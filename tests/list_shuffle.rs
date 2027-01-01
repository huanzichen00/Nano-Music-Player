use nano_music_player::{
    app::{
        action::Action,
        navigation::{Filter, Screen},
        state::{State, Target},
    },
    library::{Track, lyrics::Lyrics, playlists::Playlist},
};
use std::path::PathBuf;

fn fixture(screen: Screen) -> State {
    let mut state = State {
        tracks: [
            ("Zulu", "A", "One", 2),
            ("Shuffle Song", "A", "One", 1),
            ("Alpha", "B", "Two", 1),
        ]
        .into_iter()
        .enumerate()
        .map(|(id, (title, artist, album, number))| Track {
            path: PathBuf::from(format!("/{id}.wav")),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            number,
            genre: if id == 2 { "Jazz" } else { "Rock" }.into(),
            duration: 60.0,
            artwork: vec![],
            lyrics: Lyrics::default(),
        })
        .collect(),
        ..State::default()
    };
    state.playlists = vec![Playlist {
        id: 4,
        name: "Mix".into(),
        tracks: vec![
            state.tracks[2].path.clone(),
            PathBuf::from("/missing.wav"),
            state.tracks[0].path.clone(),
        ],
    }];
    state.navigation.open(screen);
    state
}

#[test]
fn shuffle_entry_plays_only_the_current_list_and_keeps_canonical_order() {
    for (screen, canonical) in [
        (Screen::Songs(Filter::All), vec![2, 1, 0]),
        (Screen::Songs(Filter::Genre("Rock".into())), vec![1, 0]),
        (
            Screen::Songs(Filter::Album {
                name: "One".into(),
                artist: Some("A".into()),
            }),
            vec![1, 0],
        ),
        (
            Screen::Songs(Filter::Playlist {
                id: 4,
                name: "Mix".into(),
            }),
            vec![2, 0],
        ),
        (Screen::Artist("A".into()), vec![1, 0]),
    ] {
        let mut state = fixture(screen.clone());
        state.query = "Shuffle Song".into();
        let shuffle_index = usize::from(matches!(screen, Screen::Songs(Filter::Playlist { .. })));
        assert!(matches!(
            state.rows()[shuffle_index].target,
            Target::Action(Action::ShuffleList)
        ));
        state.navigation.select(shuffle_index);
        let effects = state.apply(Action::Activate);
        assert!(!effects.is_empty());
        assert_eq!(state.navigation.current().screen, Screen::NowPlaying);
        assert!(state.shuffle);
        let mut actual = state.queue.order.clone();
        actual.sort_unstable();
        let mut expected = canonical.clone();
        expected.sort_unstable();
        assert_eq!(actual, expected, "scope {screen:?}");
        assert_eq!(state.queue.position, 0);
        assert_eq!(state.current, state.queue.current());
        state.apply(Action::ToggleShuffle);
        assert_eq!(state.queue.order, canonical, "unshuffle {screen:?}");
    }
}

#[test]
fn letter_jump_skips_shuffle_control_and_empty_shuffle_is_harmless() {
    let mut state = fixture(Screen::Songs(Filter::All));
    assert!(state.jump_to_letter('S'));
    assert_eq!(state.navigation.selected(), 2);
    assert!(matches!(state.rows()[2].target, Target::Play(1)));
    state.navigation.open(Screen::Songs(Filter::Playlist {
        id: 99,
        name: "Empty".into(),
    }));
    let previous_queue = state.queue.order.clone();
    assert_eq!(state.rows().len(), 2);
    assert!(state.apply(Action::ShuffleList).is_empty());
    assert!(!state.shuffle);
    assert_eq!(state.queue.order, previous_queue);
    assert!(matches!(
        state.navigation.current().screen,
        Screen::Songs(_)
    ));
    state.navigation.open(Screen::Settings);
    assert!(!state.supports_list_shuffle());
    assert!(state.apply(Action::ShuffleList).is_empty());
}

#[test]
fn album_lists_offer_shuffle_and_keep_tracks_in_album_order() {
    let mut state = fixture(Screen::Songs(Filter::Album {
        name: "One".into(),
        artist: Some("A".into()),
    }));
    assert!(state.supports_list_shuffle());
    assert_eq!(state.rows().len(), 3);
    assert!(matches!(
        state.rows()[0].target,
        Target::Action(Action::ShuffleList)
    ));
    assert!(matches!(state.rows()[1].target, Target::Play(1)));
    assert!(matches!(state.rows()[2].target, Target::Play(0)));
    state.navigation.select(1);
    state.apply(Action::Activate);
    assert_eq!(state.current, Some(1));
    assert_eq!(state.queue.order, [1, 0]);
    assert!(!state.shuffle);
}

#[test]
fn saved_and_smart_playlists_keep_duplicate_slots_and_skip_unavailable_tracks() {
    use nano_music_player::library::statistics::SmartPlaylist;
    for filter in [
        Filter::Playlist {
            id: 4,
            name: "Mix".into(),
        },
        Filter::SmartPlaylist(SmartPlaylist::RecentlyPlayed),
    ] {
        let mut state = fixture(Screen::Songs(filter));
        let paths = vec![
            state.tracks[0].path.clone(),
            state.tracks[1].path.clone(),
            "/unknown.wav".into(),
            state.tracks[2].path.clone(),
            state.tracks[0].path.clone(),
        ];
        state.playlists[0].tracks = paths.clone();
        state
            .smart_playlists
            .insert(SmartPlaylist::RecentlyPlayed, paths);
        state
            .unavailable_tracks
            .insert(state.tracks[1].path.clone());
        let rows = state.rows();
        assert_eq!(rows.len(), state.selection_count());
        let index = rows
            .iter()
            .position(|row| matches!(row.target, Target::Play(2)))
            .unwrap();
        state.navigation.select(index);
        state.apply(Action::Activate);
        assert_eq!(state.queue.order, [0, 2, 0]);
        assert_eq!(state.queue.position, 1);
        assert_eq!(state.current, Some(2));

        state.apply(Action::Back);
        let last = rows
            .iter()
            .rposition(|row| matches!(row.target, Target::Play(0)))
            .unwrap();
        state.navigation.select(last);
        state.apply(Action::Activate);
        assert_eq!(state.queue.position, 2);
        assert_eq!(state.current, Some(0));
        assert_eq!(state.gapless_successor(), None);
        assert!(state.advance(false).is_empty());
        state.apply(Action::SkipToPrevious);
        assert_eq!(state.current, Some(2));
    }
}

#[test]
fn artist_shuffle_keeps_folded_album_order_and_excludes_unavailable_songs() {
    let mut state = fixture(Screen::Artist("A".into()));
    for (album, number, id) in [("a", 1, 3), ("A", 2, 4), ("A", 1, 5), ("B", 0, 6)] {
        state.tracks.push(Track {
            album: album.into(),
            number,
            path: format!("/{id}.wav").into(),
            ..state.tracks[0].clone()
        });
    }
    state
        .unavailable_tracks
        .insert(state.tracks[0].path.clone());
    state.apply(Action::ShuffleList);
    state.apply(Action::ToggleShuffle);
    assert_eq!(state.queue.order, [5, 4, 3, 6, 1]);
}

#[test]
fn shuffle_round_trip_keeps_each_duplicate_in_its_original_slot() {
    let mut state = fixture(Screen::Songs(Filter::All));
    state.queue.set(vec![0, 2, 0, 1], 0, false);
    state.queue.position = 2;
    state.start(0);
    state.apply(Action::ToggleShuffle);
    assert_eq!(state.queue.position, 0);
    assert_eq!(state.queue.current(), Some(0));
    state.apply(Action::ToggleShuffle);
    assert_eq!(state.queue.position, 2);
    assert_eq!(state.gapless_successor(), Some((3, 1)));

    state.apply(Action::ToggleShuffle);
    state.queue.position = state.queue.order.iter().rposition(|&id| id == 0).unwrap();
    state.apply(Action::ToggleShuffle);
    assert_eq!(state.queue.position, 0);
    assert_eq!(state.gapless_successor(), Some((1, 2)));
}

#[test]
fn library_changes_keep_the_selected_duplicate_when_rows_shift() {
    let mut state = fixture(Screen::Songs(Filter::Playlist {
        id: 4,
        name: "Mix".into(),
    }));
    state.playlists[0].tracks.push(state.tracks[2].path.clone());
    // Edit, Shuffle, track 2, track 0, track 2.
    state.navigation.select(4);
    let other = state.tracks[0].clone();
    state.mark_track_available(&other.path, false);
    assert_eq!(state.navigation.selected(), 3);
    state.merge_library(vec![other]);
    assert_eq!(state.navigation.selected(), 4);
    state.apply(Action::Activate);
    assert_eq!(state.queue.position, 2);
    assert_eq!(state.current, Some(2));
}

#[test]
fn search_history_and_song_actions_resolve_the_same_visible_rows() {
    use nano_music_player::app::state::Effect;
    let directory = tempfile::tempdir().unwrap();
    let mut state = fixture(Screen::Search);
    for query in ["first", "second"] {
        state
            .search_history
            .update(directory.path(), &Screen::Search, query, false)
            .unwrap();
    }
    state.navigation.select(0);
    assert_eq!(state.lyrics_target(), None);
    assert!(
        matches!(state.apply(Action::Activate).as_slice(), [Effect::RecallSearch(term)] if term == "second")
    );

    let rows = state.rows();
    assert_eq!(rows.len(), 5);
    for (index, row) in rows.iter().enumerate().skip(2) {
        let Target::Play(id) = row.target else {
            panic!("expected a song")
        };
        state.navigation.select(index);
        assert_eq!(state.lyrics_target(), Some(id));
        state.apply(Action::Activate);
        assert_eq!(state.current, Some(id));
        assert_eq!(state.queue.position, index - 2);
        state.apply(Action::Back);
    }
    let previous = state.queue.order.clone();
    state.navigation.select(rows.len());
    assert!(state.apply(Action::Activate).is_empty());
    assert_eq!(state.queue.order, previous);
    assert_eq!(state.navigation.current().screen, Screen::Search);
}

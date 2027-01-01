use super::*;
use crate::library::{Track, lyrics::Lyrics};

fn fixture(directory: &std::path::Path) -> Controller {
    let mut controller = Controller::new(directory.to_owned());
    controller.state.merge_library(
        (0..20)
            .map(|id| Track {
                path: directory.join(format!("song-{id:02}.wav")),
                title: format!("Song {id:02}"),
                artist: "Artist".into(),
                album: format!("Album {}", id / 5),
                genre: "Genre".into(),
                number: id + 1,
                duration: 120.0,
                artwork: Vec::new(),
                lyrics: Lyrics::parse("[00:00]First line\n[00:10]Second line"),
            })
            .collect(),
    );
    // Exercise projection directly: no audio command or worker poll is needed.
    // Artist-photo downloads remain disabled for reusable controllers.
    controller.state.current = Some(0);
    controller.state.status = PlaybackStatus::Playing;
    controller.state.navigation.open(Screen::Songs(Filter::All));
    controller
}

#[test]
fn progress_sync_reuses_rows_and_does_not_restart_screen_transitions() {
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = fixture(directory.path());
    controller.state.navigation.select(4);
    let ui = AppWindow::new().unwrap();
    controller.initialize(&ui);
    let rows = ui.get_rows();
    let library_rows = controller.library_rows.clone();
    let generation = ui.get_screen_transition_generation();
    let selection = ui.get_selected();

    for position in [1.0, 12.5, 31.0] {
        controller.state.position = position;
        controller.sync(&ui);

        assert!(Rc::ptr_eq(&controller.library_rows, &library_rows));
        assert!(
            ui.get_rows() == rows,
            "progress must retain the Slint model"
        );
        assert_eq!(ui.get_screen_transition_generation(), generation);
        assert_eq!(ui.get_selected(), selection);
        assert!((ui.get_progress() - (position / 120.0) as f32).abs() < f32::EPSILON);
    }
    assert_eq!(ui.get_elapsed(), "0:31");
    assert_eq!(ui.get_remaining(), "−1:29");
    controller.state.position = 31.25;
    controller.sync(&ui);
    assert_eq!(ui.get_elapsed(), "0:31");
    assert_eq!(ui.get_remaining(), "−1:28");
    assert_eq!(ui.get_progress(), (31.25 / 120.0) as f32);
    controller.state.position = 31.0;
    controller.sync(&ui);
    assert_eq!(ui.get_remaining(), "−1:29");
    assert_eq!(ui.get_active_lyric(), 1);
    assert!(ui.get_playing());
}

#[test]
fn navigation_captures_source_rows_selection_and_scroll_before_destination_sync() {
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = fixture(directory.path());
    controller.state.navigation.select(11);
    let ui = AppWindow::new().unwrap();
    controller.initialize(&ui);
    ui.set_list_scroll_y(-120.0);
    let source_rows = ui.get_rows();
    let source_scroll = ui.get_list_scroll_y();
    let source_selection = ui.get_selected();
    let generation = ui.get_screen_transition_generation();

    controller
        .state
        .navigation
        .open(Screen::Groups(Group::Albums));
    controller.sync(&ui);

    assert!(ui.get_previous_rows() == source_rows);
    assert_eq!(ui.get_previous_selected(), source_selection);
    assert_eq!(ui.get_previous_list_scroll_y(), source_scroll);
    assert_eq!(ui.get_previous_screen_title(), "Songs");
    assert_eq!(ui.get_screen_title(), "Albums");
    assert_eq!(ui.get_selected(), 0);
    assert_eq!(ui.get_list_scroll_y(), 0.0);
    assert_eq!(ui.get_transition_direction(), 1);
    assert_eq!(ui.get_screen_transition_generation(), generation + 1);
    assert_eq!(ui.get_rows().row_count(), 5);
    assert!(ui.get_rows() != source_rows);
    let destination_rows = ui.get_rows();

    controller.state.navigation.select(2);
    controller.state.position = 17.5;
    controller.sync(&ui);

    assert!(ui.get_rows() == destination_rows);
    assert!(ui.get_previous_rows() == source_rows);
    assert_eq!(ui.get_selected(), 2);
    assert_eq!(ui.get_previous_selected(), source_selection);
    assert_eq!(ui.get_previous_list_scroll_y(), source_scroll);
    assert_eq!(ui.get_screen_transition_generation(), generation + 1);
}

#[test]
fn silent_fifo_cache_updates_refresh_current_lyrics_without_replacing_a_newer_notice() {
    use crate::translation::{Request, TargetLanguage};
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = fixture(directory.path());
    let first = controller.state.tracks[0].clone();
    let second = controller.state.tracks[1].clone();
    let request = Request {
        request_id: 1,
        track_id: first.path.clone(),
        target: TargetLanguage::English,
        provider_version: format!(
            "{}:{}",
            crate::translation::PROMPT_VERSION,
            crate::ai::DEFAULT_MODEL
        ),
        source: LyricsService::source(&first),
    };
    let value = |text: &str| {
        request
            .validate_response(&serde_json::json!({"translations": [text, "second"]}).to_string())
            .unwrap()
    };
    controller.lyrics.insert_cached_for_test(value("old"));
    controller.lyrics.set_translation_generation_for_test(1);
    controller.settings.translation_target = TargetLanguage::English;
    let ui = AppWindow::new().unwrap();
    controller.initialize(&ui);
    assert_eq!(ui.get_translated_lines().row_data(0).unwrap(), "old");

    // Regenerate A, remove B while browsing it, then return to A before either
    // durable completion is polled. Both notices must remain silent on A.
    controller.lyrics.apply_translation_result(
        request.clone(),
        Ok(value("new")),
        Some(&first),
        TargetLanguage::English,
    );
    controller
        .lyrics
        .remove_translation(Some(&second), TargetLanguage::English)
        .unwrap();
    controller.state.notice = "A newer operation".into();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while controller.lyrics.translation_busy() {
        controller.poll_translation(&ui);
        assert!(
            std::time::Instant::now() < deadline,
            "translation writer timed out"
        );
        std::thread::yield_now();
    }
    assert_eq!(ui.get_translated_lines().row_data(0).unwrap(), "new");
    assert_eq!(controller.state.notice, "A newer operation");
}

#[test]
fn artist_lists_reuse_the_published_projection_until_rows_change() {
    use crate::library::statistics::{StatisticsArtist, StatisticsSnapshot};
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut c = fixture(directory.path());
    let ui = AppWindow::new().unwrap();
    let mut artists = Vec::new();
    let template = c.state.tracks[0].clone();
    c.state.tracks.clear();
    for i in 0..500 {
        let name = format!("Artist {i}");
        let mut paths = Vec::new();
        for j in (0..20).rev() {
            let path = directory.path().join(format!("{i}-{j:02}.flac"));
            paths.push(path.clone());
            c.state.tracks.push(Track {
                path,
                artist: name.clone(),
                artwork: vec![1],
                ..template.clone()
            });
        }
        artists.push(StatisticsArtist {
            name,
            paths,
            plays: 1,
        });
    }
    c.state.statistics.snapshot = Some(StatisticsSnapshot {
        total_plays: 500,
        top_artists: artists,
        top_albums: vec![],
        top_tracks: vec![],
        recently_played: vec![],
        daily_plays: vec![],
        history_limited: false,
    });
    c.state
        .navigation
        .open(Screen::Statistics(StatisticsPage::Artists));
    c.initialize(&ui);
    assert_eq!(c.statistics_items.row_count(), 500);
    assert_eq!(c.statistics_artists[499].as_deref(), Some("Artist 499"));
    assert_eq!(c.row_artwork[499], Some(9999));
    let model = c.statistics_items.clone();
    for _ in 0..5 {
        c.sync(&ui);
        assert!(Rc::ptr_eq(&model, &c.statistics_items));
    }
    c.state
        .unavailable_tracks
        .insert(c.state.tracks[9999].path.clone());
    c.rows_dirty = true;
    c.sync(&ui);
    assert_eq!(c.row_artwork[499], Some(9998));
    c.state.navigation.open(Screen::Music);
    c.sync(&ui);
    assert!(c.statistics_artists.is_empty());
    assert!(c.statistics_detail_artwork.is_none());
}

#[test]
fn details_follow_the_selected_path_through_reordering_and_close_when_removed() {
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut c = fixture(directory.path());
    let ui = AppWindow::new().unwrap();
    c.initialize(&ui);
    c.state.navigation.select(4);
    c.toggle_track_details(&ui);
    let path = c.state.tracks[3].path.clone();
    assert_eq!(c.details_track, Some((3, path.clone())));
    c.state.current = Some(2);
    c.state.tracks.swap(3, 12);
    c.sync(&ui);
    assert_eq!(c.details_track, Some((12, path)));
    assert_eq!(ui.get_details_title(), "Song 03");
    c.state.tracks.remove(12);
    c.sync(&ui);
    assert!(!ui.get_track_details_open());
    assert!(c.details_track.is_none());
}

#[test]
fn word_highlight_tracks_paused_seeks_and_clears_without_rebuilding_lines() {
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = fixture(directory.path());
    controller.state.tracks[0].lyrics =
        Lyrics::parse("[00:01]<00:01.1>夜<00:01.5>空 <00:02>**blue**<00:03>\n[00:04]plain words");
    controller.state.status = PlaybackStatus::Paused;
    controller.state.navigation.open(Screen::NowPlaying);
    let ui = AppWindow::new().unwrap();
    controller.initialize(&ui);
    let lines = ui.get_lyric_lines();
    for (position, expected) in [
        (0.9, ""),
        (1.0, ""),
        (1.1, "夜"),
        (1.5, "空 "),
        (2.5, "**blue**"),
        (3.0, ""),
        (4.0, "plain"),
        (5.5, "words"),
        (7.0, ""),
        (1.1, "夜"),
    ] {
        controller.state.position = position;
        controller.sync(&ui);
        let word = ui.get_lyric_highlight();
        assert_eq!(word.current, expected);
        if !expected.is_empty() && position < 4.0 {
            assert_eq!(
                format!("{}{}{}", word.before, word.current, word.after),
                "夜空 **blue**"
            );
        }
        assert!(ui.get_lyric_lines() == lines);
    }
    controller.state.current = Some(1);
    controller.sync(&ui);
    assert_eq!(ui.get_lyric_highlight().current, "First");
}

#[test]
fn estimated_words_respect_unicode_line_boundaries_and_track_end() {
    let directory = tempfile::tempdir().unwrap();
    let mut controller = fixture(directory.path());
    let track = &mut controller.state.tracks[0];
    track.lyrics = Lyrics::parse("[00:00]夜，空！\n[00:02]…\n[00:04]don't stop");
    track.duration = 5.0;
    let estimate = &mut controller.estimated_words;
    for (position, expected) in [
        (0.0, "夜"),
        (1.0, "空"),
        (2.0, ""),
        (4.0, "don't"),
        (4.5, "stop"),
        (5.0, ""),
        (0.5, "夜"),
    ] {
        let index = track.lyrics.active(position).unwrap();
        let word = estimate.highlight(track, index, position);
        assert_eq!(word.current, expected);
        if !expected.is_empty() {
            assert_eq!(
                format!("{}{}{}", word.before, word.current, word.after),
                track.lyrics.timed[index].text
            );
        }
    }
}

#[test]
fn navigation_reuses_only_current_list_counts() {
    i_slint_backend_testing::init_no_event_loop();
    let dir = tempfile::tempdir().unwrap();
    let mut c = fixture(dir.path());
    let ui = AppWindow::new().unwrap();
    c.initialize(&ui);
    assert_eq!(c.published_row_count(), Some(21));
    c.state.navigation.select(20);
    c.execute(&ui, Action::SelectNext);
    assert_eq!(c.state.navigation.selected(), 20);
    c.state.navigation.open(Screen::Search);
    assert_eq!(c.published_row_count(), None);
    c.sync(&ui);
    c.state.query = "Song 01".into();
    assert_eq!(c.published_row_count(), None);
    c.execute(&ui, Action::SelectNext);
    assert_eq!(c.state.navigation.selected(), 0);
    assert_eq!(c.published_row_count(), Some(1));
    c.rows_dirty = true;
    assert_eq!(c.published_row_count(), None);
    c.state.navigation.open(Screen::NowPlaying);
    c.sync(&ui);
    assert_eq!(c.published_row_count(), None);
}

#[test]
#[ignore = "manual comparison of desktop selection count paths"]
fn profile_published_row_count() {
    i_slint_backend_testing::init_no_event_loop();
    let dir = tempfile::tempdir().unwrap();
    let mut c = fixture(dir.path());
    let template = c.state.tracks[0].clone();
    c.state.tracks = (0..10_000)
        .map(|i| Track {
            artist: format!("Artist {}", i % 500),
            path: dir.path().join(format!("{i}.wav")),
            ..template.clone()
        })
        .collect();
    c.state.navigation.open(Screen::Groups(Group::Artists));
    let ui = AppWindow::new().unwrap();
    c.initialize(&ui);
    for cached in [false, true] {
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let controller = std::hint::black_box(&c);
            let count = if cached {
                controller.published_row_count().unwrap()
            } else {
                controller.state.selection_count()
            };
            assert_eq!(count, 500);
        }
        eprintln!("published={cached}, 100 counts: {:?}", start.elapsed());
    }
}

#[test]
fn published_song_rows_keep_metadata_headers_and_duplicate_slots() {
    i_slint_backend_testing::init_no_event_loop();
    let dir = tempfile::tempdir().unwrap();
    let mut c = fixture(dir.path());
    let ui = AppWindow::new().unwrap();
    c.state.language = Language::SimplifiedChinese;
    c.state.tracks[3].title = "Settings".into();
    c.state.tracks[3].artist = "Music".into();
    c.state.playlists.push(crate::library::playlists::Playlist {
        id: 42,
        name: "Test".into(),
        tracks: [3, 1, 3].map(|id| c.state.tracks[id].path.clone()).to_vec(),
    });
    c.state.navigation.open(Screen::Songs(Filter::Playlist {
        id: 42,
        name: "Test".into(),
    }));
    c.initialize(&ui);
    assert_eq!(c.published_songs, [3, 1, 3]);
    assert_eq!(ui.get_rows().row_count(), 5);
    for index in [2, 4] {
        let row = ui.get_rows().row_data(index).unwrap();
        assert_eq!(row.title, "Settings");
        assert_eq!(row.subtitle, "Music");
        assert!(!row.setting && !row.chevron && !row.show_artwork);
    }
    c.state.navigation.select(4);
    c.toggle_track_details(&ui);
    assert_eq!(ui.get_details_title(), "Settings");
    c.close_track_details(&ui);
    c.execute(&ui, Action::Activate);
    assert_eq!(c.state.queue.order, [3, 1, 3]);
    assert_eq!(c.state.queue.position, 2);
    c.state.navigation.open(Screen::Search);
    c.state.query = "Song 01".into();
    c.sync(&ui);
    assert_eq!(c.published_songs, [1]);
    assert_eq!(ui.get_rows().row_count(), 1);
}

#[test]
fn activation_recomputes_an_unpublished_search_before_starting_playback() {
    i_slint_backend_testing::init_no_event_loop();
    let dir = tempfile::tempdir().unwrap();
    let mut c = fixture(dir.path());
    let ui = AppWindow::new().unwrap();
    c.state.navigation.open(Screen::Search);
    c.state.query = "Song 01".into();
    c.initialize(&ui);
    assert_eq!(c.published_songs, [1]);
    c.state.query = "Song 04".into();
    c.execute(&ui, Action::Activate);
    assert_eq!(c.state.queue.order, [4]);
    assert_eq!(c.state.current, Some(4));
}

#[test]
#[ignore = "manual comparison of local queue construction with and without a published list"]
fn profile_published_queue() {
    i_slint_backend_testing::init_no_event_loop();
    let dir = tempfile::tempdir().unwrap();
    let mut c = fixture(dir.path());
    let template = c.state.tracks[0].clone();
    c.state.tracks = (0..10_000)
        .map(|i| Track {
            title: format!("Song {:05}", (i * 7919) % 10_000),
            path: dir.path().join(format!("{i}.wav")),
            ..template.clone()
        })
        .collect();
    let ui = AppWindow::new().unwrap();
    c.initialize(&ui);
    c.state.navigation.select(5001);
    let list = crate::app::state::PublishedList {
        row_count: c.published_row_count().unwrap(),
        songs: &c.published_songs,
    };
    for cached in [false, true] {
        let start = std::time::Instant::now();
        for _ in 0..20 {
            let effects = c
                .state
                .apply_with_list(Action::Activate, cached.then_some(list));
            assert!(!effects.is_empty());
            assert_eq!(c.state.queue.position, 5000);
            assert_eq!(c.state.queue.order, c.published_songs);
            c.state.navigation.back();
        }
        eprintln!(
            "published={cached}, 20 queue activations: {:?}",
            start.elapsed()
        );
    }
}

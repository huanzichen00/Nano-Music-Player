//! List ordering, group artwork and keyboard selection for the current screen.
use super::*;

impl State {
    pub fn supports_list_shuffle(&self) -> bool {
        matches!(
            self.navigation.current().screen,
            Screen::Songs(_) | Screen::Artist(_)
        )
    }

    /// Keep ordered IDs separate so desktop rendering can borrow track metadata.
    pub(in crate::app) fn list_parts(&self) -> (Vec<Row>, Vec<usize>) {
        let menu = self.menu_rows();
        let songs = if self.is_song_list() {
            self.song_ids()
        } else {
            Vec::new()
        };
        (menu, songs)
    }

    pub fn rows(&self) -> Vec<Row> {
        let (mut rows, songs) = self.list_parts();
        rows.extend(songs.into_iter().map(|id| Row {
            title: self.tracks[id].title.clone(),
            subtitle: self.tracks[id].artist.clone(),
            artwork_id: None,
            target: Target::Play(id),
        }));
        rows
    }

    /// Song lists append their tracks after these controls and history entries.
    pub(super) fn menu_rows(&self) -> Vec<Row> {
        if self.navigation.current().screen == Screen::Search && self.query.trim().is_empty() {
            return self.search_history.rows(&Screen::Search);
        }
        let mut rows = self.list_rows();
        if self.supports_list_shuffle() {
            rows.insert(
                0,
                Row {
                    title: "Shuffle".into(),
                    subtitle: String::new(),
                    artwork_id: None,
                    target: Target::Action(Action::ShuffleList),
                },
            );
        }
        if matches!(
            self.navigation.current().screen,
            Screen::Songs(Filter::Playlist { .. })
        ) {
            rows.insert(
                0,
                Row {
                    title: "Edit".into(),
                    subtitle: String::new(),
                    artwork_id: None,
                    target: Target::Action(Action::EditPlaylist),
                },
            );
        }
        rows
    }

    fn list_rows(&self) -> Vec<Row> {
        if self.navigation.current().screen.is_statistics() {
            return self
                .statistics_entries()
                .into_iter()
                .map(|entry| entry.row)
                .collect();
        }
        if let Some(rows) = self.podcast_rows() {
            return rows;
        }
        if let Some(rows) = self.settings_rows() {
            return rows;
        }
        let row = |title: &str, target| Row {
            title: title.to_owned(),
            subtitle: String::new(),
            artwork_id: None,
            target,
        };
        let to = |title: &str, screen| row(title, Target::Screen(screen));
        match &self.navigation.current().screen {
            Screen::NetEase(page) => self.netease_rows(page),
            Screen::Videos => {
                std::iter::once(row("Import Videos…", Target::Action(Action::ImportVideos)))
                    .chain(self.videos.iter().enumerate().map(|(id, video)| Row {
                        title: video.title.clone(),
                        subtitle: format!(
                            "{}:{:02} · {}",
                            video.duration as u64 / 60,
                            video.duration as u64 % 60,
                            video.video_codec
                        ),
                        artwork_id: None,
                        target: Target::PlayVideo(id),
                    }))
                    .collect()
            }
            Screen::Lyrics(id) => vec![
                Row {
                    title: "Import / Replace Lyrics…".into(),
                    subtitle: self
                        .tracks
                        .get(*id)
                        .map_or_else(String::new, |t| t.title.clone()),
                    artwork_id: None,
                    target: Target::Action(Action::ImportLyrics),
                },
                row("Remove Lyrics", Target::Action(Action::RemoveLyrics)),
                Row {
                    title: "Use Automatic Lyrics".into(),
                    subtitle: "From audio tags and nearby files".into(),
                    artwork_id: None,
                    target: Target::Action(Action::AutomaticLyrics),
                },
                row("Generate Romaji", Target::Action(Action::GenerateRomaji)),
                row(
                    "Cancel Romaji Generation",
                    Target::Action(Action::CancelRomaji),
                ),
                row("Remove Romaji", Target::Action(Action::RemoveRomaji)),
                row("Show / Hide Romaji", Target::Action(Action::ToggleRomaji)),
                to("Find Lyrics", Screen::LyricsSearch(*id)),
            ],
            Screen::LyricSongs => {
                let mut songs: Vec<_> = self
                    .tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, track)| self.track_available(track))
                    .collect();
                songs.sort_by_cached_key(|(_, track)| track_title_key(track));
                songs
                    .into_iter()
                    .map(|(id, track)| Row {
                        title: track.title.clone(),
                        subtitle: track.artist.clone(),
                        artwork_id: None,
                        target: Target::Screen(Screen::LyricsSearch(id)),
                    })
                    .collect()
            }
            Screen::LyricsSearch(id) => self
                .tracks
                .get(*id)
                .map(|track| {
                    vec![
                        Row {
                            title: track.title.clone(),
                            subtitle: track.artist.clone(),
                            artwork_id: None,
                            target: Target::Screen(Screen::LyricSongs),
                        },
                        Row {
                            title: "Find Lyrics Online".into(),
                            subtitle: self
                                .lyrics_lookup_status
                                .get(&track.path)
                                .cloned()
                                .unwrap_or_else(|| {
                                    if track.lyrics.is_empty() {
                                        "Search online sources"
                                    } else {
                                        "Lyrics are already available"
                                    }
                                    .into()
                                }),
                            artwork_id: None,
                            target: Target::FindLyrics(*id),
                        },
                        row(
                            "Cancel Lyric Search",
                            Target::Translation(crate::translation::Command::Cancel),
                        ),
                        Row {
                            title: "Lyrics for Track".into(),
                            subtitle: "Import, replace or choose file lyrics".into(),
                            artwork_id: None,
                            target: Target::Screen(Screen::Lyrics(*id)),
                        },
                        row("DeepSeek API…", Target::Action(Action::ConfigureDeepSeek)),
                    ]
                })
                .unwrap_or_default(),
            Screen::Shortcuts => Action::CUSTOMIZABLE
                .iter()
                .map(|action| Row {
                    title: action.title().into(),
                    subtitle: String::new(),
                    artwork_id: None,
                    target: Target::Shortcut(*action),
                })
                .chain(std::iter::once(row(
                    "Restore All Defaults",
                    Target::Action(Action::RestoreShortcuts),
                )))
                .collect(),
            Screen::Music => vec![
                Row {
                    title: "Now Playing".into(),
                    subtitle: if let Some(episode) = self.podcasts.current() {
                        episode.title.clone()
                    } else if self.video_active {
                        self.video_current
                            .and_then(|id| self.videos.get(id))
                            .map(|track| track.title.clone())
                            .unwrap_or_default()
                    } else {
                        self.playing_track()
                            .map(|track| track.title.clone())
                            .unwrap_or_default()
                    },
                    artwork_id: None,
                    target: Target::Screen(Screen::NowPlaying),
                },
                row("Genius Mixes", Target::GeniusPreview),
                to("Playlists", Screen::Groups(Group::Playlists)),
                to("Artists", Screen::Groups(Group::Artists)),
                to("Albums", Screen::Groups(Group::Albums)),
                to("Songs", Screen::Songs(Filter::All)),
                to("Genres", Screen::Groups(Group::Genres)),
                row("Search", Target::Action(Action::Search)),
                to(
                    "NetEase Music",
                    Screen::NetEase(crate::app::navigation::NetEasePage::Home),
                ),
                row("Import Music…", Target::Action(Action::ImportFolder)),
            ],
            Screen::Groups(Group::Playlists) => {
                let available: HashSet<_> = self
                    .tracks
                    .iter()
                    .filter(|track| self.track_available(track))
                    .map(|track| &track.path)
                    .collect();
                let mut playlists: Vec<_> = self.playlists.iter().collect();
                playlists.sort_by_cached_key(|p| (p.name.to_lowercase(), p.name.clone(), p.id));
                let mut rows = vec![
                    row("Add", Target::Action(Action::NewPlaylist)),
                    row("Edit", Target::Action(Action::EditPlaylist)),
                    row("Genius", Target::GeniusPreview),
                    Row {
                        title: "My Top Rated".into(),
                        subtitle: format!("{} songs", self.top_rated().count()),
                        artwork_id: None,
                        target: Target::Screen(Screen::Songs(Filter::TopRated)),
                    },
                ];
                let smart_row = |kind: crate::library::statistics::SmartPlaylist| Row {
                    title: kind.label().into(),
                    subtitle: format!(
                        "{} songs",
                        self.smart_playlists.get(&kind).map_or(0, Vec::len)
                    ),
                    artwork_id: None,
                    target: Target::Screen(Screen::Songs(Filter::SmartPlaylist(kind))),
                };
                rows.push(smart_row(
                    crate::library::statistics::SmartPlaylist::RecentlyPlayed,
                ));
                rows.extend(playlists.into_iter().map(|playlist| Row {
                    title: playlist.name.clone(),
                    subtitle: format!(
                            "{} songs",
                            playlist
                                .tracks
                                .iter()
                                .filter(|path| available.contains(path))
                                .count()
                        ),
                    artwork_id: None,
                    target: Target::Screen(Screen::Songs(Filter::Playlist {
                        id: playlist.id,
                        name: playlist.name.clone(),
                    })),
                }));
                rows.extend(
                    crate::library::statistics::SmartPlaylist::ALL
                        .into_iter()
                        .filter(|kind| {
                            *kind != crate::library::statistics::SmartPlaylist::RecentlyPlayed
                        })
                        .map(smart_row),
                );
                rows
            }
            Screen::Groups(Group::Albums) => {
                let mut rows = self.group_rows(&Group::Albums, None);
                rows.insert(
                    0,
                    Row {
                        title: "All Songs".into(),
                        subtitle: format!(
                            "{} songs",
                            self.tracks
                                .iter()
                                .filter(|track| self.track_available(track))
                                .count()
                        ),
                        artwork_id: None,
                        target: Target::Screen(Screen::Songs(Filter::All)),
                    },
                );
                rows
            }
            Screen::Groups(group) => self.group_rows(group, None),
            Screen::Artist(artist) => self.group_rows(&Group::Albums, Some(artist)),
            _ => Vec::new(),
        }
    }

    fn playlist_paths(&self) -> Option<&[PathBuf]> {
        match &self.navigation.current().screen {
            Screen::Songs(Filter::Playlist { id, .. }) => Some(
                self.playlists
                    .iter()
                    .find(|playlist| playlist.id == *id)
                    .map_or(&[], |playlist| playlist.tracks.as_slice()),
            ),
            Screen::Songs(Filter::SmartPlaylist(kind)) => {
                Some(self.smart_playlists.get(kind).map_or(&[], Vec::as_slice))
            }
            _ => None,
        }
    }

    /// Resolve in saved order. Repeated entries remain distinct queue positions.
    fn ids_for_paths(&self, paths: &[PathBuf]) -> Vec<usize> {
        if paths.is_empty() {
            return Vec::new();
        }
        let by_path: HashMap<_, _> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| self.track_available(track))
            .map(|(id, track)| (&track.path, id))
            .collect();
        paths
            .iter()
            .filter_map(|path| by_path.get(path).copied())
            .collect()
    }

    pub(super) fn song_ids(&self) -> Vec<usize> {
        if let Some(paths) = self.playlist_paths() {
            return self.ids_for_paths(paths);
        }
        if matches!(
            self.navigation.current().screen,
            Screen::Songs(Filter::TopRated)
        ) {
            return self.ranked_songs();
        }
        let mut ids: Vec<_> = self.matching_tracks().map(|(id, _)| id).collect();
        if matches!(
            self.navigation.current().screen,
            Screen::Songs(
                Filter::Album { .. }
                    | Filter::Statistics {
                        album_order: true,
                        ..
                    }
            )
        ) {
            ids.sort_by_cached_key(|&id| {
                let track = &self.tracks[id];
                (
                    track.number == 0,
                    track.number,
                    track.title.to_lowercase(),
                    &track.title,
                    track.path.to_string_lossy(),
                )
            });
        } else {
            ids.sort_by_cached_key(|&id| track_title_key(&self.tracks[id]));
        }
        ids
    }

    /// Artist shuffle excludes guest credits even though opening an album includes them.
    pub(super) fn artist_song_ids(&self, artist: &str) -> Vec<usize> {
        let mut albums = BTreeMap::<&str, Vec<usize>>::new();
        for (id, track) in self.tracks.iter().enumerate() {
            if track.artist == artist && self.track_available(track) {
                albums.entry(&track.album).or_default().push(id);
            }
        }
        // BTreeMap provides the case-sensitive tie break for the stable folded sort.
        let mut albums: Vec<_> = albums.into_iter().collect();
        albums.sort_by_cached_key(|(name, _)| name.to_lowercase());
        albums
            .into_iter()
            .flat_map(|(_, mut ids)| {
                ids.sort_by_cached_key(|&id| {
                    let track = &self.tracks[id];
                    (
                        track.number == 0,
                        track.number,
                        track.title.to_lowercase(),
                        &track.title,
                        &track.path,
                    )
                });
                ids
            })
            .collect()
    }

    /// The same filter drives row construction and cheap selection counts. No
    /// persistent index can safely outlive direct edits to the public State.
    fn matching_tracks(&self) -> impl Iterator<Item = (usize, &Track)> {
        let matches = self.navigation.current().screen.track_filter(&self.query);
        self.tracks
            .iter()
            .enumerate()
            .filter(move |(_, track)| self.track_available(track) && matches(track))
    }

    fn available_path_count(&self, paths: &[PathBuf]) -> usize {
        let available: HashSet<_> = self
            .tracks
            .iter()
            .filter(|track| self.track_available(track))
            .map(|track| &track.path)
            .collect();
        paths.iter().filter(|path| available.contains(path)).count()
    }

    fn group_rows(&self, group: &Group, artist: Option<&str>) -> Vec<Row> {
        let mut groups: BTreeMap<&str, GroupedTracks<'_>> = BTreeMap::new();
        for (id, track) in self.tracks.iter().enumerate() {
            if !self.track_available(track) {
                continue;
            }
            if artist.is_some_and(|artist| track.artist != artist) {
                continue;
            }
            let entry = groups.entry(group_name(track, group)).or_default();
            if *group == Group::Albums {
                entry.artists.insert(track.artist.as_str());
            }
            if matches!(group, Group::Artists | Group::Albums) && !track.artwork.is_empty() {
                let key = (
                    track.album.to_lowercase(),
                    track.album.as_str(),
                    track.title.to_lowercase(),
                    track.title.as_str(),
                    track.path.to_string_lossy(),
                );
                if entry
                    .artwork
                    .as_ref()
                    .is_none_or(|(_, current)| key < *current)
                {
                    entry.artwork = Some((id, key));
                }
            }
        }
        let mut rows: Vec<_> = groups
            .into_iter()
            .map(|(name, entry)| Row {
                title: name.to_owned(),
                subtitle: if *group == Group::Albums {
                    artist
                        .map(str::to_owned)
                        .unwrap_or_else(|| entry.artists.into_iter().collect::<Vec<_>>().join(", "))
                } else {
                    String::new()
                },
                artwork_id: entry.artwork.map(|(id, _)| id),
                target: Target::Screen(match group {
                    Group::Artists => Screen::Artist(name.to_owned()),
                    Group::Albums => Screen::Songs(Filter::Album {
                        name: name.to_owned(),
                        // The artist narrows album discovery, not album membership:
                        // guest credits and compilations still open the full release.
                        artist: None,
                    }),
                    _ => Screen::Songs(Filter::Genre(name.to_owned())),
                }),
            })
            .collect();
        sort_rows(&mut rows);
        rows
    }

    pub fn supports_letter_jump(&self) -> bool {
        matches!(
            self.navigation.current().screen,
            Screen::Groups(Group::Artists | Group::Albums | Group::Genres | Group::Playlists)
                | Screen::Artist(_)
                | Screen::Songs(_)
                | Screen::Search
        )
    }

    pub fn jump_to_letter(&mut self, letter: char) -> bool {
        if !letter.is_ascii_alphabetic() || !self.supports_letter_jump() {
            return false;
        }
        let rows = self.rows();
        if let Some(index) = rows.iter().position(|row| {
            !matches!(
                row.target,
                Target::Action(Action::ShuffleList | Action::EditPlaylist)
            ) && row
                .title
                .chars()
                .next()
                .is_some_and(|c| c.eq_ignore_ascii_case(&letter))
        }) {
            self.navigation.select(index);
            true
        } else {
            false
        }
    }

    fn top_rated(&self) -> impl Iterator<Item = usize> + '_ {
        crate::library::statistics::top_rated_ids(&self.tracks, &self.ratings)
            .filter(|&id| self.track_available(&self.tracks[id]))
    }

    fn ranked_songs(&self) -> Vec<usize> {
        let mut ids: Vec<_> = self.top_rated().collect();
        ids.sort_by_cached_key(|id| {
            (
                std::cmp::Reverse(self.ratings[&self.tracks[*id].path]),
                track_title_key(&self.tracks[*id]),
            )
        });
        ids
    }

    fn song_header_count(&self) -> usize {
        match &self.navigation.current().screen {
            Screen::Songs(Filter::Playlist { .. }) => 2, // Edit and Shuffle
            Screen::Songs(_) => 1,
            Screen::Search if self.query.trim().is_empty() => {
                self.search_history.items(&Screen::Search).len()
            }
            _ => 0,
        }
    }

    fn is_song_list(&self) -> bool {
        matches!(
            self.navigation.current().screen,
            Screen::Songs(_) | Screen::Search
        )
    }

    pub(super) fn selected_song_slot(&self) -> Option<usize> {
        if !self.is_song_list() {
            return None;
        }
        self.navigation
            .selected()
            .checked_sub(self.song_header_count())
    }

    // Desktop merges keep track IDs stable. Only the ordinal among matching
    // entries survives unrelated rows disappearing or reappearing.
    pub(super) fn selected_track_occurrence(&self) -> Option<(usize, usize)> {
        let slot = self.selected_song_slot()?;
        let ids = self.song_ids();
        let &id = ids.get(slot)?;
        let occurrence = ids[..slot].iter().filter(|&&other| other == id).count();
        Some((id, occurrence))
    }

    pub(super) fn restore_selection(&mut self, selection: Option<(usize, usize)>) {
        let previous = self.navigation.selected();
        let selected = if let Some((id, occurrence)) = selection {
            let ids = self.song_ids();
            let headers = self.song_header_count();
            ids.iter()
                .enumerate()
                .filter(|&(_, &other)| other == id)
                .nth(occurrence)
                .map_or_else(
                    || previous.min((headers + ids.len()).saturating_sub(1)),
                    |(slot, _)| headers + slot,
                )
        } else {
            previous.min(self.selection_count().saturating_sub(1))
        };
        self.navigation.select(selected);
    }

    pub fn selection_count(&self) -> usize {
        match &self.navigation.current().screen {
            Screen::Home => self.home_icons().len(),
            Screen::NowPlaying => self.now_playing_order().len(),
            Screen::VideoPlaying => 5,
            Screen::Podcasts(crate::app::navigation::PodcastPage::Playing) => 8,
            Screen::Groups(Group::Playlists) => {
                4 + crate::library::statistics::SmartPlaylist::ALL.len() + self.playlists.len()
            }
            Screen::Groups(group) => {
                self.tracks
                    .iter()
                    .filter(|track| self.track_available(track))
                    .map(|track| group_name(track, group))
                    .collect::<BTreeSet<_>>()
                    .len()
                    + usize::from(*group == Group::Albums)
            }
            Screen::Artist(artist) => {
                self.tracks
                    .iter()
                    .filter(|track| self.track_available(track))
                    .filter(|track| &track.artist == artist)
                    .map(|track| track.album.as_str())
                    .collect::<BTreeSet<_>>()
                    .len()
                    + 1
            }
            Screen::LyricSongs => self
                .tracks
                .iter()
                .filter(|track| self.track_available(track))
                .count(),
            Screen::Songs(_) | Screen::Search => {
                let count = match &self.navigation.current().screen {
                    Screen::Songs(Filter::TopRated) => self.top_rated().count(),
                    _ => self.playlist_paths().map_or_else(
                        || self.matching_tracks().count(),
                        |paths| self.available_path_count(paths),
                    ),
                };
                count + self.song_header_count()
            }
            _ => self.rows().len(),
        }
    }
}

pub(super) fn track_title_key(track: &Track) -> (String, &str, String) {
    (
        track.title.to_lowercase(),
        &track.title,
        track.path.to_string_lossy().into_owned(),
    )
}

fn sort_rows(rows: &mut [Row]) {
    rows.sort_by_cached_key(|row| (row.title.to_lowercase(), row.title.clone()));
}

type ArtworkKey<'a> = (String, &'a str, String, &'a str, std::borrow::Cow<'a, str>);

#[derive(Default)]
struct GroupedTracks<'a> {
    artists: BTreeSet<&'a str>,
    artwork: Option<(usize, ArtworkKey<'a>)>,
}

fn group_name<'a>(track: &'a Track, group: &Group) -> &'a str {
    match group {
        Group::Artists => &track.artist,
        Group::Albums => &track.album,
        _ => &track.genre,
    }
}

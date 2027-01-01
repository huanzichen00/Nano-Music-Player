//! Cloud results and the playing queue are separate snapshots. Replacing search
//! results must never change the meaning of an in-flight engine event.
use super::{
    navigation::{NetEasePage as Page, Screen},
    state::{Effect, Row, State, Target},
};
use crate::{
    audio::PlaybackStatus,
    library::Track,
    netease::{Album, Artist, Playlist, Request, Song},
};

mod resume;

// Library IDs index a Vec<Track>, and usize::MAX belongs to podcasts.
const FIRST: usize = 1 << (usize::BITS - 1);

#[derive(Clone, Debug)]
pub enum Command {
    Favorite,
    Search,
    Restore,
    Resume,
    SignIn,
    SignOut,
    Refill,
    Edit { playlist: u64, enabled: bool },
    SubmitPlaylist,
    ToggleVisibility,
    ToggleReporting,
    CheckLikes,
    ToggleLike(bool),
    Enqueue(bool),
    Dequeue,
    CopyLink,
    Details,
    Open(Page),
    More,
    Play(usize),
    Load(usize),
}

// Keep provider display choices separate from local generation and cache settings.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum LyricMode {
    #[default]
    Auto,
    Original,
    Translation,
    Romaji,
}

#[derive(Default, Debug)]
pub(crate) struct Catalog {
    pub action: Option<Song>,
    pub queue_id: Option<usize>,
    pub source_playlist: Option<(u64, String)>,
    pub stale: bool,
    pub query: String,
    pub public: bool,
    pub playlists: Vec<Playlist>,
    pub tags: Vec<String>,
    pub comments: Vec<std::sync::Arc<crate::netease::Comment>>,
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub songs: Vec<Song>,
    pub plays: Vec<Option<u64>>,
    pub more: Option<usize>,
    pub pending: Option<u64>,
    pub error: Option<&'static str>,
    pub message: &'static str,
}

impl Catalog {
    pub fn request(&self, page: &Page) -> Option<Request> {
        let offset = self.more.unwrap_or(0);
        let query = || self.query.trim().to_owned();
        Some(match page {
            Page::SavedArtists => Request::SavedArtists { offset },
            Page::SavedAlbums => Request::SavedAlbums { offset },
            Page::Login => Request::Login,
            Page::Actions { .. } | Page::ConfirmRemove { .. } => return None,
            Page::Similar { id } => Request::Similar { id: *id },
            Page::Liked => Request::Liked { offset },
            Page::Daily => Request::Daily,
            Page::Recommended => Request::Recommended,
            Page::Fm => Request::Fm,
            Page::Recent => Request::Recent,
            Page::Listening => return None,
            Page::Ranking { weekly } => Request::Ranking {
                query: if *weekly { "week" } else { "all" },
            },
            Page::PlaylistName { .. } | Page::DeletePlaylist { .. } => return None,
            Page::Manage | Page::Playlists | Page::AddTo { .. } => Request::Playlists { offset },
            Page::Tracks { id, .. } => Request::Tracks { id: *id, offset },
            Page::Search => Request::Search {
                query: query(),
                offset,
            },
            Page::SearchPlaylists => Request::SearchPlaylists {
                query: query(),
                offset,
            },
            Page::Discover | Page::Regions => return None,
            Page::ReadComment(_) => return None,
            Page::Comments { id, hot: false } => Request::Comments { id: *id, offset },
            Page::Comments { id, hot: true } => Request::HotComments { id: *id, offset },
            Page::Charts => Request::Charts,
            Page::Tags => Request::Tags,
            Page::Popular { tag } => Request::Popular {
                query: tag.clone().unwrap_or_default(),
                offset,
            },
            Page::TopArtists => Request::TopArtists { offset },
            Page::Releases { area, .. } => Request::Releases {
                query: (*area).into(),
                offset,
            },
            Page::SearchArtists => Request::Artists {
                query: query(),
                offset,
            },
            Page::SearchAlbums => Request::Albums {
                query: query(),
                offset,
            },
            Page::Artist { id, .. } => Request::Discography { id: *id, offset },
            Page::Top { id, .. } => Request::Top { id: *id },
            Page::Album { id, .. } => Request::Album { id: *id },
            Page::Home | Page::Queue | Page::Credits(_) => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Favorite {
    Artist(u64),
    Album(u64),
}

impl Favorite {
    pub fn target(screen: &Screen) -> Option<Self> {
        match screen {
            Screen::NetEase(Page::Album { id, .. }) => Some(Self::Album(*id)),
            Screen::NetEase(Page::Artist { id, .. }) => Some(Self::Artist(*id)),
            _ => None,
        }
    }
    pub fn id(self) -> u64 {
        match self {
            Self::Album(id) | Self::Artist(id) => id,
        }
    }
    pub fn page(self) -> Page {
        match self {
            Self::Album(_) => Page::SavedAlbums,
            Self::Artist(_) => Page::SavedArtists,
        }
    }
}

pub(crate) struct PlaylistManagement {
    pub token: u64,
    pub page: Page,
    pub add: Option<(Song, String)>,
}

pub(crate) struct UploadOutcome {
    pub details: String,
    pub history: UploadHistory,
}

pub(crate) enum UploadHistory {
    Unavailable,
    Pending { song: u64, start: i64 },
    Matched,
}

#[derive(Default)]
pub struct NetEaseState {
    pub(crate) latest_upload: Option<UploadOutcome>,
    pub user: Option<String>,
    pub(crate) uid: Option<u64>,
    resume: Option<resume::SavedQueue>,
    resume_dirty: bool,
    pub(crate) favorites: std::collections::HashMap<Favorite, bool>,
    pub(crate) favorite_requests: std::collections::HashMap<u64, (Favorite, Option<bool>)>,
    pub(crate) management: Option<PlaylistManagement>,
    pub account_busy: bool,
    pub restore_failed: bool,
    queue: Vec<Song>,
    pub likes: Option<std::collections::HashSet<u64>>,
    pub likes_pending: Option<u64>,
    pub changing: bool,
    pub fm: bool,
    pub fm_pending: Option<u64>,
    pub playing: Option<Track>,
    pub annotations: Option<crate::netease::Annotations>,
    preferred_lyrics: LyricMode,
}

impl NetEaseState {
    pub fn lyric_mode(&self) -> LyricMode {
        use LyricMode::*;
        let Some(lines) = &self.annotations else {
            return Original;
        };
        match self.preferred_lyrics {
            Auto | Translation if !lines.translation.is_empty() => Translation,
            Auto | Romaji if !lines.romaji.is_empty() => Romaji,
            _ => Original,
        }
    }

    pub fn song(&self, id: usize) -> Option<&Song> {
        self.queue.get(id.checked_sub(FIRST)?)
    }
}

impl State {
    pub fn playing_track(&self) -> Option<&Track> {
        let id = self.current?;
        self.tracks
            .get(id)
            .or_else(|| self.netease.song(id).and(self.netease.playing.as_ref()))
    }

    pub fn netease_active(&self) -> bool {
        self.current
            .is_some_and(|id| self.netease.song(id).is_some())
    }

    pub fn netease_lyrics_active(&self) -> bool {
        matches!(
            self.playback_owner(),
            super::state::PlaybackOwner::NetEase(_)
        )
    }

    pub(super) fn toggle_netease_lyrics(&mut self, mode: LyricMode) {
        use LyricMode::*;
        let showing = self.presentation_mode || self.lyrics_visible && self.overlay_visible;
        self.lyrics_visible = true;
        self.overlay_visible = true;
        if let Some(lines) = &self.netease.annotations {
            let missing = match mode {
                Translation if lines.translation.is_empty() => Some("No translation available"),
                Romaji if lines.romaji.is_empty() => Some("No romaji available"),
                _ => None,
            };
            if let Some(message) = missing {
                self.notice = message.into();
                return;
            }
        }
        if matches!(
            self.notice.as_str(),
            "No translation available" | "No romaji available"
        ) {
            self.notice.clear();
        }
        self.netease.preferred_lyrics = if showing && self.netease.lyric_mode() == mode {
            Original
        } else {
            mode
        };
    }

    pub(crate) fn selected_netease_song(&self) -> Option<&Song> {
        let entry = self.navigation.current();
        if entry.screen == Screen::NetEase(Page::Queue) {
            self.netease.song(*self.queue.order.get(entry.selected)?)
        } else {
            let catalog = entry.catalog.as_ref()?;
            let header = usize::from(
                self.netease.user.is_some()
                    && matches!(entry.screen, Screen::NetEase(Page::Album { .. })),
            );
            catalog
                .action
                .as_ref()
                .or_else(|| catalog.songs.get(entry.selected.checked_sub(header)?))
        }
    }

    pub(crate) fn enqueue_netease(&mut self, song: Song, next: bool) {
        if !self.netease_active() || self.queue.current() != self.current {
            return;
        }
        let id = FIRST + self.netease.queue.len();
        self.netease.queue.push(song);
        self.queue.enqueue_request(id, next);
        self.notice = if next {
            "Queued next"
        } else {
            "Added to queue"
        }
        .into();
    }

    pub(crate) fn extend_fm(&mut self, songs: Vec<Song>) {
        if !self.netease_active() || !self.netease.fm {
            return;
        }
        for song in songs {
            if self
                .netease
                .queue
                .iter()
                .rev()
                .take(20)
                .any(|s| s.id == song.id)
            {
                continue;
            }
            self.queue.append(FIRST + self.netease.queue.len());
            self.netease.queue.push(song);
        }
    }

    pub(super) fn play_netease(&mut self, index: usize) -> Vec<Effect> {
        let id = if self.navigation.current().screen == Screen::NetEase(Page::Queue) {
            let Some(&id) = self.queue.order.get(index) else {
                return Vec::new();
            };
            if self.netease.song(id).is_none() {
                return Vec::new();
            }
            self.queue.move_to(index);
            id
        } else {
            let Some(catalog) = self.navigation.current().catalog.as_ref() else {
                return Vec::new();
            };
            if index >= catalog.songs.len() {
                return Vec::new();
            }
            self.netease.fm = self.navigation.current().screen == Screen::NetEase(Page::Fm);
            self.netease.fm_pending = None;
            self.netease.queue.clone_from(&catalog.songs);
            let id = FIRST + index;
            self.queue.set(
                (FIRST..FIRST + self.netease.queue.len()).collect(),
                id,
                self.shuffle,
            );
            id
        };
        self.navigation.open(Screen::NowPlaying);
        self.navigation.select(1);
        self.start(id)
    }

    pub(super) fn select_netease_track(&mut self, id: usize) -> bool {
        let Some(s) = self.netease.song(id) else {
            return false;
        };
        self.netease.playing = Some(Track {
            path: format!("netease://song/{}", s.id).into(),
            title: s.title.clone(),
            artist: s.artist.clone(),
            album: s.album.clone(),
            genre: String::new(),
            number: 0,
            duration: s.ms as f64 / 1000.0,
            artwork: Vec::new(),
            lyrics: Default::default(),
        });
        self.netease.annotations = None;
        self.video_active = false;
        self.current = Some(id);
        self.position = 0.0;
        self.lyrics_visible = true;
        self.overlay_visible = true;
        true
    }

    pub(super) fn start_netease(&mut self, id: usize) -> Vec<Effect> {
        if !self.select_netease_track(id) {
            return Vec::new();
        }
        self.status = PlaybackStatus::Loading;
        self.paused = false;
        self.notice = "Loading NetEase audio…".into();
        vec![Effect::NetEase(Command::Load(id))]
    }

    pub(super) fn netease_rows(&self, page: &Page) -> Vec<Row> {
        let Some(n) = self.navigation.current().catalog.as_deref() else {
            return Vec::new();
        };
        let row = |title: &str, subtitle: &str, target| Row {
            title: title.into(),
            subtitle: subtitle.into(),
            artwork_id: None,
            target,
        };
        let command = |title: &str, op| row(title, "", Target::NetEase(op));
        let open = |title: &str, subtitle: &str, page| {
            row(title, subtitle, Target::NetEase(Command::Open(page)))
        };
        let count = |key: &str, value: usize| {
            super::i18n::translate(self.language, key).replace("{0}", &value.to_string())
        };
        let joined = |parts: &[&str]| {
            parts
                .iter()
                .copied()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        };
        let song_row = |i, s: &Song| {
            let subtitle = if matches!(page, Page::Album { .. }) {
                let secs = s.ms / 1000;
                joined(&[&format!("{}:{:02}", secs / 60, secs % 60), &s.artist])
            } else {
                joined(&[&s.artist, &s.album])
            };
            row(&s.title, &subtitle, Target::NetEase(Command::Play(i)))
        };
        let mut rows = Vec::new();
        if self.netease.user.is_some()
            && let Some(item) = Favorite::target(&self.navigation.current().screen)
        {
            let label = match (item, self.netease.favorites.get(&item)) {
                (_, None) => "Check saved status",
                (Favorite::Artist(_), Some(false)) => "Save artist",
                (Favorite::Album(_), Some(false)) => "Save album",
                (Favorite::Artist(_), Some(true)) => "Unsave artist",
                (Favorite::Album(_), Some(true)) => "Unsave album",
            };
            rows.push(
                if self
                    .netease
                    .favorite_requests
                    .values()
                    .any(|(target, _)| *target == item)
                {
                    row("Loading…", "", Target::None)
                } else {
                    command(label, Command::Favorite)
                },
            );
        }
        match page {
            Page::Home => {
                if !self.netease_active()
                    && !self.netease.account_busy
                    && let Some(saved) = &self.netease.resume
                {
                    rows.push(row(
                        "Resume last queue",
                        &saved.subtitle(),
                        Target::NetEase(Command::Resume),
                    ));
                }
                for (label, page) in [
                    ("Search songs", Page::Search),
                    ("Search artists", Page::SearchArtists),
                    ("Search albums", Page::SearchAlbums),
                    ("Search playlists", Page::SearchPlaylists),
                ] {
                    rows.push(row(label, "", Target::Screen(Screen::NetEase(page))));
                }
                rows.push(open("Discover music", "", Page::Discover));
                if self.netease.account_busy {
                    rows.push(row("Loading…", "", Target::None));
                } else if self.netease.restore_failed {
                    rows.push(command("Retry sign-in", Command::Restore));
                    rows.push(command("Sign out", Command::SignOut));
                } else if let Some(user) = &self.netease.user {
                    rows.push(open("My playlists", user, Page::Playlists));
                    rows.push(open("Manage playlists", "", Page::Manage));
                    for (title, page) in [
                        ("Liked Songs", Page::Liked),
                        ("Saved artists", Page::SavedArtists),
                        ("Saved albums", Page::SavedAlbums),
                        ("Daily songs", Page::Daily),
                        ("Daily playlists", Page::Recommended),
                        ("Personal FM", Page::Fm),
                        ("Recently Played", Page::Recent),
                        ("Listening rankings", Page::Listening),
                    ] {
                        rows.push(open(title, "", page));
                    }
                    rows.push(command("Sync playback history", Command::ToggleReporting));
                    if let Some(upload) = &self.netease.latest_upload {
                        let title = match upload.history {
                            UploadHistory::Unavailable => "Latest upload",
                            UploadHistory::Pending { .. } => "Upload · History pending",
                            UploadHistory::Matched => "Upload · History matched",
                        };
                        rows.push(row(title, &upload.details, Target::None));
                    }
                    rows.push(command("Sign out", Command::SignOut));
                } else {
                    rows.push(command("Scan to sign in", Command::SignIn));
                }
                if self.netease_active() {
                    rows.push(row(
                        "Play Queue",
                        "",
                        Target::Screen(Screen::NetEase(Page::Queue)),
                    ));
                }
                return rows;
            }
            Page::Listening | Page::Playlists
                if self.netease.account_busy || self.netease.user.is_none() =>
            {
                if self.netease.account_busy {
                    return vec![row("Loading…", "", Target::None)];
                }
                if self.netease.restore_failed {
                    rows.push(command("Retry sign-in", Command::Restore));
                }
                rows.push(command("Scan to sign in", Command::SignIn));
                return rows;
            }
            Page::Listening => {
                return vec![
                    open("Weekly ranking", "", Page::Ranking { weekly: true }),
                    open("All-time ranking", "", Page::Ranking { weekly: false }),
                    open("Recently Played", "", Page::Recent),
                ];
            }
            Page::Ranking { .. } => {
                for (index, song) in n.songs.iter().enumerate() {
                    let plays = n
                        .plays
                        .get(index)
                        .copied()
                        .flatten()
                        .map(|plays| super::statistics_state::plays(self.language, plays));
                    rows.push(row(
                        &format!("{}   {}", index + 1, song.title),
                        &joined(&[plays.as_deref().unwrap_or(""), &song.artist]),
                        Target::NetEase(Command::Play(index)),
                    ));
                }
                if rows.is_empty() && n.error.is_none() && n.pending.is_none() {
                    rows.push(row("No plays yet", "", Target::None));
                }
            }
            Page::Manage | Page::AddTo { .. } => {
                if self.netease.changing && matches!(page, Page::AddTo { .. }) {
                    return vec![row("Loading…", "", Target::None)];
                }
                rows.push(open(
                    "New cloud playlist",
                    "",
                    Page::PlaylistName {
                        id: 0,
                        name: String::new(),
                    },
                ));
                for p in n.playlists.iter().filter(|p| p.editable) {
                    let command = if matches!(page, Page::AddTo { .. }) {
                        Command::Edit {
                            playlist: p.id,
                            enabled: true,
                        }
                    } else {
                        Command::Open(Page::PlaylistName {
                            id: p.id,
                            name: p.name.clone(),
                        })
                    };
                    rows.push(row(
                        &p.name,
                        &count("{0} tracks", p.count as usize),
                        Target::NetEase(command),
                    ));
                }
            }
            Page::PlaylistName { id, name } => {
                if self.netease.management.is_some() {
                    return vec![row("Loading…", "", Target::None)];
                }
                let title = if *id == 0 && n.action.is_some() {
                    "Create and add song"
                } else if *id == 0 {
                    "Create playlist"
                } else {
                    "Save playlist name"
                };
                rows.push(command(title, Command::SubmitPlaylist));
                if *id == 0 {
                    rows.push(command(
                        if n.public {
                            "Visibility · Public"
                        } else {
                            "Visibility · Private"
                        },
                        Command::ToggleVisibility,
                    ));
                } else {
                    rows.push(open(
                        "Delete cloud playlist",
                        name,
                        Page::DeletePlaylist {
                            id: *id,
                            name: name.clone(),
                        },
                    ));
                }
                return rows;
            }
            Page::DeletePlaylist { name, .. } => {
                if self.netease.management.is_some() {
                    return vec![row("Loading…", "", Target::None)];
                }
                return vec![
                    row("Cancel", "", Target::Action(super::action::Action::Back)),
                    row(
                        "Permanently delete playlist",
                        name,
                        Target::NetEase(Command::SubmitPlaylist),
                    ),
                ];
            }
            Page::Discover => {
                return vec![
                    open("Charts", "", Page::Charts),
                    open("Popular playlists", "", Page::Tags),
                    open("Popular artists", "", Page::TopArtists),
                    open("New releases", "", Page::Regions),
                ];
            }
            Page::Regions => {
                return [
                    ("ALL", "All regions"),
                    ("ZH", "Chinese releases"),
                    ("EA", "Western releases"),
                    ("JP", "Japanese releases"),
                    ("KR", "Korean releases"),
                ]
                .into_iter()
                .map(|(area, label)| open(label, "", Page::Releases { area, label }))
                .collect();
            }
            Page::Tags => {
                rows.push(open("All playlists", "", Page::Popular { tag: None }));
                for tag in &n.tags {
                    rows.push(open(
                        tag,
                        "",
                        Page::Popular {
                            tag: Some(tag.clone()),
                        },
                    ));
                }
            }
            Page::ReadComment(_) => return rows,
            Page::Comments { id, hot } => {
                if !hot {
                    rows.push(open(
                        "Popular comments",
                        "",
                        Page::Comments { id: *id, hot: true },
                    ));
                }
                for comment in &n.comments {
                    let preview = comment
                        .text
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let subtitle = joined(&[
                        &comment.author,
                        &count("{0} likes", comment.upvotes),
                        comment.date.split_whitespace().next().unwrap_or_default(),
                    ]);
                    rows.push(open(
                        &preview,
                        &subtitle,
                        Page::ReadComment(comment.clone()),
                    ));
                }
                if n.comments.is_empty()
                    && n.pending.is_none()
                    && n.error.is_none()
                    && n.more.is_none()
                {
                    rows.push(row("No comments yet", "", Target::None));
                }
            }
            Page::Actions { id, .. } => {
                if self.netease.user.is_some() {
                    if self.netease.changing || self.netease.likes_pending.is_some() {
                        rows.push(row("Loading…", "", Target::None));
                    } else if let Some(likes) = &self.netease.likes {
                        let liked = likes.contains(id);
                        rows.push(command(
                            if liked { "Unlike song" } else { "Like song" },
                            Command::ToggleLike(liked),
                        ));
                    } else {
                        rows.push(command("Check likes again", Command::CheckLikes));
                    }
                    rows.push(open("Add to playlist", "", Page::AddTo { id: *id }));
                    if let Some((playlist, name)) = &n.source_playlist {
                        rows.push(open(
                            "Remove from playlist",
                            name,
                            Page::ConfirmRemove {
                                id: *id,
                                playlist: *playlist,
                                name: name.clone(),
                            },
                        ));
                    }
                }
                if self.netease_active() {
                    rows.push(command("Play next", Command::Enqueue(true)));
                    rows.push(command("Add to queue", Command::Enqueue(false)));
                    if n.queue_id.is_some_and(|slot| {
                        self.current != Some(slot)
                            && self.queue.order.contains(&slot)
                            && self.netease.song(slot).is_some_and(|s| s.id == *id)
                    }) {
                        rows.push(command("Remove from queue", Command::Dequeue));
                    }
                }
                rows.push(command("Track Details", Command::Details));
                rows.push(open("Similar songs", "", Page::Similar { id: *id }));
                rows.push(open(
                    "Song comments",
                    "",
                    Page::Comments {
                        id: *id,
                        hot: false,
                    },
                ));
                rows.push(command("Copy song link", Command::CopyLink));
                return rows;
            }
            Page::ConfirmRemove { playlist, name, .. } => {
                if self.netease.changing {
                    return vec![row("Loading…", "", Target::None)];
                }
                return vec![
                    row("Cancel", "", Target::Action(super::action::Action::Back)),
                    row(
                        "Confirm removal",
                        name,
                        Target::NetEase(Command::Edit {
                            playlist: *playlist,
                            enabled: false,
                        }),
                    ),
                ];
            }
            Page::Login => return vec![command("Refresh QR code", Command::SignIn)],
            Page::Playlists
            | Page::Recommended
            | Page::SearchPlaylists
            | Page::Charts
            | Page::Popular { .. } => {
                for p in &n.playlists {
                    rows.push(open(
                        &p.name,
                        &joined(&[&count("{0} tracks", p.count as usize), &p.info]),
                        Page::Tracks {
                            editable: p.editable,
                            id: p.id,
                            name: p.name.clone(),
                        },
                    ));
                }
            }
            Page::Credits(credits) => {
                for artist in credits {
                    rows.push(open(
                        &artist.name,
                        "",
                        Page::Artist {
                            id: artist.id,
                            name: artist.name.clone(),
                        },
                    ));
                }
                return rows;
            }
            Page::SavedArtists | Page::SearchArtists | Page::TopArtists => {
                for artist in &n.artists {
                    let subtitle = joined(&[&count("{0} albums", artist.albums), &artist.alias]);
                    rows.push(open(
                        &artist.name,
                        &subtitle,
                        Page::Artist {
                            id: artist.id,
                            name: artist.name.clone(),
                        },
                    ));
                }
            }
            Page::SavedAlbums
            | Page::SearchAlbums
            | Page::Releases { .. }
            | Page::Artist { .. } => {
                if let Page::Artist { id, name } = page {
                    rows.push(open(
                        "Popular songs",
                        name,
                        Page::Top {
                            id: *id,
                            name: name.clone(),
                        },
                    ));
                }
                for album in &n.albums {
                    let artist = if !matches!(page, Page::Artist { .. }) {
                        album.artist.as_str()
                    } else {
                        ""
                    };
                    let subtitle =
                        joined(&[&album.date, artist, &count("{0} tracks", album.count)]);
                    rows.push(open(
                        &album.name,
                        &subtitle,
                        Page::Album {
                            id: album.id,
                            name: album.name.clone(),
                        },
                    ));
                }
            }
            Page::Queue => {
                for (index, id) in self.queue.order.iter().enumerate() {
                    if let Some(song) = self.netease.song(*id) {
                        rows.push(song_row(index, song));
                    }
                }
                if self.netease.fm && self.netease_active() {
                    rows.push(if self.netease.fm_pending.is_some() {
                        row("Loading…", "", Target::None)
                    } else {
                        command("More FM songs", Command::Refill)
                    });
                }
                return rows;
            }
            Page::Similar { .. }
            | Page::Liked
            | Page::Daily
            | Page::Fm
            | Page::Recent
            | Page::Search
            | Page::Tracks { .. }
            | Page::Album { .. }
            | Page::Top { .. } => {
                rows.extend(n.songs.iter().enumerate().map(|(i, s)| song_row(i, s)));
            }
        }
        if n.pending.is_some() {
            rows.push(row("Loading…", "", Target::None));
        } else if let Some(error) = n.error {
            rows.push(row("Retry", error, Target::NetEase(Command::More)));
        } else if n.more.is_some() {
            rows.push(command("Load more", Command::More));
        } else if rows.is_empty() && self.navigation.current().screen.is_netease_search() {
            if n.query.trim().is_empty() {
                let history = self.search_history.rows(&self.navigation.current().screen);
                if !history.is_empty() {
                    return history;
                }
            }
            let prompt = if n.query.trim().is_empty() {
                match page {
                    Page::SearchArtists => "Enter an artist name",
                    Page::SearchAlbums => "Enter an album name",
                    Page::SearchPlaylists => "Search by playlist name",
                    _ => "Enter a song or artist",
                }
            } else if n.message.is_empty() {
                "Search NetEase"
            } else {
                n.message
            };
            rows.push(command(prompt, Command::Search));
        } else if matches!(page, Page::Artist { .. }) && n.albums.is_empty() {
            rows.push(row("No albums found", "", Target::None));
        } else if rows.is_empty() && matches!(page, Page::SavedAlbums | Page::SavedArtists) {
            rows.push(row("Nothing saved yet", "", Target::None));
        } else if rows.is_empty() {
            rows.push(row("No songs or playlists", "", Target::None));
        }
        rows
    }
}

//! Cloud results and the playing queue are separate snapshots. Replacing search
//! results must never change the meaning of an in-flight engine event.
use super::{
    navigation::{NetEasePage as Page, Screen},
    state::{Effect, Row, State, Target},
};
use crate::{
    audio::PlaybackStatus,
    library::Track,
    netease::{Playlist, Song},
};

// Library IDs index a Vec<Track>, and usize::MAX belongs to podcasts.
const FIRST: usize = 1 << (usize::BITS - 1);

#[derive(Clone, Debug)]
pub enum Command {
    Search,
    SignIn,
    SignOut,
    Playlists,
    Tracks(usize),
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

#[derive(Default)]
pub struct NetEaseState {
    pub user: Option<String>,
    pub query: String,
    pub playlists: Vec<Playlist>,
    pub songs: Vec<Song>,
    pub lists_more: Option<usize>,
    pub songs_more: Option<usize>,
    pub busy: bool,
    pub error: Option<&'static str>,
    pub message: &'static str,
    queue: Vec<Song>,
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
        self.netease_active() && !self.video_active && self.podcasts.active.is_none()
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

    pub(super) fn play_netease(&mut self, index: usize) -> Vec<Effect> {
        let id = if self.navigation.current().screen == Screen::NetEase(Page::Queue) {
            let Some(&id) = self.queue.order.get(index) else {
                return Vec::new();
            };
            if self.netease.song(id).is_none() {
                return Vec::new();
            }
            self.queue.position = index;
            id
        } else {
            if index >= self.netease.songs.len() {
                return Vec::new();
            }
            self.netease.queue.clone_from(&self.netease.songs);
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

    pub(super) fn start_netease(&mut self, id: usize) -> Vec<Effect> {
        let Some(s) = self.netease.song(id) else {
            return Vec::new();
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
        self.status = PlaybackStatus::Loading;
        self.paused = false;
        self.lyrics_visible = true;
        self.overlay_visible = true;
        self.notice = "Loading NetEase audio…".into();
        vec![Effect::NetEase(Command::Load(id))]
    }

    pub(super) fn netease_rows(&self, page: &Page) -> Vec<Row> {
        let n = &self.netease;
        let row = |title: &str, subtitle: &str, target| Row {
            title: title.into(),
            subtitle: subtitle.into(),
            artwork_id: None,
            target,
        };
        let command = |title: &str, op| row(title, "", Target::NetEase(op));
        let mut rows = Vec::new();
        match page {
            Page::Home => {
                rows.push(row(
                    "Search songs",
                    "",
                    Target::Screen(Screen::NetEase(Page::Search)),
                ));
                if let Some(user) = &n.user {
                    rows.push(row(
                        "My playlists",
                        user,
                        Target::NetEase(Command::Playlists),
                    ));
                    rows.push(command("Sign out", Command::SignOut));
                } else {
                    rows.push(command("Scan to sign in", Command::SignIn));
                }
                return rows;
            }
            Page::Login => return vec![command("Refresh QR code", Command::SignIn)],
            Page::Playlists => {
                for (index, p) in n.playlists.iter().enumerate() {
                    rows.push(row(
                        &p.name,
                        &p.count.to_string(),
                        Target::NetEase(Command::Tracks(index)),
                    ));
                }
            }
            Page::Search | Page::Tracks { .. } | Page::Queue => {
                let song_row = |i, s: &Song| {
                    row(
                        &s.title,
                        &format!("{} · {}", s.artist, s.album),
                        Target::NetEase(Command::Play(i)),
                    )
                };
                if *page == Page::Queue {
                    for (index, id) in self.queue.order.iter().enumerate() {
                        if let Some(song) = n.song(*id) {
                            rows.push(song_row(index, song));
                        }
                    }
                    return rows;
                }
                for (index, s) in n.songs.iter().enumerate() {
                    rows.push(song_row(index, s));
                }
            }
        }
        let more = if *page == Page::Playlists {
            n.lists_more
        } else {
            n.songs_more
        };
        if n.busy {
            rows.push(row("Loading…", "", Target::None));
        } else if let Some(error) = n.error {
            rows.push(row("Retry", error, Target::NetEase(Command::More)));
        } else if more.is_some() {
            rows.push(command("Load more", Command::More));
        } else if rows.is_empty() {
            if *page == Page::Search {
                rows.push(command(
                    if n.query.trim().is_empty() {
                        "Enter a song or artist"
                    } else if n.message.is_empty() {
                        "Search NetEase"
                    } else {
                        n.message
                    },
                    Command::Search,
                ));
            } else {
                rows.push(row("No songs or playlists", "", Target::None));
            }
        }
        rows
    }
}

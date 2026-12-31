mod activation;
mod rows;

use super::{
    action::Action,
    i18n::Language,
    navigation::{Filter, Group, Navigation, Screen},
    typography::Font,
};
use crate::{
    audio::{PlaybackStatus, Repeat, engine::AudioCommand, queue::Queue},
    input::Surface,
    library::Track,
};
use rows::track_title_key;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::PathBuf,
};

#[derive(Clone)]
pub enum Target {
    SearchHistory(String),
    None,
    RefreshStatistics,
    RetryArtistImages,
    StatisticsRange(crate::library::statistics::StatisticsRange),
    PlayStatisticsGroup(super::navigation::StatisticsGroup),
    Screen(Screen),
    Play(usize),
    PlayVideo(usize),
    NetEase(super::netease_state::Command),
    Podcast(crate::podcast::Action),
    Action(Action),
    Shortcut(Action),
    Language(Language),
    Font(Font),
    GeniusPreview,
    DisplayMode(bool),
    Zoom(f32),
    ReplayGain(crate::audio::gain::GainMode),
    ReplayGainPreamp(f32),
    Translation(crate::translation::Command),
    FindLyrics(usize),
}

#[derive(Clone)]
pub struct Row {
    pub title: String,
    pub subtitle: String,
    pub artwork_id: Option<usize>,
    pub target: Target,
}

pub enum Effect {
    OpenNotes,
    OpenGames,
    RecallSearch(String),
    RetryArtistImages,
    DeviceInformation,
    TrackDetails,
    RefreshStatistics,
    Podcast(crate::podcast::Action),
    NetEase(super::netease_state::Command),
    Audio(AudioCommand),
    Video(crate::video::engine::Command),
    ImportVideos,
    RefreshLibrary,
    Import,
    FocusSearch,
    FocusScreen,
    Resize,
    EditShortcut(Action),
    RestoreShortcuts,
    LanguageChanged,
    FontChanged,
    WindowPreferencesChanged,
    RomajiVisibilityChanged,
    ConfigureDeepSeek,
    Translation(crate::translation::Command),
    FindLyrics {
        id: usize,
    },
    GeniusPreview,
    NewPlaylist,
    EditPlaylist {
        id: i64,
    },
    GenerateRomaji {
        id: usize,
    },
    CancelRomaji,
    RemoveRomaji {
        id: usize,
    },
    EditLyrics {
        id: usize,
        command: crate::library::scanner::LyricsCommand,
    },
}

pub struct State {
    pub artist_image_queue: crate::library::artist_images::QueueSnapshot,
    pub artist_image_error: Option<String>,
    pub statistics: super::statistics_state::StatisticsState,
    pub netease: super::netease_state::NetEaseState,
    pub podcasts: super::podcast_state::PodcastState,
    pub language: Language,
    pub font: Font,
    pub always_on_top: bool,
    pub cover_wallpaper: bool,
    pub smooth_slides: bool,
    pub navigation: Navigation,
    pub tracks: Vec<Track>,
    /// Paths temporarily hidden from library browsing; vector slots stay stable for queued IDs.
    pub unavailable_tracks: BTreeSet<PathBuf>,
    pub videos: Vec<crate::video::library::Video>,
    pub video_progress: crate::video::progress::WatchProgress,
    pub video_subtitles: crate::video::subtitles::SubtitleAssociations,
    pub video_active: bool,
    pub video_current: Option<usize>,
    pub video_generation: u64,
    pub video_position: f64,
    pub video_status: crate::video::Status,
    pub video_paused: bool,
    pub video_overlay: bool,
    pub video_importing: bool,
    pub playlists: Vec<crate::library::playlists::Playlist>,
    pub playlist_list_editing: bool,
    pub smart_playlists: HashMap<crate::library::statistics::SmartPlaylist, Vec<PathBuf>>,
    pub ratings: HashMap<PathBuf, u8>,
    pub ratings_ready: bool,
    /// The song whose rating is shown above its album track list.
    pub album_rating_path: Option<PathBuf>,
    pub gapless_playback: bool,
    pub replay_gain_mode: crate::audio::gain::GainMode,
    pub replay_gain_preamp_db: f32,
    pub replay_gain_prevent_clipping: bool,
    pub queue: Queue,
    pub current: Option<usize>,
    pub status: PlaybackStatus,
    pub paused: bool,
    pub position: f64,
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub device_mode: bool,
    pub presentation_mode: bool,
    pub zoom: f32,
    pub home_page: usize,
    pub home_order: [usize; 12],
    pub query: String,
    pub search_history: super::search_history::SearchHistory,
    pub reference_open: bool,
    pub lyrics_visible: bool,
    pub overlay_visible: bool,
    pub romaji_visible: bool,
    pub translation_target: crate::translation::TargetLanguage,
    pub netease_reporting: bool,
    pub translation_visible: bool,
    pub lyrics_lookup_status: HashMap<PathBuf, String>,
    pub romaji: HashMap<PathBuf, crate::library::romaji::Romaji>,
    pub romaji_generating: Option<PathBuf>,
    pub importing: bool,
    pub library_refreshing: bool,
    pub notice: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            artist_image_queue: Default::default(),
            artist_image_error: None,
            statistics: super::statistics_state::StatisticsState::default(),
            netease: Default::default(),
            podcasts: super::podcast_state::PodcastState::default(),
            language: Language::English,
            font: Font::Classic,
            always_on_top: true,
            cover_wallpaper: false,
            smooth_slides: true,
            navigation: Navigation::default(),
            tracks: Vec::new(),
            unavailable_tracks: BTreeSet::new(),
            videos: Vec::new(),
            video_progress: crate::video::progress::WatchProgress::default(),
            video_subtitles: crate::video::subtitles::SubtitleAssociations::default(),
            video_active: false,
            video_current: None,
            video_generation: 0,
            video_position: 0.0,
            video_status: crate::video::Status::Finished,
            video_paused: true,
            video_overlay: true,
            video_importing: false,
            playlists: Vec::new(),
            playlist_list_editing: false,
            smart_playlists: HashMap::new(),
            ratings: HashMap::new(),
            ratings_ready: false,
            album_rating_path: None,
            gapless_playback: true,
            replay_gain_mode: crate::audio::gain::GainMode::Off,
            replay_gain_preamp_db: 0.0,
            replay_gain_prevent_clipping: true,
            queue: Queue::default(),
            current: None,
            status: PlaybackStatus::Stopped,
            paused: false,
            position: 0.0,
            volume: 0.5,
            muted: false,
            shuffle: false,
            repeat: Repeat::Off,
            device_mode: true,
            presentation_mode: false,
            zoom: 1.25,
            home_page: 0,
            home_order: std::array::from_fn(|i| i),
            query: String::new(),
            search_history: Default::default(),
            reference_open: false,
            lyrics_visible: false,
            overlay_visible: false,
            romaji_visible: true,
            translation_target: crate::translation::TargetLanguage::English,
            netease_reporting: true,
            translation_visible: false,
            lyrics_lookup_status: HashMap::new(),
            romaji: HashMap::new(),
            romaji_generating: None,
            importing: false,
            library_refreshing: false,
            notice: "Import a music folder to begin".to_owned(),
        }
    }
}

/// Keep existing audio and video IDs stable. First existing slot wins, last update wins.
fn merge_by_path<T>(
    items: &mut Vec<T>,
    mut updates: Vec<T>,
    path: impl Fn(&T) -> &std::path::Path,
) {
    if updates.len() <= 1 {
        if let Some(update) = updates.pop() {
            if let Some(item) = items.iter_mut().find(|item| path(item) == path(&update)) {
                *item = update;
            } else {
                items.push(update);
            }
        }
        return;
    }

    // Resolve all destinations before mutation so the index can borrow every path.
    let mut index = HashMap::with_capacity(items.len() + updates.len());
    for (id, item) in items.iter().enumerate() {
        index.entry(path(item)).or_insert(id);
    }
    let mut next = items.len();
    let mut slots = Vec::with_capacity(updates.len());
    for update in &updates {
        let slot = index.entry(path(update)).or_insert_with(|| {
            let id = next;
            next += 1;
            id
        });
        slots.push(*slot);
    }
    items.reserve(next - items.len());
    for (slot, update) in slots.into_iter().zip(updates) {
        if slot == items.len() {
            items.push(update);
        } else {
            items[slot] = update;
        }
    }
}

const HOME_PAGE_SIZE: usize = 6;

impl State {
    fn home_icons(&self) -> &[usize] {
        self.home_order
            .chunks(HOME_PAGE_SIZE)
            .nth(self.home_page)
            .unwrap_or_default()
    }

    pub(crate) fn swap_home_icons(&mut self, from: usize, to: usize) -> bool {
        if self.navigation.current().screen != Screen::Home
            || from == to
            || from >= self.home_order.len()
            || to >= self.home_order.len()
            || to / HOME_PAGE_SIZE != self.home_page
        {
            return false;
        }
        self.home_order.swap(from, to);
        self.navigation.select(to % HOME_PAGE_SIZE);
        true
    }

    pub fn surface(&self) -> Surface {
        match &self.navigation.current().screen {
            Screen::Home => Surface::Home,
            Screen::VideoPlaying if self.navigation.selected() == 3 => Surface::VideoPlayingVolume,
            Screen::VideoPlaying => Surface::VideoPlaying,
            Screen::NowPlaying | Screen::Podcasts(super::navigation::PodcastPage::Playing)
                if self.navigation.selected() == 3 =>
            {
                Surface::NowPlayingVolume
            }
            Screen::NowPlaying | Screen::Podcasts(super::navigation::PodcastPage::Playing) => {
                Surface::NowPlaying
            }
            Screen::Placeholder(_) => Surface::Placeholder,
            _ => Surface::Library,
        }
    }

    fn start_shuffled(&mut self, ids: Vec<usize>) -> Vec<Effect> {
        if ids.is_empty() {
            return Vec::new();
        }
        let slot = rand::random_range(0..ids.len());
        self.start_local_list(ids, slot, true)
    }

    pub(super) fn start_local_list(
        &mut self,
        ids: Vec<usize>,
        slot: usize,
        shuffle: bool,
    ) -> Vec<Effect> {
        let Some(&start) = ids.get(slot) else {
            return Vec::new();
        };
        self.set_local_queue_at(ids, slot, shuffle);
        self.shuffle = shuffle;
        self.navigation.open(Screen::NowPlaying);
        self.navigation.select(1);
        self.start(start)
    }

    pub fn merge_library(&mut self, tracks: Vec<Track>) {
        self.merge_library_changes(tracks, Vec::new());
    }

    /// Update availability and stable slots together, restoring selection only once.
    pub(super) fn merge_library_changes(&mut self, tracks: Vec<Track>, missing: Vec<PathBuf>) {
        let selection = self.selected_track_occurrence();
        for track in &tracks {
            self.unavailable_tracks.remove(&track.path);
        }
        merge_by_path(&mut self.tracks, tracks, |track| &track.path);
        self.unavailable_tracks.extend(missing);
        self.restore_selection(selection);
    }

    pub fn track_available(&self, track: &Track) -> bool {
        !self.unavailable_tracks.contains(&track.path)
    }

    /// Startup refreshes must not revive deleted files or overwrite a newer
    /// import/manual lyric edit. Existing queue and playback indexes stay fixed.
    pub fn refresh_cached_track(&mut self, original: &Track, track: Track) -> bool {
        if original.path != track.path || !self.track_available(original) {
            return false;
        }
        if !self.tracks.iter().any(|current| current == original) {
            return false;
        }
        self.merge_library(vec![track]);
        true
    }

    pub fn mark_track_available(&mut self, path: &std::path::Path, available: bool) {
        let selection = self.selected_track_occurrence();
        if available {
            self.unavailable_tracks.remove(path);
        } else {
            self.unavailable_tracks.insert(path.to_path_buf());
        }
        self.restore_selection(selection);
    }

    /// Ratings are shown only in the album list opened through Now Playing.
    /// Pin the displayed song so a gapless handoff cannot redirect an in-flight edit.
    pub fn rating_target(&self) -> Option<&Track> {
        if self.video_active {
            return None;
        }
        let Screen::Songs(Filter::Album { name, artist }) = &self.navigation.current().screen
        else {
            return None;
        };
        let path = self.album_rating_path.as_ref()?;
        self.tracks.iter().find(|track| {
            &track.path == path
                && &track.album == name
                && artist.as_ref().is_none_or(|artist| &track.artist == artist)
                && self.track_available(track)
        })
    }

    pub fn lyrics_target(&self) -> Option<usize> {
        match self.navigation.current().screen {
            Screen::Lyrics(id) | Screen::LyricsSearch(id) => Some(id),
            Screen::Songs(_) | Screen::Search => {
                let slot = self.selected_song_slot()?;
                self.song_ids().get(slot).copied()
            }
            _ => self.current.filter(|id| self.tracks.get(*id).is_some()),
        }
    }

    pub fn effective_volume(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume }
    }
    pub fn duration(&self) -> f64 {
        if let Some(e) = self.podcasts.current() {
            return e.duration;
        }
        if self.video_active {
            return self
                .video_current
                .and_then(|id| self.videos.get(id))
                .map_or(0.0, |v| v.duration);
        }
        self.playing_track().map_or(0.0, |t| t.duration)
    }

    pub fn seek(&mut self, seconds: f64) -> Effect {
        if self.podcasts.active.is_some() {
            let seconds = if seconds.is_finite() {
                seconds.max(0.0)
            } else {
                0.0
            };
            self.podcasts.position = if self.duration() > 0.0 {
                seconds.min(self.duration())
            } else {
                seconds
            };
            if matches!(
                self.podcasts.status,
                PlaybackStatus::Stopped | PlaybackStatus::Error
            ) && let Some(path) = self.podcasts.current().and_then(|e| e.local_path.clone())
            {
                self.podcasts.paused = true;
                self.podcasts.status = PlaybackStatus::Loading;
                return Effect::Audio(AudioCommand::LoadAt {
                    id: crate::podcast::AUDIO_ID,
                    path,
                    volume: self.effective_volume(),
                    paused: true,
                    start: self.podcasts.position,
                    speed: self.podcasts.speed,
                });
            }
            return Effect::Audio(AudioCommand::Seek(self.podcasts.position));
        }
        if self.video_active {
            let seconds = if seconds.is_finite() { seconds } else { 0.0 };
            if matches!(
                self.video_status,
                crate::video::Status::Finished | crate::video::Status::Error
            ) && let Some(video) = self
                .video_current
                .and_then(|id| self.videos.get(id))
                .cloned()
            {
                self.video_generation += 1;
                self.video_paused = true;
                self.video_status = crate::video::Status::Loading;
                self.video_position = seconds.clamp(0.0, video.duration);
                self.video_progress
                    .record(&video.path, self.video_position, video.duration);
                return Effect::Video(crate::video::engine::Command::Load {
                    generation: self.video_generation,
                    video,
                    start: self.video_position,
                    volume: self.effective_volume(),
                    paused: true,
                });
            }
            self.video_position = seconds.clamp(0.0, self.duration().max(0.0));
            self.remember_video_progress();
            return Effect::Video(crate::video::engine::Command::Seek {
                generation: self.video_generation,
                seconds: self.video_position,
            });
        }
        let seconds = if seconds.is_finite() { seconds } else { 0.0 };
        self.position = seconds.clamp(0.0, self.duration().max(0.0));
        Effect::Audio(AudioCommand::Seek(self.position))
    }

    pub(super) fn set_repeat(&mut self, mode: Repeat) {
        self.repeat = mode;
        self.notice = format!("Repeat: {}", mode.label());
    }

    pub fn set_volume(&mut self, volume: f32) -> Effect {
        self.volume = volume.clamp(0.0, 1.0);
        self.muted = false;
        self.volume_effect()
    }

    fn available_track_ids(&self) -> Vec<usize> {
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| self.track_available(track))
            .map(|(id, _)| id)
            .collect()
    }

    fn toggle_music(&mut self) -> Vec<Effect> {
        if self.current.is_some()
            && !matches!(self.status, PlaybackStatus::Stopped | PlaybackStatus::Error)
        {
            self.paused = !self.paused;
            self.status = if self.paused {
                PlaybackStatus::Paused
            } else {
                PlaybackStatus::Playing
            };
            return vec![Effect::Audio(AudioCommand::Pause(self.paused))];
        }

        // Refresh stops a missing track but retains its slot. An explicit Play
        // retries a restored file or skips forward within the same queue.
        if let Some(id) = self.queue.current() {
            if self.queued_track_available(id) {
                return self.start(id);
            }
            let effects = self.advance(true);
            if effects.is_empty() {
                self.notice = "No playable songs in this queue".into();
            }
            return effects;
        }

        let ids = self.available_track_ids();
        let Some(id) = self
            .current
            .filter(|&id| self.queued_track_available(id))
            .or_else(|| ids.first().copied())
        else {
            self.notice = "Import a music folder to play music".into();
            return Vec::new();
        };
        if !self.netease_active() {
            self.queue.set(ids, id, self.shuffle);
        }
        self.start(id)
    }

    fn queued_track_available(&self, id: usize) -> bool {
        self.netease.song(id).is_some()
            || self
                .tracks
                .get(id)
                .is_some_and(|track| self.track_available(track))
    }

    pub fn gapless_successor(&self) -> Option<(usize, usize)> {
        if self.netease_active() || self.current.is_none() || self.queue.current() != self.current {
            return None;
        }
        self.queue
            .next_slot(self.repeat, false, |id| self.queued_track_available(id))
    }

    pub fn start(&mut self, id: usize) -> Vec<Effect> {
        self.remember_video_progress();
        if self.netease.song(id).is_some() {
            return self.start_netease(id);
        }
        let Some(track) = self.tracks.get(id) else {
            return Vec::new();
        };
        if !self.track_available(track) {
            return Vec::new();
        }
        self.video_active = false;
        self.current = Some(id);
        self.status = PlaybackStatus::Loading;
        self.paused = false;
        self.position = 0.0;
        self.notice.clear();
        self.lyrics_visible = !track.lyrics.is_empty();
        self.overlay_visible = self.lyrics_visible;
        vec![Effect::Audio(AudioCommand::Load {
            id,
            path: track.path.clone(),
            volume: self.effective_volume(),
            paused: false,
        })]
    }

    pub fn active_position(&self) -> f64 {
        if self.podcasts.active.is_some() {
            return self.podcasts.position;
        }
        if self.video_active {
            self.video_position
        } else {
            self.position
        }
    }

    pub fn landscape_video(&self) -> bool {
        self.video_active
            && self.navigation.current().screen == Screen::VideoPlaying
            && self
                .video_current
                .and_then(|id| self.videos.get(id))
                .is_some_and(|v| v.is_landscape())
    }

    pub fn merge_videos(&mut self, videos: Vec<crate::video::library::Video>) {
        merge_by_path(&mut self.videos, videos, |video| &video.path);
    }

    /// Remove one confirmed missing path, retaining progress and remapping the
    /// active index by path so deletion cannot retarget another video's session.
    pub fn remove_video(&mut self, path: &std::path::Path) {
        self.remember_video_progress();
        let current = self
            .video_current
            .and_then(|id| self.videos.get(id))
            .map(|v| v.path.clone());
        self.videos.retain(|video| video.path != path);
        self.video_current = current
            .as_ref()
            .and_then(|path| self.videos.iter().position(|v| &v.path == path));
        if self.video_active && self.video_current.is_none() {
            self.video_active = false;
            self.video_paused = true;
            self.video_status = crate::video::Status::Finished;
            self.video_generation += 1;
            self.video_position = 0.0;
            if self.navigation.current().screen == Screen::VideoPlaying {
                self.navigation.back();
                self.navigation.open(Screen::Videos);
            }
        }
        if self.navigation.current().screen == Screen::Videos {
            self.navigation
                .select(self.navigation.selected().min(self.videos.len()));
        }
    }

    fn volume_effect(&self) -> Effect {
        if self.video_active {
            Effect::Video(crate::video::engine::Command::Volume {
                generation: self.video_generation,
                volume: self.effective_volume(),
            })
        } else {
            Effect::Audio(AudioCommand::Volume(self.effective_volume()))
        }
    }

    fn video_pause(&mut self) -> Effect {
        if !matches!(
            self.video_status,
            crate::video::Status::Finished | crate::video::Status::Error
        ) {
            self.video_status = if self.video_paused {
                crate::video::Status::Paused
            } else {
                crate::video::Status::Playing
            };
        }
        Effect::Video(crate::video::engine::Command::Pause {
            generation: self.video_generation,
            paused: self.video_paused,
        })
    }

    pub fn remember_video_progress(&mut self) {
        if self.video_active
            && !matches!(
                self.video_status,
                crate::video::Status::Loading | crate::video::Status::Error
            )
            && let Some(video) = self.video_current.and_then(|id| self.videos.get(id))
        {
            let position = if self.video_status == crate::video::Status::Finished {
                video.duration
            } else {
                self.video_position
            };
            self.video_progress
                .record(&video.path, position, video.duration);
        }
    }

    pub fn start_video(&mut self, id: usize) -> Vec<Effect> {
        self.remember_video_progress();
        let Some(video) = self.videos.get(id).cloned() else {
            return Vec::new();
        };
        self.video_active = true;
        self.video_current = Some(id);
        self.video_generation = self
            .video_generation
            .checked_add(1)
            .expect("video session counter exhausted");
        self.video_position = self.video_progress.resume(&video.path, video.duration);
        self.video_paused = false;
        self.video_status = crate::video::Status::Loading;
        self.video_overlay = true;
        self.paused = true;
        if self.current.is_some() {
            self.status = PlaybackStatus::Paused;
        }
        self.notice.clear();
        if self.navigation.current().screen != Screen::VideoPlaying {
            self.navigation.open(Screen::Videos);
            self.navigation.open(Screen::VideoPlaying);
        }
        self.navigation.select(1);
        let mut effects = vec![Effect::Video(crate::video::engine::Command::Load {
            generation: self.video_generation,
            video: video.clone(),
            start: self.video_position,
            volume: self.effective_volume(),
            paused: false,
        })];
        effects.push(Effect::Video(crate::video::engine::Command::Subtitle {
            generation: self.video_generation,
            preference: self.video_subtitles.get(&video.path),
        }));
        effects
    }

    pub fn advance(&mut self, manual: bool) -> Vec<Effect> {
        if let Some((slot, id)) = self
            .queue
            .next_slot(self.repeat, manual, |id| self.queued_track_available(id))
        {
            self.queue.move_to(slot);
            return self.start(id);
        }
        self.status = PlaybackStatus::Stopped;
        self.position = self.duration();
        Vec::new()
    }

    // IDs are shared with NowPlayingView and pointer activation. Walk the visible
    // toolbar left to right, then the transport and volume, wrapping at both ends.
    fn now_playing_order(&self) -> &'static [usize] {
        if self.netease_active() {
            &[5, 4, 7, 8, 6, 0, 1, 2, 3]
        } else {
            &[5, 4, 7, 6, 0, 1, 2, 3]
        }
    }

    pub fn apply(&mut self, action: Action) -> Vec<Effect> {
        self.apply_with_row_count(action, None)
    }

    pub(super) fn apply_with_row_count(
        &mut self,
        action: Action,
        row_count: Option<usize>,
    ) -> Vec<Effect> {
        use Action::*;
        self.remember_video_progress();
        if let Some(effects) = self.apply_podcast(action) {
            return effects;
        }
        if matches!(action, Back | Home | Settings | Search | NowPlaying) {
            self.album_rating_path = None;
        }
        if self.video_active {
            match action {
                TogglePlay => {
                    if matches!(
                        self.video_status,
                        crate::video::Status::Finished | crate::video::Status::Error
                    ) {
                        return self.start_video(self.video_current.unwrap_or(0));
                    }
                    self.video_paused = !self.video_paused;
                    return vec![self.video_pause()];
                }
                NextTrack => {
                    if let Some(id) = self.video_current.filter(|id| id + 1 < self.videos.len()) {
                        return self.start_video(id + 1);
                    }
                    return Vec::new();
                }
                PreviousTrack | SkipToPrevious => {
                    if self.video_position >= 5.0 {
                        let effect = self.seek(0.0);
                        return vec![effect];
                    }
                    if let Some(id) = self.video_current.filter(|id| *id > 0) {
                        return self.start_video(id - 1);
                    }
                    let effect = self.seek(0.0);
                    return vec![effect];
                }
                NowPlaying => {
                    self.navigation.open(Screen::VideoPlaying);
                    self.navigation.select(1);
                    return vec![Effect::FocusScreen];
                }
                ToggleOverlay => {
                    self.video_overlay = !self.video_overlay;
                    return Vec::new();
                }
                ToggleLyrics | ToggleShuffle | CycleRepeat | TrackList | ToggleRomaji => {
                    return Vec::new();
                }
                _ => {}
            }
        }
        match action {
            SelectPrevious | SelectNext
                if self.navigation.current().screen == Screen::NowPlaying =>
            {
                let order = self.now_playing_order();
                let index = order
                    .iter()
                    .position(|&id| id == self.navigation.selected())
                    .unwrap_or(0);
                let step = if action == SelectPrevious {
                    order.len() - 1
                } else {
                    1
                };
                self.navigation.select(order[(index + step) % order.len()]);
            }
            SelectPrevious | SelectNext => {
                let count = row_count.unwrap_or_else(|| self.selection_count());
                if count > 0 {
                    let step = if self.surface() == Surface::Home {
                        2
                    } else {
                        1
                    };
                    let current = self.navigation.selected();
                    self.navigation.select(if action == SelectPrevious {
                        current.saturating_sub(step)
                    } else {
                        (current + step).min(count - 1)
                    });
                }
            }
            Left | Right => {
                let selected = self.navigation.selected();
                if action == Left {
                    if selected % 2 == 1 {
                        self.navigation.select(selected - 1);
                    } else if self.home_page > 0 {
                        self.home_page -= 1;
                        self.navigation.select(1);
                    }
                } else if selected.is_multiple_of(2) && selected + 1 < self.selection_count() {
                    self.navigation.select(selected + 1);
                } else if self.home_page == 0 {
                    self.home_page = 1;
                    self.navigation.select(0);
                }
            }
            NavigateLeft | NavigateRight => {
                return self.apply(if self.surface() == Surface::Home {
                    if action == NavigateLeft { Left } else { Right }
                } else if action == NavigateLeft {
                    Back
                } else {
                    Activate
                });
            }
            Activate => return self.activate(),
            Back => {
                if self.playlist_list_editing
                    && self.navigation.current().screen == Screen::Groups(Group::Playlists)
                {
                    self.playlist_list_editing = false;
                    return vec![Effect::FocusScreen];
                }
                let video = self.navigation.current().screen == Screen::VideoPlaying;
                self.navigation.back();
                if video {
                    if self.navigation.current().screen != Screen::Videos {
                        self.navigation.open(Screen::Videos);
                    }
                    self.video_paused = true;
                    return vec![self.video_pause(), Effect::FocusScreen];
                }
                return vec![Effect::FocusScreen];
            }
            Home => {
                self.playlist_list_editing = false;
                self.reference_open = false;
                self.navigation.home();
                self.home_page = 0;
                return vec![Effect::FocusScreen];
            }
            TogglePlay => return self.toggle_music(),
            NextTrack => return self.advance(true),
            PreviousTrack | SkipToPrevious => {
                if action == PreviousTrack && self.position > 3.0 {
                    let effect = self.seek(0.0);
                    return vec![effect];
                }
                if let Some((slot, id)) = self
                    .queue
                    .previous_slot(|id| self.queued_track_available(id))
                {
                    self.queue.move_to(slot);
                    return self.start(id);
                }
            }
            VolumeUp | VolumeDown => {
                let effect =
                    self.set_volume(self.volume + if action == VolumeUp { 0.05 } else { -0.05 });
                self.notice = format!("Volume: {:.0}%", self.volume * 100.0);
                return vec![effect];
            }
            ToggleMute => {
                self.muted = !self.muted;
                self.notice = if self.muted { "Muted" } else { "Unmuted" }.to_owned();
                return vec![self.volume_effect()];
            }
            ShuffleList => {
                let ids = match &self.navigation.current().screen {
                    Screen::Artist(artist) => self.artist_song_ids(artist),
                    Screen::Songs(_) => self.song_ids(),
                    _ => return Vec::new(),
                };
                return self.start_shuffled(ids);
            }
            ShuffleAll => {
                let mut ids = self.available_track_ids();
                ids.sort_by_cached_key(|&id| track_title_key(&self.tracks[id]));
                return self.start_shuffled(ids);
            }
            ToggleShuffle => {
                self.shuffle = !self.shuffle;
                if self.shuffle {
                    self.queue.shuffle();
                } else {
                    self.queue.unshuffle();
                }
                self.notice = format!("Shuffle: {}", if self.shuffle { "On" } else { "Off" });
            }
            CycleRepeat => self.set_repeat(self.repeat.cycle()),
            NowPlaying => {
                self.navigation.open(Screen::NowPlaying);
                self.navigation.select(1);
            }
            ImportVideos => {
                if !self.video_importing {
                    self.video_importing = true;
                    self.notice = "Choose local videos…".into();
                    return vec![Effect::ImportVideos];
                }
            }
            RefreshLibrary => {
                if !self.importing && !self.library_refreshing {
                    self.library_refreshing = true;
                    self.notice = "Refreshing library…".into();
                    return vec![Effect::RefreshLibrary];
                }
            }
            ImportFolder => {
                if matches!(
                    self.navigation.current().screen,
                    Screen::Videos | Screen::VideoPlaying
                ) {
                    return self.apply(ImportVideos);
                }
                if !self.importing {
                    self.importing = true;
                    self.notice = "Choose a music folder…".to_owned();
                    return vec![Effect::Import];
                }
            }
            JumpToLetter => {
                if self.supports_letter_jump() {
                    self.notice = "Press A–Z to jump".into();
                }
            }
            Search => {
                self.reference_open = false;
                self.navigation.open(Screen::Search);
                return vec![Effect::FocusSearch];
            }
            DeviceMode | ScreenMode => {
                self.device_mode = action == DeviceMode;
                return vec![Effect::Resize];
            }
            ToggleAlwaysOnTop => {
                self.always_on_top = !self.always_on_top;
                return vec![Effect::WindowPreferencesChanged];
            }
            #[cfg(all(target_os = "macos", not(feature = "mobile")))]
            ToggleCoverWallpaper => {
                self.cover_wallpaper = !self.cover_wallpaper;
                return vec![Effect::WindowPreferencesChanged];
            }
            ToggleSmoothSlides => {
                self.smooth_slides = !self.smooth_slides;
                return vec![Effect::WindowPreferencesChanged];
            }
            NewPlaylist => return vec![Effect::NewPlaylist],
            CycleReplayGain => {
                self.replay_gain_mode = match self.replay_gain_mode {
                    crate::audio::gain::GainMode::Off => crate::audio::gain::GainMode::Track,
                    crate::audio::gain::GainMode::Track => crate::audio::gain::GainMode::Album,
                    crate::audio::gain::GainMode::Album => crate::audio::gain::GainMode::Off,
                };
                return vec![Effect::WindowPreferencesChanged];
            }
            CycleReplayGainPreamp => {
                self.replay_gain_preamp_db = if self.replay_gain_preamp_db >= 6.0 {
                    -6.0
                } else {
                    self.replay_gain_preamp_db + 3.0
                };
                return vec![Effect::WindowPreferencesChanged];
            }
            ToggleReplayGainClipping => {
                self.replay_gain_prevent_clipping = !self.replay_gain_prevent_clipping;
                return vec![Effect::WindowPreferencesChanged];
            }
            ToggleGaplessPlayback => {
                self.gapless_playback = !self.gapless_playback;
                self.notice = if self.gapless_playback {
                    "Gapless Playback: On"
                } else {
                    "Gapless Playback: Off"
                }
                .into();
                return vec![Effect::WindowPreferencesChanged];
            }
            EditPlaylist => {
                if self.navigation.current().screen == Screen::Groups(Group::Playlists) {
                    self.playlist_list_editing = !self.playlist_list_editing;
                }
                if let Screen::Songs(Filter::Playlist { id, .. }) = self.navigation.current().screen
                {
                    return vec![Effect::EditPlaylist { id }];
                }
            }
            ZoomIn | ZoomOut => {
                self.zoom =
                    (self.zoom + if action == ZoomIn { 0.25 } else { -0.25 }).clamp(0.75, 3.0);
                return vec![Effect::Resize];
            }
            ShowShortcuts => {
                self.reference_open = true;
                return vec![Effect::FocusScreen];
            }
            CloseShortcuts => {
                self.reference_open = false;
                return vec![Effect::FocusScreen];
            }
            ToggleLyrics => {
                self.lyrics_visible = !self.lyrics_visible;
                self.overlay_visible = true;
                self.navigation.open(Screen::NowPlaying);
            }
            ConfigureDeepSeek => return vec![Effect::ConfigureDeepSeek],
            FindOnlineLyrics => {
                if self.navigation.current().screen == Screen::NowPlaying
                    && self
                        .current
                        .and_then(|id| self.tracks.get(id))
                        .is_some_and(|track| track.lyrics.timed.is_empty())
                {
                    self.lyrics_visible = true;
                    self.overlay_visible = true;
                }
                return vec![Effect::Translation(crate::translation::Command::FindLyrics)];
            }
            DeviceInformation => return vec![Effect::DeviceInformation],
            TrackDetails => return vec![Effect::TrackDetails],
            // Practice commands are handled by the desktop controller.
            PracticeMode
            | PracticeAddMarker
            | PracticePreviousMarker
            | PracticeNextMarker
            | PracticeRestart
            | PresentationMode => {}
            ToggleTranslation | ToggleRomaji
                if self.netease_lyrics_active()
                    && (action == ToggleTranslation
                        || !matches!(self.navigation.current().screen, Screen::Lyrics(_))) =>
            {
                use super::netease_state::LyricMode;
                self.toggle_netease_lyrics(if action == ToggleTranslation {
                    LyricMode::Translation
                } else {
                    LyricMode::Romaji
                });
            }
            ToggleTranslation => {
                return vec![Effect::Translation(crate::translation::Command::Toggle)];
            }
            ToggleRomaji => {
                self.romaji_visible = !self.romaji_visible;
                return vec![Effect::RomajiVisibilityChanged];
            }
            CancelRomaji => return vec![Effect::CancelRomaji],
            GenerateRomaji | RemoveRomaji => {
                if let Some(id) = self.lyrics_target() {
                    return vec![if action == GenerateRomaji {
                        Effect::GenerateRomaji { id }
                    } else {
                        Effect::RemoveRomaji { id }
                    }];
                }
                self.notice = "Choose a song first".into();
            }
            ToggleOverlay => {
                self.overlay_visible = !self.overlay_visible;
                self.lyrics_visible = self.overlay_visible
                    && (self.netease_lyrics_active()
                        || self
                            .playing_track()
                            .is_some_and(|track| !track.lyrics.is_empty()));
                self.navigation.open(Screen::NowPlaying);
            }
            Settings => {
                self.reference_open = false;
                self.navigation.open(Screen::Settings);
                return vec![Effect::FocusScreen];
            }
            Shortcuts => self.navigation.open(Screen::Shortcuts),
            RestoreShortcuts => return vec![Effect::RestoreShortcuts],
            ManageLyrics => {
                if let Some(id) = self.lyrics_target() {
                    self.navigation.open(Screen::Lyrics(id));
                } else {
                    self.notice = "Choose a song first".into();
                }
            }
            ImportLyrics | RemoveLyrics | AutomaticLyrics => {
                if let Some(id) = self.lyrics_target() {
                    use crate::library::scanner::LyricsCommand;
                    return vec![Effect::EditLyrics {
                        id,
                        command: match action {
                            ImportLyrics => LyricsCommand::Import,
                            RemoveLyrics => LyricsCommand::Remove,
                            _ => LyricsCommand::Automatic,
                        },
                    }];
                }
                self.notice = "Choose a song first".into();
            }
            TrackList => {
                if self.netease_active() {
                    self.navigation
                        .open(Screen::NetEase(super::navigation::NetEasePage::Queue));
                    self.navigation.select(self.queue.position);
                } else if let Some(track) = self.current.and_then(|id| self.tracks.get(id)) {
                    self.album_rating_path = Some(track.path.clone());
                    self.navigation.open(Screen::Songs(Filter::Album {
                        name: track.album.clone(),
                        artist: None,
                    }));
                }
            }
            FinishSearchEditing => {
                return vec![Effect::FocusScreen];
            }
            // The desktop controller owns the subtitle menu.
            ToggleSubtitles => {}
            SeekBackwardOne | SeekBackward | SeekForward | SeekForwardTen => {
                let has_media = if self.video_active {
                    self.video_current.is_some()
                } else {
                    self.current.is_some()
                };
                if has_media {
                    let effect = self.seek(
                        self.active_position()
                            + match action {
                                SeekBackwardOne => -1.0,
                                SeekBackward => -5.0,
                                SeekForwardTen => 10.0,
                                _ => 5.0,
                            },
                    );
                    return vec![effect];
                }
            }
        }
        Vec::new()
    }
}

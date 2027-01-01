use crate::services::{genius, lyrics, playlists as playlist_service, statistics};

mod artist_images;
mod callbacks;
mod command_line;
mod genius_ui;
mod library;
mod library_ui;
mod list_view;
mod lyrics_ui;
mod media_events;
mod media_publisher;
mod messages;
mod native_status;
mod netease;
mod notes_ui;
mod playback;
mod playlists;
mod podcasts;
mod practice;
mod presentation;
mod shortcuts;
mod statistics_ui;
mod subtitles;
mod ui_sync;
mod video;
mod video_ui;
mod wallpaper;
mod window;

pub use callbacks::connect;
use library::{LibraryTasks, LoadEvent as LibraryLoadEvent};
use lyrics::{LookupEvent, LyricsService, RomajiEvent, WriteOrigin};

use super::{
    action::{Action, Category},
    artwork::ArtworkLoader,
    config::Settings,
    i18n::{self, Language, translate},
    navigation::{Filter, Group, Screen, StatisticsPage},
    state::{Effect, State, Target},
};
use crate::shared::playlist_draft;
use crate::{
    audio::{
        PlaybackStatus,
        engine::{AudioCommand, AudioEvent, Engine},
    },
    input::{Binding, Context, Dispatch, Dispatcher, Key, KeyPress, Keymap, Modifiers},
    library::scanner,
    shared::thumbnails::{self, Prepared, Thumbnails},
    ui::{
        AppWindow, BackScroll, I18n, LibraryRow, PlaylistCandidate, StatisticsItem, SubtitleChoice,
        WheelGesture,
    },
};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use statistics::{Event as StatisticsEvent, StatisticsService};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
};

use genius::GeniusService;

use playback::PendingMedia;
use playlist_service::PlaylistsService;

pub struct Controller {
    pub state: State,
    pub dispatcher: Dispatcher,
    games: crate::shared::games::Arcade,
    engine: Engine,
    practice: super::practice::PracticeSession,
    practice_store: super::practice::PracticeStore,
    practice_saves: practice::PracticeSaves,
    practice_rows: Vec<crate::ui::PracticeMarkerRow>,
    practice_path: Option<PathBuf>,
    practice_wait: Option<(u64, std::time::Instant)>,
    presentation_restore_zoom: Option<f32>,
    presentation_zoom: f32,
    netease: netease::NetEase,
    podcasts: podcasts::Podcasts,
    video_engine: crate::video::engine::Engine,
    video_tasks: video::VideoTasks,
    video_progress_saved: std::time::Instant,
    video_thumbnails: super::video_thumbnails::VideoThumbnails,
    subtitle_tracks: Vec<crate::video::engine::SubtitleTrack>,
    subtitle_cursor: usize,
    pending_media: Option<PendingMedia>,
    handoff: u64,
    last_landscape: bool,
    last_video_generation: u64,
    directory: PathBuf,
    iphone_sync: Option<super::iphone_sync::SyncPanel>,
    settings: Settings,
    wallpaper: crate::platform::wallpaper::Wallpaper,
    wallpaper_marker: Option<(bool, Option<usize>)>,
    media: media_publisher::MediaPublisher,
    device_status: crate::platform::desktop_status::Monitor,
    statistics: StatisticsService,
    artist_images: crate::library::artist_images::ArtistImages,
    artist_images_enabled: bool,
    artist_photos: artist_images::ArtistPhotoCache,
    playback_session: Option<crate::library::statistics::ListeningSession>,
    prefetched: Option<(usize, usize, u64)>,
    prefetch_token: u64,
    failed_prefetch: Option<(usize, usize)>,
    listening_clock: std::time::Instant,
    library_tasks: LibraryTasks,
    playlists: PlaylistsService,
    playlist_candidates: Vec<PlaylistCandidate>,
    playlist_candidates_dirty: bool,
    lyrics: LyricsService,
    genius: GeniusService,
    lyrics_dirty: bool,
    dialog_open: bool,
    last_screen: Option<Screen>,
    last_navigation_depth: usize,
    last_query: String,
    time_display: ui_sync::TimeDisplay,
    rows_dirty: bool,
    last_track: Option<usize>,
    last_lyric: Option<usize>,
    estimated_words: lyrics_ui::EstimatedWords,
    last_selected: usize,
    last_scale: f32,
    last_window_size: slint::LogicalSize,
    last_window_scale_factor: f32,
    resize_debouncer: super::geometry::ResizeDebouncer,
    resize_guard: super::geometry::ResizeGuard,
    native_resize: Rc<super::window_events::NativeResizeSignals>,
    native_resize_revision: u64,
    window_menu_height: Option<f32>,
    menu_measurement: Option<(u64, f32)>,
    resize_clock: std::time::Instant,
    messages: messages::Messages,
    letter_jump: Option<(std::time::Instant, Screen)>,
    thumbnails: Thumbnails,
    library_rows: Rc<VecModel<LibraryRow>>,
    published_songs: Vec<usize>,
    statistics_items: Rc<VecModel<StatisticsItem>>,
    details_track: Option<(usize, PathBuf)>,
    last_statistics_minute: i64,
    row_artwork: Vec<Option<usize>>,
    statistics_artists: Vec<Option<String>>,
    statistics_detail_artwork: Option<usize>,
    artwork: ArtworkLoader,
    artwork_resolution: u32,
    shortcut_edit: Option<Action>,
    shortcut_capture: Option<bool>,
}

impl Controller {
    pub(super) fn save_game_score(&mut self, ui: &AppWindow) {
        let games = ui.global::<crate::ui::Games>();
        if games.get_active() {
            self.games.save(&games);
        }
    }

    fn game_event(&mut self, ui: &AppWindow, key: &str, value: f32) {
        use crate::shared::games::Request;
        let current = self.state.playing_track();
        let ctx = crate::shared::games::Context {
            prepare_preview: &|| true,
            tracks: &self.state.tracks,
            current,
            audio_path: if self.state.netease_active() {
                self.netease.current_audio_path()
            } else {
                current.map(|t| t.path.as_path())
            },
            status: self.state.status,
            playing: !self.state.paused
                && matches!(
                    self.state.status,
                    PlaybackStatus::Playing | PlaybackStatus::Loading
                ),
            position: self.state.position as f32,
            other_media: self.state.video_active || self.state.podcasts.active.is_some(),
            volume: self.state.effective_volume(),
            missing: Some(&self.state.unavailable_tracks),
            smart: &self.state.smart_playlists,
        };
        self.games
            .input(ui.global::<crate::ui::Games>(), key, value, ctx);
        let Some(request) = self.games.request.take() else {
            return;
        };
        match request {
            Request::Pause | Request::Resume => {
                let resume = matches!(request, Request::Resume);
                if self.state.paused == resume
                    && matches!(
                        self.state.status,
                        PlaybackStatus::Paused | PlaybackStatus::Playing | PlaybackStatus::Loading
                    )
                {
                    let effects = self.state.apply(Action::TogglePlay);
                    self.effects(ui, effects);
                    self.sync(ui);
                }
            }
            Request::Play(path) => {
                if let Some(id) = self.state.tracks.iter().position(|t| t.path == path) {
                    let effects = self.state.start_local_list(vec![id], 0, self.state.shuffle);
                    self.effects(ui, effects);
                    self.sync(ui);
                }
            }
            Request::Favorite(path) => {
                let old = self.state.ratings.get(&path).copied().unwrap_or(0);
                if self.state.ratings_ready
                    && (old == 5 || self.statistics.rate(&path, 5, old).is_ok())
                {
                    self.state.ratings.insert(path, 5);
                    ui.global::<crate::ui::Games>()
                        .set_prompt("Rated 5 stars".into());
                } else {
                    ui.global::<crate::ui::Games>()
                        .set_prompt("Could not save rating".into());
                }
            }
        }
    }

    fn edit_search(&mut self, ui: &AppWindow, query: String) {
        if self.state.navigation.current().screen.is_netease_search() {
            self.netease_edit(query);
        } else {
            self.state.query = query;
        }
        // Wheel scrolling can leave row zero selected but outside the viewport.
        self.state.navigation.select(0);
        ui.set_list_scroll_y(0.);
    }

    fn remove_history_row(&mut self, ui: &AppWindow, index: usize) -> bool {
        let rows = self.state.rows();
        let Some(Target::SearchHistory(term)) = rows.get(index).map(|row| &row.target) else {
            return false;
        };
        self.update_search_history(term, true);
        let selected = self
            .state
            .navigation
            .selected()
            .min(self.state.selection_count().saturating_sub(1));
        self.state.navigation.select(selected);
        self.sync(ui);
        true
    }

    fn update_search_history(&mut self, query: &str, remove: bool) {
        if self
            .state
            .search_history
            .update(
                &self.directory,
                &self.state.navigation.current().screen,
                query,
                remove,
            )
            .is_err()
        {
            self.state.notice = "Could not save search history".into();
        }
        self.rows_dirty = true;
    }

    pub fn new(directory: PathBuf) -> Self {
        let mut state = State::default();
        let mut settings =
            Settings::load(&directory.join("settings.json")).unwrap_or_else(|message| {
                state.notice = message;
                Settings::default()
            });
        state.search_history = super::search_history::SearchHistory::load(&directory);
        state.language = settings.language;
        state.font = settings.font;
        state.always_on_top = settings.always_on_top;
        state.cover_wallpaper = settings.cover_wallpaper;
        if settings.home_order.len() == 11 {
            settings.home_order.push(11);
        }
        // Ignore stale layouts without losing unrelated preferences.
        if settings.home_order.len() == state.home_order.len()
            && state
                .home_order
                .iter()
                .all(|id| settings.home_order.contains(id))
        {
            state.home_order.copy_from_slice(&settings.home_order);
        }
        state.smooth_slides = settings.smooth_slides;
        state.romaji_visible = settings.romaji_visible;
        state.netease_reporting = settings.netease_reporting;
        state.translation_visible = settings.translation_visible;
        state.zoom = settings.zoom;
        state.device_mode = settings.device_mode;
        state.gapless_playback = settings.gapless_playback;
        state.replay_gain_mode = settings.replay_gain_mode;
        state.replay_gain_preamp_db = settings.replay_gain_preamp_db;
        state.replay_gain_prevent_clipping = settings.replay_gain_prevent_clipping;
        let keymap =
            Keymap::load_or_create(&directory.join("shortcuts.json")).unwrap_or_else(|message| {
                state.notice = format!("{message}; using default shortcuts");
                Keymap::default()
            });
        let database = directory.join("library.sqlite3");
        let statistics = StatisticsService::new(database.clone());
        let (library_tasks, receiver) = LibraryTasks::start(database);
        let video_tasks = video::VideoTasks::new(directory.clone());
        match crate::video::progress::WatchProgress::load(&directory.join("video-progress.json")) {
            Ok(progress) => state.video_progress = progress,
            Err(error) => state.notice = format!("Video progress error: {error}"),
        }
        match crate::video::subtitles::SubtitleAssociations::load(
            &directory.join("video-subtitles.json"),
        ) {
            Ok(associations) => state.video_subtitles = associations,
            Err(error) => state.notice = format!("Subtitle preferences error: {error}"),
        }
        let lyrics = LyricsService::new(directory.clone(), settings.translation_visible);
        let practice_store = super::practice::PracticeStore::load(&directory.join("practice.json"))
            .unwrap_or_else(|error| {
                state.notice = format!("Practice data error: {error}");
                super::practice::PracticeStore::default()
            });
        let practice_saves = practice::PracticeSaves::new(directory.join("practice.json"));
        Self {
            practice: Default::default(),
            practice_store,
            practice_saves,
            practice_rows: Vec::new(),
            practice_path: None,
            practice_wait: None,
            presentation_restore_zoom: None,
            presentation_zoom: 1.0,
            state,
            dispatcher: Dispatcher::new(keymap),
            games: crate::shared::games::Arcade::new(&directory),
            engine: Engine::default(),
            netease: Default::default(),
            podcasts: podcasts::Podcasts::new(directory.clone()),
            video_engine: crate::video::engine::Engine::default(),
            video_tasks,
            video_progress_saved: std::time::Instant::now(),
            video_thumbnails: super::video_thumbnails::VideoThumbnails::default(),
            subtitle_tracks: Vec::new(),
            subtitle_cursor: 0,
            pending_media: None,
            handoff: 0,
            last_landscape: false,
            last_video_generation: 0,
            artist_images: crate::library::artist_images::ArtistImages::new(directory.clone()),
            artist_images_enabled: false,
            artist_photos: Default::default(),
            wallpaper: crate::platform::wallpaper::Wallpaper::new(directory.clone()),
            wallpaper_marker: None,
            directory,
            settings,
            iphone_sync: None,
            media: Default::default(),
            device_status: crate::platform::desktop_status::Monitor::new(),
            statistics,
            playback_session: None,
            prefetched: None,
            prefetch_token: 0,
            failed_prefetch: None,
            listening_clock: std::time::Instant::now(),
            library_tasks,
            playlists: PlaylistsService::new(receiver),
            playlist_candidates: Vec::new(),
            playlist_candidates_dirty: true,
            lyrics,
            genius: GeniusService::default(),
            lyrics_dirty: true,
            dialog_open: false,
            last_screen: None,
            last_navigation_depth: 1,
            last_query: String::new(),
            time_display: Default::default(),
            rows_dirty: true,
            last_track: None,
            last_lyric: None,
            estimated_words: Default::default(),
            last_selected: usize::MAX,
            last_scale: 0.0,
            last_window_size: slint::LogicalSize::new(0.0, 0.0),
            last_window_scale_factor: 0.0,
            resize_debouncer: super::geometry::ResizeDebouncer::default(),
            resize_guard: super::geometry::ResizeGuard::default(),
            native_resize: Rc::new(super::window_events::NativeResizeSignals::default()),
            native_resize_revision: 0,
            window_menu_height: None,
            menu_measurement: None,
            resize_clock: std::time::Instant::now(),
            messages: Default::default(),
            letter_jump: None,
            thumbnails: Thumbnails::default(),
            library_rows: Rc::new(VecModel::default()),
            published_songs: Vec::new(),
            statistics_items: Rc::new(VecModel::default()),
            details_track: None,
            last_statistics_minute: 0,
            row_artwork: Vec::new(),
            statistics_artists: Vec::new(),
            statistics_detail_artwork: None,
            artwork: ArtworkLoader::default(),
            artwork_resolution: 0,
            shortcut_edit: None,
            shortcut_capture: None,
        }
    }

    pub(super) fn save_netease_queue(&self) {
        if let Err(error) = self.state.save_netease_queue(&self.directory) {
            eprintln!("Could not save NetEase queue: {error}");
        }
    }

    // Only list screens whose navigable entries correspond exactly to model rows.
    // State-only callers still derive counts from their current public fields.
    fn published_row_count(&self) -> Option<usize> {
        let screen = &self.state.navigation.current().screen;
        if self.rows_dirty
            || self.last_screen.as_ref() != Some(screen)
            || self.last_query != self.state.query
        {
            return None;
        }
        match screen {
            Screen::Groups(_)
            | Screen::Artist(_)
            | Screen::Songs(_)
            | Screen::Search
            | Screen::LyricSongs
            | Screen::Videos => Some(self.library_rows.row_count()),
            Screen::Podcasts(page) if *page != super::navigation::PodcastPage::Playing => {
                Some(self.library_rows.row_count())
            }
            _ => None,
        }
    }

    pub fn execute(&mut self, ui: &AppWindow, action: Action) {
        if ui.global::<crate::ui::Games>().get_active() {
            match action {
                Action::Back => return self.game_event(ui, "back", 0.),
                Action::TogglePlay
                | Action::NextTrack
                | Action::PreviousTrack
                | Action::SkipToPrevious
                | Action::SeekForward
                | Action::SeekBackward
                    if ui.global::<crate::ui::Games>().get_page() == "rider" =>
                {
                    ()
                }
                Action::VolumeUp | Action::VolumeDown | Action::ToggleMute => (),
                _ => self.game_event(ui, "close", 0.),
            }
        }
        if ui.global::<crate::ui::Notes>().get_active()
            && !matches!(
                action,
                Action::TogglePlay
                    | Action::NextTrack
                    | Action::PreviousTrack
                    | Action::SkipToPrevious
                    | Action::VolumeUp
                    | Action::VolumeDown
                    | Action::ToggleMute
                    | Action::ToggleShuffle
                    | Action::CycleRepeat
                    | Action::SeekBackward
                    | Action::SeekForward
            )
            && !ui.invoke_finish_notes()
        {
            return;
        }
        if self.handle_presentation_action(ui, action) {
            return;
        }
        if self.handle_practice_action(ui, action) {
            return;
        }
        if action == Action::Back && (ui.get_track_details_open() || ui.get_native_status_open()) {
            self.close_track_details(ui);
            ui.set_native_status_open(false);
            ui.invoke_focus_screen();
            return;
        }
        if action == Action::Home {
            self.close_track_details(ui);
            ui.set_native_status_open(false);
        }
        if matches!(action, Action::DeviceInformation | Action::TrackDetails)
            && (self.dialog_open
                || self.state.reference_open
                || ui.get_playlist_editor_open()
                || ui.get_genius_preview_open()
                || ui.get_shortcut_editor_open()
                || ui.get_deepseek_settings_open()
                || ui.get_podcast_subscribe_open())
        {
            return;
        }
        if action == Action::ToggleSubtitles {
            if !self.dialog_open
                && self.state.video_active
                && self.state.navigation.current().screen == Screen::VideoPlaying
                && !self.state.reference_open
            {
                if ui.get_subtitle_menu_open() {
                    ui.set_subtitle_menu_open(false);
                } else {
                    self.open_subtitle_menu(ui);
                }
                ui.invoke_focus_screen();
            }
            return;
        }
        if (action == Action::RefreshLibrary
            || (action == Action::ImportFolder
                && !matches!(
                    self.state.navigation.current().screen,
                    Screen::Videos | Screen::VideoPlaying
                )))
            && self.library_tasks.busy()
        {
            self.state.notice = if self.library_tasks.is_importing() {
                "Scanning music folders…"
            } else {
                "Refreshing library…"
            }
            .into();
            self.sync(ui);
            return;
        }
        if action == Action::ImportFolder && self.lyrics.writing() {
            self.state.notice = "A lyric request is already running".into();
            self.sync(ui);
            return;
        }
        if action == Action::Home {
            if self.dialog_open {
                return;
            }
            self.dismiss_overlays_for_home(ui);
        }
        if matches!(action, Action::ShowShortcuts | Action::Shortcuts) {
            self.prepare_portrait_dialog(ui);
        }
        self.letter_jump = if action == Action::JumpToLetter && self.state.supports_letter_jump() {
            Some((
                std::time::Instant::now(),
                self.state.navigation.current().screen.clone(),
            ))
        } else {
            None
        };
        let previous_gain = self.gain_config();
        if action == Action::ToggleTranslation && !self.state.netease_lyrics_active() {
            let current = self.state.current.and_then(|id| self.state.tracks.get(id));
            if self
                .lyrics
                .shortcut_should_translate(current, self.settings.translation_target)
            {
                self.lyrics.mark_shortcut(current);
                self.translation_command(ui, crate::translation::Command::Translate);
                return;
            }
        }
        if action == Action::ToggleRomaji
            && self.state.navigation.current().screen == Screen::NowPlaying
            && !self.state.video_active
            && self.state.podcasts.active.is_none()
            && let Some(id) = self.state.current
            && let Some(track) = self.state.tracks.get(id)
            && !self
                .state
                .romaji
                .get(&track.path)
                .is_some_and(|r| r.matches(&track.lyrics))
        {
            self.start_romaji(ui, id);
            if self.state.romaji_generating.as_ref()
                == self
                    .state
                    .current
                    .and_then(|id| self.state.tracks.get(id))
                    .map(|t| &t.path)
            {
                self.state.romaji_visible = true;
                self.lyrics_dirty = true;
            }
            self.sync(ui);
            return;
        }
        if matches!(action, Action::SelectPrevious | Action::SelectNext)
            && matches!(
                self.state.navigation.current().screen,
                Screen::NetEase(super::navigation::NetEasePage::ReadComment(_))
            )
        {
            ui.invoke_scroll_comment(if action == Action::SelectNext { 1 } else { -1 });
            return;
        }
        if action == Action::ToggleShuffle && self.state.netease_active() {
            self.rows_dirty = true;
        }
        // Recording a nonempty search changes only its history, not the displayed results.
        let row_count = match action {
            Action::SelectNext
            | Action::SelectPrevious
            | Action::Activate
            | Action::ShuffleList => self.published_row_count(),
            _ => None,
        };
        if self.state.navigation.current().screen == Screen::Search
            && matches!(action, Action::Activate | Action::FinishSearchEditing)
        {
            self.update_search_history(&self.state.query.clone(), false);
        }
        let list = row_count.map(|row_count| super::state::PublishedList {
            row_count,
            songs: &self.published_songs,
        });
        let effects = self.state.apply_with_list(action, list);
        if self.gain_config() != previous_gain {
            self.cancel_gapless_prefetch();
            self.failed_prefetch = None;
        }
        // Start audio immediately; focus effects still need the new screen to exist.
        let (audio, effects): (Vec<_>, Vec<_>) = effects
            .into_iter()
            .partition(|effect| matches!(effect, Effect::Audio(_) | Effect::Video(_)));
        self.effects(ui, audio);
        self.sync(ui);
        self.effects(ui, effects);
        self.schedule_gapless_prefetch();
        self.media.sync(&self.state);
    }

    fn effects(&mut self, ui: &AppWindow, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::OpenGames => self.game_event(ui, "open", 0.),
                Effect::OpenNotes => ui
                    .global::<crate::ui::Notes>()
                    .invoke_action("start".into(), "".into()),
                Effect::RetryArtistImages => {
                    self.artist_images.retry_failed();
                }
                Effect::DeviceInformation => {
                    self.close_track_details(ui);
                    ui.set_native_status_open(!ui.get_native_status_open());
                    ui.invoke_focus_screen();
                }
                Effect::TrackDetails => self.toggle_track_details(ui),
                Effect::RefreshStatistics => {
                    self.refresh_statistics(true);
                    self.sync(ui);
                }
                Effect::NetEase(command) => {
                    self.netease_command(ui, command);
                    self.sync(ui);
                }
                Effect::Podcast(action) => self.podcast_action(ui, action),
                Effect::Audio(command) => {
                    if matches!(command, AudioCommand::Seek(_)) {
                        self.practice.cancel();
                    }
                    self.send_music(command);
                }
                Effect::Video(command) => self.send_video(command),
                Effect::ImportVideos => {
                    self.dialog_open = true;
                    self.video_tasks
                        .start_import(translate(self.state.language, "Import Videos…"), None);
                }
                Effect::RefreshLibrary => {
                    self.start_library_refresh();
                    ui.set_library_busy(self.library_tasks.busy());
                }
                Effect::Import => {
                    if self
                        .library_tasks
                        .start_import(translate(self.state.language, "Import Music Folder…"))
                    {
                        self.dialog_open = true;
                        ui.set_library_busy(true);
                    } else {
                        self.state.importing = false;
                        self.state.notice = "Refreshing library…".into();
                    }
                }
                Effect::RecallSearch(term) => {
                    ui.set_search_text(term.as_str().into());
                    self.edit_search(ui, term);
                    if self.state.navigation.current().screen == Screen::Search {
                        ui.invoke_focus_screen();
                    } else {
                        self.netease_command(ui, super::netease_state::Command::Search);
                    }
                    self.sync(ui);
                }
                Effect::FocusSearch => ui.invoke_focus_search(),
                Effect::FocusScreen => ui.invoke_focus_screen(),
                Effect::LanguageChanged => {
                    self.rows_dirty = true;
                    self.refresh_shortcuts(ui);
                    self.sync(ui);
                    self.save_settings(ui);
                }
                Effect::FontChanged
                | Effect::WindowPreferencesChanged
                | Effect::RomajiVisibilityChanged => {
                    self.rows_dirty = true;
                    self.sync(ui);
                    self.save_settings(ui);
                }
                Effect::ConfigureDeepSeek => {
                    self.prepare_portrait_dialog(ui);
                    let settings =
                        crate::ai::DeepSeekSettings::load(&self.directory.join("deepseek.json"));
                    let message = settings.as_ref().err().cloned().unwrap_or_default();
                    let settings = settings.unwrap_or_default();
                    ui.set_deepseek_key_configured(settings.has_key());
                    ui.set_deepseek_api_key("".into());
                    ui.set_deepseek_model(settings.model.into());
                    ui.set_deepseek_message(self.text(&message));
                    ui.set_deepseek_settings_open(true);
                }
                Effect::Translation(command) => self.translation_command(ui, command),
                Effect::FindLyrics { id } => self.start_online_lyrics(ui, id, false),
                Effect::GeniusPreview => {
                    self.prepare_portrait_dialog(ui);
                    ui.invoke_open_genius_preview();
                }
                Effect::NewPlaylist => self.open_playlist_draft(ui, None),
                Effect::EditPlaylist { id } => self.open_playlist_draft(ui, Some(id)),
                Effect::GenerateRomaji { id } => self.start_romaji(ui, id),
                Effect::CancelRomaji => {
                    if self.lyrics.cancel_romaji() {
                        self.state.romaji_generating = None;
                        self.state.notice = "Romaji generation cancelled".into();
                    }
                    self.sync(ui);
                }
                Effect::RemoveRomaji { id } => {
                    if let Some(track) = self.state.tracks.get(id) {
                        let path = track.path.clone();
                        let removal = self.lyrics.remove_romaji(path.clone());
                        if removal.cancelled {
                            self.state.romaji_generating = None;
                        }
                        self.state.romaji.remove(&path);
                        self.state.notice = match removal.result {
                            Ok(()) => "Romaji removed".into(),
                            Err(error) => format!("Romaji storage failed: {error}"),
                        };
                        self.lyrics_dirty = true;
                        self.sync(ui);
                    }
                }
                Effect::Resize => {
                    self.rows_dirty = true;
                    self.resize(ui);
                    self.sync(ui);
                    self.save_settings(ui);
                }
                Effect::EditShortcut(action) => {
                    self.prepare_portrait_dialog(ui);
                    self.shortcut_edit = Some(action);
                    self.shortcut_capture = None;
                    ui.set_shortcut_message(self.text("Choose how to edit this action."));
                    self.sync_editor(ui);
                    ui.invoke_focus_screen();
                }
                Effect::EditLyrics { id, command } => {
                    if self.dialog_open || self.lyrics.writing() {
                        continue;
                    }
                    if let Some(track) = self.state.tracks.get(id) {
                        let receiver = scanner::edit_lyrics(
                            self.directory.join("library.sqlite3"),
                            track.path.clone(),
                            command,
                            translate(self.state.language, "Import Lyrics"),
                        );
                        self.begin_lyric_edit(receiver);
                    }
                }
                Effect::RestoreShortcuts => {
                    if self.commit_keymap(ui, Ok(Keymap::default())) {
                        self.state.notice = "Default shortcuts restored".into();
                        self.sync(ui);
                    }
                }
            }
        }
    }

    pub fn poll(&mut self, ui: &AppWindow) {
        self.poll_artist_images();
        if self.device_status.poll() {
            self.pause_for_output_change(ui);
        }
        self.maintain_aspect_ratio(ui);
        self.poll_library_loading();
        self.poll_library_imports(ui);
        self.poll_lyric_write(ui);
        self.poll_romaji(ui);
        self.poll_podcasts(ui);
        self.poll_netease(ui);
        self.poll_statistics();
        self.poll_library_refresh();
        self.poll_translation(ui);
        self.poll_online_lyrics(ui);
        self.poll_genius(ui);
        self.poll_playlists(ui);
        self.poll_videos(ui);
        self.poll_audio_events(ui);
        self.poll_media_commands(ui);
        self.poll_practice(ui, std::time::Instant::now());
        self.schedule_gapless_prefetch();
        self.sync(ui);
        if let Err(error) = self.wallpaper.poll() {
            self.state.notice = format!("Wallpaper error: {error}");
        }
        self.media.sync(&self.state);
        if let Some(artwork) = self.artwork.poll() {
            ui.set_artwork(artwork);
        }
    }

    pub fn deepseek_command(&mut self, ui: &AppWindow, command: &str) {
        if !ui.get_deepseek_settings_open() {
            return;
        }
        match command {
            "cancel" => {
                ui.set_deepseek_api_key("".into());
                ui.set_deepseek_settings_open(false);
                ui.invoke_focus_screen();
            }
            "save" => {
                let path = self.directory.join("deepseek.json");
                let mut settings = crate::ai::DeepSeekSettings::load(&path).unwrap_or_default();
                let key = ui.get_deepseek_api_key().trim().to_owned();
                if !key.is_empty() {
                    settings.api_key = key;
                }
                settings.model = ui.get_deepseek_model().trim().to_owned();
                let result = if settings.has_key() {
                    settings.save(&path)
                } else {
                    Err("Enter a DeepSeek API key".into())
                };
                match result {
                    Ok(()) => {
                        ui.set_deepseek_api_key("".into());
                        ui.set_deepseek_key_configured(true);
                        ui.set_deepseek_settings_open(false);
                        self.state.notice = "DeepSeek settings saved".into();
                        ui.invoke_focus_screen();
                        self.sync(ui);
                    }
                    Err(error) => ui.set_deepseek_message(self.text(&error)),
                }
            }
            _ => {}
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.save_video_progress(true);
        self.save_podcast_progress();
        self.cancel_online_lyrics();
        // Drain queued user ratings/statistics before process exit.
        self.statistics.shutdown();
        // Finish an explicit Create before shutdown, so a successful write survives restart.
        self.playlists.shutdown();
    }
}

#[cfg(test)]
mod subtitle_import_controller_tests {
    use super::*;

    fn video(path: PathBuf, title: &str) -> crate::video::library::Video {
        crate::video::library::Video {
            path,
            title: title.into(),
            duration: 4.0,
            width: 320,
            height: 180,
            display_aspect: 16.0 / 9.0,
            video_codec: "h264".into(),
            audio_codec: None,
        }
    }

    #[test]
    fn pending_video_only_accepts_its_own_seek_and_subtitle() {
        use crate::video::{engine::Command, subtitles::SubtitlePreference};
        let directory = tempfile::tempdir().unwrap();
        let mut controller = Controller::new(directory.path().into());
        controller.state.video_active = true;
        controller.state.video_generation = 8;
        controller.pending_media = Some(PendingMedia::Video {
            handoff: 4,
            command: Command::Load {
                generation: 8,
                video: video(directory.path().join("movie.mp4"), "Movie"),
                start: 0.,
                volume: 1.,
                paused: true,
            },
            seek: None,
            subtitle: SubtitlePreference::Automatic,
        });
        for generation in [8, 7] {
            controller.send_video(Command::Seek {
                generation,
                seconds: generation as f64,
            });
            controller.send_video(Command::Subtitle {
                generation,
                preference: SubtitlePreference::Embedded(generation as i64),
            });
        }
        controller.send_music(AudioCommand::Seek(99.));
        assert!(matches!(
            controller.pending_media,
            Some(PendingMedia::Video {
                seek: Some(8.),
                subtitle: SubtitlePreference::Embedded(8),
                ..
            })
        ));
        controller.media_error("canceled".into());
        assert!(controller.pending_media.is_none());
    }

    #[test]
    fn delayed_subtitle_picker_result_requires_same_video_generation_and_path() {
        let directory = tempfile::tempdir().unwrap();
        let mut controller = Controller::new(directory.path().to_path_buf());
        let first = directory.path().join("first.mp4");
        let second = directory.path().join("second.mp4");
        controller
            .state
            .merge_videos(vec![video(first.clone(), "First")]);
        controller.state.video_current = Some(0);
        controller.state.video_active = true;
        controller.state.video_generation = 8;
        assert!(controller.subtitle_import_matches(8, &first));
        controller
            .state
            .merge_videos(vec![video(second.clone(), "Second")]);
        controller.state.video_current = Some(1);
        controller.state.video_generation = 9;
        assert!(!controller.subtitle_import_matches(8, &first));
        assert!(!controller.subtitle_import_matches(9, &first));
        assert!(controller.subtitle_import_matches(9, &second));
    }
}

#[cfg(test)]
#[path = "local_video_profile.rs"]
mod local_video_profile;

#[cfg(test)]
mod cached_library_controller_tests {
    use super::*;

    #[test]
    fn cached_publication_keeps_newer_imports_and_refresh_does_not_block_playlist_creation() {
        i_slint_backend_testing::init_no_event_loop();
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("song.mp3");
        std::fs::copy(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/quiet.mp3"),
            &source,
        )
        .unwrap();
        let track = crate::library::scanner::read_track(source).unwrap();
        crate::library::database::Database::open(&directory.path().join("library.sqlite3"))
            .unwrap()
            .save(&track, 1)
            .unwrap();
        let cached = library::StartupEvent::Cached(
            thumbnails::load(&directory.path().join("library.sqlite3")).unwrap(),
        );
        let mut controller = Controller::new(directory.path().to_owned());
        let mut imported = track;
        imported.title = "Newer imported title".into();
        controller.state.tracks = vec![imported];
        controller.state.navigation.open(Screen::Songs(Filter::All));
        let (sender, receiver) = std::sync::mpsc::channel();
        controller.library_tasks.replace_loading(receiver, false);
        sender.send(cached).unwrap();
        let ui = AppWindow::new().unwrap();
        controller.initialize(&ui);
        controller.poll(&ui);
        assert_eq!(controller.state.tracks[0].title, "Newer imported title");
        assert!(controller.library_tasks.ready());
        assert!(
            controller.library_tasks.loading_active(),
            "source refresh may still be running"
        );
        controller.execute(&ui, Action::NewPlaylist);
        assert!(!ui.get_playlist_library_loading());
        sender.send(library::StartupEvent::Complete).unwrap();
        controller.poll(&ui);
        assert!(!controller.library_tasks.loading_active());

        // A worker that stops before publication must not leave an endless
        // loading state. Existing imported tracks still remain available.
        let (sender, receiver) = std::sync::mpsc::channel::<library::StartupEvent>();
        drop(sender);
        controller.library_tasks.replace_loading(receiver, false);
        controller.poll(&ui);
        assert!(controller.library_tasks.ready());
        assert!(!controller.library_tasks.loading_active());
        assert!(controller.state.notice.contains("cached tracks"));
        assert!(!ui.get_playlist_library_loading());
        assert_eq!(controller.state.tracks[0].title, "Newer imported title");
    }
}

#[cfg(test)]
mod ai_controller_tests;

#[cfg(test)]
#[path = "controller/library_refresh_tests.rs"]
mod library_refresh_tests;

#[cfg(test)]
#[path = "controller/ui_sync_tests.rs"]
mod ui_sync_tests;

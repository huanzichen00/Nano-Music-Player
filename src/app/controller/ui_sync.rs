//! State projection into the desktop Slint UI and its existing refresh markers.
//!
//! Query triggers, thumbnail requests, and navigation snapshots retain the
//! controller's established synchronization order and asynchronous ownership.
use super::*;
use crate::{
    app::{
        navigation::{NetEasePage, SettingsSection},
        netease_state::{Command as Cloud, LyricMode},
    },
    ui::{ListMetrics, ShortcutRow, StatisticsDay, StatisticsSummary},
};

impl Controller {
    pub(super) fn refresh_shortcuts(&self, ui: &AppWindow) {
        self.refresh_manual(ui);
        let mut reference = Vec::new();
        for category in [
            Category::Playback,
            Category::Navigation,
            Category::Application,
        ] {
            for binding in self
                .dispatcher
                .keymap
                .bindings
                .iter()
                .filter(|b| b.action.category() == category)
            {
                reference.push(ShortcutRow {
                    category: self.text(category.title()),
                    title: self.text(binding.action.title()),
                    keys: binding.label(cfg!(target_os = "macos")).into(),
                });
                if binding.action != Action::ToggleSubtitles
                    && self.dispatcher.dispatch(
                        &KeyPress {
                            key: binding.key.clone(),
                            modifiers: binding.modifiers,
                            repeat: false,
                        },
                        Context {
                            surface: crate::input::Surface::VideoPlaying,
                            text_input: false,
                            reference_open: false,
                            native_dialog: false,
                        },
                    ) == Dispatch::Action(Action::ToggleSubtitles)
                {
                    reference.push(ShortcutRow {
                        category: self.text(category.title()),
                        title: self.text(Action::ToggleSubtitles.title()),
                        keys: binding.label(cfg!(target_os = "macos")).into(),
                    });
                }
            }
        }
        ui.set_shortcuts(ModelRc::new(VecModel::from(reference)));
    }

    pub(super) fn text(&self, key: &str) -> slint::SharedString {
        translate(self.state.language, key).into()
    }

    pub(super) fn close_track_details(&mut self, ui: &AppWindow) {
        self.details_track = None;
        self.netease.details = None;
        ui.set_details_extra("".into());
        ui.set_details_artist_link(false);
        ui.set_details_album_link(false);
        ui.set_details_selection(-1);
        ui.set_track_details_open(false);
    }

    /// Desktop imports preserve slots. Only resolve by path again after a reorder.
    fn details_track_id(&mut self, ui: &AppWindow) -> Option<usize> {
        let (id, path) = self.details_track.as_mut()?;
        if self
            .state
            .tracks
            .get(*id)
            .is_none_or(|track| track.path != *path)
        {
            let Some(updated) = self
                .state
                .tracks
                .iter()
                .position(|track| track.path == *path)
            else {
                self.close_track_details(ui);
                return None;
            };
            *id = updated;
            ui.set_details_artwork(self.thumbnails.cached(updated).unwrap_or_default());
        }
        Some(*id)
    }

    pub(super) fn toggle_track_details(&mut self, ui: &AppWindow) {
        if ui.get_track_details_open() {
            self.close_track_details(ui);
            return;
        }
        let id = match &self.state.navigation.current().screen {
            Screen::Lyrics(id) | Screen::LyricsSearch(id) => Some(*id),
            Screen::NowPlaying => self.state.current,
            Screen::NetEase(_) => self
                .state
                .current
                .filter(|_| !self.state.video_active && self.state.podcasts.active.is_none()),
            _ => {
                self.state
                    .rows()
                    .get(self.state.navigation.selected())
                    .and_then(|row| match &row.target {
                        Target::Play(id) => Some(*id),
                        Target::Screen(Screen::Songs(Filter::Statistics { paths, .. }))
                            if paths.len() == 1 =>
                        {
                            self.state
                                .tracks
                                .iter()
                                .position(|t| paths.contains(&t.path))
                        }
                        _ => None,
                    })
                    .or(self.state.current.filter(|_| {
                        !self.state.video_active && self.state.podcasts.active.is_none()
                    }))
            }
        };
        if let Some(song) = self
            .state
            .selected_netease_song()
            .or_else(|| id.and_then(|id| self.state.netease.song(id)))
        {
            self.show_netease_details(ui, song.clone());
        } else if let Some((id, track)) =
            id.and_then(|id| self.state.tracks.get(id).map(|t| (id, t)))
        {
            self.details_track = Some((id, track.path.clone()));
            ui.set_details_title(track.title.as_str().into());
            ui.set_details_artist(track.artist.as_str().into());
            ui.set_details_album(track.album.as_str().into());
            ui.set_details_artwork(self.thumbnails.cached(id).unwrap_or_default());
        } else {
            self.state.notice = "Choose a song first".into();
            self.sync(ui);
            return;
        }
        ui.set_native_status_open(false);
        ui.set_track_details_open(true);
        ui.invoke_reset_details_scroll();
        ui.invoke_focus_screen();
    }

    pub(super) fn sync_statistics_view(&mut self, ui: &AppWindow) -> Vec<crate::app::state::Row> {
        use crate::app::statistics_projection::{bar_ratio, chart_ceiling, grouped_number};
        let entries = self.state.statistics_entries();
        self.statistics_artists = entries
            .iter()
            .map(|e| match &e.row.target {
                Target::Screen(Screen::StatisticsDetail { group, .. })
                    if group.artist.is_none() =>
                {
                    Some(group.name.clone())
                }
                _ => None,
            })
            .collect();
        let items = entries
            .iter()
            .map(|e| StatisticsItem {
                title: e.row.title.as_str().into(),
                subtitle: e.row.subtitle.as_str().into(),
                value: e.value.as_str().into(),
                rank: e.rank,
                ratio: e.ratio,
                icon: e.icon,
                chevron: matches!(
                    e.row.target,
                    Target::Screen(_)
                        | Target::StatisticsRange(_)
                        | Target::RefreshStatistics
                        | Target::PlayStatisticsGroup(_)
                        | Target::RetryArtistImages
                ),
                artwork: self
                    .artist_photo_for_target(&e.row.target)
                    .map(|p| p.image.clone())
                    .or_else(|| e.row.artwork_id.and_then(|id| self.thumbnails.cached(id)))
                    .unwrap_or_default(),
            })
            .collect::<Vec<_>>();
        self.statistics_items = Rc::new(VecModel::from(items));
        ui.set_statistics_items(self.statistics_items.clone().into());
        let snapshot = self.state.statistics.snapshot.as_ref();
        let peak = snapshot.map_or(0, |s| {
            s.daily_plays.iter().map(|d| d.plays).max().unwrap_or(0)
        });
        let maximum = if peak == 0 { 0 } else { chart_ceiling(peak) };
        let days = snapshot.map_or_else(Vec::new, |s| {
            s.daily_plays
                .iter()
                .map(|day| StatisticsDay {
                    label: day.date.format("%Y-%m-%d").to_string().into(),
                    short_label: day.date.format("%m/%d").to_string().into(),
                    plays: grouped_number(day.plays).into(),
                    ratio: bar_ratio(day.plays, maximum),
                })
                .collect::<Vec<_>>()
        });
        ui.set_statistics_days(ModelRc::new(VecModel::from(days)));
        let (total, artists, albums, tracks) = self.state.statistics_counts();
        let detail = self.state.statistics_detail_info();
        self.statistics_detail_artwork = detail.artwork_id;
        let photo = self.current_artist_photo();
        ui.set_statistics_summary(StatisticsSummary {
            total: if snapshot.is_some() {
                grouped_number(total).into()
            } else {
                "-".into()
            },
            artists: grouped_number(artists).into(),
            albums: grouped_number(albums).into(),
            tracks: grouped_number(tracks).into(),
            range_label: self.text(self.state.statistics.range.label()),
            footer: self.state.statistics_note().into(),
            detail_title: detail.title.into(),
            detail_subtitle: detail.subtitle.into(),
            detail_artwork: photo
                .map(|p| p.image.clone())
                .or_else(|| detail.artwork_id.and_then(|id| self.thumbnails.cached(id)))
                .unwrap_or_default(),
            photo_credit: photo.map_or_else(
                || "".into(),
                |p| {
                    translate(self.state.language, "Photo: {0} · {1}")
                        .replace("{0}", &p.credit.author)
                        .replace("{1}", &p.credit.license)
                        .into()
                },
            ),
            photo_url: photo
                .map_or_else(|| "".into(), |p| p.credit.description_url.as_str().into()),
            chart_maximum: grouped_number(maximum).into(),
            chart_middle: if maximum == 1 {
                "0.5".into()
            } else {
                grouped_number(maximum / 2).into()
            },
        });
        entries.into_iter().map(|entry| entry.row).collect()
    }

    pub(super) fn sync(&mut self, ui: &AppWindow) {
        self.sync_wallpaper();
        if self.state.presentation_mode
            && (self.state.video_active || self.state.podcasts.active.is_some())
        {
            self.set_presentation_mode(ui, false);
        }
        ui.set_presentation_mode(self.state.presentation_mode);
        self.sync_practice(ui);
        ui.set_library_busy(self.library_tasks.busy());
        if self.state.translation_target != self.settings.translation_target
            || self.state.translation_visible != self.lyrics.visible()
        {
            self.state.translation_target = self.settings.translation_target;
            self.state.translation_visible = self.lyrics.visible();
            self.rows_dirty = true;
        }
        ui.global::<I18n>()
            .set_language(self.state.language.index() as i32);
        let current_screen = self.state.navigation.current().screen.clone();
        let screen = &current_screen;
        let screen_changed = self.last_screen.as_ref() != Some(screen);
        if screen.is_statistics()
            && *screen != Screen::Statistics(StatisticsPage::ArtistImages)
            && (screen_changed || self.statistics.needs_query(self.state.statistics.range))
        {
            self.refresh_statistics(false);
        }
        if screen_changed && ui.get_track_details_open() {
            self.close_track_details(ui);
        }
        if screen.is_statistics() && screen.statistics_kind() == 5 {
            let minute = chrono::Utc::now().timestamp() / 60;
            if minute != self.last_statistics_minute {
                self.rows_dirty = true;
                self.last_statistics_minute = minute;
            }
        }
        let home_page = self.state.home_page as i32;
        if matches!(screen, Screen::Home) && ui.get_home_page() != home_page {
            ui.set_home_transition_direction(if home_page > ui.get_home_page() {
                1
            } else {
                -1
            });
        }
        let navigation_depth = self.state.navigation.depth();
        let transition_direction = if navigation_depth >= self.last_navigation_depth {
            1
        } else {
            -1
        };
        ui.set_smooth_slides(self.state.smooth_slides);
        if !self.state.smooth_slides {
            ui.invoke_cancel_screen_transition();
        }
        ui.set_transition_direction(transition_direction);
        if screen_changed && self.last_screen.is_some() {
            if ui.get_screen() == 12 {
                ui.set_previous_comment_scroll(ui.get_comment_scroll());
            }
            ui.set_previous_screen(ui.get_screen());
            ui.set_previous_screen_title(ui.get_screen_title());
            ui.set_previous_selected(ui.get_selected());
            ui.set_previous_home_page(ui.get_home_page());
            ui.set_previous_home_transition_direction(ui.get_home_transition_direction());
            ui.set_previous_rows(ui.get_rows());
            ui.set_previous_playlist_list(ui.get_playlist_list());
            ui.set_previous_music_list(ui.get_music_list());
            ui.set_previous_podcast_list(ui.get_podcast_list());
            ui.set_previous_playlist_content(ui.get_playlist_content());
            ui.set_previous_shuffle_list(ui.get_shuffle_list());
            ui.set_previous_statistics_page(ui.get_statistics_page());
            ui.set_previous_statistics_note(ui.get_statistics_note());
            ui.set_previous_statistics_kind(ui.get_statistics_kind());
            ui.set_previous_statistics_range_index(ui.get_statistics_range_index());
            ui.set_previous_statistics_items(ui.get_statistics_items());
            ui.set_previous_statistics_days(ui.get_statistics_days());
            ui.set_previous_statistics_summary(ui.get_statistics_summary());
            ui.set_previous_statistics_loading(ui.get_statistics_loading());
            ui.set_previous_statistics_failed(ui.get_statistics_failed());
            ui.set_previous_rating_visible(ui.get_rating_visible());
            ui.set_previous_rating_title(ui.get_rating_title());
            ui.set_previous_rating(ui.get_rating());
            ui.set_previous_list_scroll_y(ui.get_list_scroll_y());
            ui.set_previous_lyric_scroll_y(ui.get_lyric_scroll_y());
        }
        let landscape = self.state.landscape_video();
        ui.set_video_landscape(landscape);
        if landscape != self.last_landscape {
            self.last_landscape = landscape;
            self.resize(ui);
        }
        if self.last_video_generation != self.state.video_generation {
            self.last_video_generation = self.state.video_generation;
            self.subtitle_tracks.clear();
            self.subtitle_cursor = 0;
            ui.set_subtitle_menu_open(false);
            ui.set_subtitle_choices(ModelRc::new(VecModel::from(self.subtitle_choices())));
            ui.set_video_frame(slint::Image::default());
        }
        if screen != &Screen::VideoPlaying && ui.get_subtitle_menu_open() {
            ui.set_subtitle_menu_open(false);
        }
        ui.set_video_overlay(self.state.video_overlay);
        ui.set_video_title(
            self.state
                .video_current
                .and_then(|id| self.state.videos.get(id))
                .map_or("", |v| v.title.as_str())
                .into(),
        );
        self.sync_netease(ui, screen, screen_changed);
        ui.set_cloud_naming(matches!(
            screen,
            Screen::NetEase(NetEasePage::PlaylistName { .. })
        ));
        ui.set_cloud_saving(self.state.netease.management.is_some());
        ui.set_screen(match screen {
            Screen::Home => 0,
            Screen::NowPlaying => 2,
            Screen::Podcasts(crate::app::navigation::PodcastPage::Playing) => 10,
            Screen::VideoPlaying => 9,
            Screen::Search => 3,
            _ if screen.is_netease_search() => 3,
            Screen::NetEase(NetEasePage::Login) => 11,
            Screen::NetEase(NetEasePage::ReadComment(_)) => 12,
            Screen::Placeholder(_) => 4,
            Screen::Settings | Screen::SettingsSection(_) => 5,
            Screen::Shortcuts => 6,
            Screen::Lyrics(_) | Screen::LyricsSearch(_) => 7,
            Screen::Languages | Screen::Fonts => 8,
            _ => 1,
        });
        ui.set_screen_title(match screen {
            Screen::Artist(_)
            | Screen::NetEase(
                NetEasePage::Popular { tag: Some(_) }
                | NetEasePage::Actions { .. }
                | NetEasePage::Tracks { .. }
                | NetEasePage::Album { .. }
                | NetEasePage::Artist { .. }
                | NetEasePage::Top { .. },
            )
            | Screen::Songs(
                Filter::Album { .. }
                | Filter::Genre(_)
                | Filter::Playlist { .. }
                | Filter::Statistics { .. },
            ) => screen.title().into(),
            _ => self.text(screen.title()),
        });
        ui.set_statistics_page(screen.is_statistics());
        ui.set_statistics_note(if screen.is_statistics() {
            self.state.statistics_note().into()
        } else {
            "".into()
        });
        if screen.is_statistics() {
            ui.set_statistics_kind(screen.statistics_kind());
            ui.set_statistics_range_index(match self.state.statistics.range {
                crate::library::statistics::StatisticsRange::Last7Days => 0,
                crate::library::statistics::StatisticsRange::Last30Days => 1,
                crate::library::statistics::StatisticsRange::AllTime => 2,
            });
            let image_queue = *screen == Screen::Statistics(StatisticsPage::ArtistImages);
            ui.set_statistics_loading(self.state.statistics.loading && !image_queue);
            ui.set_statistics_failed(self.state.statistics.failed && !image_queue);
        }
        ui.set_settings_root(*screen == Screen::Settings);
        ui.set_device_mode(self.state.device_mode);
        let rating_target = self.state.rating_target();
        ui.set_rating_visible(rating_target.is_some());
        ui.set_rating_enabled(self.state.ratings_ready);
        ui.set_rating_target_path(
            rating_target
                .map_or_else(String::new, |t| t.path.to_string_lossy().into_owned())
                .into(),
        );
        ui.set_rating_title(rating_target.map_or("", |t| t.title.as_str()).into());
        ui.set_rating(
            rating_target
                .and_then(|t| self.state.ratings.get(&t.path))
                .copied()
                .unwrap_or(0) as i32,
        );
        ui.set_playlist_list(matches!(screen, Screen::Groups(Group::Playlists)));
        ui.set_playlist_list_editing(self.state.playlist_list_editing);
        ui.set_music_list(*screen == Screen::Music);
        ui.set_playlist_content(matches!(screen, Screen::Songs(Filter::Playlist { .. })));
        ui.set_shuffle_list(self.state.supports_list_shuffle());
        ui.set_ui_font_family(self.state.font.family().into());
        ui.set_keep_on_top(self.state.always_on_top);
        ui.set_selected(self.state.navigation.selected() as i32);
        if !ui
            .get_home_order()
            .iter()
            .eq(self.state.home_order.map(|id| id as i32))
        {
            ui.set_home_order(ModelRc::new(VecModel::from(
                self.state.home_order.map(|id| id as i32).to_vec(),
            )));
        }
        ui.set_home_page(self.state.home_page as i32);

        self.sync_device_status(ui);
        // Publish only the active owner's state. Transient music/podcast flips
        // rebuild the transport buttons and discard an in-progress mouse click.
        ui.set_playing(if self.state.podcasts.active.is_some() {
            self.state.podcasts.status == PlaybackStatus::Playing
        } else if self.state.video_active {
            self.state.video_status == crate::video::Status::Playing
        } else {
            self.state.status == PlaybackStatus::Playing
        });
        ui.set_has_track(self.state.current.is_some());
        ui.set_track_path(
            self.state
                .current
                .and_then(|id| self.state.tracks.get(id))
                .map_or_else(String::new, |track| {
                    track.path.to_string_lossy().into_owned()
                })
                .into(),
        );
        ui.set_volume(self.state.volume);
        ui.set_muted(self.state.muted);
        ui.set_shuffle(self.state.shuffle);
        ui.set_repeat_mode(self.state.repeat.label().into());
        if self.last_notice != self.state.notice {
            self.last_notice.clone_from(&self.state.notice);
            self.notice_since = std::time::Instant::now();
        }
        ui.set_notice(
            if self.notice_since.elapsed().as_secs() < 3
                || self.netease.buffering() && self.state.notice == "Loading NetEase audio…"
                || self.state.importing
                || self.state.video_importing
                || self.state.romaji_generating.is_some()
            {
                i18n::notice(self.state.language, &self.state.notice).into()
            } else {
                "".into()
            },
        );
        ui.set_reference_open(self.state.reference_open);
        ui.set_lyrics_visible(self.state.lyrics_visible);
        let lookup_status = self
            .state
            .current
            .and_then(|id| self.state.tracks.get(id))
            .and_then(|track| self.state.lyrics_lookup_status.get(&track.path));
        let online = self.state.netease_lyrics_active();
        let mut empty_lyrics_message = i18n::notice(
            self.state.language,
            if online
                && self.state.netease.annotations.is_none()
                && self.state.status != PlaybackStatus::Error
            {
                "Loading lyrics…"
            } else {
                lookup_status.map_or("No lyrics available", String::as_str)
            },
        );
        let lookup_pending = matches!(
            lookup_status.map(String::as_str),
            Some("Searching online lyrics…" | "Saving online lyrics…")
        );
        if self.state.current.is_some()
            && !self.state.netease_active()
            && !lookup_pending
            && self.dispatcher.keymap.bindings.iter().any(|binding| {
                binding.matches(&Key::Letter('f'), Modifiers::default())
                    && matches!(
                        binding.action,
                        Action::JumpToLetter | Action::FindOnlineLyrics
                    )
            })
        {
            empty_lyrics_message.push_str("\n\n");
            empty_lyrics_message.push_str(&self.text(if lookup_status.is_some() {
                "Press F to try again"
            } else {
                "Press F to find lyrics"
            }));
        }
        ui.set_empty_lyrics_message(empty_lyrics_message.into());
        let (translated, romaji) = if online {
            let mode = self.state.netease.lyric_mode();
            (mode == LyricMode::Translation, mode == LyricMode::Romaji)
        } else {
            (self.lyrics.visible(), self.state.romaji_visible)
        };
        if online
            && (ui.get_translation_visible() != translated || ui.get_romaji_visible() != romaji)
        {
            self.rows_dirty = true;
        }
        ui.set_translation_visible(translated);
        ui.set_romaji_visible(romaji);
        ui.set_overlay_visible(self.state.overlay_visible);
        self.time_display.sync(ui, &self.state);
        if screen_changed
            || self.rows_dirty
            || self.last_query != self.state.query
            || (matches!(
                screen,
                Screen::Music | Screen::SettingsSection(SettingsSection::Translation)
            ) && self.last_track != self.state.current)
        {
            let metadata_rows = matches!(
                screen,
                Screen::Groups(Group::Artists | Group::Albums | Group::Genres)
                    | Screen::Artist(_)
                    | Screen::Songs(_)
                    | Screen::Search
                    | Screen::Videos
            );
            let source_rows = if screen.is_statistics() {
                self.sync_statistics_view(ui)
            } else {
                self.statistics_artists.clear();
                self.statistics_detail_artwork = None;
                self.state.rows()
            };
            self.row_artwork = source_rows.iter().map(|row| row.artwork_id).collect();
            self.thumbnails.bind_rows(self.row_artwork.iter().copied());
            let podcast_styles = self.podcast_row_styles(&source_rows);
            let rows = source_rows
                .into_iter()
                .enumerate()
                .map(|(index, row)| LibraryRow {
                    setting: self.state.is_settings_list()
                        || matches!(row.target, Target::NetEase(Cloud::ToggleReporting)),
                    toggle: matches!(row.target, Target::NetEase(Cloud::ToggleReporting))
                        || (self.state.is_settings_list()
                            && self.state.setting_toggle(&row.target).is_some()),
                    checked: self.state.setting_selected(&row.target)
                        || self.state.setting_toggle(&row.target).unwrap_or(false),
                    value: self.text(&self.state.setting_value(&row.target)),
                    icon: podcast_styles.get(&index).map(|style| style.0).unwrap_or_else(|| {
                        match (&row.target, screen) {
                            (Target::SearchHistory(_), _) => 24,
                            (Target::PlayVideo(_), _) => 9,
                            (Target::NetEase(Cloud::Open(NetEasePage::Listening | NetEasePage::Ranking { .. })), _) => 22,
                            (Target::NetEase(Cloud::Play(_)), _) => 12,
                            (
                                Target::NetEase(
                                    Cloud::ToggleLike(true) | Cloud::Open(NetEasePage::Liked),
                                ),
                                _,
                            ) => 13,
                            (Target::NetEase(Cloud::ToggleLike(false)), _) => 17,
                            (Target::NetEase(Cloud::Open(NetEasePage::Similar { .. })), _) => 5,
                            (
                                Target::NetEase(
                                    Cloud::Enqueue(_)
                                    | Cloud::Edit { enabled: true, .. }
                                    | Cloud::Open(NetEasePage::AddTo { .. }),
                                ),
                                _,
                            ) => 2,
                            (
                                Target::NetEase(
                                    Cloud::Dequeue
                                    | Cloud::Edit { enabled: false, .. }
                                    | Cloud::Open(NetEasePage::ConfirmRemove { .. }),
                                ),
                                _,
                            ) => 18,
                            (Target::NetEase(Cloud::Open(NetEasePage::Discover)), _) => 21,
                            (Target::NetEase(Cloud::Open(NetEasePage::Charts)), _) => 22,
                            (Target::NetEase(Cloud::Open(NetEasePage::TopArtists)), _) => 3,
                            (
                                Target::NetEase(Cloud::Open(
                                    NetEasePage::Regions | NetEasePage::Releases { .. },
                                )),
                                _,
                            ) => 4,
                            (Target::NetEase(Cloud::Open(NetEasePage::Comments { .. })), _) => 23,
                            (Target::NetEase(Cloud::Resume), _) => 2,
                            (Target::NetEase(Cloud::Favorite), _) => 13,
                            (Target::NetEase(Cloud::Open(NetEasePage::SavedArtists)), _) => 3,
                            (Target::NetEase(Cloud::Open(NetEasePage::SavedAlbums)), _) => 4,
                            (Target::NetEase(Cloud::Open(NetEasePage::Manage|NetEasePage::PlaylistName{..})),_)=>2,
                            (Target::NetEase(Cloud::Open(NetEasePage::DeletePlaylist{..})),_)=>18,
                            (Target::NetEase(Cloud::Details), _) => 19,
                            (Target::NetEase(Cloud::CopyLink), _) => 20,
                            (Target::NetEase(Cloud::Open(NetEasePage::Daily)), _) => 14,
                            (Target::NetEase(Cloud::Open(NetEasePage::Fm)), _) => 15,
                            (Target::NetEase(Cloud::Open(NetEasePage::Recent)), _) => 16,
                            (Target::Screen(Screen::NetEase(NetEasePage::SearchArtists)), _)
                            | (Target::NetEase(Cloud::Open(NetEasePage::Artist { .. })), _) => 3,
                            (Target::Screen(Screen::NetEase(NetEasePage::SearchAlbums)), _)
                            | (Target::NetEase(Cloud::Open(NetEasePage::Album { .. })), _) => 4,
                            (
                                Target::Screen(Screen::NetEase(
                                    NetEasePage::Queue | NetEasePage::SearchPlaylists,
                                )),
                                _,
                            )
                            | (
                                Target::NetEase(Cloud::Open(
                                    NetEasePage::Playlists
                                    | NetEasePage::Popular { .. }
                                    | NetEasePage::Tags
                                    | NetEasePage::Recommended
                                    | NetEasePage::Tracks { .. },
                                )),
                                _,
                            ) => 2,
                            (Target::Screen(Screen::NetEase(_)), _)
                            | (Target::NetEase(Cloud::Open(NetEasePage::Top { .. })), _) => 5,
                            (Target::GeniusPreview, _) => 1,
                            (Target::Screen(Screen::NowPlaying), Screen::Music) => 8,
                            (Target::Screen(Screen::Groups(Group::Playlists)), Screen::Music) => 2,
                            (Target::Screen(Screen::Groups(Group::Artists)), Screen::Music) => 3,
                            (Target::Screen(Screen::Groups(Group::Albums)), Screen::Music) => 4,
                            (Target::Screen(Screen::Songs(Filter::All)), Screen::Music) => 5,
                            (Target::Screen(Screen::Groups(Group::Genres)), Screen::Music) => 6,
                            (
                                Target::Screen(Screen::Songs(
                                    Filter::TopRated
                                    | Filter::SmartPlaylist(
                                        crate::library::statistics::SmartPlaylist::MostPlayed
                                        | crate::library::statistics::SmartPlaylist::RecentlyAdded
                                        | crate::library::statistics::SmartPlaylist::NeverPlayed,
                                    ),
                                )),
                                _,
                            ) => 7,
                            (
                                Target::Screen(Screen::Songs(_)),
                                Screen::Groups(Group::Playlists),
                            ) => 2,
                            _ => 0,
                        }
                    }),
                    title: if matches!(row.target, Target::SearchHistory(_)) || matches!(
                        row.target,
                        Target::NetEase(
                            Cloud::Play(_)
                                | Cloud::Edit { enabled: true, .. }
                                | Cloud::Open(
                                    NetEasePage::ReadComment(_)
                                        | NetEasePage::Popular { tag: Some(_) }
                                        | NetEasePage::Artist { .. }
                                        | NetEasePage::Album { .. }
                                        | NetEasePage::Tracks { .. }
                                )
                        )
                    ) || matches!(&row.target,Target::NetEase(Cloud::Open(NetEasePage::PlaylistName{id,..})) if *id!=0)
                        || screen.is_statistics()
                        || *screen == Screen::LyricSongs
                        || (matches!(screen, Screen::LyricsSearch(_))
                            && matches!(&row.target, Target::Screen(Screen::LyricSongs)))
                        || matches!(
                            &row.target,
                            Target::PlayVideo(_)
                                | Target::Podcast(crate::podcast::Action::Play(..))
                                | Target::Screen(Screen::Podcasts(
                                    crate::app::navigation::PodcastPage::Feed(_)
                                ))
                        )
                        || (metadata_rows && !matches!(&row.target, Target::Action(_)))
                        || matches!(
                            &row.target,
                            Target::Screen(Screen::Songs(Filter::Playlist { .. }))
                        ) {
                        row.title.into()
                    } else {
                        self.text(&row.title)
                    },
                    subtitle: if matches!(
                        row.target,
                        Target::NetEase(Cloud::Play(_) | Cloud::Open(_) | Cloud::Edit { .. } | Cloud::SubmitPlaylist | Cloud::Resume)
                    ) {
                        row.subtitle.into()
                    } else if matches!(row.target, Target::FindLyrics(_)) {
                        i18n::notice(self.state.language, &row.subtitle).into()
                    } else if matches!(row.target, Target::Action(Action::AutomaticLyrics)) {
                        self.text(&row.subtitle)
                    } else if let Target::Shortcut(action) = row.target {
                        self.text(&self.dispatcher.keymap.labels(action))
                    } else if matches!(screen, Screen::Groups(Group::Playlists)) {
                        i18n::notice(self.state.language, &row.subtitle).into()
                    } else {
                        if screen.is_statistics()
                            || metadata_rows
                            || *screen == Screen::LyricSongs
                            || (matches!(screen, Screen::LyricsSearch(_))
                                && matches!(row.target, Target::Screen(Screen::LyricSongs)))
                            || matches!(
                                row.target,
                                Target::Translation(crate::translation::Command::Translate)
                            ) && self.state.current.is_some()
                            || (*screen == Screen::Music
                                && matches!(row.target, Target::Screen(Screen::NowPlaying)))
                            || matches!(
                                screen,
                                Screen::Lyrics(_) | Screen::Languages | Screen::Fonts
                            )
                        {
                            row.subtitle.into()
                        } else {
                            self.text(&row.subtitle)
                        }
                    },
                    artwork: if let Some(image) = podcast_styles.get(&index).and_then(|style| style.1.clone()) {
                        image
                    } else if let Target::PlayVideo(id) = row.target {
                        self.state
                            .videos
                            .get(id)
                            .and_then(|video| self.video_thumbnails.cached(&video.path))
                            .unwrap_or_default()
                    } else {
                        row.artwork_id
                            .and_then(|id| self.thumbnails.cached(id))
                            .unwrap_or_default()
                    },
                    show_artwork: matches!(
                        row.target,
                        Target::PlayVideo(_)
                            | Target::Screen(Screen::Podcasts(
                                crate::app::navigation::PodcastPage::Feed(_)
                            ))
                    ) || (!matches!(row.target, Target::Action(_))
                        && matches!(
                            screen,
                            Screen::Groups(
                                crate::app::navigation::Group::Artists
                                    | crate::app::navigation::Group::Albums
                            ) | Screen::Artist(_)
                        )),
                    chevron: matches!(
                        row.target,
                        Target::Screen(_)
                            | Target::NetEase(Cloud::Open(_) | Cloud::SignIn)
                            | Target::RefreshStatistics
                            | Target::Shortcut(_)
                            | Target::GeniusPreview
                            | Target::Action(
                                Action::ConfigureDeepSeek
                                    | Action::ManageLyrics
                                    | Action::ImportLyrics
                                    | Action::ImportFolder
                                    | Action::ImportVideos
                                    | Action::NewPlaylist
                                    | Action::EditPlaylist
                                    | Action::Search
                            )
                    ) && !(*screen == Screen::Music
                        && matches!(row.target, Target::Screen(Screen::NowPlaying))),
                    font_family: if let Target::Font(font) = row.target {
                        font.family().into()
                    } else {
                        "".into()
                    },
                })
                .collect::<Vec<_>>();
            self.library_rows = Rc::new(VecModel::from(rows));
            ui.set_rows(self.library_rows.clone().into());
            self.last_query.clone_from(&self.state.query);
            self.rows_dirty = false;
            if screen_changed {
                ui.set_list_scroll_y(0.0);
            }
        }
        let scale = ui.get_display_scale();
        if screen_changed
            || self.last_selected != self.state.navigation.selected()
            || (scale - self.last_scale).abs() > 0.01
        {
            if matches!(
                screen,
                Screen::Music
                    | Screen::NetEase(_)
                    | Screen::Statistics(_)
                    | Screen::StatisticsDetail { .. }
                    | Screen::Videos
                    | Screen::Groups(_)
                    | Screen::Artist(_)
                    | Screen::Songs(_)
                    | Screen::Search
                    | Screen::Settings
                    | Screen::SettingsSection(_)
                    | Screen::Shortcuts
                    | Screen::Lyrics(_)
                    | Screen::LyricsSearch(_)
                    | Screen::LyricSongs
                    | Screen::Languages
                    | Screen::Fonts
                    | Screen::Podcasts(_)
            ) {
                let row_height = ui.get_list_row_height();
                let playlist_list = *screen == Screen::Groups(Group::Playlists);
                let row_index = self.state.navigation.selected().saturating_sub(
                    if matches!(
                        screen,
                        Screen::Songs(Filter::Playlist { .. }) | Screen::Groups(Group::Playlists)
                    ) {
                        2
                    } else {
                        usize::from(playlist_list || self.state.supports_list_shuffle())
                    },
                );
                let row_y = row_index as f32 * row_height;
                let visible_height = ui.get_list_viewport_height() - ui.get_list_header_height();
                let scroll = ui.get_list_scroll_y();
                if row_y + scroll < 0.0 {
                    ui.set_list_scroll_y(-row_y);
                } else if row_y + row_height + scroll > visible_height {
                    ui.set_list_scroll_y(visible_height - row_y - row_height);
                }
            }
            self.last_selected = self.state.navigation.selected();
        }
        self.refresh_thumbnails(ui, screen);
        self.refresh_video_thumbnails(ui, screen);
        if screen_changed && self.last_screen.is_some() {
            ui.set_screen_transition_generation(ui.get_screen_transition_generation() + 1);
        }
        if screen_changed && ui.get_cloud_naming() {
            ui.invoke_focus_search();
        }
        self.last_screen = Some(screen.clone());
        self.last_navigation_depth = navigation_depth;
        let track = self.state.playing_track();
        let artwork_resolution = (240.0 * scale * ui.window().scale_factor()).ceil() as u32;
        let track_changed = self.last_track != self.state.current;
        if track_changed || artwork_resolution != self.artwork_resolution {
            let artwork = track
                .zip(self.state.current)
                .map(|(track, id)| {
                    let preview = self.thumbnails.cached(id).or_else(|| {
                        self.thumbnails
                            .cached_images()
                            .find_map(|(cached_id, image)| {
                                self.state
                                    .tracks
                                    .get(cached_id)
                                    .filter(|cached| {
                                        image.size().width > 0 && cached.artwork == track.artwork
                                    })
                                    .map(|_| image.clone())
                            })
                    });
                    self.artwork.seed_preview(id, preview);
                    self.artwork.request(id, &track.artwork, artwork_resolution)
                })
                .unwrap_or_else(|| {
                    self.artwork.cancel();
                    slint::Image::default()
                });
            // Keep the existing cover visible while a sharper version is prepared on resize.
            if track_changed || artwork.size().width > 0 {
                ui.set_artwork(artwork);
            }
            self.artwork_resolution = artwork_resolution;
        }
        if self.last_track != self.state.current || self.lyrics_dirty {
            ui.set_track_title(track.map_or("", |t| t.title.as_str()).into());
            ui.set_track_artist(track.map_or("", |t| t.artist.as_str()).into());
            ui.set_track_album(track.map_or("", |t| t.album.as_str()).into());
            ui.set_lyric_lines(ModelRc::new(VecModel::from(
                track.map_or_else(Vec::new, |t| {
                    t.lyrics.lines().into_iter().map(Into::into).collect()
                }),
            )));
            ui.set_timed_lyrics(track.is_some_and(|t| !t.lyrics.timed.is_empty()));
            let (translation, romaji): (&[String], &[String]) = if self.state.netease_active() {
                self.state
                    .netease
                    .annotations
                    .as_ref()
                    .map_or((&[], &[]), |lines| {
                        (lines.translation.as_slice(), lines.romaji.as_slice())
                    })
            } else {
                let translated = track.and_then(|track| {
                    self.lyrics
                        .cached_translation(track, self.settings.translation_target)
                });
                let romaji = track.and_then(|track| {
                    self.state
                        .romaji
                        .get(&track.path)
                        .filter(|romaji| romaji.matches(&track.lyrics))
                });
                (
                    translated.map_or(&[], |t| t.lines.as_slice()),
                    romaji.map_or(&[], |r| r.lines.as_slice()),
                )
            };
            let model = |lines: &[String]| {
                ModelRc::new(VecModel::from(
                    lines
                        .iter()
                        .map(|line| slint::SharedString::from(line.as_str()))
                        .collect::<Vec<_>>(),
                ))
            };
            ui.set_translated_lines(model(translation));
            ui.set_romaji_lines(model(romaji));
            ui.set_lyric_scroll_y(0.0);
            self.last_lyric = None;
            self.last_track = self.state.current;
            self.lyrics_dirty = false;
        }
        let active = track.and_then(|t| t.lyrics.active(self.state.position));
        ui.set_active_lyric(active.map_or(-1, |index| index as i32));
        let highlight = match track.zip(active) {
            Some((track, index))
                if *screen == Screen::NowPlaying && !self.state.presentation_mode =>
            {
                self.estimated_words
                    .highlight(track, index, self.state.position)
            }
            Some((track, index)) => crate::shared::lyric_highlight::at(
                Some(&track.lyrics.timed[index]),
                self.state.position,
            ),
            None => Default::default(),
        };
        ui.set_lyric_highlight(highlight);
        if self.state.lyrics_visible
            && (active != self.last_lyric || (scale - self.last_scale).abs() > 0.01)
        {
            if active.is_none() {
                ui.set_lyric_scroll_y(0.0);
            }
            // Slint scrolls to the measured row position, including wrapped plain/LRC lines.
            self.last_lyric = active;
        }
        self.last_scale = scale;
        self.sync_podcasts(ui);
    }

    pub(super) fn refresh_thumbnails(&mut self, ui: &AppWindow, screen: &Screen) {
        let details = self.details_track_id(ui);
        let changes = self.thumbnails.poll();
        if !changes.is_empty() {
            for (index, id) in self.thumbnails.changed_rows(&changes) {
                let image = self.thumbnails.cached(id).unwrap_or_default();
                if let Some(mut row) = self.library_rows.row_data(index)
                    && row.artwork != image
                {
                    row.artwork = image.clone();
                    self.library_rows.set_row_data(index, row);
                }
                if screen.is_statistics()
                    && let Some(mut row) = self.statistics_items.row_data(index)
                {
                    let image = self
                        .statistics_artists
                        .get(index)
                        .and_then(Option::as_deref)
                        .and_then(|artist| self.artist_photos.get(artist))
                        .map(|photo| photo.image.clone())
                        .unwrap_or(image);
                    if row.artwork != image {
                        row.artwork = image;
                        self.statistics_items.set_row_data(index, row);
                    }
                }
            }
            if screen.is_statistics() {
                let mut summary = ui.get_statistics_summary();
                summary.detail_artwork = self
                    .current_artist_photo()
                    .map(|p| p.image.clone())
                    .or_else(|| {
                        self.statistics_detail_artwork
                            .and_then(|id| self.thumbnails.cached(id))
                    })
                    .unwrap_or_default();
                ui.set_statistics_summary(summary);
            }
            if let Some(id) = details.filter(|id| changes.contains(id)) {
                ui.set_details_artwork(self.thumbnails.cached(id).unwrap_or_default());
            }
        }
        let resolution = ((ui.global::<ListMetrics>().get_artwork_row_height()
            - 2.0 * ui.global::<ListMetrics>().get_artwork_padding())
            * ui.get_display_scale()
            * ui.window().scale_factor())
        .ceil() as u32;
        let ids = if matches!(
            screen,
            Screen::Groups(Group::Albums | Group::Artists) | Screen::Artist(_)
        ) || screen.is_statistics()
        {
            let height = ui.get_list_row_height().max(1.0);
            let top = (-ui.get_list_scroll_y()).max(0.0);
            let prefix = usize::from(self.state.supports_list_shuffle());
            let start = (top / height).floor() as usize + prefix;
            let end = ((top + ui.get_list_viewport_height() - ui.get_list_header_height()) / height)
                .ceil() as usize
                + prefix;
            self.row_artwork
                .iter()
                .take(end.saturating_add(1))
                .skip(start.saturating_sub(1))
                .filter_map(|id| *id)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut ids = ids;
        let mut resolution = resolution;
        if screen.is_statistics()
            && let Some(id) = self.statistics_detail_artwork
        {
            ids.push(id);
            resolution = resolution
                .max((240.0 * ui.get_display_scale() * ui.window().scale_factor()).ceil() as u32);
        }
        if ui.get_track_details_open()
            && let Some(id) = details
        {
            ids.push(id);
            resolution = resolution
                .max((96.0 * ui.get_display_scale() * ui.window().scale_factor()).ceil() as u32);
        }
        self.thumbnails
            .set_visible(&self.state.tracks, &ids, resolution);
        self.request_visible_artist_photos(ui, screen);
    }

    fn refresh_video_thumbnails(&mut self, ui: &AppWindow, screen: &Screen) {
        let changed = self.video_thumbnails.poll();
        if *screen != Screen::Videos {
            return;
        }
        // Row zero is Import. Other rows follow the current generation's video IDs.
        for id in changed {
            if let Some(video) = self.state.videos.get(id)
                && let Some(mut row) = self.library_rows.row_data(id + 1)
            {
                row.artwork = self
                    .video_thumbnails
                    .cached(&video.path)
                    .unwrap_or_default();
                self.library_rows.set_row_data(id + 1, row);
            }
        }
        // Request only visible rows plus one on either side, without rebuilding
        // title/subtitle strings. One pending receiver bounds extraction.
        let height = ui.get_list_row_height().max(1.0);
        let start = ((-ui.get_list_scroll_y()).max(0.0) / height).floor() as usize;
        let end = start + (ui.get_list_viewport_height() / height).ceil() as usize + 1;
        for (id, video) in self
            .state
            .videos
            .iter()
            .enumerate()
            .take(end)
            .skip(start.saturating_sub(2))
        {
            if !self.video_thumbnails.request(id, video) {
                break;
            }
        }
    }

    pub(super) fn sync_editor(&self, ui: &AppWindow) {
        ui.set_shortcut_editor_open(self.shortcut_edit.is_some());
        ui.set_shortcut_recording(self.shortcut_capture.is_some());
        if let Some(action) = self.shortcut_edit {
            ui.set_shortcut_title(self.text(action.title()));
            ui.set_shortcut_keys(self.text(&self.dispatcher.keymap.labels(action)));
        }
    }
}

#[derive(Default)]
pub(super) struct TimeDisplay {
    minute: Option<i64>,
    queue: Option<(Language, usize, usize)>,
    elapsed: Option<u64>,
    duration: Option<u64>,
    remaining: Option<u64>,
}

impl TimeDisplay {
    fn sync(&mut self, ui: &AppWindow, state: &State) {
        let now = chrono::Utc::now();
        let minute = now.timestamp().div_euclid(60);
        if self.minute.replace(minute) != Some(minute) {
            ui.set_clock_text(
                now.with_timezone(&chrono::Local)
                    .format("%-I:%M %p")
                    .to_string()
                    .into(),
            );
        }
        let queue = (
            state.language,
            state.queue.position,
            state.queue.order.len(),
        );
        if self.queue.replace(queue) != Some(queue) {
            ui.set_track_count(if queue.2 == 0 {
                "".into()
            } else {
                translate(state.language, "{0} of {1}")
                    .replace("{0}", &(state.queue.position + 1).to_string())
                    .replace("{1}", &queue.2.to_string())
                    .into()
            });
        }

        let duration = state.duration();
        let position = state.active_position();
        ui.set_progress(if duration > 0.0 {
            (position / duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        });
        ui.set_duration_seconds(duration as f32);
        // The countdown can tick before elapsed time crosses a whole second.
        let elapsed = position as u64;
        let remaining = (duration - position) as u64;
        let total = duration as u64;
        if self.elapsed.replace(elapsed) != Some(elapsed) {
            ui.set_elapsed(format_time(elapsed).into());
        }
        if self.duration.replace(total) != Some(total) {
            ui.set_duration(format_time(total).into());
        }
        if self.remaining.replace(remaining) != Some(remaining) {
            ui.set_remaining(format!("−{}", format_time(remaining)).into());
        }
    }
}

fn format_time(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

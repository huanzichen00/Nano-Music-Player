//! Resolve the selected control or library row without rebuilding its song list.
use super::*;
use crate::app::navigation::{PodcastPage, StatisticsPage};

impl State {
    pub(super) fn activate(&mut self, list: Option<PublishedList<'_>>) -> Vec<Effect> {
        use Action::*;
        let selected = self.navigation.selected();
        match self.navigation.current().screen {
            Screen::Home => {
                const NOTES: usize = 10;
                const GAMES: usize = 11;
                let icons = self.home_icons();
                // Clamp a stale selection within this page. Only an explicit
                // Notes or Games selection should open the editor instead of navigating.
                let slot = if selected < icons.len() {
                    selected
                } else if let Some(last) = icons
                    .iter()
                    .rposition(|&icon| icon != NOTES && icon != GAMES)
                {
                    last
                } else {
                    return Vec::new();
                };
                let icon = icons[slot];
                self.navigation.select(slot);
                let screen = match icon {
                    0 => Screen::Music,
                    1 => Screen::Videos,
                    2 => Screen::NetEase(crate::app::navigation::NetEasePage::Home),
                    3 => {
                        self.notice.clear();
                        Screen::Podcasts(PodcastPage::Home)
                    }
                    4 => Screen::Placeholder("Photos".into()),
                    5 => Screen::Placeholder("Radio".into()),
                    6 => Screen::Placeholder("Clock".into()),
                    7 => Screen::Settings,
                    8 => Screen::Statistics(StatisticsPage::Home),
                    GAMES => return vec![Effect::OpenGames],
                    NOTES => return vec![Effect::OpenNotes],
                    _ => Screen::Placeholder("Fitness".into()),
                };
                self.navigation.open(screen);
                Vec::new()
            }
            Screen::VideoPlaying => {
                let controls = [
                    PreviousTrack,
                    TogglePlay,
                    NextTrack,
                    ToggleMute,
                    ToggleOverlay,
                ];
                self.apply(controls[selected.min(controls.len() - 1)])
            }
            Screen::NowPlaying => {
                match selected {
                    7 if self.netease_active() => return self.apply(ToggleTranslation),
                    8 if self.netease_active() => return self.apply(ToggleRomaji),
                    7 => return vec![Effect::GeniusPreview],
                    _ => {}
                }
                let controls = [
                    PreviousTrack,
                    TogglePlay,
                    NextTrack,
                    ToggleMute,
                    ToggleShuffle,
                    CycleRepeat,
                    TrackList,
                ];
                self.apply(controls[selected.min(controls.len() - 1)])
            }
            _ => self.activate_row(selected, list),
        }
    }

    fn activate_row(&mut self, selected: usize, list: Option<PublishedList<'_>>) -> Vec<Effect> {
        if let Some(slot) = self.selected_song_slot() {
            return self.start_local_list(self.queue_songs(list), slot, self.shuffle);
        }
        let rows = self.menu_rows();
        let Some(row) = rows.get(selected) else {
            return Vec::new();
        };
        match row.target.clone() {
            Target::SearchHistory(term) => vec![Effect::RecallSearch(term)],
            Target::None => Vec::new(),
            Target::RefreshStatistics => vec![Effect::RefreshStatistics],
            Target::RetryArtistImages => vec![Effect::RetryArtistImages],
            Target::StatisticsRange(range) => {
                self.statistics.range = range;
                self.statistics.snapshot = None;
                self.statistics.failed = false;
                self.navigation.back();
                Vec::new()
            }
            Target::PlayStatisticsGroup(group) => {
                self.navigation.open(Screen::Songs(group.filter()));
                self.navigation
                    .select(usize::from(self.supports_list_shuffle()));
                self.apply(Action::Activate)
            }
            Target::Screen(screen) => self.open_selected_screen(screen),
            Target::DisplayMode(device) => self.apply(if device {
                Action::DeviceMode
            } else {
                Action::ScreenMode
            }),
            Target::Zoom(zoom) => {
                self.zoom = zoom;
                vec![Effect::Resize]
            }
            Target::ReplayGain(mode) => {
                self.replay_gain_mode = mode;
                vec![Effect::WindowPreferencesChanged]
            }
            Target::ReplayGainPreamp(db) => {
                self.replay_gain_preamp_db = db;
                vec![Effect::WindowPreferencesChanged]
            }
            Target::Language(language) => {
                self.language = language;
                vec![Effect::LanguageChanged]
            }
            Target::Font(font) => {
                self.font = font;
                vec![Effect::FontChanged]
            }
            Target::Action(action) => self.apply_with_list(action, list),
            Target::GeniusPreview => vec![Effect::GeniusPreview],
            Target::Translation(command) => vec![Effect::Translation(command)],
            Target::FindLyrics(id) => vec![Effect::FindLyrics { id }],
            Target::Shortcut(action) => vec![Effect::EditShortcut(action)],
            Target::NetEase(crate::app::netease_state::Command::Play(index)) => {
                self.play_netease(index)
            }
            Target::NetEase(crate::app::netease_state::Command::Resume) => self.resume_netease(),
            Target::NetEase(command) => vec![Effect::NetEase(command)],
            Target::Podcast(command) => vec![Effect::Podcast(command)],
            Target::PlayVideo(id) => self.start_video(id),
            Target::Play(_) => {
                // Rankings can retain unavailable rows between playable tracks.
                let slot = playable_ids(&rows[..selected]).count();
                self.start_local_list(playable_ids(&rows).collect(), slot, self.shuffle)
            }
        }
    }

    fn open_selected_screen(&mut self, screen: Screen) -> Vec<Effect> {
        if self.playlist_list_editing
            && self.navigation.current().screen == Screen::Groups(Group::Playlists)
        {
            return match screen {
                Screen::Songs(Filter::Playlist { id, .. }) => vec![Effect::EditPlaylist { id }],
                _ => Vec::new(),
            };
        }
        self.navigation.open(match screen {
            Screen::NowPlaying if self.podcasts.active.is_some() => {
                Screen::Podcasts(PodcastPage::Playing)
            }
            Screen::NowPlaying if self.video_active => Screen::VideoPlaying,
            other => other,
        });
        if self.navigation.current().screen.is_netease_search() {
            return vec![Effect::FocusSearch];
        }
        let selected = match self.navigation.current().screen {
            Screen::Languages => Some(self.language.index()),
            Screen::Fonts => Some(self.font.index()),
            _ if self.is_settings_list() => self
                .rows()
                .iter()
                .position(|row| self.setting_selected(&row.target)),
            _ => None,
        };
        if let Some(index) = selected {
            self.navigation.select(index);
        }
        Vec::new()
    }
}

fn playable_ids(rows: &[Row]) -> impl Iterator<Item = usize> {
    rows.iter().filter_map(|row| match row.target {
        Target::Play(id) => Some(id),
        _ => None,
    })
}

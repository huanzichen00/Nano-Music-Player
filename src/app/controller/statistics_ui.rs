use super::*;

impl Controller {
    pub fn set_rating(&mut self, ui: &AppWindow, path: &std::path::Path, stars: u8) {
        if stars > 5
            || !self.state.ratings_ready
            || self
                .state
                .rating_target()
                .is_none_or(|track| track.path != path)
            || self.dialog_open
            || self.state.reference_open
            || ui.get_playlist_editor_open()
            || ui.get_genius_preview_open()
            || ui.get_shortcut_editor_open()
            || ui.get_deepseek_settings_open()
        {
            return;
        }
        let old = self.state.ratings.get(path).copied().unwrap_or(0);
        if old == stars {
            return;
        }
        self.state.ratings.insert(path.to_path_buf(), stars);
        self.rows_dirty = true;
        if let Err(previous) = self.statistics.rate(path, stars, old) {
            self.state.ratings.insert(path.to_path_buf(), previous);
            self.state.notice = "Could not save rating".into();
        }
        self.sync(ui);
    }

    pub(super) fn refresh_statistics(&mut self, force: bool) {
        let tracks = self
            .state
            .tracks
            .iter()
            .filter(|t| self.state.track_available(t))
            .map(|t| crate::library::statistics::StatisticsTrack {
                path: t.path.clone(),
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
            })
            .collect();
        self.state.statistics.failed = false;
        match self
            .statistics
            .query(self.state.statistics.range, tracks, force)
        {
            Ok(Some(snapshot)) => {
                self.state.statistics.snapshot = Some(snapshot);
                self.state.statistics.loading = false;
            }
            Ok(None) => self.state.statistics.loading = true,
            Err(error) => {
                self.state.statistics.loading = false;
                self.state.statistics.failed = true;
                eprintln!("Statistics query failed: {error}");
            }
        }
        self.state.clamp_statistics_selection();
        self.rows_dirty = true;
    }

    pub(super) fn poll_statistics(&mut self) {
        while let Some(event) = self.statistics.poll(&self.state.ratings) {
            match event {
                StatisticsEvent::Statistics { range, snapshot } => {
                    if range == self.state.statistics.range {
                        self.state.statistics.snapshot = Some(snapshot);
                        self.state.statistics.loading = false;
                        self.state.statistics.failed = false;
                        self.state.clamp_statistics_selection();
                        self.rows_dirty |= self.state.navigation.current().screen.is_statistics();
                    }
                }
                StatisticsEvent::StatisticsFailed { range, error } => {
                    if range == self.state.statistics.range {
                        self.state.statistics.loading = false;
                        self.state.statistics.failed = true;
                        self.rows_dirty |= self.state.navigation.current().screen.is_statistics();
                        eprintln!("Statistics query failed: {error}");
                    }
                }
                StatisticsEvent::RatingsLoaded(ratings) => {
                    self.state.ratings = ratings;
                    self.state.ratings_ready = true;
                    self.rows_dirty = true;
                }
                StatisticsEvent::RatingReverted { path, stars } => {
                    self.state.ratings.insert(path, stars);
                    self.rows_dirty = true;
                    self.state.notice = "Could not save rating".into();
                }
                StatisticsEvent::SmartPlaylists(playlists) => {
                    if self.state.smart_playlists != playlists {
                        self.state.smart_playlists = playlists;
                        self.rows_dirty |= matches!(
                            self.state.navigation.current().screen,
                            Screen::Groups(Group::Playlists)
                                | Screen::Songs(Filter::SmartPlaylist(_))
                        );
                    }
                }
                StatisticsEvent::Unavailable(error) => {
                    self.state.notice = format!("Playback statistics unavailable: {error}");
                }
            }
        }
    }
}

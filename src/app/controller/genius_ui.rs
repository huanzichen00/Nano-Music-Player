use super::*;

impl Controller {
    fn start_genius(&mut self, ui: &AppWindow, refresh: bool) {
        let current = self.state.current.and_then(|id| self.state.tracks.get(id));
        match self
            .genius
            .start(&self.directory, &self.state.tracks, current, refresh)
        {
            Ok(true) => {
                ui.set_genius_busy(true);
                ui.set_genius_message(self.text("Generating…"));
            }
            Ok(false) => {}
            Err(message) => ui.set_genius_message(self.text(message)),
        }
    }

    #[cfg(test)]
    pub(super) fn prepare_genius_seed(&mut self, refresh: bool) -> Option<PathBuf> {
        let current = self.state.current.and_then(|id| self.state.tracks.get(id));
        self.genius.prepare_seed(current, refresh)
    }

    #[cfg(test)]
    pub(super) fn library_revision(&self) -> u64 {
        GeniusService::library_revision_for(&self.state.tracks)
    }

    pub(super) fn poll_genius(&mut self, ui: &AppWindow) {
        if let Some(result) = self.genius.poll(&self.state.tracks) {
            let message = match result {
                Ok(sparse) => {
                    let rows = self
                        .genius
                        .entries()
                        .iter()
                        .map(|entry| crate::ui::GeniusRow {
                            title: entry.title.as_str().into(),
                            artist: entry.artist.as_str().into(),
                            path: entry.path.to_string_lossy().into_owned().into(),
                        })
                        .collect::<Vec<_>>();
                    ui.set_genius_songs(ModelRc::new(VecModel::from(rows)));
                    if sparse {
                        "Short local playlist"
                    } else {
                        "Genius playlist ready"
                    }
                }
                Err(message) => message,
            };
            ui.set_genius_message(self.text(message));
        }
        if let Some(saved) = self.genius.poll_save() {
            let success = saved.result.is_ok();
            if let Ok(playlist) = saved.result {
                self.state.playlists.push(playlist);
                self.rows_dirty = true;
            }
            if saved.current_preview && ui.get_genius_preview_open() {
                ui.set_genius_message(self.text(if success {
                    "Genius playlist saved"
                } else {
                    "Could not save Genius playlist; retry"
                }));
            }
        }
        ui.set_genius_busy(self.genius.is_busy());
    }

    #[cfg(test)]
    pub(super) fn apply_genius_result(
        &mut self,
        request: &crate::genius::Request,
        result: Result<crate::genius::ResultSet, crate::genius::Error>,
    ) -> Result<bool, &'static str> {
        self.genius
            .apply_result(request, result, &self.state.tracks)
    }

    #[cfg(test)]
    pub(super) fn genius_context_matches(&self, request: &crate::genius::Request) -> bool {
        self.genius.context_matches(request, &self.state.tracks)
    }

    pub(super) fn genius_command(&mut self, ui: &AppWindow, command: &str) {
        match command {
            "create" => {
                self.genius
                    .set_seed(PathBuf::from(ui.get_genius_seed_path().as_str()));
                self.start_genius(ui, false);
            }
            "refresh" => self.start_genius(ui, true),
            "close" => {
                self.genius.close();
                ui.set_genius_busy(false);
                ui.set_genius_songs(ModelRc::default());
                ui.set_genius_message("".into());
            }
            "play" => {
                let ids = self.genius_playable_indices();
                if ids.is_empty() || ids.len() != self.genius.entries().len() {
                    ui.set_genius_message(self.text("Library or seed changed; result discarded"));
                    return;
                }
                let (start, keep, position) = self.install_genius_queue(ids);
                if keep.is_some() {
                    if self.practice.enabled() {
                        let path = self.state.tracks[start].path.clone();
                        if let Err(error) = self.start_practice(&path, position, None) {
                            self.state.notice = error;
                        }
                    } else {
                        self.state.position = position;
                        self.send_music(crate::audio::engine::AudioCommand::Seek(position));
                        self.send_music(crate::audio::engine::AudioCommand::Pause(false));
                    }
                } else if let Some(effect) = self.state.start(start).into_iter().next() {
                    self.effects(ui, vec![effect]);
                }
                self.sync(ui);
            }
            "save" => {
                match self.save_genius_playlist() {
                    Ok(true) => {
                        ui.set_genius_busy(true);
                        ui.set_genius_message(self.text("Saving…"));
                    }
                    Ok(false) => {}
                    Err(_) => {
                        ui.set_genius_message(self.text("Could not save Genius playlist; retry"))
                    }
                }
                self.sync(ui);
            }
            _ => {}
        }
    }

    pub(super) fn genius_playable_indices(&self) -> Vec<usize> {
        self.genius.playable_indices(&self.state.tracks)
    }

    pub(super) fn install_genius_queue(&mut self, ids: Vec<usize>) -> (usize, Option<usize>, f64) {
        let keep = self.state.current.filter(|id| {
            *id == ids[0]
                && !self.state.video_active
                && self.pending_media.is_none()
                && matches!(
                    self.state.status,
                    PlaybackStatus::Playing | PlaybackStatus::Paused | PlaybackStatus::Loading
                )
        });
        let start = keep.unwrap_or(ids[0]);
        let position = self.state.position;
        self.state.set_local_queue(ids, start, false);
        if self.state.shuffle {
            self.state.queue.shuffle();
        }
        if keep.is_some() {
            self.state.position = position;
            self.state.paused = false;
            if self.state.status == PlaybackStatus::Paused {
                self.state.status = PlaybackStatus::Playing;
            }
        }
        (start, keep, position)
    }

    pub(super) fn save_genius_playlist(&mut self) -> Result<bool, String> {
        self.genius
            .save_playlist(&self.directory.join("library.sqlite3"), &self.state.tracks)
    }

    #[cfg(test)]
    pub(super) fn finish_genius_save_for_test(&mut self) -> Result<(), String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Some(saved) = self.genius.poll_save() {
                self.state.playlists.push(saved.result?);
                return Ok(());
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Genius save timed out"
            );
            std::thread::yield_now();
        }
    }
}

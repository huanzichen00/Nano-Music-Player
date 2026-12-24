use super::*;

impl Controller {
    /// Import original local files without changing their contents. This is also
    /// the generated-clip QA entry point, avoiding native picker automation.
    pub fn import_videos(&mut self, paths: Vec<PathBuf>) {
        if self.state.video_importing {
            return;
        }
        self.state.video_importing = true;
        self.video_tasks.start_import(String::new(), Some(paths));
    }

    pub(super) fn poll_videos(&mut self, ui: &AppWindow) {
        let previous_status = self.state.video_status;
        if let Some(result) = self.video_tasks.poll_subtitle() {
            self.dialog_open = false;
            if let Ok(video::SubtitleSelection {
                generation,
                video_path,
                selected: Some(path),
            }) = &result
                && self.subtitle_import_matches(*generation, video_path)
            {
                self.set_video_subtitle(crate::video::subtitles::SubtitlePreference::External(
                    path.clone(),
                ));
                ui.set_subtitle_choices(ModelRc::new(VecModel::from(self.subtitle_choices())));
            }
            if let Err(error) = result {
                self.state.notice = error;
            }
            ui.invoke_focus_screen();
        }
        if let Some(result) = self.video_tasks.poll_loading() {
            match result {
                Ok(videos) => {
                    self.video_thumbnails.clear();
                    self.state.merge_videos(videos);
                }
                Err(error) => self.state.notice = format!("Video library error: {error}"),
            }
            self.rows_dirty = true;
        }
        while let Some(update) = self.video_tasks.poll_import() {
            if update.picker_closed {
                self.dialog_open = false;
                ui.invoke_focus_screen();
            }
            match update.event {
                crate::video::import::Event::WorkerStopped => {
                    self.state.video_importing = false;
                    self.state.notice = "Video library stopped unexpectedly".into();
                }
                crate::video::import::Event::SelectionClosed => {}
                crate::video::import::Event::RemovedMissing { path, result } => match result {
                    Ok(true) => {
                        let active_removed = self.state.video_active
                            && self
                                .state
                                .video_current
                                .and_then(|id| self.state.videos.get(id))
                                .is_some_and(|video| video.path == path);
                        self.save_video_progress(true);
                        self.state.remove_video(&path);
                        if active_removed {
                            self.pending_media = None;
                            self.pending_subtitle = None;
                            self.pending_seek = None;
                            let _ = self
                                .video_engine
                                .send(crate::video::engine::Command::Stop { handoff: 0 });
                            ui.set_video_frame(slint::Image::default());
                        }
                        self.video_thumbnails.clear();
                        self.rows_dirty = true;
                        self.state.notice = "Removed missing video".into();
                    }
                    Ok(false) => self.state.notice.clear(),
                    Err(error) => self.state.notice = format!("Video library error: {error}"),
                },
                crate::video::import::Event::Completed(result) => {
                    self.state.video_importing = false;
                    match result {
                        Ok(Some(result)) => {
                            self.video_thumbnails.clear();
                            self.state.merge_videos(result.videos);
                            self.state.notice = if result.errors.is_empty() {
                                format!("Imported {} videos", result.imported)
                            } else {
                                format!(
                                    "Imported {} videos · {} errors: {}",
                                    result.imported,
                                    result.errors.len(),
                                    result.errors[0]
                                )
                            };
                        }
                        Ok(None) => self.state.notice = "Import cancelled".into(),
                        Err(error) => self.state.notice = format!("Video import failed: {error}"),
                    }
                    self.rows_dirty = true;
                    if !self.dialog_open {
                        ui.invoke_focus_screen();
                    }
                }
            }
        }
        self.poll_video_events(ui);
        self.save_video_progress(
            previous_status != crate::video::Status::Finished
                && self.state.video_status == crate::video::Status::Finished,
        );
    }

    pub(super) fn save_video_progress(&mut self, force: bool) {
        self.state.remember_video_progress();
        if !self.state.video_progress.is_dirty()
            || (!force && self.video_progress_saved.elapsed() < std::time::Duration::from_secs(5))
        {
            return;
        }
        // Retry failed saves at the same bounded interval; leave the in-memory history dirty.
        self.video_progress_saved = std::time::Instant::now();
        if let Err(error) = self
            .state
            .video_progress
            .save(&self.directory.join("video-progress.json"))
        {
            self.state.notice = format!("Video progress error: {error}");
        }
    }

    /// A lightweight 60 Hz frame pump; metadata/navigation remain on the 50 ms poll.
    pub fn poll_video_frame(&mut self, ui: &AppWindow) {
        if let Some(frame) = self.video_engine.take_frame()
            && self.state.video_active
            && self.pending_media.is_none()
            && frame.generation == self.state.video_generation
            && self.state.navigation.current().screen == Screen::VideoPlaying
            && self.state.video_status != crate::video::Status::Error
        {
            let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                &frame.rgba,
                frame.width,
                frame.height,
            );
            ui.set_video_frame(slint::Image::from_rgba8(pixels));
        }
    }
}

use super::*;

impl Controller {
    /// Persist the user's explicit subtitle choice for the active video and
    /// apply it to the current generation. UI menus call this for Off,
    /// Automatic, embedded tracks, and imported/replaced sidecars.
    pub fn set_video_subtitle(&mut self, preference: crate::video::subtitles::SubtitlePreference) {
        let Some(path) = self
            .state
            .video_current
            .and_then(|id| self.state.videos.get(id))
            .map(|video| video.path.clone())
        else {
            return;
        };
        let preference = match preference {
            crate::video::subtitles::SubtitlePreference::External(path) => {
                let valid_extension = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "ass" | "ssa"));
                if !valid_extension || !path.is_file() {
                    self.state.notice = format!(
                        "Subtitle file is missing or unsupported: {}",
                        path.display()
                    );
                    return;
                }
                match std::fs::canonicalize(path) {
                    Ok(path) => crate::video::subtitles::SubtitlePreference::External(path),
                    Err(error) => {
                        self.state.notice = format!("Could not open subtitle file: {error}");
                        return;
                    }
                }
            }
            other => other,
        };
        self.state.video_subtitles.set(&path, preference.clone());
        if let Err(error) = self
            .state
            .video_subtitles
            .save(&self.directory.join("video-subtitles.json"))
        {
            self.state.notice = format!("Could not save subtitle preference: {error}");
        }
        if self.state.video_active {
            self.send_video(crate::video::engine::Command::Subtitle {
                generation: self.state.video_generation,
                preference,
            });
        }
    }

    pub(super) fn subtitle_choices(&self) -> Vec<SubtitleChoice> {
        let selected = self
            .state
            .video_current
            .and_then(|id| self.state.videos.get(id))
            .map(|video| self.state.video_subtitles.get(&video.path))
            .unwrap_or_default();
        let mut choices = vec![
            SubtitleChoice {
                id: -2,
                label: self.text("Automatic"),
                selected: selected == crate::video::subtitles::SubtitlePreference::Automatic,
            },
            SubtitleChoice {
                id: -1,
                label: self.text("Off"),
                selected: selected == crate::video::subtitles::SubtitlePreference::Off,
            },
        ];
        choices.extend(self.subtitle_tracks.iter().map(|track| {
            let preference = if track.external {
                track.external_path.clone().map_or(
                    crate::video::subtitles::SubtitlePreference::Embedded(track.id),
                    crate::video::subtitles::SubtitlePreference::External,
                )
            } else {
                crate::video::subtitles::SubtitlePreference::Embedded(track.id)
            };
            SubtitleChoice {
                id: track.id as i32,
                label: if track.title.is_empty() {
                    if track.language.is_empty() {
                        format!(
                            "{}{}",
                            self.text(if track.external { "External" } else { "Track" }),
                            track.id
                        )
                        .into()
                    } else {
                        format!("{} · {}", track.language, track.id).into()
                    }
                } else {
                    format!("{} · {}", track.title, track.id).into()
                },
                selected: selected == preference,
            }
        }));
        choices
    }

    pub(super) fn choose_video_subtitle(&mut self, id: i32) {
        let preference = match id {
            -2 => crate::video::subtitles::SubtitlePreference::Automatic,
            -1 => crate::video::subtitles::SubtitlePreference::Off,
            _ => {
                let Some(track) = self
                    .subtitle_tracks
                    .iter()
                    .find(|track| track.id == i64::from(id))
                else {
                    return;
                };
                if track.external {
                    track.external_path.clone().map_or(
                        crate::video::subtitles::SubtitlePreference::Embedded(track.id),
                        crate::video::subtitles::SubtitlePreference::External,
                    )
                } else {
                    crate::video::subtitles::SubtitlePreference::Embedded(track.id)
                }
            }
        };
        self.set_video_subtitle(preference);
    }

    pub(super) fn open_subtitle_menu(&mut self, ui: &AppWindow) {
        let choices = self.subtitle_choices();
        self.subtitle_cursor = choices
            .iter()
            .position(|choice| choice.selected)
            .unwrap_or(0);
        ui.set_subtitle_menu_selected(self.subtitle_cursor as i32);
        ui.set_subtitle_choices(ModelRc::new(VecModel::from(choices)));
        ui.set_subtitle_menu_open(true);
    }

    pub(super) fn begin_subtitle_import(&mut self) {
        if self.video_tasks.subtitle_pending() || self.dialog_open {
            return;
        }
        let Some((generation, video_path)) = self
            .state
            .video_current
            .filter(|_| self.state.video_active)
            .and_then(|id| {
                self.state
                    .videos
                    .get(id)
                    .map(|video| (self.state.video_generation, video.path.clone()))
            })
        else {
            return;
        };
        let title = self.text("Import ASS/SSA…").to_string();
        self.video_tasks
            .start_subtitle_import(generation, video_path, title);
        self.dialog_open = true;
    }

    pub(super) fn subtitle_import_matches(
        &self,
        generation: u64,
        video_path: &std::path::Path,
    ) -> bool {
        video::subtitle_import_matches(
            generation,
            video_path,
            self.state.video_active,
            self.state.video_generation,
            self.state
                .video_current
                .and_then(|id| self.state.videos.get(id))
                .map(|video| video.path.as_path()),
        )
    }
}

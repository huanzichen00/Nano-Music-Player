use super::*;

impl Controller {
    fn refresh_playlist_candidates(&mut self) {
        self.playlists.refresh_candidates(
            self.state
                .tracks
                .iter()
                .filter(|song| self.state.track_available(song)),
        );
        self.playlist_candidates = playlist_draft::candidates(&self.playlists);
        self.playlist_candidates_dirty = false;
    }

    pub(super) fn open_playlist_draft(&mut self, ui: &AppWindow, id: Option<i64>) {
        if ui.get_playlist_editor_open()
            || ui.get_deepseek_settings_open()
            || ui.get_genius_preview_open()
            || ui.get_shortcut_editor_open()
            || self.state.reference_open
            || self.dialog_open
        {
            return;
        }
        self.prepare_portrait_dialog(ui);
        if self.playlists.resume(id) {
            self.refresh_playlist_candidates();
            self.sync_playlist_draft(ui);
            ui.set_playlist_editor_open(true);
            ui.invoke_focus_screen();
            return;
        }
        if self.playlists.is_saving() {
            return;
        }
        if let Some(id) = id {
            let Some(playlist) = self.state.playlists.iter().find(|p| p.id == id).cloned() else {
                return;
            };
            self.playlists.begin_edit(&playlist);
            self.refresh_playlist_candidates();
            ui.set_playlist_editing(true);
            ui.set_playlist_name(playlist.name.into());
            ui.set_playlist_persisted(false);
            ui.set_playlist_message("Changes not saved".into());
            self.sync_playlist_draft(ui);
            ui.invoke_open_saved_playlist_editor();
        } else {
            self.playlist_command(ui, "new", "");
            ui.invoke_open_playlist_editor();
        }
    }

    fn sync_playlist_draft(&self, ui: &AppWindow) {
        let (candidates, draft) = playlist_draft::models(
            self.playlist_candidates.clone(),
            self.playlists.paths(),
            self.text("Unavailable song"),
        );
        ui.set_playlist_candidates(candidates);
        ui.set_playlist_draft(draft);
    }

    pub fn playlist_command(&mut self, ui: &AppWindow, command: &str, id: &str) {
        if self.playlists.is_saving() {
            return;
        }
        if !matches!(command, "new" | "cancel") && !ui.get_playlist_editor_open() {
            return;
        }
        let path = PathBuf::from(id);
        if let Some(target) = command
            .strip_prefix("move:")
            .and_then(|index| index.parse::<usize>().ok())
        {
            if self.playlists.move_to(&path, target) {
                ui.set_playlist_message(
                    if self.playlists.is_editing() {
                        "Changes not saved"
                    } else {
                        "Draft only · not saved"
                    }
                    .into(),
                );
                self.sync_playlist_draft(ui);
            }
            return;
        }
        match command {
            "new" => {
                self.playlists.begin_new();
                ui.set_playlist_editing(false);
                self.refresh_playlist_candidates();
                ui.set_playlist_saving(false);
                ui.set_playlist_persisted(false);
                ui.set_playlist_library_loading(
                    self.state.tracks.is_empty() && !self.library_tasks.ready(),
                );
            }
            "toggle" => {
                if !self.playlists.toggle(&path) {
                    return;
                }
            }
            "review" => {
                if ui.get_playlist_name().trim().is_empty() && !self.playlists.is_editing() {
                    let prefix = self.text("New Playlist");
                    let mut number = 1;
                    let name = loop {
                        let name = format!("{prefix} {number}");
                        if !self
                            .state
                            .playlists
                            .iter()
                            .any(|playlist| playlist.name.to_lowercase() == name.to_lowercase())
                        {
                            break name;
                        }
                        number += 1;
                    };
                    ui.set_playlist_name(name.into());
                }
            }
            "up" | "down" => self.playlists.nudge(&path, command == "down"),
            "remove" => self.playlists.remove(&path),
            "cancel" => {
                self.playlists.cancel();
                self.playlist_candidates.clear();
            }
            "create" => {
                self.playlists.save(
                    &self.directory.join("library.sqlite3"),
                    ui.get_playlist_name().as_str(),
                    &self.state.tracks,
                );
                ui.set_playlist_saving(true);
                ui.set_playlist_message("Saving playlist…".into());
                return;
            }
            _ => return,
        }
        ui.set_playlist_message(
            if self.playlists.is_editing() {
                "Changes not saved"
            } else {
                "Draft only · not saved"
            }
            .into(),
        );
        self.sync_playlist_draft(ui);
    }

    pub(super) fn poll_playlists(&mut self, ui: &AppWindow) {
        if let Some(result) = self.playlists.poll_load() {
            match result {
                Ok(playlists) => {
                    for playlist in playlists {
                        if !self.state.playlists.iter().any(|p| p.id == playlist.id) {
                            self.state.playlists.push(playlist);
                        }
                    }
                    self.rows_dirty = true;
                }
                Err(_) => self.state.notice = "Could not load playlists".into(),
            }
        }
        if ui.get_playlist_editor_open() {
            ui.set_playlist_library_loading(
                self.state.tracks.is_empty() && !self.library_tasks.ready(),
            );
            if self.playlist_candidates_dirty {
                self.refresh_playlist_candidates();
                self.sync_playlist_draft(ui);
            }
        }
        if let Some(result) = self.playlists.poll_save() {
            ui.set_playlist_saving(false);
            match result {
                Ok(saved) => {
                    let playlist = saved.playlist;
                    let screen = Screen::Songs(Filter::Playlist {
                        id: playlist.id,
                        name: playlist.name.clone(),
                    });
                    self.state
                        .navigation
                        .rename_playlist(playlist.id, &playlist.name);
                    if let Some(existing) = self
                        .state
                        .playlists
                        .iter_mut()
                        .find(|p| p.id == playlist.id)
                    {
                        *existing = playlist;
                    } else {
                        self.state.playlists.push(playlist);
                    }
                    self.rows_dirty = true;
                    ui.set_playlist_persisted(true);
                    if ui.get_playlist_editor_open() && !saved.editing {
                        self.state.navigation.open(Screen::Groups(Group::Playlists));
                        self.state.navigation.open(screen);
                    }
                    ui.set_playlist_editor_open(false);
                    self.state.notice = "Playlist saved".into();
                    self.playlist_candidates.clear();
                    ui.invoke_focus_screen();
                }
                Err(error) => {
                    let message = match error.as_str() {
                        "playlist name cannot be empty" => "Choose a playlist name",
                        "playlist name cannot exceed 100 characters" => {
                            "Playlist name must be 100 characters or fewer"
                        }
                        "playlist name contains control characters" => {
                            "Use a single-line playlist name"
                        }
                        "playlist must contain at least one track" => "Choose at least one song",
                        "a playlist with that name already exists" => {
                            "A playlist with this name already exists"
                        }
                        "selected songs are unavailable" => "Some selected songs are unavailable",
                        "playlist no longer exists" => "Playlist no longer exists",
                        _ => "Could not save playlist. Try again.",
                    };
                    ui.set_playlist_message(message.into());
                    if !ui.get_playlist_editor_open() {
                        self.state.notice = message.into();
                    }
                }
            }
        }
    }
}

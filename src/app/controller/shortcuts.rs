use super::*;

impl Controller {
    pub fn dispatch_modal_navigation(
        &mut self,
        ui: &AppWindow,
        event: slint::language::KeyEvent,
        editing: bool,
    ) -> bool {
        if ui.get_practice_open() {
            return self.dispatch_practice(ui, event, editing);
        }
        if self.dialog_open || self.shortcut_capture.is_some() {
            return false;
        }
        let subtitles = ui.get_subtitle_menu_open();
        if subtitles && editing {
            return true;
        }
        let Some(press) = KeyPress::from_slint(&event) else {
            return subtitles;
        };
        if subtitles {
            let resolved = self.dispatcher.dispatch(
                &press,
                Context {
                    surface: crate::input::Surface::SubtitleMenu,
                    text_input: false,
                    reference_open: false,
                    native_dialog: false,
                },
            );
            match resolved {
                Dispatch::Action(Action::Home) => {
                    ui.set_subtitle_menu_open(false);
                    self.execute(ui, Action::Home);
                }
                Dispatch::Action(Action::Back | Action::ToggleSubtitles) => {
                    ui.set_subtitle_menu_open(false);
                    ui.invoke_focus_screen();
                }
                Dispatch::Action(action @ (Action::SelectNext | Action::SelectPrevious)) => {
                    let mut choices = self.subtitle_choices();
                    let count = choices.len().max(1);
                    self.subtitle_cursor = if action == Action::SelectNext {
                        (self.subtitle_cursor + 1) % count
                    } else {
                        self.subtitle_cursor.checked_sub(1).unwrap_or(count - 1)
                    };
                    for (index, choice) in choices.iter_mut().enumerate() {
                        choice.selected = index == self.subtitle_cursor;
                    }
                    ui.set_subtitle_menu_selected(self.subtitle_cursor as i32);
                    ui.set_subtitle_choices(ModelRc::new(VecModel::from(choices)));
                }
                Dispatch::Action(Action::Activate) => {
                    if let Some(choice) = self.subtitle_choices().get(self.subtitle_cursor) {
                        self.choose_video_subtitle(choice.id);
                    }
                    ui.set_subtitle_menu_open(false);
                    self.sync(ui);
                }
                _ => {}
            }
            return true;
        }
        let resolved = self.dispatcher.dispatch(
            &press,
            Context {
                surface: crate::input::Surface::Library,
                text_input: editing,
                reference_open: self.state.reference_open,
                native_dialog: false,
            },
        );
        if resolved == Dispatch::Action(Action::Home) {
            ui.set_keyboard_navigation(true);
            self.execute(ui, Action::Home);
            return true;
        }
        if editing
            || self.state.reference_open
            || ui.get_deepseek_settings_open()
            || ui.get_playlist_editor_open()
            || ui.get_shortcut_editor_open()
            || !ui.get_genius_preview_open()
        {
            return false;
        }
        self.letter_jump = None;
        let command = match resolved {
            Dispatch::Action(Action::Back) => Some("close"),
            Dispatch::Action(Action::Activate) => Some(if ui.get_genius_songs().row_count() == 0 {
                "create"
            } else {
                "play"
            }),
            _ if !press.repeat && press.modifiers == Modifiers::default() => match press.key {
                Key::Letter('r') if ui.get_genius_preview_stage() > 0 => {
                    Some(if ui.get_genius_songs().row_count() == 0 {
                        "create"
                    } else {
                        "refresh"
                    })
                }
                Key::Letter('s') => Some("save"),
                _ => None,
            },
            _ => None,
        };
        if let Some(command) = command
            && ui.invoke_prepare_genius_action(command.into())
        {
            ui.set_keyboard_navigation(true);
            self.genius_command(ui, command);
        }
        true
    }

    pub(super) fn dismiss_overlays_for_home(&mut self, ui: &AppWindow) {
        ui.set_practice_open(false);
        self.practice.cancel();
        if ui.get_podcast_subscribe_open() {
            self.podcast_command(ui, "close");
        }
        ui.set_subtitle_menu_open(false);
        if ui.get_genius_preview_open() {
            self.genius_command(ui, "close");
            ui.set_genius_preview_open(false);
        }
        if ui.get_deepseek_settings_open() {
            ui.set_deepseek_api_key("".into());
            ui.set_deepseek_settings_open(false);
        }
        if ui.get_playlist_editor_open() {
            // Home hides the draft; reopening New Playlist resumes it unchanged.
            self.playlists.suspend();
            ui.set_playlist_editor_open(false);
        }
        self.shortcut_edit = None;
        self.shortcut_capture = None;
        self.sync_editor(ui);
        self.state.reference_open = false;
    }

    pub fn dispatch(
        &mut self,
        ui: &AppWindow,
        event: slint::language::KeyEvent,
        text_input: bool,
    ) -> bool {
        if ui.get_practice_open() {
            return self.dispatch_practice(ui, event, text_input);
        }
        let press = KeyPress::from_slint(&event);
        let key = press.as_ref().map(|press| &press.key);
        if ui.get_deepseek_settings_open() && !self.state.reference_open {
            if key == Some(&Key::Escape) {
                self.deepseek_command(ui, "cancel");
                return true;
            }
            return false;
        }
        if let Some(action) = self.shortcut_edit
            && !self.state.reference_open
        {
            if event.repeat {
                return true;
            }
            if key == Some(&Key::Escape) {
                self.shortcut_command(ui, "cancel");
            } else if let (Some(replace), Some(press)) = (self.shortcut_capture, press.as_ref()) {
                let binding = Binding {
                    action,
                    key: press.key.clone(),
                    optional_shift: false,
                    modifiers: press.modifiers,
                };
                let result = self.dispatcher.keymap.edit(action, Some(binding), replace);
                if self.commit_keymap(ui, result) {
                    self.shortcut_capture = None;
                }
            } else if self.shortcut_capture.is_none() && key == Some(&Key::Enter) {
                self.shortcut_command(ui, "replace");
            }
            self.sync_editor(ui);
            return true;
        }
        let Some(press) = press else {
            return false;
        };
        let context = Context {
            surface: if self.state.presentation_mode {
                crate::input::Surface::NowPlaying
            } else {
                self.state.surface()
            },
            text_input,
            reference_open: self.state.reference_open,
            native_dialog: self.dialog_open,
        };
        if text_input || self.dialog_open || self.state.reference_open {
            self.letter_jump = None;
        }
        if (ui.get_track_details_open() || ui.get_native_status_open())
            && self.shortcut_edit.is_none()
            && !text_input
        {
            self.letter_jump = None;
            match self.dispatcher.dispatch(&press, context) {
                Dispatch::Action(
                    action @ (Action::Back
                    | Action::Home
                    | Action::TrackDetails
                    | Action::DeviceInformation),
                ) => {
                    self.execute(ui, action);
                    return true;
                }
                Dispatch::Action(action)
                    if ui.get_track_details_open()
                        && self.netease.details.is_some()
                        && action.category() == Category::Navigation =>
                {
                    ui.set_keyboard_navigation(true);
                    match action {
                        Action::SelectPrevious | Action::SelectNext => {
                            let available = [
                                ui.get_details_artist_link(),
                                ui.get_details_album_link(),
                                true,
                            ];
                            let current = ui.get_details_selection();
                            let step = if action == Action::SelectNext { 1 } else { -1 };
                            for distance in 1..=3 {
                                let index = (current + distance * step).rem_euclid(3);
                                if available[index as usize] {
                                    ui.set_details_selection(index);
                                    break;
                                }
                            }
                        }
                        Action::Activate | Action::NavigateRight => {
                            self.netease_details_link(ui, ui.get_details_selection())
                        }
                        _ => {}
                    }
                    return true;
                }
                Dispatch::Action(action) if action.category() == Category::Navigation => {
                    return true;
                }
                _ => {}
            }
        }
        // Some key events retain the base semicolon alongside Shift.
        let colon = press.key == Key::Character(':')
            || (press.key == Key::Character(';') && press.modifiers.shift);
        if colon
            && !press.modifiers.primary
            && !press.modifiers.alt
            && !press.modifiers.secondary
            && !text_input
            && !self.dialog_open
            && !self.state.reference_open
            && !ui.get_track_details_open()
            && !ui.get_native_status_open()
            && self.dispatcher.dispatch(&press, context) == Dispatch::Ignored
        {
            if !press.repeat {
                self.letter_jump = None;
                ui.invoke_start_command();
            }
            return true;
        }
        if self.letter_jump.as_ref().is_some_and(|(since, screen)| {
            since.elapsed().as_secs_f32() >= 3.0
                || *screen != self.state.navigation.current().screen
        }) {
            self.letter_jump = None;
        }
        if self.letter_jump.is_some() && press.repeat {
            return true;
        }
        if self.letter_jump.take().is_some()
            && !press.modifiers.primary
            && !press.modifiers.secondary
            && !press.modifiers.alt
        {
            self.state.notice.clear();
            if let Key::Letter(letter) = press.key {
                if !self.state.jump_to_letter(letter) {
                    self.state.notice = format!("No entries for {}", letter.to_ascii_uppercase());
                }
                ui.set_keyboard_navigation(true);
            }
            self.sync(ui);
            return true;
        }
        match self.dispatcher.dispatch(&press, context) {
            Dispatch::Ignored
                if !text_input
                    && !self.dialog_open
                    && !self.state.reference_open
                    && press.modifiers == Modifiers::default()
                    && !press.repeat =>
            {
                if press.key == Key::Letter('i')
                    && ui.get_screen() == 3
                    && !ui.get_track_details_open()
                    && !ui.get_native_status_open()
                    && !self.state.presentation_mode
                {
                    ui.invoke_focus_search();
                    return true;
                }
                if press.key == Key::Letter('a')
                    && !self.state.presentation_mode
                    && !ui.get_native_status_open()
                    && !ui.get_playlist_editor_open()
                    && !ui.get_genius_preview_open()
                    && !ui.get_shortcut_editor_open()
                    && !ui.get_podcast_subscribe_open()
                    && self.open_song_actions(ui)
                {
                    return true;
                }
                if let Key::Digit(digit @ '0'..='5') = press.key
                    && let Some(path) = self.state.rating_target().map(|track| track.path.clone())
                {
                    self.set_rating(ui, &path, (digit as u8) - b'0');
                    true
                } else {
                    false
                }
            }
            Dispatch::Ignored => false,
            Dispatch::Consumed => true,
            Dispatch::Action(Action::TrackDetails)
                if !text_input
                    && !self.state.reference_open
                    && !self.state.presentation_mode
                    && press.key == Key::Letter('d')
                    && press.modifiers == Modifiers::default()
                    && !press.repeat
                    && ui.get_screen() == 3
                    && self.remove_history_row(ui, self.state.navigation.selected()) =>
            {
                true
            }
            Dispatch::Action(Action::FinishSearchEditing)
                if press.key == Key::Enter
                    && self.state.navigation.current().screen.is_netease_search() =>
            {
                self.netease_command(ui, crate::app::netease_state::Command::Search);
                self.sync(ui);
                true
            }
            Dispatch::Action(action) => {
                if action.category() == Category::Navigation {
                    ui.set_keyboard_navigation(true);
                }
                self.execute(ui, action);
                true
            }
        }
    }

    pub(super) fn commit_keymap(&mut self, ui: &AppWindow, map: Result<Keymap, String>) -> bool {
        match map.and_then(|map| {
            map.save(&self.directory.join("shortcuts.json"))?;
            Ok(map)
        }) {
            Ok(map) => {
                self.dispatcher.keymap = map;
                self.rows_dirty = true;
                self.refresh_shortcuts(ui);
                ui.set_shortcut_message(self.text("Saved. Your shortcuts are active."));
                self.sync(ui);
                true
            }
            Err(message) => {
                ui.set_shortcut_message(i18n::notice(self.state.language, &message).into());
                false
            }
        }
    }

    pub fn shortcut_command(&mut self, ui: &AppWindow, command: &str) {
        if command == "cancel" {
            if self.shortcut_capture.take().is_some() {
                ui.set_shortcut_message(self.text("Recording cancelled."));
            } else {
                self.shortcut_edit = None;
            }
        } else if let Some(action) = self.shortcut_edit {
            match command {
                "replace" | "add" => {
                    self.shortcut_capture = Some(command == "replace");
                    ui.set_shortcut_message(self.text("Press a key combination. Escape cancels."));
                }
                "clear" => {
                    self.commit_keymap(ui, self.dispatcher.keymap.edit(action, None, true));
                }
                "restore" => {
                    self.commit_keymap(ui, self.dispatcher.keymap.restore_action(action));
                }
                "done" => {
                    self.shortcut_edit = None;
                    self.shortcut_capture = None;
                }
                _ => {}
            }
        }
        self.sync_editor(ui);
        ui.invoke_focus_screen();
    }
}

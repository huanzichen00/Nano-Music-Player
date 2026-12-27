use super::*;
use crate::app::{navigation::NetEasePage, netease_state::Command, typography::Font};
use crate::ui::ManualRow;

// One table for execution and the localized in-app manual.
const COMMANDS: &[(&str, Action)] = &[
    ("home", Action::Home),
    ("back", Action::Back),
    ("search", Action::Search),
    ("now", Action::NowPlaying),
    ("settings", Action::Settings),
    ("keys", Action::ShowShortcuts),
    ("toggle", Action::TogglePlay),
    ("prev", Action::PreviousTrack),
    ("next", Action::NextTrack),
    ("mute", Action::ToggleMute),
    ("lyrics", Action::ToggleLyrics),
    ("shuffle", Action::ToggleShuffle),
    ("repeat", Action::CycleRepeat),
    ("seamless", Action::ToggleGaplessPlayback),
    ("queue", Action::TrackList),
    ("details", Action::TrackDetails),
];

impl Controller {
    pub(super) fn refresh_manual(&self, ui: &AppWindow) {
        let row = |keys: &str, label: &str| ManualRow {
            keys: keys.into(),
            label: self.text(label),
        };
        let mut rows = vec![
            row("", "Default navigation"),
            row("jk", "Leave input · within 250 ms"),
            row("i", "Edit the search again"),
            row("h / l", "Back / open in lists"),
            row("j / k", "Down / up"),
            row(":", "Type a command, then Enter"),
            row("Esc", "Cancel command or close help"),
            row("", "Commands"),
            row(":help", "User manual"),
            row(":playlist", "Playlists"),
            row(":nlist", "My playlists"),
            row(":font", "Tab · classic / jetbrains / maple"),
            row(":black", "Black mode"),
            row(":light", "Classic colors"),
            row(":q", "Close help or go back"),
        ];
        rows.extend(COMMANDS.iter().map(|(name, action)| {
            let label = match action {
                Action::TrackList => "NetEase queue / album tracks",
                _ => action.title(),
            };
            row(&format!(":{name}"), label)
        }));
        ui.set_manual_rows(ModelRc::new(VecModel::from(rows)));
    }

    pub(super) fn run_command(&mut self, ui: &AppWindow, input: &str) -> bool {
        let name = input.trim().to_ascii_lowercase();
        match name.as_str() {
            "" => ui.invoke_close_command(),
            "help" => ui.invoke_show_manual(),
            name if name.starts_with("font ") => {
                self.state.font = match name[5..].trim() {
                    "classic" => Font::Classic,
                    "jetbrains" => Font::JetBrainsMono,
                    "maple" => Font::MapleMono,
                    _ => return false,
                };
                ui.invoke_close_command();
                self.effects(ui, vec![Effect::FontChanged]);
            }
            "playlist" | "nlist" => {
                ui.invoke_close_manual();
                ui.set_keyboard_navigation(true);
                self.letter_jump = None;
                if name == "playlist" {
                    self.state.navigation.open(Screen::Groups(Group::Playlists));
                } else if self.state.netease.user.is_some() {
                    self.netease_command(ui, Command::Open(NetEasePage::Playlists));
                } else {
                    self.state
                        .navigation
                        .open(Screen::NetEase(NetEasePage::Playlists));
                    // Load this page once session restoration or QR sign-in succeeds.
                    if let Some(catalog) = self.state.navigation.catalog_mut() {
                        catalog.stale = true;
                    }
                }
                self.sync(ui);
                ui.invoke_focus_screen();
            }
            "black" | "light" => {
                ui.invoke_close_command();
                self.settings.black_mode = name == "black";
                ui.set_black_mode(self.settings.black_mode);
                self.save_settings(ui);
                self.sync(ui);
            }
            "q" if ui.get_manual_open() => ui.invoke_close_manual(),
            name => {
                let name = if name == "q" { "back" } else { name };
                let Some((_, action)) = COMMANDS.iter().find(|(key, _)| *key == name) else {
                    return false;
                };
                ui.invoke_close_manual();
                ui.set_keyboard_navigation(true);
                self.execute(ui, *action);
            }
        }
        true
    }
}

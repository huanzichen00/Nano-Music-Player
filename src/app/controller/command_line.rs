use super::*;
use crate::app::{navigation::NetEasePage, netease_state::Command, typography::Font};
use crate::ui::{ManualRow, ManualSection};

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
        let section = |title: &str, preview: &str, rows: Vec<ManualRow>| ManualSection {
            title: self.text(title),
            preview: preview.into(),
            rows: ModelRc::new(VecModel::from(rows)),
        };
        let mut commands = vec![
            row(":help", "User manual"),
            row(":practice", "Practice Mode"),
            row(":mark", "Mark position"),
            row(":playlist", "Playlists"),
            row(":nlist", "My playlists"),
            row(":font", "Tab · classic / jetbrains / maple"),
            row(":black", "Black mode"),
            row(":light", "Classic colors"),
            row(":q", "Close help or go back"),
        ];
        commands.extend(COMMANDS.iter().map(|(name, action)| {
            let label = match action {
                Action::TrackList => "NetEase queue / album tracks",
                _ => action.title(),
            };
            row(&format!(":{name}"), label)
        }));
        let sections = vec![
            section(
                "Default navigation",
                "h j k l   [ ]   x v",
                vec![
                    row("j / k", "Down / up"),
                    row("h / l", "Back / open in lists"),
                    row("Enter", Action::Activate.title()),
                    row("[ / ]", "Previous / next track"),
                    row("x / v", "Back 1s / ahead 5s"),
                    row("Shift+X/V", "Back 5s / ahead 10s"),
                    row("Space", Action::TogglePlay.title()),
                    row("- / =", "Volume down / up"),
                    row("n", Action::NowPlaying.title()),
                    row("Shift+H", Action::Home.title()),
                    row("f → A–Z", Action::JumpToLetter.title()),
                    row("d", Action::TrackDetails.title()),
                    row("b", Action::DeviceInformation.title()),
                    row(":", "Type a command, then Enter"),
                    row("Esc", Action::Back.title()),
                ],
            ),
            section("Commands", ":search   :font   :queue", commands),
            section(
                "Playback & lyrics",
                "m s r   y t   p q",
                vec![
                    row("m", Action::ToggleMute.title()),
                    row("s", "Shuffle / video subtitles"),
                    row("Shift+S", Action::ShuffleAll.title()),
                    row("r", Action::CycleRepeat.title()),
                    row("y", Action::ToggleLyrics.title()),
                    row("t", Action::ToggleTranslation.title()),
                    row("Shift+R", Action::ToggleRomaji.title()),
                    row("f", "Find lyrics in Now Playing"),
                    row("p", Action::PracticeMode.title()),
                    row("q", Action::PresentationMode.title()),
                ],
            ),
            section(
                "Search & editing",
                "i   jk   Ctrl+A   Ctrl+E",
                vec![
                    row(
                        if cfg!(target_os = "macos") {
                            "Cmd+F"
                        } else {
                            "Ctrl+F"
                        },
                        Action::Search.title(),
                    ),
                    row("i", "Edit the search again"),
                    row("jk", "Leave input · within 250 ms"),
                    row("d", "Delete selected search"),
                    row("Ctrl+B", "Move back one character"),
                    row("Ctrl+F", "Move forward one character"),
                    row("Ctrl+A", "Start of line"),
                    row("Ctrl+E", "End of line"),
                    row("Tab", "Complete font or practice"),
                    row("Esc", "Cancel command or go back"),
                ],
            ),
            section(
                "Practice Mode",
                ":practice   :mark",
                vec![
                    row(":practice", "Practice Mode"),
                    row("on / off", "Practice mode on / off"),
                    row("delay N", "Start delay (0–30 s)"),
                    row("lead N", "Lead-in (0–10 s)"),
                    row("start", "Start practice"),
                    row("restart", "Restart Practice"),
                    row("cancel", "Cancel countdown"),
                    row("prev", "Previous Practice Marker"),
                    row("next", "Next Practice Marker"),
                    row("close", "Close practice panel"),
                    row(":mark Name", "Mark position"),
                ],
            ),
        ];
        ui.set_manual_sections(ModelRc::new(VecModel::from(sections)));
    }

    pub(super) fn run_command(&mut self, ui: &AppWindow, input: &str) -> bool {
        ui.set_command_error("".into());
        let (verb, args) = split_command(input);
        let name = verb.to_ascii_lowercase();
        match name.as_str() {
            "practice" | "mark" => {
                let (sub, value) = split_command(args);
                let sub = sub.to_ascii_lowercase();
                let (command, payload) = match (name.as_str(), sub.as_str(), value) {
                    ("mark", _, _) => ("add", args),
                    (_, "", "") => ("open", ""),
                    (_, "prev", "") => ("previous", ""),
                    (
                        _,
                        "open" | "close" | "on" | "off" | "start" | "restart" | "cancel" | "next",
                        "",
                    ) => (sub.as_str(), ""),
                    (_, "delay", _) => ("delay", value),
                    (_, "lead", _) => ("lead_in", value),
                    _ => {
                        ui.set_command_error(":practice + Tab".into());
                        return false;
                    }
                };
                if let Err(error) = self.try_practice_command(ui, command, "", payload) {
                    ui.set_command_error(self.text(&error));
                    return false;
                }
                ui.invoke_close_manual();
            }
            "font" => {
                self.state.font = match args.to_ascii_lowercase().as_str() {
                    "classic" => Font::Classic,
                    "jetbrains" => Font::JetBrainsMono,
                    "maple" => Font::MapleMono,
                    _ => return false,
                };
                ui.invoke_close_command();
                self.effects(ui, vec![Effect::FontChanged]);
            }
            _ if !args.is_empty() => return false,
            "" => ui.invoke_close_command(),
            "help" => ui.invoke_show_manual(),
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

fn split_command(input: &str) -> (&str, &str) {
    let input = input.trim();
    input
        .split_once(char::is_whitespace)
        .map_or((input, ""), |(verb, rest)| (verb, rest.trim_start()))
}

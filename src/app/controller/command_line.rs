use super::*;
use crate::app::{navigation::NetEasePage, netease_state::Command, typography::Font};
use crate::audio::Repeat;
use crate::ui::{CommandChoice, ManualRow, ManualSection};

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
    ("device", Action::DeviceInformation),
];

// Keep the completion order and the values accepted on Enter together.
// A trailing space leaves the cursor ready for a numeric argument.
const PRACTICE: &[(&str, &str)] = &[
    ("on", "on"),
    ("off", "off"),
    ("delay ", "delay"),
    ("lead ", "lead_in"),
    ("start", "start"),
    ("restart", "restart"),
    ("prev", "previous"),
    ("next", "next"),
    ("cancel", "cancel"),
    ("open", "open"),
    ("close", "close"),
];
const FONTS: &[(&str, Font)] = &[
    ("classic", Font::Classic),
    ("jetbrains", Font::JetBrainsMono),
    ("maple", Font::MapleMono),
];
const SWITCHES: &[(&str, bool)] = &[("on", true), ("off", false)];
const REPEATS: &[(&str, Repeat)] = &[
    ("off", Repeat::Off),
    ("all", Repeat::All),
    ("one", Repeat::One),
];

fn argument<T: Copy>(choices: &[(&str, T)], input: &str) -> Option<T> {
    choices.iter().find_map(|(name, value)| {
        name.trim_end()
            .eq_ignore_ascii_case(input)
            .then_some(*value)
    })
}

pub(super) fn complete_command(input: &str) -> ModelRc<CommandChoice> {
    let (verb, prefix) = split_command(input);
    let verb = verb.to_ascii_lowercase();
    let prefix = prefix.to_ascii_lowercase();
    let mut choices = Vec::new();
    let mut add = |name: &str| {
        if name.starts_with(&prefix) {
            choices.push(CommandChoice {
                label: name.trim_end().into(),
                text: format!("{verb} {name}").into(),
            });
        }
    };
    match verb.as_str() {
        "practice" => PRACTICE.iter().for_each(|(name, _)| add(name)),
        "font" => FONTS.iter().for_each(|(name, _)| add(name)),
        "repeat" => REPEATS.iter().for_each(|(name, _)| add(name)),
        "mute" | "shuffle" | "seamless" => SWITCHES.iter().for_each(|(name, _)| add(name)),
        _ => {}
    }
    ModelRc::new(VecModel::from(choices))
}

fn practice_arguments<'a>(verb: &str, args: &'a str) -> Option<(&'static str, &'a str)> {
    if verb == "mark" {
        return Some(("add", args));
    }
    if args.is_empty() {
        return Some(("open", ""));
    }
    let (sub, value) = split_command(args);
    let command = argument(PRACTICE, sub)?;
    (value.is_empty() || matches!(command, "delay" | "lead_in")).then_some((command, value))
}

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
            row(":volume N", "Volume (0–100)"),
            row(":seek", "Time or offset · 1:20 / -5"),
            row(":playlist", "Playlists"),
            row(":nlist", "My playlists"),
            row(":font", "Tab · classic / jetbrains / maple"),
            row(":black", "Black mode"),
            row(":light", "Classic colors"),
            row(":q", "Close help or go back"),
        ];
        commands.extend(COMMANDS.iter().map(|(name, action)| {
            let label = match action {
                Action::Search => "Search with optional text",
                Action::ToggleMute => "Mute · on / off",
                Action::ToggleShuffle => "Shuffle · on / off",
                Action::ToggleGaplessPlayback => "Gapless · on / off",
                Action::CycleRepeat => "Repeat · off / all / one",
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
                    row("Tab", "Complete command arguments"),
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
                let Some((command, payload)) = practice_arguments(&name, args) else {
                    ui.set_command_error(":practice + Tab".into());
                    return false;
                };
                if let Err(error) = self.try_practice_command(ui, command, "", payload) {
                    ui.set_command_error(self.text(&error));
                    return false;
                }
                ui.invoke_close_manual();
            }
            "font" => {
                let Some(font) = argument(FONTS, args) else {
                    return false;
                };
                self.state.font = font;
                ui.invoke_close_command();
                self.effects(ui, vec![Effect::FontChanged]);
            }
            "search" => {
                ui.invoke_close_manual();
                if ui.get_practice_open() {
                    self.practice_command(ui, "close", "", "");
                }
                if !args.is_empty() {
                    if self.state.navigation.current().screen == Screen::Search {
                        ui.set_search_text(args.into());
                        self.edit_search(ui, args.to_owned());
                    } else {
                        // Opening Search restores this query without editing the outgoing page.
                        self.state.query = args.to_owned();
                    }
                }
                ui.set_keyboard_navigation(true);
                self.execute(ui, Action::Search);
            }
            "volume" | "seek" => {
                let effect = if name == "volume" {
                    let Ok(percent @ 0..=100) =
                        args.strip_suffix('%').unwrap_or(args).parse::<u8>()
                    else {
                        ui.set_command_error(":volume 0–100".into());
                        return false;
                    };
                    self.state.set_volume(f32::from(percent) / 100.)
                } else {
                    let Some(target) = seek_target(args, self.state.active_position()) else {
                        ui.set_command_error(":seek 1:20  /  +10  /  -5".into());
                        return false;
                    };
                    if self.state.duration() <= 0. {
                        ui.set_command_error(self.text("Choose a song first"));
                        return false;
                    }
                    self.state.seek(target)
                };
                ui.invoke_close_manual();
                self.effects(ui, vec![effect]);
                self.sync(ui);
                self.publish_media_snapshot();
            }
            "mute" | "shuffle" | "seamless" if !args.is_empty() => {
                let Some(enabled) = argument(SWITCHES, args) else {
                    ui.set_command_error(format!(":{name} on / off").into());
                    return false;
                };
                let (current, action) = match name.as_str() {
                    "mute" => (self.state.muted, Action::ToggleMute),
                    "shuffle" => (self.state.shuffle, Action::ToggleShuffle),
                    _ => (self.state.gapless_playback, Action::ToggleGaplessPlayback),
                };
                ui.invoke_close_manual();
                if current != enabled {
                    self.execute(ui, action);
                }
            }
            "repeat" if !args.is_empty() => {
                let Some(mode) = argument(REPEATS, args) else {
                    ui.set_command_error(":repeat off / all / one".into());
                    return false;
                };
                ui.invoke_close_manual();
                self.state.set_repeat(mode);
                self.sync(ui);
                self.schedule_gapless_prefetch();
                self.publish_media_snapshot();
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

fn seek_target(args: &str, current: f64) -> Option<f64> {
    use crate::app::practice::parse_time;
    if let Some(offset) = args.strip_prefix('+') {
        Some(current + parse_time(offset).ok()?)
    } else if let Some(offset) = args.strip_prefix('-') {
        Some(current - parse_time(offset).ok()?)
    } else {
        parse_time(args).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_accepts_absolute_and_signed_times() {
        assert_eq!(seek_target("1:20.500", 42.), Some(80.5));
        assert_eq!(seek_target("+0:30", 42.), Some(72.));
        assert_eq!(seek_target("-5", 42.), Some(37.));
        for invalid in ["", "+", "1:60", "NaN", "--2", "1 2"] {
            assert_eq!(seek_target(invalid, 42.), None);
        }
    }
}

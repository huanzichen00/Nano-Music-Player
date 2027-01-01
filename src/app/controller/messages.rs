//! Localize transient notices and lyric prompts when their displayed inputs change.
use super::*;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Messages {
    notice: String,
    since: Option<Instant>,
    visible: bool,
    language: Option<Language>,
    lyrics: String,
    hint: Option<&'static str>,
    lookup_shortcut: Option<bool>,
}

impl Messages {
    pub(super) fn shortcuts_changed(&mut self) {
        self.lookup_shortcut = None;
    }

    pub(super) fn sync(
        &mut self,
        ui: &AppWindow,
        state: &State,
        keymap: &Keymap,
        buffering: bool,
        now: Instant,
    ) {
        let language_changed = self.language.replace(state.language) != Some(state.language);
        let changed = self.notice != state.notice;
        if changed {
            self.notice.clone_from(&state.notice);
            self.since = Some(now);
        }
        let visible = !self.notice.is_empty()
            && (self
                .since
                .is_some_and(|start| now.duration_since(start) < Duration::from_secs(3))
                || buffering && self.notice == "Loading NetEase audio…"
                || state.importing
                || state.video_importing
                || state.romaji_generating.is_some());
        if changed || visible != self.visible || language_changed {
            self.visible = visible;
            ui.set_notice(if visible {
                i18n::notice(state.language, &self.notice).into()
            } else {
                Default::default()
            });
        }

        let lookup = state
            .current
            .and_then(|id| state.tracks.get(id))
            .and_then(|track| state.lyrics_lookup_status.get(&track.path))
            .map(String::as_str);
        let message = if state.netease_lyrics_active()
            && state.netease.annotations.is_none()
            && state.status != PlaybackStatus::Error
        {
            "Loading lyrics…"
        } else {
            lookup.unwrap_or("No lyrics available")
        };
        let hint = if state.current.is_some()
            && !state.netease_active()
            && !matches!(
                lookup,
                Some("Searching online lyrics…" | "Saving online lyrics…")
            )
            && *self.lookup_shortcut.get_or_insert_with(|| {
                keymap.bindings.iter().any(|binding| {
                    binding.matches(&Key::Letter('f'), Modifiers::default())
                        && matches!(
                            binding.action,
                            Action::JumpToLetter | Action::FindOnlineLyrics
                        )
                })
            }) {
            Some(if lookup.is_some() {
                "Press F to try again"
            } else {
                "Press F to find lyrics"
            })
        } else {
            None
        };
        if language_changed || self.lyrics != message || self.hint != hint {
            message.clone_into(&mut self.lyrics);
            self.hint = hint;
            let mut text = i18n::notice(state.language, message);
            if let Some(key) = hint {
                text.push_str("\n\n");
                text.push_str(i18n::translated_text(state.language, key));
            }
            ui.set_empty_lyrics_message(text.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_lifetime_and_shortcut_changes_survive_repeated_syncs() {
        i_slint_backend_testing::init_no_event_loop();
        let ui = AppWindow::new().unwrap();
        let mut view = Messages::default();
        let mut state = State::default();
        let mut keys = Keymap::default();
        let start = Instant::now();
        state.notice = "Settings".into();
        state.current = Some(0);
        view.sync(&ui, &state, &keys, false, start);
        assert_eq!(ui.get_notice(), "Settings");
        assert!(ui.get_empty_lyrics_message().contains("Press F"));
        keys.bindings.clear();
        view.shortcuts_changed();
        state.language = Language::SimplifiedChinese;
        view.sync(&ui, &state, &keys, false, start + Duration::from_secs(2));
        assert_eq!(ui.get_notice(), "设置");
        assert_eq!(
            ui.get_empty_lyrics_message(),
            translate(state.language, "No lyrics available")
        );
        let expired = start + Duration::from_secs(3);
        view.sync(&ui, &state, &keys, false, expired);
        assert_eq!(ui.get_notice(), "");
        state.importing = true;
        view.sync(&ui, &state, &keys, false, expired);
        assert_eq!(ui.get_notice(), "设置");
        state.importing = false;
        view.sync(&ui, &state, &keys, false, expired);
        assert_eq!(ui.get_notice(), "");
    }
}

use super::*;
use crate::{library::Track, shared::lyric_highlight, ui::LyricHighlight};
use unicode_segmentation::UnicodeSegmentation;

/// Only the portrait player estimates missing word times. Keep the source
/// unchanged for the editor, annotations and other lyric views.
#[derive(Default)]
pub(super) struct EstimatedWords {
    text: String,
    ranges: Vec<std::ops::Range<usize>>,
}

impl EstimatedWords {
    pub(super) fn highlight(
        &mut self,
        track: &Track,
        index: usize,
        position: f64,
    ) -> LyricHighlight {
        let lines = &track.lyrics.timed;
        let line = &lines[index];
        if !line.words.is_empty() {
            // A rest in an exact timeline must stay silent.
            return lyric_highlight::at(Some(line), position);
        }
        if self.text != line.text {
            self.text.clone_from(&line.text);
            self.ranges.clear();
            self.ranges.extend(
                line.text
                    .unicode_word_indices()
                    .map(|(start, word)| start..start + word.len()),
            );
        }
        let count = self.ranges.len();
        let end = lines.get(index + 1).map_or_else(
            || (track.duration * 1000.0).round() as i64,
            |next| next.at_ms,
        );
        let elapsed = ((position * 1000.0).round() as i64).saturating_sub(line.at_ms);
        // Don't stretch a short phrase over a long instrumental break or outro.
        let span = end
            .saturating_sub(line.at_ms)
            .min((count as i64 * 1200).max(3000));
        if count == 0 || elapsed < 0 || elapsed >= span {
            return LyricHighlight::default();
        }
        let slot = (elapsed as u128 * count as u128 / span as u128) as usize;
        lyric_highlight::from_range(line, self.ranges[slot].clone())
    }
}

impl Controller {
    pub(super) fn start_romaji(&mut self, ui: &AppWindow, id: usize) {
        match self.lyrics.start_romaji(self.state.tracks.get(id)) {
            Ok(path) => {
                self.state.romaji_generating = Some(path);
                self.state.notice = "Generating romaji…".into();
            }
            Err(error) => self.state.notice = error,
        }
        self.sync(ui);
    }

    pub(super) fn poll_romaji(&mut self, ui: &AppWindow) {
        for event in self.lyrics.poll_romaji(&self.state.tracks) {
            match event {
                RomajiEvent::Loaded(cache) => {
                    for (path, romaji) in cache {
                        self.state.romaji.entry(path).or_insert(romaji);
                    }
                    self.lyrics_dirty = true;
                }
                RomajiEvent::StorageFailed(error) => {
                    self.state.notice = format!("Romaji storage failed: {error}");
                }
                RomajiEvent::Progress { done, total } => {
                    self.state.notice = format!("Generating romaji… {done}/{total}");
                }
                RomajiEvent::Generated {
                    path,
                    romaji,
                    storage,
                } => {
                    self.state.romaji_generating = None;
                    self.state.romaji.insert(path, romaji);
                    self.state.romaji_visible = true;
                    self.lyrics_dirty = true;
                    self.rows_dirty = true;
                    self.state.notice = match storage {
                        Ok(()) => "Romaji generated".into(),
                        Err(error) => format!("Romaji storage failed: {error}"),
                    };
                    self.save_settings(ui);
                }
                RomajiEvent::Finished { notice } => {
                    self.state.romaji_generating = None;
                    self.state.notice = notice;
                }
            }
        }
    }

    #[cfg(test)]
    pub(super) fn translation_source(
        track: &crate::library::Track,
    ) -> Vec<crate::translation::SourceLine> {
        LyricsService::source(track)
    }

    pub(super) fn begin_lyric_edit(
        &mut self,
        receiver: std::sync::mpsc::Receiver<lyrics::WriteResult>,
    ) {
        self.dialog_open = true;
        if let Some(path) = self.lyrics.begin_manual_write(receiver) {
            self.state
                .lyrics_lookup_status
                .insert(path, "Online lyric search cancelled".into());
            self.rows_dirty = true;
        }
    }

    pub(super) fn poll_lyric_write(&mut self, ui: &AppWindow) {
        let Some(completion) = self.lyrics.poll_write() else {
            return;
        };
        let online_path = match completion.origin {
            WriteOrigin::Manual => {
                self.dialog_open = false;
                None
            }
            WriteOrigin::Online(path) => Some(path),
        };
        let mut translate = false;
        self.state.notice = match completion.result {
            Ok(Some(update)) => {
                if let Some((id, track)) = self
                    .state
                    .tracks
                    .iter_mut()
                    .enumerate()
                    .find(|(_, track)| track.path == update.path)
                {
                    track.lyrics = update.lyrics;
                    self.lyrics_dirty = true;
                    if self.state.current == Some(id) {
                        self.state.lyrics_visible = !track.lyrics.is_empty();
                        self.state.overlay_visible = self.state.lyrics_visible;
                        self.last_track = None;
                        translate = completion.translate_after.as_ref() == Some(&update.path);
                    }
                }
                if online_path.is_some() {
                    "Found on LRCLIB"
                } else {
                    "Lyrics updated"
                }
                .into()
            }
            Ok(None) => "Import cancelled".into(),
            Err(error) => format!("Lyrics import failed: {error}"),
        };
        if let Some(path) = online_path {
            self.state
                .lyrics_lookup_status
                .insert(path, self.state.notice.clone());
        } else {
            ui.invoke_focus_screen();
        }
        self.rows_dirty = true;
        if translate {
            self.start_translation(ui);
        }
    }

    pub(super) fn cancel_online_lyrics(&mut self) {
        if let Some(path) = self.lyrics.cancel_lookup() {
            self.state
                .lyrics_lookup_status
                .insert(path, "Online lyric search cancelled".into());
            self.rows_dirty = true;
        }
    }

    pub(super) fn start_online_lyrics(&mut self, ui: &AppWindow, id: usize, translate_after: bool) {
        if self.lyrics.lookup_busy()
            || self.lyrics.writing()
            || self.lyrics.translation_busy()
            || self.library_tasks.is_importing()
        {
            self.state.notice = "A lyric request is already running".into();
            self.sync(ui);
            return;
        }
        match self
            .lyrics
            .start_lookup(self.state.tracks.get(id), translate_after)
        {
            Ok(path) => {
                self.state
                    .lyrics_lookup_status
                    .insert(path, "Searching online lyrics…".into());
                self.rows_dirty = true;
                self.state.notice = "Searching online lyrics…".into();
            }
            Err(message) => {
                if let Some(track) = self.state.tracks.get(id) {
                    self.state
                        .lyrics_lookup_status
                        .insert(track.path.clone(), message.clone());
                    self.rows_dirty = true;
                }
                self.state.notice = message;
            }
        }
        self.sync(ui);
    }

    #[cfg(test)]
    pub(super) fn accepts_online_lyrics(
        &self,
        request: &crate::library::online_lyrics::Request,
    ) -> bool {
        self.lyrics.accepts_lookup(
            request,
            &self.state.tracks,
            &self.state.unavailable_tracks,
            self.state.current.and_then(|id| self.state.tracks.get(id)),
        )
    }

    pub(super) fn poll_online_lyrics(&mut self, ui: &AppWindow) {
        let Some(event) = self.lyrics.poll_lookup(
            &self.state.tracks,
            &self.state.unavailable_tracks,
            self.state.current.and_then(|id| self.state.tracks.get(id)),
        ) else {
            return;
        };
        match event {
            LookupEvent::Saving => {
                self.state.notice = "Saving online lyrics…".into();
                if let Some(path) = self.lyrics.lookup_path() {
                    self.state
                        .lyrics_lookup_status
                        .insert(path.to_owned(), self.state.notice.clone());
                }
            }
            LookupEvent::Failed { path, notice } => {
                self.state.notice = notice;
                if let Some(path) = path {
                    self.state
                        .lyrics_lookup_status
                        .insert(path, self.state.notice.clone());
                }
            }
        }
        self.rows_dirty = true;
        self.sync(ui);
    }

    fn current_translation_cached(&self) -> bool {
        self.state
            .current
            .and_then(|id| self.state.tracks.get(id))
            .is_some_and(|track| {
                self.lyrics
                    .cached_translation(track, self.settings.translation_target)
                    .is_some()
            })
    }

    pub(super) fn translation_command(
        &mut self,
        ui: &AppWindow,
        command: crate::translation::Command,
    ) {
        use crate::translation::Command;
        if self.state.netease_lyrics_active() {
            match command {
                Command::Toggle => return self.execute(ui, Action::ToggleTranslation),
                Command::Translate
                | Command::Regenerate
                | Command::Remove
                | Command::FindLyrics => {
                    self.state.notice = "Lyrics provided by NetEase".into();
                    self.sync(ui);
                    return;
                }
                Command::Cancel | Command::SetTarget(_) => {}
            }
        }
        match command {
            Command::Translate => {
                self.lyrics.set_visible(true);
                self.lyrics_dirty = true;
                self.save_settings(ui);
                if self.current_translation_cached() {
                    self.state.notice = "Translation ready".into();
                    self.sync(ui);
                } else {
                    self.start_translation(ui);
                }
            }
            Command::Regenerate => {
                self.lyrics.set_visible(true);
                self.lyrics_dirty = true;
                self.save_settings(ui);
                self.start_translation(ui);
            }
            Command::Cancel => {
                let finding = self.lyrics.lookup_path().is_some();
                self.cancel_online_lyrics();
                self.lyrics.cancel_translation();
                self.state.notice = if finding {
                    "Online lyric search cancelled"
                } else {
                    "Translation cancellation requested"
                }
                .into();
                self.sync(ui);
            }
            Command::Toggle => {
                self.lyrics.toggle_visible();
                self.save_settings(ui);
                self.lyrics_dirty = true;
                self.sync(ui);
            }
            Command::Remove => {
                self.cancel_online_lyrics();
                self.state.notice = match self.remove_translation_for_current() {
                    Ok(()) => "Saving…".into(),
                    Err(error) => error,
                };
                self.sync(ui);
            }
            Command::SetTarget(target) => self.set_translation_target(ui, target),
            Command::FindLyrics => {
                if let Some(id) = self.state.current {
                    self.start_online_lyrics(ui, id, false);
                } else {
                    self.state.notice = "Choose a song first".into();
                    self.sync(ui);
                }
            }
        }
    }

    fn start_translation(&mut self, ui: &AppWindow) {
        if self.lyrics.translation_busy() {
            self.state.notice = "Translation is already running".into();
            self.sync(ui);
            return;
        }
        let Some(track) = self.state.current.and_then(|id| self.state.tracks.get(id)) else {
            self.state.notice = "Choose a song first".into();
            self.sync(ui);
            return;
        };
        if track.lyrics.is_empty() {
            self.start_online_lyrics(ui, self.state.current.unwrap(), true);
            return;
        }
        self.state.notice = match self
            .lyrics
            .start_translation(Some(track), self.settings.translation_target)
        {
            Ok(()) => "Generating translation…".into(),
            Err(error) => error,
        };
        self.sync(ui);
    }

    pub(super) fn poll_translation(&mut self, ui: &AppWindow) {
        let revision = self.lyrics.translation_cache_revision();
        let notice = self.lyrics.poll_translation(
            self.state.current.and_then(|id| self.state.tracks.get(id)),
            self.settings.translation_target,
        );
        if let Some(notice) = notice {
            self.state.notice = notice.into();
            if notice == "Translation removed" {
                self.save_settings(ui);
            }
        }
        if notice.is_some() || revision != self.lyrics.translation_cache_revision() {
            self.lyrics_dirty = true;
            self.sync(ui);
        }
    }

    #[cfg(test)]
    pub(super) fn apply_translation_result(
        &mut self,
        request: crate::translation::Request,
        result: Result<crate::translation::Translation, crate::translation::Error>,
    ) -> &'static str {
        let current = self.state.current.and_then(|id| self.state.tracks.get(id));
        self.lyrics
            .apply_translation_result(request, result, current, self.settings.translation_target)
            .or_else(|| {
                self.lyrics
                    .finish_translation_writes_for_test(current, self.settings.translation_target)
            })
            .expect("translation fixture completion")
    }

    fn set_translation_target(
        &mut self,
        ui: &AppWindow,
        target: crate::translation::TargetLanguage,
    ) {
        if let Some(path) = self
            .lyrics
            .change_target(self.settings.translation_target, target)
        {
            self.state
                .lyrics_lookup_status
                .insert(path, "Online lyric search cancelled".into());
            self.rows_dirty = true;
        }
        self.settings.translation_target = target;
        self.lyrics_dirty = true;
        self.save_settings(ui);
        self.sync(ui);
    }

    pub(super) fn remove_translation_for_current(&mut self) -> Result<(), String> {
        self.lyrics.remove_translation(
            self.state.current.and_then(|id| self.state.tracks.get(id)),
            self.settings.translation_target,
        )?;
        Ok(())
    }
}

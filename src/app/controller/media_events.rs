//! Drain engine events and system-media commands at the existing poll points.
//! The controller retains worker ownership and task scheduling.

use super::Controller;
use crate::{
    app::state::PlaybackOwner,
    audio::{PlaybackStatus, engine::AudioEvent},
    ui::AppWindow,
};
use slint::{ModelRc, VecModel};

impl Controller {
    pub(super) fn poll_audio_events(&mut self, ui: &AppWindow) {
        while let Ok(event) = self.engine.events.try_recv() {
            self.handle_audio_event(ui, event);
        }
    }

    pub(super) fn handle_audio_event(&mut self, ui: &AppWindow, event: AudioEvent) {
        if self.podcast_audio_event(&event) {
            return;
        }
        // Stop acknowledgements release a pending owner and must bypass event filtering.
        if let AudioEvent::Stopped { handoff } = event {
            self.finish_video_handoff(handoff);
            return;
        }
        let owner = self.state.playback_owner();
        if self.pending_media.is_some() || matches!(owner, PlaybackOwner::Video { .. }) {
            return;
        }
        let current = owner.music_id();
        match event {
            AudioEvent::Progress {
                id,
                status,
                position,
                observed_at,
            } if current == Some(id) => {
                if !self.state.paused && status == PlaybackStatus::Playing {
                    self.games.observe_audio(position, observed_at);
                }
                self.update_playback_session(id, status, position, observed_at);
                self.practice_progress(id, status, position, std::time::Instant::now());
                self.state.position = position;
                self.state.status = if self.state.paused {
                    PlaybackStatus::Paused
                } else {
                    status
                };
            }
            AudioEvent::Transitioned { from, to, token } if current == Some(from) => {
                if matches!(owner, PlaybackOwner::NetEase(_)) {
                    self.transition_netease(from, to, token);
                    return;
                }
                let Some(has_lyrics) = self.state.tracks.get(to).map(|t| !t.lyrics.is_empty())
                else {
                    return;
                };
                self.complete_playback_session();
                self.prefetched = None;
                // The source may have started just before repeat/shuffle/gain intent
                // changed. Worker generation filtering makes this authoritative.
                let position = self
                    .state
                    .gapless_successor()
                    .filter(|(_, next)| *next == to)
                    .map(|(position, _)| position)
                    .or_else(|| self.state.queue.order.iter().position(|id| *id == to));
                if let Some(position) = position {
                    self.state.queue.move_to(position);
                }
                self.state.current = Some(to);
                self.state.position = 0.0;
                self.state.status = if self.state.paused {
                    PlaybackStatus::Paused
                } else {
                    PlaybackStatus::Playing
                };
                self.state.lyrics_visible = has_lyrics;
                self.state.overlay_visible = self.state.lyrics_visible;
                self.last_track = None;
                self.lyrics_dirty = true;
                self.begin_playback_session(to);
                self.rows_dirty = true;
                self.schedule_gapless_prefetch();
            }
            AudioEvent::PrefetchFailed { id, token, .. }
                if matches!(owner, PlaybackOwner::NetEase(_)) =>
            {
                self.netease_decode_failed(id, token);
            }
            AudioEvent::PrefetchFailed { id, token, message }
                if self.prefetched.is_some_and(|(from, to, expected)| {
                    current == Some(from) && to == id && expected == token
                }) =>
            {
                if let Some((from, to, _)) = self.prefetched.take() {
                    self.failed_prefetch = Some((from, to));
                }
                self.state.notice = format!("Could not prepare next track: {message}");
            }
            AudioEvent::Finished(id) if current == Some(id) => {
                self.complete_playback_session();
                if self.practice.enabled() {
                    self.practice.cancel();
                    self.state.paused = true;
                    self.state.status = PlaybackStatus::Stopped;
                    self.state.position = self.state.duration();
                    return;
                }
                let effects = self.state.advance(false);
                self.effects(ui, effects);
            }
            AudioEvent::Error { id, message } if id.is_none() || id == current => {
                self.practice.cancel();
                self.finish_netease_report("exception");
                self.state.status = PlaybackStatus::Error;
                self.state.notice = format!("Playback error: {message}");
            }
            _ => {}
        }
    }

    fn owns_video(&self, generation: u64) -> bool {
        self.state.playback_owner() == PlaybackOwner::Video { generation }
    }

    pub(super) fn poll_video_events(&mut self, ui: &AppWindow) {
        while let Ok(event) = self.video_engine.events.try_recv() {
            match event {
                crate::video::engine::Event::MissingFile { generation, path }
                    if self.owns_video(generation) =>
                {
                    self.state.video_status = crate::video::Status::Error;
                    self.state.video_paused = true;
                    ui.set_video_frame(slint::Image::default());
                    self.video_tasks.remove_missing(path);
                }
                crate::video::engine::Event::SubtitleTracks { generation, tracks }
                    if self.owns_video(generation) =>
                {
                    self.subtitle_tracks = tracks;
                    ui.set_subtitle_choices(ModelRc::new(VecModel::from(self.subtitle_choices())));
                }
                crate::video::engine::Event::SubtitleError {
                    generation,
                    message,
                } if self.owns_video(generation) => {
                    self.state.notice = format!("Subtitle error: {message}");
                }
                crate::video::engine::Event::Stopped { handoff } => {
                    self.finish_music_handoff(handoff)
                }
                crate::video::engine::Event::Finished(generation)
                    if self.owns_video(generation) =>
                {
                    self.state.video_status = crate::video::Status::Finished;
                    self.state.video_paused = true;
                    self.state.video_position = self.state.duration();
                    self.state.video_overlay = true;
                }
                crate::video::engine::Event::Error {
                    generation,
                    message,
                } if self.owns_video(generation) => {
                    self.state.video_status = crate::video::Status::Error;
                    self.state.video_paused = true;
                    self.state.notice = format!("Playback error: {message}");
                    ui.set_video_frame(slint::Image::default());
                }
                _ => {}
            }
        }
        if let Some(progress) = self.video_engine.take_progress()
            && self.pending_media.is_none()
            && self.owns_video(progress.generation)
        {
            self.state.video_position = progress.position;
            self.state.video_status = match progress.status {
                crate::video::Status::Playing | crate::video::Status::Paused
                    if self.state.video_paused =>
                {
                    crate::video::Status::Paused
                }
                status => status,
            };
        }
    }

    pub(super) fn poll_media_commands(&mut self, ui: &AppWindow) {
        while let Some(command) = self.media.poll_command() {
            self.handle_media_command(ui, command);
        }
    }
}

#[cfg(test)]
#[path = "media_events_tests.rs"]
mod tests;

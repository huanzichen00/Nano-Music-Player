//! Only the audio worker's first-sample event changes the displayed track.
//! Network replies can arrive in any order, including after that event.
use super::*;

pub(super) struct Next {
    from: usize,
    to: usize,
    song_id: u64,
    uid: Option<u64>,
    pub(super) request: u64,
    file: Option<tempfile::NamedTempFile>,
    bitrate_kbps: u32,
    metadata: Vec<Event>,
    appended: Option<u64>,
    started: bool,
}

impl Controller {
    pub(in crate::app::controller) fn schedule_netease_next(&mut self, from: usize) {
        if self.netease.file.is_none()
            || self.state.netease.account_busy
            || self.state.queue.current() != Some(from)
        {
            self.cancel_netease_next();
            return;
        }
        let Some((_, to)) = self.state.queue.next_slot(self.state.repeat, false, |id| {
            self.state.netease.song(id).is_some()
        }) else {
            self.cancel_netease_next();
            return;
        };
        if self
            .netease
            .next
            .as_ref()
            .is_some_and(|n| (n.from, n.to) != (from, to) || n.uid != self.state.netease.uid)
        {
            self.cancel_netease_next();
        }
        if self.failed_prefetch == Some((from, to)) {
            return;
        }
        if self.netease.next.is_none() {
            let Some(service) = &self.netease.service else {
                return;
            };
            let song = self.state.netease.song(to).unwrap();
            let request = if from == to {
                // Repeat one can reopen the current seekable file.
                let Some(request) = self.netease.media else {
                    return;
                };
                request
            } else {
                self.netease.serial += 1;
                if service.prefetch(self.netease.serial, song).is_err() {
                    self.failed_prefetch = Some((from, to));
                    return;
                }
                self.netease.serial
            };
            self.netease.next = Some(Next {
                from,
                to,
                song_id: song.id,
                uid: self.state.netease.uid,
                request,
                file: None,
                bitrate_kbps: 0,
                metadata: Vec::new(),
                appended: None,
                started: false,
            });
        }
        let next = self.netease.next.as_ref().unwrap();
        if next.appended.is_some() {
            return;
        }
        let file = if from == to {
            &self.netease.file
        } else {
            &next.file
        };
        let Some(file) = file else { return };
        self.prefetch_token = self.prefetch_token.wrapping_add(1);
        let token = self.prefetch_token;
        if self
            .engine
            .send(AudioCommand::AppendNext {
                id: to,
                token,
                path: file.path().to_owned(),
                gain: self.gain_config(),
            })
            .is_ok()
        {
            self.netease.next.as_mut().unwrap().appended = Some(token);
        } else {
            self.fail_netease_next();
        }
    }

    // Cancel before seeking, preserving the buffered file for re-append.
    // A callback that won the race already owns the file, even if its
    // Transitioned event has not reached the controller yet.
    pub(in crate::app::controller) fn unqueue_netease_next(&mut self) {
        if let Some(next) = &mut self.netease.next
            && !next.started
            && let Some(token) = next.appended
        {
            let _ = self.engine.send(AudioCommand::CancelPrefetch { token });
            next.started = self.engine.prefetch_started(token);
            if !next.started {
                next.appended = None;
            }
        }
    }

    pub(in crate::app::controller) fn cancel_netease_next(&mut self) {
        self.unqueue_netease_next();
        if let Some(next) = self.netease.next.take_if(|n| !n.started)
            && let Some(service) = &self.netease.service
        {
            service.cancel_prefetch(next.request);
        }
    }

    pub(super) fn can_remove_netease_slot(&mut self, id: usize) -> bool {
        if self.netease.next.as_ref().is_some_and(|next| next.to == id) {
            self.cancel_netease_next();
            // The protected current slot may already be the successor.
            return self.netease.next.is_none();
        }
        true
    }

    fn fail_netease_next(&mut self) {
        if let Some(next) = &self.netease.next {
            self.failed_prefetch = Some((next.from, next.to));
            self.cancel_netease_next();
        }
    }

    pub(super) fn netease_next_event(&mut self, event: Event) {
        let next = self.netease.next.as_mut().unwrap();
        match event {
            Event::Audio(file, bitrate_kbps) => {
                next.bitrate_kbps = bitrate_kbps;
                next.file = Some(file);
            }
            Event::Lyrics { .. } | Event::Artwork(_) => next.metadata.push(event),
            Event::Failed(_) | Event::Result(_) => self.fail_netease_next(),
        }
    }

    pub(in crate::app::controller) fn netease_decode_failed(&mut self, id: usize, token: u64) {
        if self
            .netease
            .next
            .as_ref()
            .is_some_and(|n| n.to == id && n.appended == Some(token))
        {
            self.fail_netease_next();
        }
    }

    // Manual skips and natural EOF on a slow connection can reuse a request
    // already in flight. Slot IDs are recycled when a new queue replaces it.
    pub(super) fn take_netease_next(&mut self, id: usize, song_id: u64) -> Option<Next> {
        self.netease.next.take_if(|n| {
            n.to == id && n.song_id == song_id && n.uid == self.state.netease.uid && n.from != n.to
        })
    }

    pub(super) fn adopt_netease_next(&mut self, next: Next, playing: bool) {
        if let Some(service) = &self.netease.service {
            service.promote_prefetch(next.request);
        }
        self.netease.media = Some(next.request);
        self.netease.file = None;
        self.netease.bitrate_kbps = next.bitrate_kbps;
        for event in next.metadata {
            self.netease_media(event);
        }
        if playing {
            self.netease.file = next.file;
        } else if let Some(file) = next.file {
            self.netease_media(Event::Audio(file, next.bitrate_kbps));
        }
    }

    pub(in crate::app::controller) fn transition_netease(
        &mut self,
        from: usize,
        to: usize,
        token: u64,
    ) {
        let Some(next) = self
            .netease
            .next
            .take_if(|n| n.from == from && n.to == to && n.appended == Some(token))
        else {
            return;
        };
        self.complete_playback_session();
        self.failed_prefetch = None;
        if let Some(slot) = self.state.queue.order.iter().position(|&id| id == to) {
            self.state.queue.move_to(slot);
        }
        if from != to {
            self.state.select_netease_track(to);
            self.artwork.clear();
            self.adopt_netease_next(next, true);
        }
        self.state.position = 0.0;
        self.state.status = if self.state.paused {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Playing
        };
        self.media_marker = None;
        self.last_track = None;
        self.lyrics_dirty = true;
        self.rows_dirty = true;
        self.begin_playback_session(to);
        if self.state.queue.position + 3 >= self.state.queue.order.len() {
            self.refill_fm();
        }
        self.schedule_gapless_prefetch();
    }
}

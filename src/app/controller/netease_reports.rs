//! Keep cloud listens out of the local library database. Each load owns a
//! snapshot, since the reducer may replace the queue before releasing the sink.
use super::*;
use crate::{library::statistics::ListeningSession, netease::SongSource};

#[derive(Default)]
pub(super) struct Reports {
    current: Option<Listen>,
    pending: Option<Request>,
    end_token: Option<u64>,
}

struct Listen {
    slot: usize,
    uid: u64,
    id: u64,
    source: Option<SongSource>,
    clock: ListeningSession,
    started: bool,
}

impl Listen {
    fn request(&self, phase: &'static str, seconds: u64) -> Request {
        let (source, source_id) = match self.source {
            Some(SongSource::Playlist(id)) => ("list", id),
            Some(SongSource::Album(id)) => ("album", id),
            Some(SongSource::Daily) => ("dailySongRecommend", 0),
            Some(SongSource::Fm) => ("userfm", 0),
            None => ("", 0),
        };
        Request::Report {
            uid: self.uid,
            id: self.id,
            phase,
            seconds,
            source,
            source_id,
        }
    }
}

impl Reports {
    pub(super) fn clear(&mut self) {
        self.current = None;
        self.pending = None;
    }

    pub(super) fn acknowledge(&mut self, token: u64) -> bool {
        if self.end_token != Some(token) {
            return false;
        }
        self.end_token = None;
        true
    }
}

impl NetEase {
    pub(in crate::app::controller) fn report_clock(&mut self) -> Option<&mut ListeningSession> {
        self.reports
            .current
            .as_mut()
            .map(|listen| &mut listen.clock)
    }
}

impl Controller {
    fn reporting_uid(&self) -> Option<u64> {
        let n = &self.state.netease;
        n.uid.filter(|&uid| {
            uid != 0 && n.user.is_some() && !n.account_busy && self.state.netease_reporting
        })
    }

    pub(in crate::app::controller) fn begin_netease_report(&mut self, slot: usize) {
        self.flush_netease_report();
        let (Some(uid), Some(song), Some(track)) = (
            self.reporting_uid(),
            self.state.netease.song(slot),
            self.state.netease.playing.as_ref(),
        ) else {
            return;
        };
        let mut clock =
            ListeningSession::new(track.path.clone(), Some(Duration::from_millis(song.ms)));
        clock.set_paused(self.listening_clock.elapsed(), self.state.paused);
        self.netease.reports.current = Some(Listen {
            slot,
            uid,
            id: song.id,
            source: song.source,
            clock,
            started: false,
        });
    }

    pub(in crate::app::controller) fn observe_netease_report(
        &mut self,
        slot: usize,
        status: PlaybackStatus,
        position: f64,
        observed_at: Instant,
    ) {
        let uid = self.reporting_uid();
        let Some(listen) = &mut self.netease.reports.current else {
            return;
        };
        if listen.slot != slot || uid != Some(listen.uid) {
            return;
        }
        listen.clock.observe(
            observed_at.saturating_duration_since(self.listening_clock),
            Duration::from_secs_f64(position),
            status == PlaybackStatus::Playing && !self.state.paused,
        );
        // Avoid reporting a load, seek or instant skip as a play.
        if !listen.started && listen.clock.listened().as_secs() > 0 {
            listen.started = true;
            let request = listen.request("start", 0);
            let _ = self.netease.send(request);
        }
    }

    pub(in crate::app::controller) fn finish_netease_report(&mut self, phase: &'static str) {
        if let Some(listen) = self.netease.reports.current.take()
            && listen.started
            && self.reporting_uid() == Some(listen.uid)
        {
            // Queue the next URL first. The SDK uses a single authenticated pipe.
            self.netease.reports.pending =
                Some(listen.request(phase, listen.clock.listened().as_secs()));
        }
    }

    pub(super) fn flush_netease_report(&mut self) {
        if let Some(request @ Request::Report { uid, .. }) = self.netease.reports.pending.take()
            && self.reporting_uid() == Some(uid)
        {
            self.netease.reports.end_token = self.netease.send(request).ok();
        }
    }

    pub(in crate::app) fn shutdown_netease_reports(&mut self) {
        self.finish_netease_report("interrupt");
        self.flush_netease_report();
        if let Some(token) = self.netease.reports.end_token.take()
            && let Some(service) = &self.netease.service
        {
            service.wait_for_report(token);
        }
    }
}

//! Keep cloud listens out of the local library database. Each load owns a
//! snapshot, since the reducer may replace the queue before releasing the sink.
use super::*;
use crate::{library::statistics::ListeningSession, netease::SongSource};

#[derive(Default)]
pub(super) struct Reports {
    current: Option<Listen>,
    pending: Option<Request>,
    in_flight: std::collections::BTreeMap<u64, (u64, &'static str)>,
}

struct Listen {
    slot: usize,
    uid: u64,
    id: u64,
    source: Option<SongSource>,
    clock: ListeningSession,
    started_ms: Option<i64>,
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
            started_ms: self.started_ms.expect("only started listens are reported"),
            event_ms: chrono::Utc::now().timestamp_millis(),
            source,
            source_id,
        }
    }
}

impl Reports {
    pub(super) fn clear(&mut self) {
        self.current = None;
        self.pending = None;
        self.in_flight.clear();
    }
}

impl NetEase {
    fn send_report(&mut self, request: Request) {
        let Request::Report { uid, phase, .. } = request else {
            unreachable!()
        };
        if let Ok(token) = self.send(request) {
            self.reports.in_flight.insert(token, (uid, phase));
        } else {
            record_report(phase, "unavailable");
        }
    }

    pub(in crate::app::controller) fn report_clock(&mut self) -> Option<&mut ListeningSession> {
        self.reports
            .current
            .as_mut()
            .map(|listen| &mut listen.clock)
    }
}

fn record_report(phase: &str, result: &str) {
    crate::shared::diagnostics::record(
        "netease_report",
        serde_json::json!({"phase": phase, "result": result}),
    );
}

impl Controller {
    pub(super) fn handle_report(&mut self, token: u64, event: &Event) -> bool {
        let Some((uid, phase)) = self.netease.reports.in_flight.remove(&token) else {
            return false;
        };
        let result = match event {
            Event::Result(Reply::Reported { reported: true }) => "accepted",
            Event::Failed("Sign in again") => "login",
            Event::Failed(_) => "failed",
            _ => "unexpected",
        };
        record_report(phase, result);
        if result == "accepted" && self.reporting_uid() == Some(uid) {
            self.state.navigation.invalidate_cloud_page(Page::Recent);
            if phase != "start" {
                for weekly in [true, false] {
                    self.state
                        .navigation
                        .invalidate_cloud_page(Page::Ranking { weekly });
                }
            }
        }
        true
    }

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
            // Search, recent and artist results lack a playlist context.
            source: song
                .source
                .or_else(|| (song.album_id != 0).then_some(SongSource::Album(song.album_id))),
            clock,
            started_ms: None,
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
        if listen.started_ms.is_none() && listen.clock.listened().as_secs() > 0 {
            listen.started_ms = Some(
                chrono::Utc::now().timestamp_millis()
                    - listen.clock.listened().as_millis() as i64
                    - observed_at.elapsed().as_millis() as i64,
            );
            let request = listen.request("start", 0);
            self.netease.send_report(request);
        }
    }

    pub(in crate::app::controller) fn finish_netease_report(&mut self, phase: &'static str) {
        if let Some(listen) = self.netease.reports.current.take()
            && listen.started_ms.is_some()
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
            self.netease.send_report(request);
        }
    }

    pub(in crate::app) fn shutdown_netease_reports(&mut self) {
        self.finish_netease_report("interrupt");
        self.flush_netease_report();
        // The helper processes requests serially, so the newest reply covers older ones.
        if let Some((token, _)) = self.netease.reports.in_flight.pop_last()
            && let Some(service) = &self.netease.service
        {
            service.wait_for_report(token);
        }
    }
}

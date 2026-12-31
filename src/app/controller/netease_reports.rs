//! Keep cloud listens out of the local library database. Each load owns a
//! snapshot, since the reducer may replace the queue before releasing the sink.
use super::*;
use crate::app::netease_state::{UploadHistory, UploadOutcome};
use crate::{library::statistics::ListeningSession, netease::SongSource};

#[derive(Default)]
pub(super) struct Reports {
    current: Option<Listen>,
    pending: Option<Request>,
    in_flight: std::collections::BTreeMap<u64, Receipt>,
    history: HistoryCheck,
}

struct Receipt {
    uid: u64,
    phase: &'static str,
    id: u64,
    started_ms: i64,
}

#[derive(Default)]
struct HistoryCheck {
    uid: u64,
    last_seen: std::collections::HashMap<u64, i64>,
    checks: std::collections::VecDeque<PlayCheck>,
}

struct PlayCheck {
    id: u64,
    start: i64,
    baseline: i64,
    matched: bool,
}

impl HistoryCheck {
    fn for_account(&mut self, uid: u64) -> &mut Self {
        if self.uid != uid {
            *self = Self {
                uid,
                ..Default::default()
            };
        }
        self
    }

    fn expect_play(&mut self, id: u64, started_ms: i64) {
        // Recently Played exposes one latest timestamp per song.
        // A late end reply must not reset a match observed after start.
        if self
            .checks
            .iter()
            .any(|c| c.id == id && c.start >= started_ms)
        {
            return;
        }
        self.checks.retain(|c| c.id != id);
        self.checks.push_back(PlayCheck {
            id,
            start: started_ms,
            matched: false,
            baseline: self.last_seen.get(&id).copied().unwrap_or_default(),
        });
        if self.checks.len() > 32 {
            self.checks.pop_front();
        }
    }

    fn observe(&mut self, times: &[(u64, i64)]) -> (usize, usize) {
        let mut latest = std::collections::HashMap::<u64, i64>::new();
        for &(id, time) in times {
            let entry = latest.entry(id).or_default();
            *entry = (*entry).max(time);
        }
        let mut matched = 0;
        let mut pending = 0;
        for check in self.checks.iter_mut().filter(|check| !check.matched) {
            let played = latest.get(&check.id).copied().unwrap_or_default();
            if played >= check.start && played > check.baseline {
                check.matched = true;
                matched += 1;
            } else {
                pending += 1;
            }
        }
        self.last_seen = latest;
        (matched, pending)
    }
}

struct Listen {
    slot: usize,
    uid: u64,
    id: u64,
    source: Option<SongSource>,
    duration_ms: u64,
    bitrate_kbps: u32,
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
        let started_ms = self.started_ms.expect("only started listens are reported");
        Request::Report {
            source,
            event_ms: if phase == "start" {
                started_ms
            } else {
                chrono::Utc::now().timestamp_millis()
            },
            duration_ms: self.duration_ms,
            bitrate_kbps: self.bitrate_kbps,
            source_id,
            version: env!("CARGO_PKG_VERSION"),
            uid: self.uid,
            id: self.id,
            phase,
            seconds,
            started_ms,
        }
    }
}

impl Reports {
    pub(super) fn clear(&mut self) {
        self.current = None;
        self.pending = None;
        self.in_flight.clear();
        self.history = HistoryCheck::default();
    }
}

impl Controller {
    fn send_report(&mut self, request: Request) {
        let Request::Report {
            uid,
            phase,
            id,
            started_ms,
            ..
        } = request
        else {
            unreachable!()
        };
        if let Ok(token) = self.netease.send(request) {
            self.netease.reports.in_flight.insert(
                token,
                Receipt {
                    uid,
                    phase,
                    id,
                    started_ms,
                },
            );
        } else {
            self.record_report(phase, "unavailable", None, None);
        }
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
    fn record_report(
        &mut self,
        phase: &'static str,
        result: &'static str,
        reason: Option<&crate::netease::ReportFailure>,
        code: Option<i32>,
    ) {
        let mut fields = serde_json::json!({"phase": phase, "result": result});
        let mut details = format!("{phase} · {result}");
        if let Some(reason) = reason {
            fields["reason"] = serde_json::json!(reason);
            if let Some(label) = fields["reason"].as_str() {
                details.push_str(&format!(" · {label}"));
            }
        }
        if let Some(code) = code {
            fields["code"] = code.into();
            details.push_str(&format!(" · {code}"));
        }
        crate::shared::diagnostics::record("netease_report", fields);
        self.state.netease.latest_upload = Some(UploadOutcome {
            details,
            history: UploadHistory::Unavailable,
        });
        self.rows_dirty |= self.state.navigation.current().screen == Screen::NetEase(Page::Home);
    }

    fn refresh_upload_history(&mut self) {
        let Some(upload) = &mut self.state.netease.latest_upload else {
            return;
        };
        if let UploadHistory::Pending { song, start } = upload.history
            && self
                .netease
                .reports
                .history
                .checks
                .iter()
                .any(|check| check.matched && check.id == song && check.start == start)
        {
            upload.history = UploadHistory::Matched;
            self.rows_dirty |=
                self.state.navigation.current().screen == Screen::NetEase(Page::Home);
        }
    }

    pub(super) fn handle_report(&mut self, token: u64, event: &Event) -> bool {
        let Some(Receipt {
            uid,
            phase,
            id,
            started_ms,
        }) = self.netease.reports.in_flight.remove(&token)
        else {
            return false;
        };
        if self.reporting_uid() != Some(uid) {
            return true;
        }
        let (result, reason, code) = match event {
            Event::Result(Reply::Reported {
                reported: true,
                code,
            }) => ("accepted", None, *code),
            Event::Result(Reply::ReportFailed {
                report_failure,
                code,
            }) => ("failed", Some(report_failure), *code),
            Event::Failed("Sign in again") => ("login", None, None),
            Event::Failed(_) => ("failed", None, None),
            _ => ("unexpected", None, None),
        };
        self.record_report(phase, result, reason, code);
        if result == "accepted" {
            self.state.navigation.invalidate_cloud_page(Page::Recent);
            self.netease
                .reports
                .history
                .for_account(uid)
                .expect_play(id, started_ms);
            if let Some(upload) = &mut self.state.netease.latest_upload {
                upload.history = UploadHistory::Pending {
                    song: id,
                    start: started_ms,
                };
                self.refresh_upload_history();
            }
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

    pub(super) fn observe_recent(&mut self, times: &[(u64, i64)]) {
        if let Some(uid) = self.reporting_uid() {
            let (matched, pending) = self.netease.reports.history.for_account(uid).observe(times);
            self.refresh_upload_history();
            if matched + pending > 0 {
                crate::shared::diagnostics::record(
                    "netease_history_check",
                    serde_json::json!({"matched":matched,"pending":pending}),
                );
            }
        }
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
            duration_ms: song.ms,
            bitrate_kbps: self.netease.bitrate_kbps,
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
            self.send_report(request);
        }
    }

    pub(in crate::app::controller) fn finish_netease_report(&mut self, phase: &'static str) {
        if let Some(listen) = self.netease.reports.current.take()
            && listen.started_ms.is_some()
            && self.reporting_uid() == Some(listen.uid)
        {
            // Queue the next URL first. The SDK uses a single authenticated pipe.
            self.netease.reports.pending =
                Some(listen.request(phase, listen.clock.listened().as_secs_f64().round() as u64));
        }
    }

    pub(super) fn flush_netease_report(&mut self) {
        if let Some(request @ Request::Report { uid, .. }) = self.netease.reports.pending.take()
            && self.reporting_uid() == Some(uid)
        {
            self.send_report(request);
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_failures_only_accept_known_categories() {
        let reply: Reply =
            serde_json::from_str(r#"{"report_failure":"service","code":401}"#).unwrap();
        assert!(matches!(
            reply,
            Reply::ReportFailed {
                report_failure: crate::netease::ReportFailure::Service,
                code: Some(401)
            }
        ));
        assert!(serde_json::from_str::<Reply>(r#"{"report_failure":"private"}"#).is_err());
    }

    #[test]
    fn recent_requires_a_new_timestamp_for_the_right_song_and_account() {
        let mut check = HistoryCheck::default();
        check.for_account(7).observe(&[(1, 500)]);
        check.expect_play(1, 500);
        check.expect_play(2, 600);
        assert_eq!(check.observe(&[(1, 500), (2, 599), (3, 700)]), (0, 2));
        assert_eq!(check.observe(&[(1, 700), (1, 500), (2, 599)]), (1, 1));
        check.expect_play(1, 500);
        assert_eq!(check.observe(&[(1, 700)]), (0, 1));
        assert_eq!(check.for_account(8).observe(&[(2, 900)]), (0, 0));
    }

    #[test]
    fn recent_reply_preserves_time_without_changing_song_order() {
        let reply: Reply =
            serde_json::from_str(r#"{"songs":[],"more":false,"play_times":[[23,1700000000123]]}"#)
                .unwrap();
        let Reply::Recent { play_times, .. } = reply else {
            panic!()
        };
        assert_eq!(play_times, [(23, 1700000000123)]);
    }
}

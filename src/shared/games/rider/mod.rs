mod aerial;
mod chart;
mod demo;
mod lyrics;
mod scene;
mod timing;
use super::*;
use crate::audio::PlaybackStatus;
use chart::Beat;
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Phase {
    Idle,
    Loading,
    Running,
    Failed,
    Finished,
}

const HERO: f32 = 48.;
const SPEED: f32 = 136.;

#[derive(Default)]
struct Relay {
    celebrate_until: f32,
    flawless: bool,
    hits: i32,
    perfect: i32,
    rounds: i32,
}

impl Relay {
    fn reset(&mut self) {
        self.hits = 0;
        self.perfect = 0;
    }

    fn hit(&mut self, perfect: bool, time: f32) -> Option<(&'static str, i32)> {
        self.hits += 1;
        self.perfect += i32::from(perfect);
        if self.hits < 4 {
            return None;
        }
        self.rounds += 1;
        self.celebrate_until = time + 0.48;
        self.flawless = self.perfect == 4;
        let reward = if self.flawless {
            ("Perfect relay!", 200)
        } else {
            ("Relay!", 100)
        };
        self.reset();
        Some(reward)
    }
}

const STAR_WINDOW: f32 = 0.085;
const HIT_WINDOW: f32 = 0.16;

pub(super) struct Rider {
    demo: demo::Demo,
    flight: aerial::Flight,
    dense: bool,
    relay: Relay,
    path: Option<PathBuf>,
    pending: Option<Receiver<chart::Section>>,
    covered: f32,
    phase: Phase,
    scroll: lyrics::Scroll,
    timing: timing::Timing,
    paused: bool,
    ended_at: Option<Instant>,
    beats: Vec<Beat>,
    title: String,
    theme: usize,
    duration: f32,
    start: f32,
    time: f32,
    sample: f32,
    observed: Option<(f32, Instant)>,
    y: f32,
    vy: f32,
    held: bool,
    jump_at: Option<f32>,
    released_at: Option<f32>,
    releases: i32,
    held_for: f32,
    feedback: &'static str,
    points: i32,
    attempts: i32,
    hits: i32,
    perfect: i32,
    best_combo: i32,
    flash: f32,
    combo: i32,
    score: i32,
    active_head: Option<Beat>,
    collected: Option<f32>,
    stars: i32,
    charge: i32,
    double_left: i32,
    fever_end: Option<f32>,
}

fn theme(track: &Track) -> usize {
    let genre = track.genre.to_lowercase();
    for (index, tags) in [
        ["electr", "dance", "pop"],
        ["latin", "reggae", "folk"],
        ["piano", "classical", "jazz"],
        ["ambient", "space", "post-rock"],
    ]
    .iter()
    .enumerate()
    {
        if tags.iter().any(|s| genre.contains(s)) {
            return index;
        }
    }
    track.title.bytes().fold(0usize, |sum, b| sum + b as usize) % 4
}

impl Rider {
    pub fn new(ctx: &Context, offset_ms: i32, dense: bool) -> Self {
        let mut game = Self {
            relay: Relay::default(),
            demo: Default::default(),
            flight: Default::default(),
            dense,
            path: None,
            pending: None,
            beats: vec![],
            title: String::new(),
            theme: 0,
            duration: 60.,
            start: 1.3,
            time: 0.,
            sample: 0.,
            observed: None,
            y: 0.,
            vy: 0.,
            held: false,
            jump_at: None,
            released_at: None,
            releases: 0,
            held_for: 0.,
            feedback: "",
            points: 0,
            attempts: 0,
            hits: 0,
            perfect: 0,
            best_combo: 0,
            flash: 0.,
            combo: 0,
            score: 0,
            active_head: None,
            collected: None,
            stars: 0,
            charge: 0,
            double_left: 0,
            fever_end: None,
            phase: Phase::Idle,
            scroll: Default::default(),
            timing: timing::Timing::new(offset_ms),
            covered: 0.,
            paused: false,
            ended_at: None,
        };
        if let Some(track) = ctx
            .current
            .filter(|_| !ctx.other_media && ctx.status != PlaybackStatus::Stopped)
        {
            game.path = Some(track.path.clone());
            game.title = if track.artist.is_empty() {
                track.title.clone()
            } else {
                format!("{} · {}", track.title, track.artist)
            };
            game.theme = theme(track);
            game.duration = if track.duration > 0. {
                track.duration as f32
            } else {
                f32::INFINITY
            };
            game.time = ctx.position;
            game.sample = ctx.position;
            game.paused = !ctx.playing;
            game.phase = Phase::Loading;
            game.load(ctx);
        }
        game
    }
    pub(super) fn used_demo(&self) -> bool {
        self.demo.used
    }

    fn restart(&mut self, ctx: &Context) {
        let demo = self.demo.enabled;
        *self = Self::new(ctx, self.timing.ms, self.dense);
        self.set_demo(demo);
    }

    pub fn finished(&self) -> bool {
        self.phase == Phase::Finished
    }
    fn load(&mut self, ctx: &Context) {
        if ctx.status == PlaybackStatus::Error {
            self.phase = Phase::Failed;
            return;
        }
        if self.pending.is_none() && self.covered == 0. {
            let Some(file) = ctx.audio_path else {
                return;
            };
            let file = file.to_path_buf();
            let position = ctx.position;
            let (tx, rx) = mpsc::sync_channel(1);
            self.pending = Some(rx);
            std::thread::spawn(move || {
                chart::analyze(&file, position, tx);
            });
        }
        while self.pending.is_some() && self.covered < ctx.position + 12. {
            match self.pending.as_ref().unwrap().try_recv() {
                Ok(section) => {
                    self.covered = section.until;
                    let appended_at = self.beats.len();
                    self.beats.extend(section.beats);
                    chart::link(&mut self.beats, appended_at);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    if self.covered == 0. || self.covered + 0.25 < ctx.position {
                        self.phase = Phase::Failed;
                    } else if !self.duration.is_finite() {
                        self.duration = self.covered;
                    }
                    break;
                }
            }
        }
        if self.phase == Phase::Loading && self.pending.is_none() && self.covered <= ctx.position {
            self.phase = Phase::Failed;
        }
        if self.phase == Phase::Loading
            && self.covered > ctx.position
            && ctx.status != PlaybackStatus::Loading
        {
            self.time = ctx.position;
            self.sample = ctx.position;
            self.observed = None;
            self.start = self.time + 1.3;
            self.sync_ground();
            self.phase = Phase::Running;
        }
    }
    fn practice(&mut self) {
        self.phase = Phase::Running;
        self.path = None;
        self.time = 0.;
        self.duration = 60.;
        self.start = 1.3;
        // Introduce taps first, then holds and closer pairs.
        self.beats = (0..10)
            .flat_map(|bar| {
                let pattern: &[(f32, i32)] = match bar {
                    0 => &[(1.5, 20), (3., 28), (4.5, 32)],
                    1 | 2 => &[(0., 65), (1.5, 24), (3., 65), (4.5, 24)],
                    _ if bar % 2 == 0 => &[(0., 28), (0.75, 22), (2., 65), (3.5, 25), (4.25, 32)],
                    _ => &[(0., 65), (1.25, 24), (2., 32), (3., 65), (4.5, 65)],
                };
                pattern.iter().map(move |&(offset, height)| Beat {
                    time: bar as f32 * 6. + offset,
                    release: (height == 65 && bar >= 2).then_some(
                        bar as f32 * 6. + offset + if offset == 0. { 0.24 } else { 0.29 },
                    ),
                    star: (bar >= 2 && (offset == 0. || offset == 3.)).then_some(
                        bar as f32 * 6. + offset + if height == 65 { 0.5 } else { 0.375 },
                    ),
                    height,
                    period: None,
                    terrain: Default::default(),
                    surge: bar == 5 || bar == 8,
                    extra: [None; 8],
                    power: if height == 65 { 1. } else { 0.7 },
                })
            })
            .collect();
        chart::link(&mut self.beats, 0);
    }
    // Five perfect hits or bonus stars double the next five wall scores.
    fn energize(&mut self) {
        if self.double_left > 0 {
            return;
        }
        self.charge += 1;
        if self.charge == 5 {
            self.double_left = 5;
            let now = self.time - self.timing.ms as f32 / 1000.;
            chart::fever(&mut self.beats, now, self.double_left);
            self.charge = 0;
        }
    }
    fn jump(&mut self) {
        if self.held {
            return;
        }
        // A run can straddle landing. Tapping a star never launches the
        // next jump, and a repeated press cannot collect it twice.
        if let Some(head) = self.active_head
            && let Some(at) = head
                .stars(self.dense)
                .filter(|at| (self.time - at).abs() <= STAR_WINDOW)
                .min_by(|a, b| (self.time - a).abs().total_cmp(&(self.time - b).abs()))
        {
            if self.collected.is_none_or(|last| at > last) {
                self.collected = Some(at);
                self.stars += 1;
                self.points = 75;
                self.score += self.points;
                self.feedback = "Star!";
                self.perform(head, at);
                self.flash = self.time + 0.48;
                self.energize();
            }
            return;
        }
        if self.y == 0. && self.vy == 0. {
            // A fast second tap can precede wall contact. Arm the run
            // at the head press so those notes already accept input.
            let ms = self.timing.ms;
            let from = self
                .beats
                .partition_point(|b| b.time < self.time - ms as f32 / 1000. - HIT_WINDOW);
            let head = self.beats[from..]
                .iter()
                .map(|b| b.delayed(ms))
                .take_while(|b| b.time <= self.time + HIT_WINDOW)
                .find(|b| b.height > 0 && b.time >= self.start);
            // A mistimed tap on a run after landing should not launch a
            // stray jump. Always give an actual head in range priority.
            if self.dense && head.is_none() {
                let now = self.time - ms as f32 / 1000.;
                let first = self.beats.partition_point(|b| b.time < now - 1.6);
                if self.beats[first..from]
                    .iter()
                    .any(|b| b.height > 0 && b.stars(true).any(|at| (at - now).abs() <= HIT_WINDOW))
                {
                    return;
                }
            }
            if let Some(b) = head {
                self.flight.ground = b.terrain.base;
            }
            self.active_head = head;
            self.held = true;
            self.jump_at = Some(self.time);
            self.demo.automatic_head = self.demo.enabled;
            self.released_at = None;
            self.held_for = 0.;
            self.vy = 417.;
        }
    }
    fn release(&mut self) {
        self.demo.release_at = None;
        if self.held {
            self.released_at = Some(self.time);
            self.held = false;
        }
    }
    fn judge(&mut self, beat: Beat) {
        self.attempts += 1;
        let doubled = self.double_left > 0;
        if doubled {
            self.double_left -= 1;
            if self.double_left == 0 {
                self.fever_end = Some(self.time);
            }
        }
        self.active_head = None;
        let offset = self.jump_at.take().map(|t| t - beat.time);
        self.timing
            .record(offset.filter(|_| !self.demo.automatic_head));
        self.demo.automatic_head = false;
        let miss = match offset {
            None => Some("Miss"),
            Some(d) if d < -HIT_WINDOW => Some("Too early"),
            Some(d) if d > HIT_WINDOW => Some("Too late"),
            _ if beat.long() && self.held_for < 0.16 => Some("Hold longer"),
            _ if self.y < beat.height as f32 => Some("Miss"),
            _ => None,
        };
        self.flash = self.time + 0.48;
        if let Some(reason) = miss {
            self.combo = 0;
            self.relay.reset();
            self.feedback = reason;
            self.points = 0;
        } else {
            self.active_head = Some(beat);
            self.hits += 1;
            self.combo += 1;
            self.best_combo = self.best_combo.max(self.combo);
            let perfect =
                offset.is_some_and(|d| d.abs() <= 0.07) && (beat.long() || self.held_for < 0.20);
            self.perfect += i32::from(perfect);
            self.feedback = if perfect { "Perfect" } else { "Good" };
            self.points = (if perfect { 100 } else { 50 }) + 5 * self.combo.min(20);
            if let (Some(target), Some(actual)) = (beat.release, self.released_at)
                && (actual - target).abs() <= 0.055
            {
                self.releases += 1;
                self.points += 50;
                self.feedback = "Clean release";
            }
            if let Some((message, bonus)) = self.relay.hit(perfect, self.time) {
                self.feedback = message;
                self.points += bonus;
            }
            if doubled {
                self.points *= 2;
            } else if perfect {
                self.energize();
            }
            self.score += self.points;
        }
        // Crossing the wall changes the collision plane, not world height.
        if self.y > 0. {
            self.y = (self.y + (self.flight.ground - beat.terrain.landing) as f32).max(0.);
            if self.y == 0. {
                self.land();
            }
        }
        self.flight.ground = beat.terrain.landing;
    }
    fn sync_ground(&mut self) {
        let now = self.time - self.timing.ms as f32 / 1000.;
        let end = self.beats.partition_point(|b| b.time <= now);
        self.flight.ground = self.beats[..end]
            .iter()
            .rev()
            .find(|b| b.height > 0 && b.contact() <= now)
            .map_or(0, |b| b.terrain.landing);
    }

    fn advance(&mut self, target: f32) {
        // A player cannot answer cues hidden during a stall. Demo can
        // replay them, and tick handles explicit seeks before we get here.
        if !self.demo.enabled && target - self.time > 0.5 {
            self.combo = 0;
            self.relay.reset();
            self.time = target;
            self.land();
            self.sync_ground();
            self.y = 0.;
            self.vy = 0.;
            self.release();
            self.jump_at = None;
            self.released_at = None;
            self.active_head = None;
            return;
        }
        self.play_until(target);
    }

    fn simulate(&mut self, target: f32) {
        while self.time < target {
            let previous = self.time;
            self.time = (previous + 1. / 120.).min(target);
            let dt = self.time - previous;
            if self.held {
                self.held_for += dt;
            }
            self.vy -= self.gravity() * dt;
            self.y = (self.y + self.vy * dt).max(0.);
            if self.y == 0. {
                self.land();
            }
            let delay = self.timing.ms as f32 / 1000.;
            let first = self
                .beats
                .partition_point(|b| b.time < previous - delay - 0.37);
            for i in first..self.beats.len() {
                let beat = self.beats[i].delayed(self.timing.ms);
                if beat.time > self.time {
                    break;
                }
                if beat.height > 0 && previous < beat.contact() && beat.contact() <= self.time {
                    if beat.time >= self.start {
                        self.judge(beat);
                    } else {
                        self.flight.ground = beat.terrain.landing;
                    }
                }
            }
        }
    }
    fn finish(&mut self) {
        self.phase = Phase::Finished;
        self.pending = None;
        self.paused = false;
        self.ended_at = Some(Instant::now());
    }
    pub(super) fn observe_audio(&mut self, position: f32, observed_at: Instant) {
        if self.path.is_some() && !self.paused && self.phase == Phase::Running {
            self.observed = Some((position, observed_at));
        }
    }

    fn advance_audio(&mut self, position: f32, now: Instant) {
        // One worker interval plus one UI poll. Never run indefinitely through
        // a stalled output, or project a timestamp across an explicit seek.
        let age = self
            .observed
            .filter(|(sample, _)| *sample == position)
            .map_or(0., |(_, at)| {
                now.saturating_duration_since(at).as_secs_f32().min(0.10)
            });
        self.advance(position + age);
    }

    fn tick(&mut self, ctx: &Context, dt: f32) {
        let active = ctx
            .current
            .filter(|_| !ctx.other_media && ctx.status != PlaybackStatus::Stopped);
        if self.finished() {
            if active.is_some()
                && ctx.playing
                && self
                    .ended_at
                    .is_some_and(|t| t.elapsed().as_secs_f32() >= 2.)
            {
                self.restart(ctx);
            }
            return;
        }
        let Some(path) = self.path.as_ref() else {
            if active.is_some() {
                self.restart(ctx);
            } else if self.phase == Phase::Running && !self.paused {
                self.advance((self.time + dt).min(self.duration));
                if self.time >= self.duration {
                    self.finish();
                }
            }
            return;
        };
        if active.is_none_or(|t| t.path != *path) {
            self.finish();
            return;
        }
        if ctx.status == PlaybackStatus::Error {
            self.phase = Phase::Failed;
            self.pending = None;
            return;
        }
        if self.phase == Phase::Failed {
            return;
        }
        if ctx.position < 0.5 && self.sample > 1. && self.sample >= self.duration - 0.5 {
            self.finish();
            return;
        }
        if ctx.position + 0.5 < self.sample || ctx.position > self.sample + 1. {
            // Seeking starts a new attempt at the new location, with a fresh lead-in.
            self.restart(ctx);
            return;
        }
        if self.phase == Phase::Loading || self.pending.is_some() {
            self.load(ctx);
        }
        self.sample = ctx.position;
        if self.paused || !ctx.playing {
            self.observed = None;
        }
        self.paused = !ctx.playing;
        if self.paused || self.phase != Phase::Running || ctx.status != PlaybackStatus::Playing {
            return;
        }
        self.advance_audio(ctx.position, Instant::now());
    }
    fn calibrate(&mut self, ms: i32) {
        let timing = timing::Timing::new(ms);
        if self.timing.ms == timing.ms {
            return;
        }
        self.timing = timing;
        // A short lead-in prevents moving an already judged cue back into play.
        self.start = self.start.max(self.time + 0.65);
        self.release();
        self.jump_at = None;
        self.released_at = None;
        self.active_head = None;
        self.flash = 0.;
    }

    pub fn input(&mut self, g: &Games, key: &str, ctx: &Context, dt: f32) -> Option<Request> {
        if self.demo.enabled
            && self.phase == Phase::Running
            && (matches!(key, "down" | "release") || (key == "go" && !self.paused))
        {
            return None;
        }
        let mut request = None;
        // Judge both ends of a press at the time of the input, not at the
        // last rendered frame. Practice retains its separate local clock.
        if matches!(key, "go" | "release" | "down" | "demo")
            && self.path.is_some()
            && self.phase == Phase::Running
            && !self.paused
            && ctx.playing
            && ctx.status == PlaybackStatus::Playing
            && ctx
                .current
                .is_some_and(|track| Some(&track.path) == self.path.as_ref())
            && (ctx.position - self.sample).abs() < 0.5
        {
            self.advance_audio(ctx.position, Instant::now());
        }
        match key {
            "tick" => {
                let before = (self.phase, self.paused, self.time, self.covered);
                self.tick(ctx, dt);
                self.sync_lyrics(g, ctx);
                if before == (self.phase, self.paused, self.time, self.covered) {
                    return None;
                }
            }
            "demo" => {
                if self.phase == Phase::Idle {
                    self.practice();
                }
                self.set_demo(!self.demo.enabled);
            }
            "standard" | "dense" | "switch-mode" if self.paused && self.phase == Phase::Running => {
                self.dense = match key {
                    "switch-mode" => !self.dense,
                    _ => key == "dense",
                };
            }
            "earlier" | "later" | "reset-sync" | "apply-sync"
                if self.paused && self.phase == Phase::Running =>
            {
                let ms = match key {
                    "earlier" => self.timing.ms - 10,
                    "later" => self.timing.ms + 10,
                    "apply-sync" => self.timing.suggestion().unwrap_or(self.timing.ms),
                    _ => 0,
                };
                self.calibrate(ms);
            }
            "go" if self.finished() && self.path.is_none() => {
                self.restart(ctx);
                if self.phase == Phase::Idle {
                    self.practice();
                }
            }
            "go" if self.finished() || self.phase == Phase::Failed => self.restart(ctx),
            "go" if self.phase == Phase::Idle => self.practice(),
            "go" | "pause" if self.paused || key == "pause" => {
                if self.phase != Phase::Running && !self.paused {
                    return None;
                }
                if self.path.is_some() {
                    request = Some(if self.paused {
                        Request::Resume
                    } else {
                        Request::Pause
                    });
                }
                self.paused = !self.paused;
                if self.demo.release_at.is_none() {
                    self.held = false;
                }
                self.observed = None;
            }
            "go" if self.phase == Phase::Running => {
                self.jump();
            }
            "down" if !self.paused && self.phase == Phase::Running => self.dive(),
            "release" => self.release(),
            _ => return None,
        }
        if key != "tick" {
            self.sync_lyrics(g, ctx);
        }
        self.present(g);
        request
    }
    pub fn present(&self, g: &Games) {
        g.set_rider_phase(
            match self.phase {
                Phase::Idle => "idle",
                Phase::Failed => "failed",
                Phase::Finished => "finished",
                Phase::Loading => "loading",
                Phase::Running => "running",
            }
            .into(),
        );
        g.set_paused(self.paused && matches!(self.phase, Phase::Loading | Phase::Running));
        g.set_score(self.score);
        g.set_status(
            format!(
                "{}:{:02}    × {}",
                self.time as i32 / 60,
                self.time as i32 % 60,
                self.combo
            )
            .into(),
        );
        g.set_track(
            match self.phase {
                Phase::Idle => "No song selected",
                _ if self.path.is_none() => "Practice · 60 s",
                _ => &self.title,
            }
            .into(),
        );
        g.set_rider_offset(self.timing.ms);
        if self.paused {
            g.set_rider_samples(self.timing.sample_count() as i32);
            g.set_rider_median(self.timing.median().unwrap_or_default());
            g.set_rider_suggestion(self.timing.suggestion().unwrap_or(self.timing.ms));
        }
        g.set_rider_error(if self.feedback == "Perfect" || self.feedback == "Good" {
            self.timing
                .last
                .map(|ms| format!("{ms:+} ms"))
                .unwrap_or_default()
                .into()
        } else {
            "".into()
        });
        g.set_rider_points(self.points);
        g.set_rider_releases(self.releases);
        g.set_rider_dense(self.dense);
        g.set_rider_demo(self.demo.enabled);
        g.set_rider_rounds(self.relay.rounds);
        let celebrated = self.time < self.relay.celebrate_until;
        g.set_rider_progress(if celebrated { 4 } else { self.relay.hits });
        let hint = self.next_bonus();
        g.set_rider_tail_ahead(hint == "Release");
        g.set_rider_stars(self.stars);
        g.set_rider_air_jumps(self.flight.jumps);
        g.set_rider_dives(self.flight.dives);
        g.set_rider_trick(if hint == "Release" { "" } else { hint }.into());
        g.set_rider_charge(self.charge);
        g.set_rider_double(self.double_left);
        if self.finished() {
            let accuracy = if self.attempts == 0 {
                "—".to_string()
            } else {
                format!(
                    "{:.1}%",
                    50. * (self.hits + self.perfect) as f32 / self.attempts as f32
                )
            };
            g.set_rider_accuracy(accuracy.into());
            g.set_rider_hits(format!("{}/{}", self.hits, self.attempts).into());
            g.set_rider_perfect(self.perfect);
            g.set_rider_combo(self.best_combo);
        }
        g.set_prompt(
            match self.phase {
                Phase::Idle => "Tap for 60 s practice",
                Phase::Failed => "Analysis failed · Tap to retry",
                Phase::Finished if self.path.is_none() => "Play again",
                Phase::Finished => "Round over · Tap to continue",
                _ if self.paused => "Resume",
                Phase::Loading => "Syncing with song…",
                Phase::Running if self.time < self.flash => self.feedback,
                Phase::Running if self.attempts == 0 && !self.demo.enabled => "Press at the ring",
                _ => "",
            }
            .into(),
        );
        g.set_ticking(true);
        g.set_frame(frame(&self.render()));
    }

    fn next_bonus(&self) -> &'static str {
        let ms = self.timing.ms;
        let from = self
            .beats
            .partition_point(|b| b.time < self.time - ms as f32 / 1000. - 1.6);
        for b in self.beats[from..]
            .iter()
            .map(|b| b.delayed(ms))
            .take_while(|b| b.time <= self.time + 0.75)
        {
            if b.height == 0 || b.time < self.start {
                continue;
            }
            if b.release.is_some_and(|at| at >= self.time) {
                return "Release";
            }
            if let Some(at) = b
                .stars(self.dense)
                .filter(|&at| {
                    at + STAR_WINDOW >= self.time && self.collected.is_none_or(|t| at > t)
                })
                .min_by(f32::total_cmp)
            {
                return match b.action(at, self.dense) {
                    aerial::Action::Jump => "Double jump",
                    aerial::Action::Dive => "Dive",
                    aerial::Action::Star
                        if self.dense || self.active_head.is_some_and(|h| h.time == b.time) =>
                    {
                        "Star"
                    }
                    aerial::Action::Star => "",
                };
            }
        }
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn course() -> Rider {
        let ctx = Context {
            prepare_preview: &|| true,
            tracks: &[],
            current: None,
            audio_path: None,
            status: PlaybackStatus::Stopped,
            playing: false,
            volume: 0.,
            other_media: false,
            smart: &Default::default(),
            missing: None,
            position: 0.,
        };
        let mut run = Rider::new(&ctx, 0, false);
        run.practice();
        run
    }

    pub(super) fn until(run: &mut Rider, time: f32) {
        while run.time < time {
            run.advance((run.time + 0.04).min(time));
        }
    }

    #[test]
    fn calibration_shifts_judgement_without_moving_playback_or_replaying_cues() {
        let mut run = course();
        run.calibrate(120);
        until(&mut run, 1.62);
        run.jump();
        run.held = false;
        until(&mut run, 1.90);
        assert_eq!(run.timing.last, Some(0));
        assert_eq!(run.perfect, 1);
        run.calibrate(500);
        assert_eq!(run.time, 1.90);
        assert_eq!(run.timing.ms, 250);
        until(&mut run, 2.5);
        assert_eq!(run.attempts, 1);
        assert_eq!(run.beats[0].time, 1.5);
        assert_eq!(
            run.beats
                .iter()
                .find(|b| b.time == 12.)
                .unwrap()
                .delayed(100)
                .star,
            Some(12.6)
        );
    }

    #[test]
    fn delayed_poll_and_between_frame_input_use_the_audio_timestamp() {
        let mut run = course();
        run.path = Some("test.wav".into());
        let at = Instant::now();
        run.time = 1.39;
        run.observe_audio(1.42, at);
        run.advance_audio(1.42, at + std::time::Duration::from_millis(65));
        assert!((run.time - 1.485).abs() < 0.001);
        run.advance_audio(1.42, at + std::time::Duration::from_millis(80));
        run.jump();
        assert!((run.jump_at.unwrap() - 1.5).abs() < 0.001);
        run.advance_audio(1.42, at + std::time::Duration::from_secs(1));
        assert!((run.time - 1.52).abs() < 0.001);
        run.advance_audio(1.60, at + std::time::Duration::from_secs(1));
        assert_eq!(run.time, 1.60);
    }

    #[test]
    fn idle_gets_no_points_and_every_practice_jump_can_be_perfect() {
        let mut run = course();
        let mut idle = course();
        for b in run.beats.clone() {
            until(&mut run, b.time);
            run.jump();
            until(&mut run, b.time + if b.long() { 0.22 } else { 0.05 });
            run.held = false;
        }
        until(&mut run, 60.);
        until(&mut idle, 60.);
        assert_eq!(idle.score, 0);
        assert_eq!(run.attempts, run.beats.len() as i32);
        assert_eq!(run.attempts, idle.attempts);
        assert_eq!(run.perfect, run.attempts);
        assert_eq!(run.best_combo, run.perfect);
        assert!(run.score > 100 * run.hits);
        for theme in 0..4 {
            run.theme = theme;
            assert_eq!(run.render().dimensions(), (240, 306));
        }
    }

    #[test]
    fn relay_and_bonuses_score_together_and_survive_difficulty_changes() {
        let mut r = course();
        for at in [1.5, 3.] {
            until(&mut r, at);
            r.jump();
            r.release();
        }
        until(&mut r, 3.5);
        assert_eq!(r.relay.hits, 2);
        until(&mut r, 5.);
        assert_eq!(r.relay.hits, 0);
        for at in [6., 7.59, 9., 10.5] {
            until(&mut r, at);
            r.jump();
            until(&mut r, at + if at == 6. || at == 9. { 0.22 } else { 0.04 });
            r.release();
        }
        until(&mut r, 11.);
        assert_eq!((r.feedback, r.points), ("Relay!", 220));
        assert_eq!((r.relay.rounds, r.relay.hits), (1, 0));
        until(&mut r, 12.);
        r.jump();
        until(&mut r, 12.24);
        r.release();
        until(&mut r, 12.4);
        assert_eq!((r.relay.hits, r.releases), (1, 1));
        r.dense = true;
        let score = r.score;
        until(&mut r, 12.575);
        r.jump();
        assert_eq!(r.score, score + 75);
        assert_eq!(r.relay.rounds, 1);
        assert_eq!(r.relay.hits, 1);
    }

    #[test]
    fn standard_keeps_the_first_jump_clear_even_during_fever() {
        let mut r = course();
        for _ in 0..5 {
            r.energize();
        }
        until(&mut r, 1.5);
        r.jump();
        r.release();
        until(&mut r, 1.8);
        assert_eq!(r.next_bonus(), "");
        assert!(r.y > 0.);
        r.dive();
        assert_eq!(r.flight.dives, 0);
        if let Some(dir) = std::env::var_os("NANO_GAMES_SNAPSHOTS") {
            r.render()
                .save(std::path::PathBuf::from(dir).join("nano-games-rider-standard.png"))
                .unwrap();
        }
    }

    #[test]
    fn missed_dense_taps_after_landing_leave_the_next_jump_available() {
        for hit_first in [false, true] {
            let mut r = course();
            r.dense = true;
            until(&mut r, 1.5);
            if hit_first {
                r.jump();
                r.release();
            }
            // Last star at 2.75, next jump at 3.0.
            until(&mut r, 2.64);
            r.jump();
            assert_eq!((r.stars, r.vy), (0, 0.));
            until(&mut r, 2.9);
            r.jump();
            r.release();
            until(&mut r, 3.3);
            assert_eq!(r.feedback, "Good");
        }
    }

    #[test]
    fn dense_stars_accept_fast_taps_before_contact_and_after_landing() {
        let mut r = course();
        r.dense = true;
        until(&mut r, 1.5);
        r.jump();
        r.release();
        for i in 1..=5 {
            until(&mut r, 1.5 + i as f32 * 0.25);
            r.jump();
            r.jump();
            assert_eq!(r.stars, i);
        }
        assert_eq!(r.y, 0.);
        until(&mut r, 3.);
        r.jump();
        r.release();
        until(&mut r, 3.32);
        assert_eq!((r.combo, r.perfect), (2, 2));
    }

    #[test]
    fn rebound_dive_and_late_rebound_leave_the_next_head_playable() {
        let mut r = course();
        r.dense = true;
        until(&mut r, 4.50);
        r.jump();
        r.release();
        until(&mut r, 4.75);
        assert_eq!(r.next_bonus(), "Double jump");
        let height = r.y;
        r.jump();
        r.release();
        until(&mut r, 4.92);
        assert!(r.y + r.flight.ground as f32 > height);
        assert_eq!(r.next_bonus(), "Dive");
        until(&mut r, 5.);
        r.dive();
        r.dive();
        assert!(r.flight.diving);
        until(&mut r, 5.20);
        assert_eq!(
            (r.flight.ground, r.y, r.flight.jumps, r.flight.dives),
            (12, 0., 1, 1)
        );
        until(&mut r, 6.);
        r.jump();
        until(&mut r, 6.20);
        r.release();
        until(&mut r, 6.58);
        r.jump();
        r.release();
        assert_eq!(r.flight.jumps, 2);
        until(&mut r, 6.72);
        if let Some(dir) = std::env::var_os("NANO_GAMES_SNAPSHOTS") {
            r.render()
                .save(std::path::PathBuf::from(dir).join("nano-games-rider-steps.png"))
                .unwrap();
        }
        until(&mut r, 7.35);
        assert_eq!((r.flight.ground, r.y), (24, 0.));
        until(&mut r, 7.5);
        r.jump();
        r.release();
        until(&mut r, 7.85);
        assert_eq!((r.flight.ground, r.combo), (36, 3));
    }

    #[test]
    fn relay_effects_freeze_on_pause_and_leave_the_timing_rail_clear() {
        let mut r = course();
        for b in r.beats.clone().into_iter().take(4) {
            until(&mut r, b.time);
            r.jump();
            until(&mut r, b.time + if b.long() { 0.20 } else { 0.04 });
            r.release();
        }
        until(&mut r, 6.54);
        assert_eq!(r.feedback, "Perfect relay!");
        r.paused = true;
        for theme in 0..4 {
            r.theme = theme;
            let until = r.relay.celebrate_until;
            let win = r.render();
            assert!(win == r.render());
            r.relay.celebrate_until = 0.;
            let normal = r.render();
            r.relay.celebrate_until = until;
            assert!(win != normal);
            let rail = 232 * 240 * 3;
            assert!(win.as_raw()[rail..] == normal.as_raw()[rail..]);
            if let Some(directory) = std::env::var_os("NANO_GAMES_SNAPSHOTS") {
                win.save(
                    std::path::PathBuf::from(directory)
                        .join(format!("nano-games-rider-theme-{theme}.png")),
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn timed_release_rewards_only_a_real_key_up_on_a_successful_hold() {
        for (press, release, bonus) in [
            (12., Some(12.24), true),
            (12., Some(12.17), false),
            (12., Some(12.32), false),
            (12., None, false),
            (12.12, Some(12.24), false),
        ] {
            let mut r = course();
            until(&mut r, press);
            r.jump();
            if let Some(at) = release {
                until(&mut r, at);
                r.release();
                until(&mut r, 12.33);
                r.release(); // duplicate events cannot overwrite the first release
            }
            until(&mut r, 12.40);
            assert_eq!(r.releases, i32::from(bonus));
            if press == 12. {
                assert_eq!(r.combo, 1);
                assert_eq!(r.score, if bonus { 155 } else { 105 });
            } else {
                assert_eq!(r.score, 0);
            }
        }
    }

    #[test]
    fn stars_require_a_second_press_and_do_not_change_landing_or_break_combo() {
        let mut run = course();
        let mut skip = course();
        for r in [&mut run, &mut skip] {
            until(r, 12.);
            r.jump();
            until(r, 12.45);
            r.jump(); // Still held
            assert_eq!(r.stars, 0);
            r.held = false;
            until(r, 12.5);
        }
        run.jump();
        run.jump();
        assert_eq!((run.stars, run.charge), (1, 2));
        assert_eq!(run.score - skip.score, 75);
        assert_eq!(run.y, skip.y);
        until(&mut run, 12.9);
        until(&mut skip, 12.9);
        assert_eq!((run.y, skip.y), (0., 0.));
        assert_eq!((run.combo, skip.combo), (1, 1));
        skip.jump();
        assert_eq!(skip.stars, 0);
    }

    #[test]
    fn fever_adds_unseen_runs_and_finishes_with_a_frozen_burst_above_the_rail() {
        let mut r = course();
        r.dense = true;
        until(&mut r, 1.20);
        let before = r.beats.clone();
        for _ in 0..5 {
            r.energize();
        }
        assert_eq!(r.beats[0], before[0]);
        assert_eq!(&r.beats[4..], &before[4..]);
        for (old, new) in before[1..4].iter().zip(&r.beats[1..4]) {
            assert_eq!(
                (old.time, old.release, old.height),
                (new.time, new.release, new.height)
            );
            assert!(new.stars(true).count() > old.stars(true).count());
            assert!(new.stars(false).eq(old.stars(false)));
        }
        until(&mut r, 3.);
        r.jump();
        r.release();
        until(&mut r, 3.17);
        r.jump();
        r.release();
        until(&mut r, 3.30);
        assert_eq!(r.flight.jumps, 1);
        if let Some(dir) = std::env::var_os("NANO_GAMES_SNAPSHOTS") {
            r.render()
                .save(std::path::PathBuf::from(dir).join("nano-games-rider-fever.png"))
                .unwrap();
        }
        until(&mut r, 7.95);
        assert_eq!(r.double_left, 0);
        r.paused = true;
        let finale = r.render();
        assert!(finale == r.render());
        r.fever_end = None;
        let base = r.render();
        assert!(finale != base);
        let rail = 232 * 240 * 3;
        assert!(finale.as_raw()[rail..] == base.as_raw()[rail..]);
    }

    #[test]
    fn perfect_streak_doubles_exactly_five_following_walls() {
        let mut run = course();
        for (i, b) in run.beats.clone().into_iter().take(11).enumerate() {
            until(&mut run, b.time);
            run.jump();
            until(&mut run, b.time + if b.long() { 0.23 } else { 0.06 });
            run.held = false;
            until(&mut run, b.contact() + 0.01);
            let base = 100 + 5 * (i as i32 + 1) + if i % 4 == 3 { 200 } else { 0 };
            assert_eq!(
                run.points,
                if (5..10).contains(&i) { base * 2 } else { base }
            );
        }
        assert_eq!((run.double_left, run.charge), (0, 1));
    }

    #[test]
    fn late_tap_scores_less_and_a_short_press_breaks_combo_on_a_high_wall() {
        let mut run = course();
        until(&mut run, 4.60);
        run.jump();
        run.held = false;
        until(&mut run, 5.);
        assert_eq!((run.feedback, run.combo, run.score), ("Good", 1, 55));
        until(&mut run, 6.);
        run.jump();
        run.held = false;
        until(&mut run, 6.4);
        assert_eq!((run.feedback, run.combo, run.score), ("Hold longer", 0, 55));
        assert_eq!(run.best_combo, 1);
    }
}

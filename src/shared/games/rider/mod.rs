mod chart;
mod scene;
use super::*;
use chart::Beat;
use std::sync::mpsc::{self, Receiver};

const HERO: f32 = 48.;
const SPEED: f32 = 136.;

pub(super) struct Rider {
    path: Option<PathBuf>,
    pending: Option<Receiver<Vec<Beat>>>,
    beats: Vec<Beat>,
    title: String,
    theme: usize,
    duration: f32,
    start: f32,
    time: f32,
    sample: f32,
    observed: Instant,
    y: f32,
    vy: f32,
    held: bool,
    flash: f32,
    combo: i32,
    score: i32,
    pub done: bool,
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
    pub fn new(ctx: &Context) -> Self {
        let mut game = Self {
            path: None,
            pending: None,
            beats: vec![],
            title: String::new(),
            theme: 0,
            duration: 60.,
            start: 1.3,
            time: 0.,
            sample: 0.,
            observed: Instant::now(),
            y: 0.,
            vy: 0.,
            held: false,
            flash: 0.,
            combo: 0,
            score: 0,
            done: false,
        };
        if let Some(track) = ctx.current.filter(|t| {
            ctx.playing && !ctx.other_media && t.duration > 0. && !t.path.as_os_str().is_empty()
        }) {
            let (tx, rx) = mpsc::channel();
            let path = track.path.clone();
            game.path = Some(path.clone());
            game.title = track.title.clone();
            game.theme = theme(track);
            game.duration = track.duration as f32;
            game.time = ctx.position;
            game.sample = ctx.position;
            game.start = ctx.position + 1.3;
            game.pending = Some(rx);
            std::thread::spawn(move || {
                chart::analyze(&path, tx);
            });
        } else {
            game.practice();
        }
        game
    }
    fn practice(&mut self) {
        self.path = None;
        self.time = 0.;
        self.duration = 60.;
        self.start = 1.3;
        self.beats = (0..120)
            .map(|i| Beat {
                time: i as f32 * 0.5,
                height: if i % 3 == 0 { 18 + (i * 7) % 24 } else { 0 },
                power: 0.4 + ((i * 17) % 6) as f32 / 10.,
            })
            .collect();
    }
    fn advance(&mut self, target: f32) {
        if target - self.time > 0.5 {
            self.combo = 0;
            self.time = target;
            self.y = 0.;
            self.vy = 0.;
            return;
        }
        while self.time < target {
            let previous = self.time;
            self.time = (previous + 1. / 120.).min(target);
            let dt = self.time - previous;
            let gravity = if self.held && self.vy > 0. {
                980.
            } else {
                1590.
            };
            self.vy -= gravity * dt;
            self.y = (self.y + self.vy * dt).max(0.);
            if self.y == 0. {
                self.vy = 0.;
            }
            if self.time < self.start {
                continue;
            }
            let first = self.beats.partition_point(|b| b.time <= previous);
            for beat in self.beats[first..]
                .iter()
                .take_while(|b| b.time <= self.time)
            {
                if self.y < beat.height as f32 {
                    self.combo = 0;
                    self.flash = self.time + 0.18;
                } else if (self.y - (beat.height as f32 + if beat.height > 0 { 14. } else { 0. }))
                    .abs()
                    <= 32.
                {
                    self.combo += 1;
                    self.score += 50 + 5 * self.combo.min(20);
                } else {
                    self.combo = 0;
                }
            }
        }
    }
    fn tick(&mut self, ctx: &Context, dt: f32) {
        if let Some(rx) = &self.pending {
            loop {
                match rx.try_recv() {
                    Ok(batch) => self.beats.extend(batch),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.pending = None;
                        if self.beats.is_empty() {
                            self.practice();
                        }
                        break;
                    }
                }
            }
        }
        let target = if let Some(path) = &self.path {
            if !ctx.playing
                || !ctx.current.is_some_and(|t| t.path == *path)
                || ctx.position + 0.5 < self.sample
            {
                self.done = true;
                return;
            }
            if ctx.position != self.sample {
                self.observed = Instant::now();
                self.sample = ctx.position;
            }
            // The playback worker publishes every 50 ms. Interpolate briefly,
            // then freeze on a stall instead of generating unearned points.
            self.sample + self.observed.elapsed().as_secs_f32().min(0.10)
        } else {
            self.time + dt
        };
        self.advance(target.min(self.duration));
        self.done = self.time >= self.duration;
    }
    pub fn input(&mut self, g: &Games, key: &str, ctx: &Context, dt: f32) {
        match key {
            "tick" if !self.done => self.tick(ctx, dt),
            "go" if self.done => *self = Self::new(ctx),
            "go" => {
                self.held = true;
                if self.y == 0. {
                    self.vy = 417.;
                }
            }
            "release" => self.held = false,
            "init" => (),
            _ => return,
        }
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
            if self.path.is_none() {
                "Practice · 60 s"
            } else {
                &self.title
            }
            .into(),
        );
        g.set_prompt(
            if self.done {
                "Play again"
            } else if self.beats.is_empty() {
                "Loading…"
            } else if self.time < self.start {
                "Tap to jump · Hold for height"
            } else {
                ""
            }
            .into(),
        );
        g.set_ticking(!self.done);
        g.set_frame(frame(&self.render()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_jumps_clear_high_blocks_and_misses_end_combo() {
        let ctx = Context {
            prepare_preview: &|| true,
            tracks: &[],
            current: None,
            playing: false,
            volume: 0.,
            other_media: false,
            smart: &Default::default(),
            missing: None,
            position: 0.,
        };
        let mut run = Rider::new(&ctx);
        run.time = 1.26;
        run.vy = 417.;
        run.held = true;
        run.advance(1.52);
        assert!(run.y > 60. && run.score > 0);
        let mut short = Rider::new(&ctx);
        short.vy = 417.;
        short.advance(0.26);
        assert!(short.y < run.y);
        run.advance(2.);
        run.advance(2.5);
        run.advance(3.);
        assert_eq!(run.combo, 0);
        for theme in 0..4 {
            run.theme = theme;
            assert_eq!(run.render().dimensions(), (240, 306));
        }
    }
}

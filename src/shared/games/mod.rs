//! Shared handheld games. Slint owns input and the timer, never the playback queue.
mod breaker;
mod quiz;
mod rider;
use crate::{library::Track, ui::Games};
use image::{Rgb, RgbImage};
use slint::{Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};
use std::collections::{BTreeSet, HashMap};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

pub(crate) struct Context<'a> {
    pub tracks: &'a [Track],
    pub prepare_preview: &'a dyn Fn() -> bool,
    pub current: Option<&'a Track>,
    // The playable file can differ from the stable track ID (e.g. a buffered stream).
    pub audio_path: Option<&'a Path>,
    pub status: crate::audio::PlaybackStatus,
    pub smart: &'a HashMap<crate::library::statistics::SmartPlaylist, Vec<PathBuf>>,
    pub missing: Option<&'a BTreeSet<PathBuf>>,
    pub volume: f32,
    pub playing: bool,
    pub position: f32,
    pub other_media: bool,
}
impl Context<'_> {
    fn available(&self, t: &Track) -> bool {
        !self.missing.is_some_and(|paths| paths.contains(&t.path))
    }
}

pub(crate) enum Request {
    Pause,
    Resume,
    Favorite(PathBuf),
    Play(PathBuf),
}

pub(crate) struct Arcade {
    scores: [i32; 3],
    file: PathBuf,
    last: Instant,
    pub request: Option<Request>,
    quiz: Option<quiz::Quiz>,
    rider: Option<rider::Rider>,
    breaker: Option<breaker::Breaker>,
}

impl Arcade {
    pub fn new(dir: &Path) -> Self {
        let file = dir.join("game-scores.json");
        let scores = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            file,
            scores,
            last: Instant::now(),
            request: None,
            quiz: None,
            rider: None,
            breaker: None,
        }
    }
    /// Preserve the worker's sample time across UI polling and frame delays.
    pub fn observe_audio(&mut self, position: f64, observed_at: Instant) {
        if let Some(run) = self.rider.as_mut() {
            run.observe_audio(position as f32, observed_at);
        }
    }
    /// A route loss or an explicit transport command supersedes auto-resume.
    pub fn interrupt_preview(&mut self, g: Games) {
        if self.quiz.as_ref().is_some_and(quiz::Quiz::owns_output) {
            self.save(&g);
            self.menu(&g, false);
        }
    }
    pub fn save(&mut self, g: &Games) {
        if self.rider.as_ref().is_some_and(rider::Rider::used_demo) {
            return;
        }
        let best = &mut self.scores[g.get_selected() as usize];
        if g.get_score() > *best {
            *best = g.get_score();
            let tmp = self.file.with_extension("tmp");
            if let Err(err) = fs::write(&tmp, serde_json::to_vec(&self.scores).unwrap())
                .and_then(|_| fs::rename(tmp, &self.file))
            {
                eprintln!("Could not save game scores: {err}");
            }
        }
    }
    fn menu(&mut self, g: &Games, active: bool) {
        self.rider = None;
        self.quiz = None;
        self.breaker = None;
        g.set_active(active);
        g.set_ticking(false);
        g.set_paused(false);
        g.set_page("hub".into());
        g.set_frame(Image::default());
        g.set_rider_demo(false);
        g.set_rider_lyric("".into());
        g.set_rider_highlight(Default::default());
        g.set_best(ModelRc::new(VecModel::from(self.scores.to_vec())));
        g.set_score(0);
    }
    pub fn input(&mut self, g: Games, key: &str, value: f32, ctx: Context<'_>) {
        if key == "open" {
            self.menu(&g, true);
            return;
        }
        if !g.get_active() {
            return;
        }
        let hub = g.get_page() == "hub";
        if matches!(key, "close" | "back") {
            if let Some(quiz) = &mut self.quiz {
                self.request = quiz.finish(&ctx);
            }
            self.save(&g);
            self.menu(&g, key == "back" && !hub);
            return;
        }
        if hub {
            let index = match key {
                "select" => value as i32,
                "go" => g.get_selected(),
                "up" | "down" => {
                    g.set_selected(
                        (g.get_selected() + if key == "up" { -1 } else { 1 }).rem_euclid(3),
                    );
                    return;
                }
                _ => return,
            };
            if index == 2 {
                g.set_selected(index);
                g.set_page("rider".into());
                let run = rider::Rider::new(&ctx, g.get_rider_offset(), g.get_rider_dense());
                run.present(&g);
                self.rider = Some(run);
                self.last = Instant::now();
                return;
            }
            if index == 1 {
                g.set_selected(index);
                self.quiz = Some(quiz::Quiz::new(&g));
                return;
            }
            if index != 0 {
                return;
            }
            g.set_selected(index);
            g.set_page("breaker".into());
            self.breaker = Some(breaker::Breaker::new(&ctx));
            self.last = Instant::now();
        }
        if let Some(quiz) = &mut self.quiz {
            self.request = quiz.input(&g, key, value, &ctx);
            if g.get_page() == "results" {
                self.save(&g);
                if matches!(self.request, Some(Request::Play(_))) {
                    self.menu(&g, false);
                }
            }
            return;
        }
        if let Some(run) = &mut self.rider {
            let now = Instant::now();
            self.request = run.input(&g, key, &ctx, (now - self.last).as_secs_f32().min(0.08));
            if key == "tick" {
                self.last = now;
            }
            if run.finished() {
                self.save(&g);
            }
            return;
        }
        if let Some(game) = &mut self.breaker {
            if !hub && (key == "pause" || (key == "go" && g.get_paused())) && game.lives > 0 {
                g.set_paused(!g.get_paused());
                game.clear_keys();
                self.last = Instant::now();
            } else if !hub && !g.get_paused() {
                match key {
                    "go" if game.lives == 0 => *game = breaker::Breaker::new(&ctx),
                    "go" => game.serve(),
                    "move" => game.move_to(value),
                    "left" | "right" => game.arrow(key, value > 0.),
                    "tick" => {
                        let now = Instant::now();
                        game.step((now - self.last).as_secs_f32().min(0.08), &ctx);
                        self.last = now;
                    }
                    _ => return,
                }
            }
            g.set_score(game.score);
            g.set_ticking(game.lives > 0 && !g.get_paused());
            g.set_status(format!("{}   ♫ {:02}", "♥".repeat(game.lives), game.level).into());
            g.set_track(ctx.current.map_or("♪", |t| t.title.as_str()).into());
            g.set_prompt(
                if g.get_paused() {
                    "Resume"
                } else if game.lives == 0 {
                    "Play again"
                } else if game.waiting() {
                    "Slide to move · Tap to serve"
                } else {
                    ""
                }
                .into(),
            );
            g.set_frame(frame(&game.render()));
            if game.lives == 0 {
                self.save(&g);
            }
        }
    }
}

fn frame(pixels: &RgbImage) -> Image {
    Image::from_rgb8(SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
        pixels.as_raw(),
        pixels.width(),
        pixels.height(),
    ))
}

fn rect(img: &mut RgbImage, x: i32, y: i32, w: i32, h: i32, c: Rgb<u8>) {
    for row in y.max(0)..(y + h).min(img.height() as i32) {
        for col in x.max(0)..(x + w).min(img.width() as i32) {
            img.put_pixel(col as u32, row as u32, c);
        }
    }
}

fn disc(img: &mut RgbImage, x: i32, y: i32, r: i32, c: Rgb<u8>) {
    for dy in -r..=r {
        let w = ((r * r - dy * dy) as f32).sqrt() as i32;
        rect(img, x - w, y + dy, 2 * w + 1, 1, c);
    }
}

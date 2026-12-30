use super::{Context, Rgb, RgbImage, disc, rect};
use image::Pixel;
use std::sync::mpsc::{self, Receiver};

const COLORS: [Rgb<u8>; 5] = [
    Rgb([255, 111, 108]),
    Rgb([255, 183, 73]),
    Rgb([99, 221, 202]),
    Rgb([99, 157, 255]),
    Rgb([192, 134, 255]),
];
const WHITE: Rgb<u8> = Rgb([248, 250, 255]);
const INK: Rgb<u8> = Rgb([22, 23, 41]);
const PADDLE: f32 = 278.;
const R: f32 = 6.;

#[derive(Clone, Copy)]
struct Ball {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}
struct DropItem {
    x: f32,
    y: f32,
    kind: usize,
}
struct Note {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    color: Rgb<u8>,
}
pub(super) struct Breaker {
    pub score: i32,
    pub lives: usize,
    pub level: usize,
    x: f32,
    left: bool,
    right: bool,
    time: f32,
    wide: f32,
    pierce: f32,
    balls: Vec<Ball>,
    drops: Vec<DropItem>,
    notes: Vec<Note>,
    bricks: Vec<bool>,
    covers: Vec<RgbImage>,
    pending: Receiver<RgbImage>,
    theme: Rgb<u8>,
}

fn brick(i: usize) -> (i32, i32) {
    (9 + 37 * (i % 6) as i32, 12 + 37 * (i / 6) as i32)
}

impl Breaker {
    pub fn new(ctx: &Context) -> Self {
        let mut game = Self {
            score: 0,
            lives: 3,
            level: 0,
            x: 120.,
            left: false,
            right: false,
            time: 0.,
            wide: 0.,
            pierce: 0.,
            balls: vec![],
            drops: vec![],
            notes: vec![],
            bricks: vec![],
            covers: vec![],
            pending: mpsc::channel().1,
            theme: COLORS[2],
        };
        game.next(ctx);
        game
    }
    fn next(&mut self, ctx: &Context) {
        self.level += 1;
        self.bricks = vec![true; 6 * (self.level + 2).min(5)];
        self.balls.clear();
        self.drops.clear();
        self.covers.clear();
        self.theme = COLORS[(self.level + 1) % 5];
        let (tx, rx) = mpsc::channel();
        self.pending = rx;
        let offset = (self.level - 1) * 18 % ctx.tracks.len().max(1);
        let mut seen = std::collections::HashSet::new();
        let mut bytes = 0;
        let covers: Vec<_> = ctx
            .current
            .into_iter()
            .chain(ctx.tracks[offset..].iter())
            .chain(&ctx.tracks[..offset])
            .filter(|t| !t.artwork.is_empty() && seen.insert((&t.artist, &t.album)))
            .take(self.bricks.len())
            .take_while(|t| {
                bytes += t.artwork.len();
                bytes <= 24 * 1024 * 1024
            })
            .map(|t| t.artwork.clone())
            .collect();
        if !covers.is_empty() {
            std::thread::spawn(move || {
                for data in covers {
                    if let Some(pic) = crate::shared::artwork::decode_thumbnail(&data, 34) {
                        let rgb = image::DynamicImage::ImageRgba8(pic).into_rgb8();
                        if tx
                            .send(image::imageops::resize(
                                &rgb,
                                34,
                                34,
                                image::imageops::FilterType::Triangle,
                            ))
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            });
        }
    }
    pub fn waiting(&self) -> bool {
        self.balls.is_empty()
    }
    pub fn serve(&mut self) {
        if self.waiting() {
            let speed = 143. + (self.level.min(10) as f32) * 9.;
            self.balls.push(Ball {
                x: self.x,
                y: PADDLE - R - 1.,
                vx: speed * 0.53,
                vy: -speed * 0.848,
            });
        }
    }
    pub fn clear_keys(&mut self) {
        self.left = false;
        self.right = false;
    }
    pub fn arrow(&mut self, key: &str, down: bool) {
        if key == "left" {
            self.left = down;
        } else {
            self.right = down;
        }
        if down {
            self.move_to(self.x + if self.left { -8. } else { 8. });
        }
    }
    fn half(&self) -> f32 {
        if self.wide > self.time { 43. } else { 28. }
    }
    pub fn move_to(&mut self, x: f32) {
        self.x = x.clamp(self.half(), 240. - self.half());
    }
    pub fn step(&mut self, mut dt: f32, ctx: &Context) {
        for img in self.pending.try_iter() {
            if self.covers.is_empty() {
                let pixel =
                    image::imageops::resize(&img, 1, 1, image::imageops::FilterType::Triangle);
                self.theme = pixel[(0, 0)].map(|v| v.saturating_add(55));
            }
            self.covers.push(img);
        }
        // Substeps keep even the fastest record from tunnelling through a brick.
        while dt > 0. && self.lives > 0 {
            let step = dt.min(1. / 120.);
            dt -= step;
            self.advance(step);
            if !self.bricks.contains(&true) {
                self.next(ctx);
            }
        }
    }
    fn advance(&mut self, dt: f32) {
        self.time += dt;
        self.move_to(self.x + dt * 260. * ((self.right as i32 - self.left as i32) as f32));
        let half = self.half();
        let playing = !self.waiting();
        for ball in &mut self.balls {
            let (ox, oy) = (ball.x, ball.y);
            ball.x += ball.vx * dt;
            ball.y += ball.vy * dt;
            if ball.x < R || ball.x > 240. - R {
                ball.x = ball.x.clamp(R, 240. - R);
                ball.vx *= -1.;
            }
            if ball.y < R {
                ball.y = R;
                ball.vy = ball.vy.abs();
            }
            if oy + R <= PADDLE && ball.y + R >= PADDLE && (ball.x - self.x).abs() < half + 3. {
                let speed = ball.vx.hypot(ball.vy);
                let angle = ((ball.x - self.x) / half).clamp(-1., 1.) * 1.15;
                ball.vx = speed * angle.sin();
                ball.vy = -speed * angle.cos();
                ball.y = PADDLE - R;
            }
            for (i, alive) in self.bricks.iter_mut().enumerate() {
                if !*alive {
                    continue;
                }
                let (x, y) = brick(i);
                let (x, y) = (x as f32, y as f32);
                if ball.x + R < x || ball.x - R > x + 34. || ball.y + R < y || ball.y - R > y + 34.
                {
                    continue;
                }
                *alive = false;
                self.score += 100;
                for j in -1..=1 {
                    self.notes.push(Note {
                        x: x + 17.,
                        y: y + 17.,
                        vx: j as f32 * 53.,
                        vy: -80. + j as f32 * 12.,
                        life: 0.6,
                        color: COLORS[i % 5],
                    });
                }
                if i % 5 == 2 {
                    self.drops.push(DropItem {
                        x: x + 17.,
                        y: y + 17.,
                        kind: (i / 5 + self.level) % 3,
                    });
                }
                if self.time >= self.pierce {
                    if ox + R < x || ox - R > x + 34. {
                        ball.vx *= -1.;
                        ball.x = ox;
                    } else {
                        ball.vy *= -1.;
                        ball.y = oy;
                    }
                    break;
                }
            }
        }
        self.balls.retain(|b| b.y < 313.);
        if playing && self.waiting() {
            self.lives -= 1;
            self.drops.clear();
        }
        self.drops.retain_mut(|d| {
            d.y += dt * 88.;
            if (d.y - PADDLE).abs() < 7. && (d.x - self.x).abs() < half + 5. {
                match d.kind {
                    0 => self.wide = self.time + 10.,
                    1 => {
                        if let Some(&b) = self.balls.first() {
                            self.balls.push(Ball { vx: -b.vx, ..b });
                        }
                    }
                    _ => self.pierce = self.time + 6.,
                }
                return false;
            }
            d.y < 310.
        });
        self.notes.retain_mut(|n| {
            n.life -= dt;
            n.x += n.vx * dt;
            n.y += n.vy * dt;
            n.vy += 300. * dt;
            n.life > 0.
        });
    }
    pub fn render(&self) -> RgbImage {
        let mut img = RgbImage::from_pixel(240, 306, INK);
        for i in 0..24 {
            let h = (12. + 10. * (self.time * 3. + i as f32).sin()) as i32;
            rect(
                &mut img,
                i * 10 + 1,
                306 - h,
                8,
                h,
                self.theme.map(|v| v / 4 + 14),
            );
        }
        for (i, &live) in self.bricks.iter().enumerate() {
            if !live {
                continue;
            }
            let (x, y) = brick(i);
            if self.covers.is_empty() {
                rect(&mut img, x, y, 34, 34, COLORS[i % 5]);
                disc(&mut img, x + 17, y + 17, 13, INK);
                disc(&mut img, x + 17, y + 17, 5, COLORS[i % 5]);
                disc(&mut img, x + 17, y + 17, 1, WHITE);
            } else {
                image::imageops::replace(
                    &mut img,
                    &self.covers[i % self.covers.len()],
                    x.into(),
                    y.into(),
                );
            }
            rect(&mut img, x, y, 34, 1, self.theme);
        }
        for n in &self.notes {
            let (x, y) = (n.x as i32, n.y as i32);
            disc(&mut img, x, y, 2, n.color);
            rect(&mut img, x + 2, y - 7, 1, 7, n.color);
            rect(&mut img, x + 2, y - 7, 4, 2, n.color);
        }
        for d in &self.drops {
            let (x, y) = (d.x as i32, d.y as i32);
            disc(&mut img, x, y, 8, COLORS[d.kind]);
            match d.kind {
                0 => rect(&mut img, x - 5, y - 1, 11, 3, INK),
                1 => {
                    disc(&mut img, x - 3, y, 2, INK);
                    disc(&mut img, x + 3, y, 2, INK);
                }
                _ => {
                    rect(&mut img, x - 1, y - 5, 3, 10, INK);
                    rect(&mut img, x - 4, y - 3, 9, 2, INK);
                }
            }
        }
        let w = self.half() as i32;
        for (i, c) in [
            WHITE,
            Rgb([209, 217, 231]),
            Rgb([158, 165, 182]),
            self.theme,
        ]
        .into_iter()
        .enumerate()
        {
            rect(&mut img, self.x as i32 - w, 278 + i as i32 * 2, 2 * w, 2, c);
        }
        let mut draw = |x: i32, y: i32| {
            disc(
                &mut img,
                x,
                y,
                7,
                if self.pierce > self.time {
                    COLORS[0]
                } else {
                    WHITE
                },
            );
            disc(&mut img, x, y, 6, Rgb([4, 6, 15]));
            disc(&mut img, x, y, 3, self.theme);
            disc(
                &mut img,
                x + ((self.time * 8.).cos() * 5.) as i32,
                y + ((self.time * 8.).sin() * 5.) as i32,
                1,
                WHITE,
            );
        };
        if self.waiting() {
            draw(self.x as i32, 270);
        }
        for b in &self.balls {
            draw(b.x as i32, b.y as i32);
        }
        img
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_bounce_collect_and_clear() {
        let ctx = Context {
            prepare_preview: &|| true,
            tracks: &[],
            smart: &Default::default(),
            missing: None,
            volume: 1.,
            playing: false,
            position: 0.,
            other_media: false,
            current: None,
            audio_path: None,
            status: Default::default(),
        };
        let mut game = Breaker::new(&ctx);
        game.serve();
        for _ in 0..120 {
            game.step(1. / 60., &ctx);
        }
        assert!(game.score >= 100);
        game.drops = vec![
            DropItem {
                x: game.x,
                y: PADDLE,
                kind: 0,
            },
            DropItem {
                x: game.x,
                y: PADDLE,
                kind: 1,
            },
        ];
        game.step(0.01, &ctx);
        assert_eq!(game.balls.len(), 2);
        assert_eq!(game.half(), 43.);
        game.bricks.fill(false);
        game.step(0.01, &ctx);
        assert_eq!(game.level, 2);
        for _ in 0..3 {
            game.serve();
            game.balls[0].y = 315.;
            game.step(0.01, &ctx);
        }
        assert_eq!(game.lives, 0);
    }
}

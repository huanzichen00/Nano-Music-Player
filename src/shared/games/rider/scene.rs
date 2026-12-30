use super::*;
type Color = Rgb<u8>;
const WHITE: Color = Rgb([255, 248, 222]);
const DARK: Color = Rgb([25, 20, 51]);
const GOLD: Color = Rgb([255, 208, 80]);
const STAR: Color = Rgb([255, 121, 207]);
const PINK: Color = Rgb([255, 70, 116]);

fn sky(theme: usize) -> (Color, Color, Color) {
    match theme {
        0 => (Rgb([25, 22, 75]), Rgb([173, 59, 167]), Rgb([76, 249, 255])),
        1 => (
            Rgb([131, 52, 125]),
            Rgb([255, 155, 80]),
            Rgb([255, 222, 125]),
        ),
        2 => (Rgb([11, 26, 70]), Rgb([69, 117, 174]), Rgb([187, 231, 255])),
        _ => (Rgb([9, 10, 48]), Rgb([72, 36, 122]), Rgb([204, 152, 255])),
    }
}

fn landscape(img: &mut RgbImage, theme: usize, t: f32, accent: Color) {
    let slow = (t * 7.) as i32;
    for i in 0..60 {
        let x = (i * 83 - slow).rem_euclid(240);
        let y = (i * 47 + i * i * 17 + if theme == 2 { (t * 27.) as i32 } else { 0 }) % 222;
        rect(img, x, y, 2, 2, if i % 3 == 0 { WHITE } else { accent });
        if i % 13 == 0 {
            rect(img, x - 2, y, 6, 1, WHITE);
            rect(img, x, y - 2, 1, 6, WHITE);
        }
    }
    let sun = if theme == 1 { GOLD } else { accent };
    let y = if theme == 1 { 127 } else { 66 };
    disc(img, 164, y, 31, sun);
    match theme {
        0 => {
            for i in 0..5 {
                rect(img, 132, y + i * 6, 65, 1 + i / 2, Rgb([128, 49, 151]));
            }
            for layer in 0..2 {
                for i in 0..14 {
                    let x = (i * 22 - slow * (layer + 1)).rem_euclid(308) - 28;
                    let y = 99 + ((i * 31 + i * i * 17) % 72) + layer * 37;
                    let color = if layer == 0 { Rgb([78, 41, 123]) } else { DARK };
                    rect(img, x, y, 21, 230 - y, color);
                    rect(img, x + 5, y - 7, 9, 7, color);
                    rect(img, x + 8, y - 18, 1, 18, accent);
                    for k in 0..(230 - y) / 8 {
                        rect(
                            img,
                            x + 3,
                            y + 4 + k * 8,
                            if (k + i) % 3 == 0 { 14 } else { 5 },
                            2,
                            if i % 2 == 0 { PINK } else { accent },
                        );
                    }
                }
            }
        }
        1 => {
            for i in 0..4 {
                rect(img, 128, y + i * 6, 72, 2, Rgb([255, 160, 86]));
            }
            rect(img, 0, 155, 240, 76, Rgb([131, 70, 135]));
            for i in 0..36 {
                let x = (i * 73 - slow * 2).rem_euclid(250);
                rect(
                    img,
                    x,
                    156 + i * 2,
                    8 + i % 11,
                    1,
                    if (x - 164).abs() < 35 { GOLD } else { PINK },
                );
            }
            for i in 0..3 {
                let x = (i * 116 - slow * 3).rem_euclid(348) - 32;
                for j in 0..23 {
                    rect(img, x + j / 3, 222 - j * 4, 5, 5, DARK);
                }
                for dir in [-1, 1] {
                    for j in 0..8 {
                        rect(
                            img,
                            x + 7 + dir * j * 3,
                            130 - j * 3 + j * j / 2,
                            5,
                            5,
                            DARK,
                        );
                        rect(img, x + 7 + dir * j * 2, 130 + j * 2, 4, 6, DARK);
                    }
                }
            }
        }
        2 => {
            for i in 0..7 {
                let x = (i * 60 - slow).rem_euclid(420) - 75;
                let peak = 90 + (i * 31) % 50;
                for j in 0..(226 - peak) / 2 {
                    rect(
                        img,
                        x - j * 2,
                        peak + 2 * j,
                        4 * j + 2,
                        2,
                        if j < 7 { WHITE } else { Rgb([48, 65, 111]) },
                    );
                }
            }
            for i in 0..6 {
                let x = (i * 68 - (t * 48.) as i32).rem_euclid(408) - 72;
                rect(img, x, 171, 66, 39, DARK);
                rect(img, x, 169, 66, 3, WHITE);
                rect(img, x, 199, 66, 3, PINK);
                for j in 0..4 {
                    rect(img, x + 5 + j * 15, 179, 10, 12, GOLD);
                }
                for j in 0..2 {
                    disc(img, x + 12 + j * 40, 211, 5, DARK);
                }
            }
            rect(img, 0, 216, 240, 2, WHITE);
        }
        _ => {
            for i in -51..=51 {
                rect(img, 164 + i, 66 - i / 4, 2, 4, WHITE);
            }
            disc(img, 42, 128, 15, PINK);
            disc(img, 39, 124, 12, Rgb([255, 128, 152]));
            for i in 0..10 {
                let x = (i * 37 - slow * 4).rem_euclid(370) - 25;
                let y = 170 + (i * 17) % 40;
                disc(img, x, y, 8 + i % 7, DARK);
                disc(img, x - 3, y - 4, 4, Rgb([91, 71, 134]));
            }
        }
    }
}

// Pixel sprite with a headband, ear cups, scarf and alternating stride.
fn runner(img: &mut RgbImage, feet: i32, t: f32, jumping: bool, hit: bool) {
    let x = HERO as i32 - 10;
    let frames = (t * 9.) as i32 % 2;
    let y = feet - 32 + if !jumping { frames } else { 0 };
    let suit = if hit { PINK } else { WHITE };
    for (dx, dy, w, h, c) in [
        (3, 2, 17, 15, DARK),
        (6, 0, 11, 2, DARK),
        (6, 3, 11, 3, suit),
        (4, 6, 3, 8, suit),
        (10, 8, 11, 7, suit),
        (16, 9, 2, 4, DARK),
        (2, 9, 6, 7, GOLD),
        (5, 16, 12, 11, DARK),
        (8, 18, 7, 7, suit),
        (3, 16, 14, 3, PINK),
        (-6, 15 + frames, 11, 3, PINK),
        (-10, 13 + frames, 5, 3, PINK),
        (1, 21, 5, 4, GOLD),
    ] {
        rect(img, x + dx, y + dy, w, h, c);
    }
    let stride = if jumping || frames == 0 { 4 } else { 0 };
    rect(img, x + 5 - stride, y + 26, 6, 5, DARK);
    rect(img, x + 12 + stride, y + 26, 5, 5, DARK);
    rect(img, x + 5 - stride, y + 30, 7, 3, suit);
    rect(
        img,
        x + 12 + stride,
        y + if jumping { 27 } else { 30 },
        7,
        3,
        suit,
    );
}

fn star(img: &mut RgbImage, x: i32, y: i32) {
    for (row, mask) in [
        0b00000100000,
        0b00001110000,
        0b00001110000,
        0b11111111111,
        0b01111111110,
        0b00111111100,
        0b00111111100,
        0b00111011100,
        0b01110001110,
        0b01000000010,
    ]
    .iter()
    .enumerate()
    {
        for bit in 0..11 {
            if mask & (1 << bit) != 0 {
                rect(img, x + bit - 5, y + row as i32 - 5, 1, 1, STAR);
            }
        }
    }
    rect(img, x - 1, y - 2, 2, 2, WHITE);
}

impl Rider {
    pub(super) fn render(&self) -> RgbImage {
        let t = self.time;
        let theme = self.theme;
        let (top, bottom, accent) = sky(theme);
        let mut img = RgbImage::new(240, 306);
        for (y, row) in img.rows_mut().enumerate() {
            let f = (y as f32 / 180.).min(1.);
            let color = Rgb(std::array::from_fn(|i| {
                (top[i] as f32 * (1. - f) + bottom[i] as f32 * f) as u8
            }));
            for p in row {
                *p = color;
            }
        }
        landscape(&mut img, theme, t, accent);
        rect(&mut img, 0, 230, 240, 76, DARK);
        rect(&mut img, 0, 228, 240, 4, accent);
        let ms = self.timing.ms;
        let from = self
            .beats
            .partition_point(|b| b.time < t - ms as f32 / 1000. - 0.74);
        let visible = self.beats[from..]
            .iter()
            .map(|b| b.delayed(ms))
            .take_while(|b| b.time < t + 1.65);
        let cyan = Rgb([84, 238, 255]);
        let boosted = self.double_left > 0;
        let rail = if boosted { STAR } else { Rgb([86, 75, 129]) };
        if boosted {
            rect(&mut img, 0, 228, 240, 4, GOLD);
            for j in 0..10 {
                let x = (j * 29 - (t * SPEED * 1.7) as i32).rem_euclid(270) - 30;
                rect(
                    &mut img,
                    x,
                    211 - j * 9,
                    8 + j,
                    1,
                    if j % 2 == 0 { GOLD } else { WHITE },
                );
            }
        }
        let mut pulse = 0.;
        for beat in visible.clone() {
            let x = (HERO + (beat.time - t) * SPEED).round() as i32;
            // Only playable cues should pulse the timing ring. Background
            // transients still appear in the waveform beneath the rail.
            if beat.height > 0 && beat.time >= self.start {
                for cue in [Some(beat.time), beat.release, beat.star]
                    .into_iter()
                    .flatten()
                {
                    if t >= cue {
                        pulse = f32::max(pulse, 1. - (t - cue) * 6.);
                    }
                }
            }
            let wave = (beat.power * 14.) as i32;
            for i in -4i32..=4 {
                let h = (wave - i.abs() * 3).max(1);
                rect(&mut img, x + i * 4, 281 - h, 2, h, rail);
            }
        }
        let ring = HERO as i32;
        rect(&mut img, 0, 250, 240, 2, rail);
        disc(&mut img, ring, 251, 12 + (pulse * 3.) as i32, WHITE);
        disc(&mut img, ring, 251, 10, if self.held { cyan } else { DARK });
        for beat in visible {
            if beat.time < self.start || beat.height == 0 {
                continue;
            }
            let color = if beat.long() { cyan } else { GOLD };
            let x = (HERO + (beat.time - t) * SPEED).round() as i32;
            let wall = (HERO + (beat.contact() - t) * SPEED).round() as i32;
            let y = 228 - beat.height;
            rect(&mut img, wall - 11, y - 2, 22, beat.height + 2, DARK);
            rect(&mut img, wall - 9, y, 18, beat.height, color);
            rect(&mut img, wall - 9, y, 18, 3, WHITE);
            for j in 0..if beat.long() { 2 } else { 1 } {
                for i in -5i32..=5 {
                    rect(&mut img, wall + i, y + 6 + i.abs() + j * 10, 1, 3, DARK);
                }
            }
            if let Some(at) = beat.release {
                let end = (HERO + (at - t) * SPEED).round() as i32;
                rect(&mut img, x, 248, end - x, 6, cyan);
                for (radius, fill) in [
                    (9i32, DARK),
                    (7, Rgb([114, 255, 203])),
                    (4, DARK),
                    (2, WHITE),
                ] {
                    for dy in -radius..=radius {
                        let w = radius - dy.abs();
                        rect(&mut img, end - w, 251 + dy, 2 * w + 1, 1, fill);
                    }
                }
            } else if beat.long() {
                rect(&mut img, x, 248, 26, 6, cyan);
                rect(&mut img, x + 24, 245, 3, 12, cyan);
            }
            if let Some(at) = beat.star
                && self.collected != Some(at)
                && at >= t - 0.10
            {
                let sx = (HERO + (at - t) * SPEED).round() as i32;
                disc(&mut img, sx, 251, 8, DARK);
                star(&mut img, sx, 251);
            }
            if beat.time >= t - 0.12 {
                disc(&mut img, x, 251, 7, color);
                disc(&mut img, x, 251, 3, DARK);
            }
        }
        if self.points > 0 && self.flash > t {
            let radius = 9. + 60. * (0.48 - (self.flash - t));
            for i in 0..8 {
                let (dy, dx) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
                let x = ring + (dx * radius) as i32;
                let y = 210 - self.y as i32 + (dy * radius) as i32;
                if self.collected.is_some_and(|at| (at - t).abs() < 0.4) && i % 2 == 0 {
                    star(&mut img, x, y);
                } else {
                    rect(&mut img, x, y, 3, 3, if i % 2 == 0 { GOLD } else { WHITE });
                }
            }
        }
        runner(
            &mut img,
            228 - self.y as i32,
            t,
            self.y > 0.,
            self.points == 0 && t < self.flash,
        );
        rect(&mut img, 10, 290, 220, 4, Rgb([69, 60, 105]));
        rect(
            &mut img,
            10,
            290,
            (220. * (t / self.duration).min(1.)) as i32,
            4,
            accent,
        );
        img
    }
}

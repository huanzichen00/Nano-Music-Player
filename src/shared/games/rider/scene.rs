use super::*;
type Color = Rgb<u8>;
const WHITE: Color = Rgb([255, 248, 222]);
const DARK: Color = Rgb([25, 20, 51]);
const GOLD: Color = Rgb([255, 208, 80]);
const STAR: Color = Rgb([255, 121, 207]);
const VIOLET: Color = Rgb([202, 128, 255]);
const CORAL: Color = Rgb([255, 86, 102]);
const PINK: Color = Rgb([255, 70, 116]);

const SPECTRUM: [Color; 6] = [
    CORAL,
    GOLD,
    Rgb([94, 255, 170]),
    Rgb([70, 227, 255]),
    VIOLET,
    STAR,
];

fn fever_lights(img: &mut RgbImage, t: f32, pulse: f32) {
    let offset = (t * SPEED * 1.8) as i32;
    for x in 0..240 {
        let phase = (x + offset).rem_euclid(144) as usize;
        let a = SPECTRUM[phase / 24];
        let b = SPECTRUM[(phase / 24 + 1) % SPECTRUM.len()];
        let c = mix(a, b, (phase as u16 % 24) * 10);
        rect(img, x, 228, 1, 4, c);
        rect(img, x, 228, 1, 1, mix(c, WHITE, 155));
        if phase % 24 < 14 {
            rect(img, x, 224, 1, 2, c);
        }
    }
    for j in 0..14 {
        let x = (j * 67 - offset - offset * (j % 3) / 4).rem_euclid(300) - 60;
        let y = 215 - j * 10;
        let width = 10 + j % 5 * 4 + (pulse * 12.) as i32;
        let color = SPECTRUM[j as usize % SPECTRUM.len()];
        rect(img, x, y, width, 1, color);
        rect(img, x, y, 4, 1, WHITE);
    }
}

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

// Integer blending keeps glows cheap on the 240 px software canvas.
fn mix(a: Color, b: Color, amount: u16) -> Color {
    Rgb(std::array::from_fn(|i| {
        ((a[i] as u16 * (256 - amount) + b[i] as u16 * amount) >> 8) as u8
    }))
}

fn glow(img: &mut RgbImage, x: i32, y: i32, radius: i32, color: Color, strength: u16) {
    let rr = radius * radius;
    for py in (y - radius).max(0)..=(y + radius).min(228) {
        for px in (x - radius).max(0)..=(x + radius).min(239) {
            let d = (py - y).pow(2) + (px - x).pow(2);
            if d < rr {
                let f = (rr - d) * 256 / rr;
                let pixel = img.get_pixel_mut(px as u32, py as u32);
                *pixel = mix(*pixel, color, (strength as i32 * f * f >> 16) as u16);
            }
        }
    }
}

fn burst(img: &mut RgbImage, x: i32, y: i32, age: f32, tint: Color) {
    if !(0.0..0.46).contains(&age) {
        return;
    }
    let p = age / 0.46;
    for k in 0..12 {
        let (dy, dx) = (k as f32 * std::f32::consts::TAU / 12. + 0.18).sin_cos();
        let speed = if k % 2 == 0 { 43. } else { 29. };
        for j in 0..3 {
            let u = (p - j as f32 * 0.046).max(0.);
            let r = 3. + speed * (2. * u - u * u);
            let xx = x + (dx * r) as i32;
            let yy = y + (dy * r + 19. * u * u) as i32;
            let size = if j == 0 && p < 0.72 { 3 } else { 1 };
            if yy < 216 && xx > 4 && xx < 235 {
                rect(
                    img,
                    xx,
                    yy,
                    size,
                    size,
                    if j == 0 && k % 2 == 0 { WHITE } else { tint },
                );
            }
        }
    }
}

impl Rider {
    // Reconstruct the recent arc behind the scarf from vertical velocity.
    // Absolute song time also freezes the trail when playback is paused.
    fn trail(&self, img: &mut RgbImage, boosted: bool) {
        let tint = if self.flight.diving {
            CORAL
        } else if self.flight.gravity > 0. {
            VIOLET
        } else if boosted {
            GOLD
        } else if self.held {
            Rgb([97, 245, 255])
        } else {
            PINK
        };
        let feet = 228 - self.flight.ground - self.y as i32;
        let shadow = 11 - (self.y / 12.) as i32;
        rect(
            img,
            HERO as i32 - shadow,
            226 - self.flight.ground,
            shadow * 2,
            2,
            DARK,
        );
        if boosted {
            glow(img, HERO as i32, feet - 16, 32, GOLD, 115);
        }
        if self.y < 2. && !boosted {
            return;
        }
        let gravity = self.gravity();
        for step in (0..17).rev() {
            let dt = step as f32 * 2. / SPEED;
            let height = self.y - self.vy * dt - gravity * dt * dt * 0.5;
            if height < 0. && self.y >= 2. {
                continue;
            }
            let x = HERO as i32 - 8 - step * 2;
            let y = 212 - self.flight.ground - height.clamp(0., 133.) as i32;
            if boosted {
                let wave = ((self.time * 15. - step as f32 * 0.4).sin() * 2.) as i32;
                for (row, color) in SPECTRUM.iter().enumerate() {
                    rect(
                        img,
                        x,
                        y + wave + row as i32 * 2 - 6,
                        2,
                        2,
                        mix(DARK, *color, (255 - step * 9) as u16),
                    );
                }
                continue;
            }
            let w = 1 + (17 - step) / 5;
            let c = mix(DARK, tint, (255 - step * 11) as u16);
            rect(img, x, y - w, 2, w * 2, c);
            if step < 12 {
                rect(img, x, y - 1, 2, 2, mix(c, WHITE, 120));
            }
            if step % 4 == 0 {
                rect(img, x, y + 6 + step / 2, 2, 2, tint);
            }
        }
        glow(img, HERO as i32, feet - 16, 24, tint, 86);
    }
}

fn landscape(img: &mut RgbImage, theme: usize, t: f32, accent: Color, beat: f32) {
    let slow = (t * 7.) as i32;
    let sun = if theme == 1 { GOLD } else { accent };
    let y = if theme == 1 { 127 } else { 66 };
    glow(img, 164, y, 84, sun, 108 + (beat * 52.) as u16);
    // Long, low contrast ribbons in the snow sky and high clouds at dusk.
    if theme == 2 {
        for x in (0..240).step_by(2) {
            let wave = (x as f32 * 0.034 + t * 0.45).sin();
            let py = 56 + (wave * 13. + (x as f32 * 0.079 - t * 0.6).cos() * 6.) as i32;
            for j in 0..8 {
                let tint = mix(accent, Rgb([63, 255, 194]), (128. + 100. * wave) as u16);
                let bg = *img.get_pixel(x, (py + j * 4) as u32);
                rect(
                    img,
                    x as i32,
                    py + j * 4,
                    2,
                    4,
                    mix(bg, tint, (j * 11) as u16),
                );
            }
        }
    } else if theme == 1 {
        for i in 0..12 {
            let x = (i * 61 - slow / 2).rem_euclid(310) - 62;
            let y = 45 + (37 * i) % 94;
            rect(img, x, y, 17 + i * 3, 2, Rgb([250, 154, 126]));
            rect(img, x + 10, y - 3, 7 + i, 3, Rgb([250, 154, 126]));
        }
    } else {
        // Occasional diagonal shooting stars in the night themes.
        for (start, speed) in [(0., 1.0), (3.7, 1.3)] {
            let age = (t * speed + start).rem_euclid(8.);
            if age < 1.4 {
                for k in 0..18 {
                    let x = 258 - (age * 210.) as i32 + k * 3;
                    let y = 35 + (age * 70.) as i32 - k;
                    rect(
                        img,
                        x,
                        y,
                        3,
                        if k < 2 { 2 } else { 1 },
                        mix(WHITE, accent, (k * 14) as u16),
                    );
                }
            }
        }
    }
    for i in 0..60 {
        let x = (i * 83 - slow).rem_euclid(240);
        let y = (i * 47 + i * i * 17 + if theme == 2 { (t * 27.) as i32 } else { 0 }) % 222;
        rect(img, x, y, 2, 2, if i % 3 == 0 { WHITE } else { accent });
        if i % 13 == 0 {
            rect(img, x - 2, y, 6, 1, WHITE);
            rect(img, x, y - 2, 1, 6, WHITE);
        }
    }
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

        let ms = self.timing.ms;
        let from = self
            .beats
            .partition_point(|b| b.time < t - ms as f32 / 1000. - 2.1);
        let visible = self.beats[from..]
            .iter()
            .map(|b| b.delayed(ms))
            .take_while(|b| b.time < t + 1.65);
        let pulse = visible
            .clone()
            .filter(|b| b.height > 0 && b.time >= self.start && t >= b.time)
            .map(|b| 1. - (t - b.time) * 6.)
            .fold(0., f32::max);
        landscape(&mut img, theme, t, accent, pulse);
        rect(&mut img, 0, 230, 240, 76, DARK);
        rect(&mut img, 0, 228, 240, 4, accent);
        let cyan = Rgb([84, 238, 255]);
        let boosted = self.double_left > 0;
        let rail = if boosted { STAR } else { Rgb([86, 75, 129]) };
        if boosted {
            fever_lights(&mut img, t, pulse);
        }
        if let Some(end) = self.fever_end {
            for (i, x) in [54, 189, 122].into_iter().enumerate() {
                burst(
                    &mut img,
                    x,
                    95 + 19 * i as i32,
                    t - end - i as f32 * 0.085,
                    SPECTRUM[i * 2],
                );
            }
        }

        for beat in visible.clone() {
            let x = (HERO + (beat.time - t) * SPEED).round() as i32;
            let wave = (beat.power * 14.) as i32;
            for i in -4i32..=4 {
                let h = (wave - i.abs() * 3).max(1);
                rect(&mut img, x + i * 4, 281 - h, 2, h, rail);
            }
        }
        // Deck edges pass the runner at wall contact. Upper decks float
        // above the baseline, lower ones form solid stairs.
        for b in visible
            .clone()
            .filter(|b| b.height > 0 && b.terrain.landing > 0)
        {
            let x = (HERO + (b.contact() - t) * SPEED).round() as i32;
            let y = 228 - b.terrain.landing;
            let width = (b.terrain.width * SPEED).round() as i32;
            let floating = b.terrain.landing >= 24;
            let edge = if floating { VIOLET } else { accent };
            rect(
                &mut img,
                x,
                y,
                width,
                if floating { 10 } else { 231 - y },
                DARK,
            );
            rect(&mut img, x, y, width, 3, edge);
            rect(&mut img, x, y, width, 1, WHITE);
            for dx in (4..width - 4).step_by(12) {
                rect(&mut img, x + dx, y + 5, 6, 2, mix(DARK, edge, 153));
            }
            if floating {
                for dx in [11, width - 14] {
                    rect(&mut img, x + dx, y + 10, 4, 3, edge);
                    rect(
                        &mut img,
                        x + dx + 1,
                        y + 13,
                        2,
                        2 + (t * 12.) as i32 % 3,
                        cyan,
                    );
                }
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
            let y = 228 - beat.terrain.base - beat.height;
            glow(&mut img, wall, y + 2, 19, color, 75);
            rect(&mut img, wall - 11, y - 2, 22, beat.height + 2, DARK);
            rect(&mut img, wall - 9, y, 18, beat.height, color);
            rect(&mut img, wall - 9, y, 18, 3, WHITE);
            rect(
                &mut img,
                wall - 9,
                y + 3,
                2,
                beat.height - 3,
                mix(WHITE, color, 98),
            );
            rect(
                &mut img,
                wall + 6,
                y + 3,
                3,
                beat.height - 3,
                mix(color, DARK, 90),
            );
            for k in 0..(beat.height - 12) / 6 {
                rect(
                    &mut img,
                    wall - 7,
                    225 - beat.terrain.base - 6 * k,
                    13,
                    2,
                    mix(color, DARK, (98 - k * 9) as u16),
                );
            }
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
            for at in beat.stars(self.dense) {
                if self.collected.is_some_and(|last| at <= last) || at < t - STAR_WINDOW {
                    continue;
                }
                let sx = (HERO + (at - t) * SPEED).round() as i32;
                disc(&mut img, sx, 251, 8, DARK);
                match beat.action(at, self.dense) {
                    aerial::Action::Star => star(&mut img, sx, 251),
                    aerial::Action::Jump => {
                        disc(&mut img, sx, 251, 8, VIOLET);
                        disc(&mut img, sx, 251, 6, DARK);
                        disc(&mut img, sx, 251, 4, VIOLET);
                        disc(&mut img, sx, 251, 2, WHITE);
                    }
                    aerial::Action::Dive => {
                        for i in -6i32..=6 {
                            rect(&mut img, sx + i, 254 - i.abs(), 1, 3, CORAL);
                        }
                        rect(&mut img, sx - 1, 244, 3, 10, CORAL);
                    }
                }
            }
            if beat.time >= t - 0.12 {
                disc(&mut img, x, 251, 7, color);
                disc(&mut img, x, 251, 3, DARK);
            }
        }
        self.trail(&mut img, boosted);
        if let Some(at) = self.flight.landing_at {
            let p = (t - at) / 0.24;
            if (0.0..1.).contains(&p) {
                for side in [-1, 1] {
                    for k in 0..5 {
                        let x = ring + side * (7 + (p * (22. + k as f32 * 6.)) as i32);
                        let y = 225
                            - self.flight.ground
                            - (p * (1. - p) * ((k + 1) * 14) as f32) as i32;
                        rect(&mut img, x, y, 4, 2, if k % 2 == 0 { CORAL } else { GOLD });
                    }
                }
            }
        }
        // A star collected right after the fourth hit updates feedback
        // without cancelling the relay celebration.
        if self.relay.celebrate_until > t {
            let age = 0.48 - (self.relay.celebrate_until - t);
            burst(&mut img, 112, 111, age, GOLD);
            burst(&mut img, 189, 94, age - 0.065, cyan);
            if self.relay.flawless {
                burst(&mut img, 154, 137, age - 0.115, STAR);
            }
        }
        if self.points > 0 && self.flash > t {
            let radius = 9. + 60. * (0.48 - (self.flash - t));
            for i in 0..8 {
                let (dy, dx) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
                let x = ring + (dx * radius) as i32;
                let y = 210 - self.flight.ground - self.y as i32 + (dy * radius) as i32;
                if self.collected.is_some_and(|at| (at - t).abs() < 0.4) && i % 2 == 0 {
                    star(&mut img, x, y);
                } else {
                    rect(&mut img, x, y, 3, 3, if i % 2 == 0 { GOLD } else { WHITE });
                }
            }
        }
        runner(
            &mut img,
            228 - self.flight.ground - self.y as i32,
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

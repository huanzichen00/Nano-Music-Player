use super::*;
use crate::{
    audio::engine::{AudioCommand, AudioEvent, Engine},
    library::statistics::SmartPlaylist,
};
use rand::seq::SliceRandom;
use slint::Model;
use std::collections::{HashMap, HashSet};

struct Question {
    path: PathBuf,
    artist: String,
    choices: [String; 4],
    answer: usize,
    start: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Easy,
    Hard,
    Cover,
    Memory,
}

impl Mode {
    fn seconds(self) -> f32 {
        if self == Self::Hard { 3. } else { 10. }
    }
}

fn questions(ctx: &Context, mode: Mode) -> Vec<Question> {
    let mut rng = rand::rng();
    let mut tracks: Vec<_> = ctx
        .tracks
        .iter()
        .filter(|t| !t.title.trim().is_empty() && ctx.available(t))
        .collect();
    tracks.shuffle(&mut rng);
    let mut history = HashSet::new();
    if mode == Mode::Memory {
        let recent = ctx
            .smart
            .get(&SmartPlaylist::RecentlyPlayed)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let rank: HashMap<_, _> = recent.iter().enumerate().map(|(i, p)| (p, i)).collect();
        if let Some(top) = ctx.smart.get(&SmartPlaylist::MostPlayed) {
            for (i, path) in top.iter().enumerate() {
                if let Some(&age) = rank.get(path)
                    && age >= recent.len().div_ceil(2)
                    && i < top.len().div_ceil(2)
                {
                    history.insert(path);
                }
            }
        }
    }
    let mut artists = HashMap::<_, Vec<_>>::new();
    if mode == Mode::Hard {
        for &t in &tracks {
            artists.entry(&t.artist).or_default().push(t);
        }
    }
    if tracks
        .iter()
        .map(|t| t.title.trim().to_lowercase())
        .collect::<HashSet<_>>()
        .len()
        < 4
    {
        return vec![];
    }
    if mode == Mode::Cover
        && tracks
            .iter()
            .filter(|t| !t.artwork.is_empty())
            .map(|t| (&t.artist, &t.album))
            .collect::<HashSet<_>>()
            .len()
            < 4
    {
        return vec![];
    }
    let mut used = HashSet::new();
    let mut deck = vec![];
    for &t in &tracks {
        if mode == Mode::Memory && !history.contains(&t.path) {
            continue;
        }
        if mode == Mode::Cover && t.artwork.is_empty() {
            continue;
        }
        if mode != Mode::Cover && t.duration < f64::from(mode.seconds()) {
            continue;
        }
        if mode == Mode::Hard && t.artist.trim().is_empty() {
            continue;
        }
        let key = t.title.trim().to_lowercase();
        if used.contains(&key) {
            continue;
        }
        let pool = if mode == Mode::Hard {
            &artists[&t.artist]
        } else {
            &tracks
        };
        let mut choices = vec![t];
        let mut titles = HashSet::from([key.clone()]);
        let offset = rand::random_range(0..pool.len());
        for &other in pool[offset..].iter().chain(&pool[..offset]) {
            if mode == Mode::Cover
                && (other.artwork.is_empty()
                    || (t.album == other.album && t.artist == other.artist)
                    || t.artwork == other.artwork)
            {
                continue;
            }
            if titles.insert(other.title.trim().to_lowercase()) {
                choices.push(other);
            }
            if choices.len() == 4 {
                break;
            }
        }
        if choices.len() != 4 {
            continue;
        }
        used.insert(key);
        choices.shuffle(&mut rng);
        let answer = choices.iter().position(|o| o.path == t.path).unwrap();
        let remaining = (t.duration - f64::from(mode.seconds())).max(0.);
        deck.push(Question {
            path: t.path.clone(),
            artist: t.artist.clone(),
            answer,
            choices: std::array::from_fn(|i| choices[i].title.clone()),
            start: remaining * rand::random_range(0.1..0.85),
        });
        if deck.len() == 10 {
            break;
        }
    }
    deck
}

pub(super) struct Quiz {
    deck: Vec<Question>,
    mode: Mode,
    index: usize,
    hits: usize,
    preview: Option<Engine>,
    resume: Option<PathBuf>,
    started: Instant,
    loading: bool,
    cover: Option<RgbImage>,
    reveal: i32,
    volume: f32,
}

fn rows(g: &Games, entries: impl IntoIterator<Item = String>) {
    g.set_choices(ModelRc::new(VecModel::from(
        entries.into_iter().map(Into::into).collect::<Vec<_>>(),
    )));
    g.set_cursor(0);
}

impl Quiz {
    pub fn new(g: &Games) -> Self {
        g.set_page("modes".into());
        g.set_prompt("".into());
        rows(
            g,
            ["Easy · 10 s", "Hard · 3 s", "Cover art", "Rediscover"].map(str::to_owned),
        );
        Self {
            deck: vec![],
            mode: Mode::Easy,
            index: 0,
            hits: 0,
            preview: None,
            resume: None,
            started: Instant::now(),
            loading: false,
            cover: None,
            reveal: 0,
            volume: 0.,
        }
    }
    pub fn owns_output(&self) -> bool {
        self.preview.is_some()
    }
    pub fn finish(&mut self, ctx: &Context) -> Option<Request> {
        self.preview = None;
        let path = self.resume.take()?;
        (ctx.current.is_some_and(|t| t.path == path) && !ctx.playing).then_some(Request::Resume)
    }
    fn begin(&mut self, g: &Games, ctx: &Context) -> Option<Request> {
        self.mode = match g.get_cursor() {
            1 => Mode::Hard,
            2 => Mode::Cover,
            3 => Mode::Memory,
            _ => Mode::Easy,
        };
        self.deck = questions(ctx, self.mode);
        let audio = self.mode != Mode::Cover;
        if audio && (ctx.other_media || ctx.volume == 0.) {
            g.set_prompt("Enable music audio first".into());
            return None;
        }
        if self.deck.is_empty() {
            g.set_prompt(
                match self.mode {
                    Mode::Hard => "Need 4 songs by one artist",
                    Mode::Cover => "Need 4 different covers",
                    Mode::Memory => "Need older listening history",
                    _ => "Need 4 different song titles",
                }
                .into(),
            );
            return None;
        }
        if audio && !(ctx.prepare_preview)() {
            g.set_prompt("Preview unavailable".into());
            return None;
        }
        self.preview =
            audio.then(|| Engine::preview(std::time::Duration::from_secs_f32(self.mode.seconds())));
        if audio && ctx.playing {
            self.resume = ctx.current.map(|t| t.path.clone());
        }
        self.ask(g, ctx);
        self.resume.is_some().then_some(Request::Pause)
    }
    fn ask(&mut self, g: &Games, ctx: &Context) {
        let q = &self.deck[self.index];
        g.set_page("question".into());
        g.set_status(format!("{:02} / {:02}", self.index + 1, self.deck.len()).into());
        g.set_prompt("".into());
        rows(g, q.choices.clone());
        g.set_answer(-1);
        g.set_pick(-1);
        self.cover = ctx
            .tracks
            .iter()
            .find(|t| t.path == q.path)
            .and_then(|t| crate::shared::artwork::decode_thumbnail(&t.artwork, 176))
            .map(|img| image::DynamicImage::ImageRgba8(img).into_rgb8());
        g.set_frame(Image::default());
        self.reveal = -1;
        self.started = Instant::now();
        self.loading = self.preview.is_some();
        self.volume = ctx.volume;
        g.set_remaining(1.);
        g.set_ticking(true);
        if let Some(engine) = &self.preview {
            g.set_prompt("Loading…".into());
            if engine
                .send(AudioCommand::LoadAt {
                    id: self.index,
                    path: q.path.clone(),
                    volume: ctx.volume,
                    paused: false,
                    start: q.start,
                    speed: 1.,
                })
                .is_err()
            {
                self.answer(g, -2);
            }
        } else if self.cover.is_none() {
            self.answer(g, -2);
        } else {
            self.tick(g, ctx);
        }
    }
    fn tick(&mut self, g: &Games, ctx: &Context) {
        if let Some(engine) = &self.preview {
            if ctx.volume != self.volume {
                self.volume = ctx.volume;
                let _ = engine.send(AudioCommand::Volume(ctx.volume));
            }
            while let Ok(event) = engine.events.try_recv() {
                match event {
                    AudioEvent::Progress { id, .. } if id == self.index && self.loading => {
                        self.started = Instant::now();
                        self.loading = false;
                        g.set_prompt("".into());
                    }
                    AudioEvent::Error { .. } => return self.answer(g, -2),
                    AudioEvent::Finished(id) if id == self.index => return self.answer(g, -1),
                    _ => (),
                }
            }
            if self.loading {
                if self.started.elapsed().as_secs() > 8 {
                    self.answer(g, -2);
                }
                return;
            }
        }
        let remaining = (1. - self.started.elapsed().as_secs_f32() / self.mode.seconds()).max(0.);
        g.set_remaining(remaining);
        if remaining == 0. {
            return self.answer(g, -1);
        }
        let step = ((1. - remaining) * 10.) as i32;
        if let Some(cover) = &self.cover
            && self.mode == Mode::Cover
            && step != self.reveal
        {
            self.reveal = step;
            let blurred = image::imageops::blur(cover, 1. + (9 - step) as f32 * 1.4);
            g.set_frame(frame(&blurred));
        }
    }
    fn answer(&mut self, g: &Games, pick: i32) {
        if let Some(engine) = &self.preview {
            let _ = engine.send(AudioCommand::Stop { handoff: 0 });
        }
        g.set_ticking(false);
        let q = &self.deck[self.index];
        if pick == q.answer as i32 {
            self.hits += 1;
            g.set_score(g.get_score() + 100 + (900. * g.get_remaining()).round() as i32);
        }
        if let Some(pic) = &self.cover {
            g.set_frame(frame(pic));
        }
        g.set_page("answer".into());
        g.set_pick(pick);
        g.set_answer(q.answer as i32);
        g.set_prompt(
            if pick == -2 {
                "Preview unavailable"
            } else if pick == -1 {
                "Time up"
            } else if pick == q.answer as i32 {
                "Correct!"
            } else {
                "Next question"
            }
            .into(),
        );
    }
    pub fn input(&mut self, g: &Games, key: &str, value: f32, ctx: &Context) -> Option<Request> {
        let page = g.get_page();
        if key == "tick" && page == "question" {
            self.tick(g, ctx);
            return None;
        }
        if key == "star" && page != "results" {
            return None;
        }
        let count = g.get_choices().row_count() as i32;
        match key {
            "up" | "down" => {
                g.set_cursor((g.get_cursor() + if key == "up" { -1 } else { 1 }).rem_euclid(count));
                return None;
            }
            "choice" | "star" if (0..count).contains(&(value as i32)) => g.set_cursor(value as i32),
            "go" => (),
            _ => return None,
        }
        match page.as_str() {
            "modes" => return self.begin(g, ctx),
            "question" if !self.loading => self.answer(g, g.get_cursor()),
            "answer" => {
                self.index += 1;
                if self.index == self.deck.len() {
                    g.set_page("results".into());
                    g.set_prompt("Play · ★ Rate 5 stars".into());
                    g.set_status(format!("✓  {} / {}", self.hits, self.deck.len()).into());
                    rows(
                        g,
                        self.deck
                            .iter()
                            .map(|q| format!("{} · {}", q.choices[q.answer], q.artist)),
                    );
                    return self.finish(ctx);
                }
                self.ask(g, ctx);
            }
            "results" => {
                let path = self.deck[g.get_cursor() as usize].path.clone();
                if !ctx
                    .tracks
                    .iter()
                    .any(|t| t.path == path && ctx.available(t))
                {
                    return None;
                }
                if key == "star" {
                    return Some(Request::Favorite(path));
                }
                return Some(Request::Play(path));
            }
            _ => (),
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hard_and_memory_pools_follow_artist_and_listening_order() {
        let tracks: Vec<_> = (0..6)
            .map(|i| Track {
                path: format!("{i}.wav").into(),
                title: format!("Track {i}"),
                album: String::new(),
                artist: if i < 4 { "Band" } else { "Solo" }.into(),
                genre: String::new(),
                number: 1,
                duration: 60.,
                artwork: vec![],
                lyrics: Default::default(),
            })
            .collect();
        let smart = HashMap::from([
            (
                SmartPlaylist::MostPlayed,
                tracks.iter().map(|t| t.path.clone()).collect(),
            ),
            (
                SmartPlaylist::RecentlyPlayed,
                tracks.iter().rev().map(|t| t.path.clone()).collect(),
            ),
        ]);
        let ctx = Context {
            prepare_preview: &|| true,
            tracks: &tracks,
            current: None,
            audio_path: None,
            status: Default::default(),
            playing: false,
            position: 0.,
            other_media: false,
            volume: 1.,
            smart: &smart,
            missing: None,
        };
        let hard = questions(&ctx, Mode::Hard);
        assert_eq!(hard.len(), 4);
        assert!(
            hard.iter()
                .all(|q| q.artist == "Band" && q.choices.iter().all(|t| t.as_str() < "Track 4"))
        );
        let memory = questions(&ctx, Mode::Memory);
        assert_eq!(memory.len(), 3);
        assert!(
            memory
                .iter()
                .all(|q| q.choices[q.answer].as_str() < "Track 3")
        );
    }
}

//! Keep the syllable being sung close to the input ring. Only the display
//! interpolates character times. Source lyrics and their rests are untouched.
use super::*;
use crate::library::lyrics::Lyrics;
use crate::ui::LyricHighlight;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

struct Phrase<'a> {
    text: &'a str,
    range: Range<usize>,
    progress: f32,
}

fn phrase(lyrics: &Lyrics, position: f64, duration: f64) -> Option<Phrase<'_>> {
    if lyrics.timed.is_empty() {
        let count = lyrics.plain.len();
        if count == 0 {
            return None;
        }
        // No clock in plain text. Give each row a share of the song.
        let span = if duration.is_finite() && duration > 0. {
            duration / count as f64
        } else {
            4.
        };
        let row = position / span;
        let text = lyrics.plain.get(row as usize)?.as_str();
        return Some(Phrase {
            text,
            range: 0..text.len(),
            progress: row.fract() as f32,
        });
    }
    let i = lyrics.active(position)?;
    let line = &lyrics.timed[i];
    let now = (position * 1000.).round() as i64;
    let line_end = lyrics
        .timed
        .get(i + 1)
        .map(|next| next.at_ms)
        .unwrap_or_else(|| (duration * 1000.).round() as i64);
    let mut start = line.at_ms;
    let mut end = line_end;
    let mut range = 0..line.text.len();
    if !line.words.is_empty() {
        let next = line.words.partition_point(|cue| cue.at_ms <= now);
        if let Some(n) = next.checked_sub(1) {
            start = line.words[n].at_ms;
            range.start = line.words[n].byte;
        }
        if let Some(cue) = line.words.get(next) {
            end = cue.at_ms;
            range.end = cue.byte;
        }
        if next == 0 {
            range = 0..0;
        }
    }
    // The final line can have no end or a long instrumental outro.
    if end <= start || (i + 1 == lyrics.timed.len() && end == line_end) {
        let max_span = (line.text.chars().count() as i64 * 450).clamp(2500, 10000);
        end = if end <= start {
            start + max_span
        } else {
            end.min(start + max_span)
        };
    }
    let progress = ((now - start) as f32 / (end - start) as f32).clamp(0., 1.);
    line.text.get(range.clone())?;
    Some(Phrase {
        text: &line.text,
        range,
        progress,
    })
}

#[derive(Default)]
pub(super) struct Scroll {
    // Segment only when the word (or the untimed line) changes.
    word: String,
    boundaries: Vec<usize>,
}

impl Scroll {
    fn highlight(&mut self, p: Phrase<'_>) -> (LyricHighlight, f32) {
        let word = &p.text[p.range.clone()];
        if self.word != word {
            self.word.clear();
            self.word.push_str(word);
            self.boundaries.clear();
            self.boundaries.extend(
                word.grapheme_indices(true)
                    .filter(|(_, s)| !s.trim().is_empty())
                    .map(|(i, _)| i),
            );
        }
        let phase = p.progress * self.boundaries.len() as f32;
        let slot = phase as usize;
        let offset = |i| p.range.start + self.boundaries.get(i).copied().unwrap_or(word.len());
        let start = offset(slot);
        let end = offset(slot + 1);
        (
            LyricHighlight {
                before: p.text[..start].into(),
                current: p.text[start..end].into(),
                after: p.text[end..].into(),
            },
            phase.fract(),
        )
    }
}

impl Rider {
    pub(super) fn sync_lyrics(&mut self, g: &Games, ctx: &Context) {
        // Read from the current track on every tick. Cloud text can arrive on pause.
        let position = if self.paused { ctx.position } else { self.time };
        let active = ctx
            .current
            .filter(|track| self.phase == Phase::Running && self.path.as_ref() == Some(&track.path))
            .and_then(|track| phrase(&track.lyrics, position.into(), self.duration.into()));
        let Some(p) = active.filter(|p| !p.text.trim().is_empty()) else {
            if !g.get_rider_lyric().is_empty() {
                g.set_rider_lyric("".into());
                g.set_rider_highlight(Default::default());
            }
            return;
        };
        if g.get_rider_lyric() != p.text {
            g.set_rider_lyric(p.text.into());
        }
        let (highlight, progress) = self.scroll.highlight(p);
        if g.get_rider_highlight() != highlight {
            g.set_rider_highlight(highlight);
        }
        g.set_rider_char_progress(progress);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_cues_override_line_estimates_and_keep_silent_gaps() {
        let lyrics = Lyrics::parse("[00:01]<00:01.20>前后<00:02.00><00:03.00>末<00:04.00>");
        let mut scroll = Scroll::default();
        for (pos, expected) in [
            (1.1, ""),
            (1.2, "前"),
            (1.75, "后"),
            (2.2, ""),
            (3.1, "末"),
            (4.1, ""),
            (1.3, "前"),
        ] {
            let (h, _) = scroll.highlight(phrase(&lyrics, pos, 6.).unwrap());
            assert_eq!(h.current, expected);
            assert_eq!(format!("{}{}{}", h.before, h.current, h.after), "前后末");
        }
    }

    #[test]
    fn line_and_plain_fallback_follow_seeks_without_splitting_graphemes() {
        let mut scroll = Scroll::default();
        for lyrics in [
            Lyrics::parse("[00:00]甲乙\n[00:02]é🌈"),
            Lyrics::plain_text("甲乙\né🌈"),
        ] {
            for (pos, expected) in [(2.25, "é"), (3.5, "🌈"), (0.5, "甲"), (1.25, "乙")] {
                let (h, progress) = scroll.highlight(phrase(&lyrics, pos, 4.).unwrap());
                assert_eq!(h.current, expected);
                assert!((progress - pos.fract() as f32).abs() < 0.01);
            }
        }
    }
}

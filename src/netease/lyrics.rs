//! NetEase supplies independent LRC timelines. Auxiliary tracks are sparse:
//! credits, pauses and untranslated lines need not have matching entries.
use super::Event;
use crate::library::lyrics::{Line, Lyrics, WordCue};

#[derive(Debug, Default, serde::Deserialize)]
pub struct LyricTracks {
    // Required to distinguish lyrics from other untagged helper replies.
    pub lyrics: String,
    #[serde(default)]
    pub translation: String,
    #[serde(default)]
    pub romaji: String,
    #[serde(default)]
    pub yrc: String,
    #[serde(default)]
    pub ytlrc: String,
    #[serde(default)]
    pub yromalrc: String,
}

impl LyricTracks {
    pub(super) fn into_event(self) -> Event {
        let fallback = parse(&self.lyrics);
        let has_timed_text = fallback
            .timed
            .iter()
            .any(|line| !line.text.trim().is_empty());
        let (original, annotations) = if let Some(original) = parse_yrc(&self.yrc, !has_timed_text)
        {
            let mut annotations = Annotations::aligned(&original, &self.ytlrc, &self.yromalrc);
            if annotations.translation.is_empty() {
                annotations.translation = align(&original, parse(&self.translation));
            }
            if annotations.romaji.is_empty() {
                annotations.romaji = align(&original, parse(&self.romaji));
            }
            (original, annotations)
        } else {
            let original = fallback;
            let annotations = Annotations::aligned(&original, &self.translation, &self.romaji);
            (original, annotations)
        };
        Event::Lyrics {
            original,
            annotations,
        }
    }
}

fn parse_yrc(source: &str, salvage: bool) -> Option<Lyrics> {
    let mut timed = Vec::new();
    for row in source.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if row.is_empty() || row.starts_with('{') {
            continue;
        }
        // Prefer complete LRC over a damaged timeline. When no timed fallback
        // exists, preserve valid YRC rows at their original absolute times.
        match yrc_line(row) {
            Some(line) => timed.push(line),
            None if salvage => continue,
            None => return None,
        }
    }
    timed.sort_by_key(|line| line.at_ms);
    (!timed.is_empty()).then_some(Lyrics {
        timed,
        plain: Vec::new(),
    })
}

// [line start,duration](absolute start,duration,flag)text... in milliseconds.
fn yrc_line(row: &str) -> Option<Line> {
    let (header, body) = row.strip_prefix('[')?.split_once(']')?;
    let (start, duration) = header.split_once(',')?;
    let at_ms = i64::from(start.parse::<u32>().ok()?);
    let line_end = at_ms + i64::from(duration.parse::<u32>().ok()?);
    let mut words = Vec::new();
    let mut text = String::new();
    let mut end = at_ms;
    let mut previous = at_ms;
    for part in body.strip_prefix('(')?.split('(') {
        let tag = part.split_once(')').and_then(|(tag, tail)| {
            let mut fields = tag.split(',');
            let start = i64::from(fields.next()?.parse::<u32>().ok()?);
            let duration = i64::from(fields.next()?.parse::<u32>().ok()?);
            fields.next()?.parse::<i32>().ok()?;
            fields.next().is_none().then_some((start, duration, tail))
        });
        let Some((start, duration, tail)) = tag else {
            if words.is_empty()
                || part.starts_with(|c: char| c.is_ascii_digit()) && part.contains(',')
            {
                return None;
            }
            text.push('(');
            text.push_str(part);
            continue;
        };
        if start < previous || start > line_end {
            return None;
        }
        if !words.is_empty() && end < start {
            words.push(WordCue {
                at_ms: end,
                byte: text.len(),
            });
        }
        words.push(WordCue {
            at_ms: start,
            byte: text.len(),
        });
        text.push_str(tail);
        previous = start;
        end = (start + duration).min(line_end);
    }
    words.push(WordCue {
        at_ms: end,
        byte: text.len(),
    });
    (!text.trim().is_empty()).then_some(Line { at_ms, text, words })
}

/// Retry only the text request, and only while this playback slot is live.
pub(super) fn fetch(
    mut request: impl FnMut() -> Option<LyricTracks>,
    live: impl Fn() -> bool,
) -> Option<Event> {
    let mut best = None;
    for _ in 0..2 {
        if !live() {
            return None;
        }
        let Some(tracks) = request() else {
            continue;
        };
        let event = tracks.into_event();
        if let Event::Lyrics { original, .. } = &event {
            if original
                .timed
                .iter()
                .any(|line| !line.text.trim().is_empty())
            {
                return Some(event);
            }
            if !original.plain.is_empty() {
                best = Some(event);
            }
        }
    }
    Some(best.unwrap_or_else(|| LyricTracks::default().into_event()))
}

#[derive(Debug, Default)]
pub struct Annotations {
    pub translation: Vec<String>,
    pub romaji: Vec<String>,
}

pub(super) fn parse(text: &str) -> Lyrics {
    // Newer responses can start with JSON credits instead of LRC metadata.
    let lines: Vec<_> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|line| !line.trim_start().starts_with("{\"t\":"))
        .collect();
    Lyrics::parse(&lines.join("\n"))
}

impl Annotations {
    pub fn aligned(original: &Lyrics, translation: &str, romaji: &str) -> Self {
        Self {
            translation: align(original, parse(translation)),
            romaji: align(original, parse(romaji)),
        }
    }
}

fn align(original: &Lyrics, extra: Lyrics) -> Vec<String> {
    if original.is_empty() || extra.is_empty() {
        return Vec::new();
    }
    if original.timed.is_empty() || extra.timed.is_empty() {
        // Without a shared clock only equal-length text can be paired safely.
        let lines = extra.lines();
        return if original.lines().len() == lines.len() {
            lines
        } else {
            Vec::new()
        };
    }

    // Match each annotation to its nearest original. Prefer exact timestamps
    // over rounded ones even when the rounded line arrives first.
    const TOLERANCE_MS: u64 = 250;
    let source = &original.timed;
    let mut best = vec![u64::MAX; source.len()];
    let mut lines = vec![String::new(); source.len()];
    for line in extra.timed {
        if line.text.trim().is_empty() {
            continue;
        }
        let next = source.partition_point(|s| s.at_ms < line.at_ms);
        let nearest = [next.checked_sub(1), (next < source.len()).then_some(next)]
            .into_iter()
            .flatten()
            .min_by_key(|&i| source[i].at_ms.abs_diff(line.at_ms))
            .unwrap();
        let distance = source[nearest].at_ms.abs_diff(line.at_ms);
        if distance <= TOLERANCE_MS
            && distance < best[nearest]
            && !source[nearest].text.trim().is_empty()
        {
            best[nearest] = distance;
            lines[nearest] = line.text;
        }
    }
    if lines.iter().all(String::is_empty) {
        Vec::new()
    } else {
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_tracks_keep_literal_parentheses_rests_and_aligned_annotations() {
        let tracks = LyricTracks {
            lyrics: "[00:02]fallback".into(),
            yrc: "{\"t\":0}\n[1000,1400](1100,250,0)夜(空) (1500,500,0)星".into(),
            translation: "[00:02]old".into(),
            ytlrc: "[00:01]new".into(),
            romaji: "[00:01]reading".into(),
            ..Default::default()
        };
        let Event::Lyrics {
            original,
            annotations,
        } = tracks.into_event()
        else {
            panic!()
        };
        assert_eq!(annotations.translation, ["new"]);
        assert_eq!(annotations.romaji, ["reading"]);
        let line = &original.timed[0];
        assert_eq!(line.text, "夜(空) 星");
        assert_eq!(line.active_word(1.0), None);
        assert_eq!(&line.text[line.active_word(1.1).unwrap()], "夜(空) ");
        assert_eq!(line.active_word(1.35), None);
        assert_eq!(&line.text[line.active_word(1.5).unwrap()], "星");
        assert_eq!(line.active_word(2.0), None);
    }

    #[test]
    fn retry_recovers_valid_word_rows_and_stops_on_cancel() {
        let mut replies = [
            LyricTracks::default(),
            LyricTracks {
                yrc: "[500,80](bad)A\n[1000,900](1000,400,0)B".into(),
                ..Default::default()
            },
        ]
        .into_iter();
        let Some(Event::Lyrics { original, .. }) = fetch(|| replies.next(), || true) else {
            panic!()
        };
        assert_eq!(original.lines(), ["B"]);
        assert_eq!(original.timed[0].at_ms, 1000);
        let count = std::cell::Cell::new(0);
        assert!(
            fetch(
                || {
                    count.set(count.get() + 1);
                    None
                },
                || count.get() == 0
            )
            .is_none()
        );
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn failed_retry_preserves_plain_text_without_inventing_timestamps() {
        let mut first = Some(LyricTracks {
            lyrics: "first\nsecond".into(),
            ..Default::default()
        });
        let Some(Event::Lyrics { original, .. }) = fetch(|| first.take(), || true) else {
            panic!()
        };
        assert_eq!(original.plain, ["first", "second"]);
        assert!(original.timed.is_empty());
    }

    #[test]
    fn damaged_word_timeline_falls_back_to_all_original_lines() {
        let tracks = LyricTracks {
            lyrics: "[00:01]A\n[00:02]B".into(),
            yrc: "[1000,900](1000,400,0)A\n[2000,900](bad)B".into(),
            translation: "[00:02]second".into(),
            ..Default::default()
        };
        let Event::Lyrics {
            original,
            annotations,
        } = tracks.into_event()
        else {
            panic!()
        };
        assert_eq!(original.lines(), ["A", "B"]);
        assert_eq!(annotations.translation, ["", "second"]);
    }

    #[test]
    fn missing_rows_offsets_and_rounding_preserve_the_source_clock() {
        let original =
            parse("{\"t\":0,\"c\":[]}\n[00:01.00]A\n[00:03.00]B\n[00:05.00]C\n[00:08.00]D");
        let a = Annotations::aligned(
            &original,
            "[offset:100]\n[00:01.100]甲\n[00:04.96]near\n[00:05.10]丙\n[00:12.00]unrelated",
            "[00:03.07]bi\n[00:08.00]di",
        );
        assert_eq!(a.translation, ["甲", "", "丙", ""]);
        assert_eq!(a.romaji, ["", "bi", "", "di"]);
        assert_eq!(original.active(4.99), Some(1));
        assert_eq!(original.lines(), ["A", "B", "C", "D"]);
    }

    #[test]
    fn missing_and_unrelated_tracks_do_not_mask_other_annotations() {
        let original = parse("[00:01.0]A\n[00:02.0]B");
        let a = Annotations::aligned(&original, "[00:08]unrelated", "");
        assert!(a.translation.is_empty() && a.romaji.is_empty());
        let a = Annotations::aligned(&parse("A\nB"), "甲\n乙", "partial");
        assert_eq!(a.translation, ["甲", "乙"]);
        assert!(a.romaji.is_empty());
        assert!(parse("{\"t\":0,\"c\":[]}").is_empty());
    }
}

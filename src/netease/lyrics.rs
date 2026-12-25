//! NetEase supplies independent LRC timelines. Auxiliary tracks are sparse:
//! credits, pauses and untranslated lines need not have matching entries.
use crate::library::lyrics::Lyrics;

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

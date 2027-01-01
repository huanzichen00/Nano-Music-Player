use crate::{library::lyrics::Line, ui::LyricHighlight};

pub(crate) fn at(line: Option<&Line>, position: f64) -> LyricHighlight {
    let Some((line, range)) =
        line.and_then(|line| line.active_word(position).map(|range| (line, range)))
    else {
        return LyricHighlight::default();
    };
    from_range(line, range)
}

pub(crate) fn from_range(line: &Line, range: std::ops::Range<usize>) -> LyricHighlight {
    LyricHighlight {
        before: line.text[..range.start].into(),
        current: line.text[range.clone()].into(),
        after: line.text[range.end..].into(),
    }
}

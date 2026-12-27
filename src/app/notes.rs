//! A notebook is a tree of ordinary UTF-8 text files in the active profile.
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Notebook {
    root: PathBuf,
    folder: PathBuf,
    pub entries: Vec<String>,
    opened: Option<(PathBuf, String)>,
}

impl Notebook {
    pub fn new(profile: &Path) -> Self {
        let root = profile.join("Notes");
        Self {
            folder: root.clone(),
            root,
            entries: vec![],
            opened: None,
        }
    }

    pub fn title(&self) -> &str {
        self.folder
            .strip_prefix(&self.root)
            .unwrap()
            .to_str()
            .unwrap()
    }

    fn check_folder(&self) -> io::Result<()> {
        if self.folder.canonicalize()? != self.root.canonicalize()?.join(self.title()) {
            return Err(io::Error::other("Folder changed"));
        }
        Ok(())
    }

    pub fn refresh(&mut self) -> io::Result<()> {
        self.entries.clear();
        fs::create_dir_all(&self.root)?;
        self.check_folder()?;
        for item in fs::read_dir(&self.folder)? {
            let item = item?;
            let Ok(mut name) = item.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let kind = item.file_type()?;
            if kind.is_dir() {
                name.push('/');
            } else if !kind.is_file() || !name.ends_with(".txt") {
                continue;
            }
            self.entries.push(name);
        }
        self.entries
            .sort_by_key(|s| (!s.ends_with('/'), s.to_lowercase()));
        Ok(())
    }

    fn path(&self, name: &str) -> io::Result<PathBuf> {
        self.check_folder()?;
        let stem = name.strip_suffix('/').unwrap_or(name);
        if stem.trim().is_empty()
            || stem.starts_with('.')
            || stem.contains(['/', '\\'])
            || stem.contains(char::is_control)
        {
            return Err(io::Error::other("Invalid name"));
        }
        Ok(self.folder.join(stem))
    }

    fn existing(&self, name: &str) -> io::Result<PathBuf> {
        let path = self.path(name)?;
        let kind = path.symlink_metadata()?.file_type();
        if !self.entries.iter().any(|s| s == name)
            || !(if name.ends_with('/') {
                kind.is_dir()
            } else {
                kind.is_file()
            })
        {
            return Err(io::Error::other("Entry changed"));
        }
        Ok(path)
    }

    pub fn open(&mut self, name: &str) -> io::Result<Option<String>> {
        let path = self.existing(name)?;
        if name.ends_with('/') {
            self.folder = path;
            Ok(None)
        } else {
            let body = fs::read_to_string(&path)?;
            self.opened = Some((path, body.clone()));
            Ok(Some(body))
        }
    }

    pub fn up(&mut self) -> Option<String> {
        if self.folder == self.root {
            return None;
        }
        let name = format!("{}/", self.folder.file_name()?.to_str()?);
        self.folder.pop();
        Some(name)
    }

    pub fn save(&mut self, body: &str) -> io::Result<()> {
        self.check_folder()?;
        let (path, original) = self
            .opened
            .as_mut()
            .ok_or_else(|| io::Error::other("No file"))?;
        if original == body {
            return Ok(());
        }
        if !path.symlink_metadata()?.is_file() || fs::read_to_string(&*path)? != *original {
            return Err(io::Error::other("File changed on disk"));
        }
        let mut tmp = tempfile::NamedTempFile::new_in(&self.folder)?;
        tmp.write_all(body.as_bytes())?;
        tmp.persist(&*path)?;
        body.clone_into(original);
        Ok(())
    }

    pub fn name(&self, old: Option<&str>, input: &str) -> io::Result<String> {
        let mut name = input.trim().to_owned();
        self.path(&name)?;
        let folder = old.unwrap_or(&name).ends_with('/');
        if folder && !name.ends_with('/') {
            name.push('/')
        }
        if !folder && !name.ends_with(".txt") {
            name.push_str(".txt")
        }
        let path = self.path(&name)?;
        if let Some(old) = old {
            if old == name {
                return Ok(name);
            }
            if path.symlink_metadata().is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(self.existing(old)?, path)?;
        } else if folder {
            fs::create_dir(path)?;
        } else {
            fs::File::create_new(path)?;
        }
        Ok(name)
    }

    pub fn trash(&self, name: &str) -> io::Result<()> {
        let path = self.existing(name)?;
        let trash = self.root.join(".Trash");
        fs::create_dir_all(&trash)?;
        if trash.is_symlink() {
            return Err(io::Error::other("Invalid trash directory"));
        }
        let slot = tempfile::tempdir_in(trash)?;
        fs::rename(&path, slot.path().join(path.file_name().unwrap()))?;
        let _ = slot.keep();
        Ok(())
    }
}

// Slint selection offsets are bytes. Keep composed characters and emoji intact.
pub(super) fn destination(text: &str, cursor: i32, key: &str) -> i32 {
    let pos = text.floor_char_boundary((cursor.max(0) as usize).min(text.len()));
    let start = text[..pos].rfind('\n').map_or(0, |i| i + 1);
    let end = pos + text[pos..].find('\n').unwrap_or(text.len() - pos);
    let column = || text[start..pos].graphemes(true).count();
    let at_column = |line: &str| {
        line.grapheme_indices(true)
            .nth(column())
            .map_or(line.len(), |(i, _)| i)
    };
    let target = match key {
        "a" => start,
        "e" => end,
        "b" => text[..pos]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i),
        "f" => pos + text[pos..].graphemes(true).next().map_or(0, str::len),
        "p" if start > 0 => {
            let prev = text[..start - 1].rsplit('\n').next().unwrap();
            start - 1 - prev.len() + at_column(prev)
        }
        "n" if end < text.len() => end + 1 + at_column(text[end + 1..].split('\n').next().unwrap()),
        _ => pos,
    };
    target as i32
}

/// Indent logical lines, preserving selection direction and excluding a trailing
/// line whose first byte is exactly the end of a nonempty selection.
pub(super) fn indent(text: &str, anchor: i32, cursor: i32, remove: bool) -> (String, i32, i32) {
    let clamp = |i: i32| text.floor_char_boundary((i.max(0) as usize).min(text.len()));
    let (a, c) = (clamp(anchor), clamp(cursor));
    let start = text[..a.min(c)].rfind('\n').map_or(0, |i| i + 1);
    let mut result = text[..start].to_owned();
    let (mut new_a, mut new_c) = (a, c);
    let mut offset = start;
    loop {
        let tail = &text[offset..];
        let end = tail.find('\n').map_or(text.len(), |n| offset + n + 1);
        let skip = if !remove {
            0
        } else if tail.starts_with('\t') {
            1
        } else {
            tail.bytes().take(4).take_while(|&b| b == b' ').count()
        };
        let prefix = if remove { "" } else { "    " };
        let adjust = |pos: usize, updated: &mut usize| {
            if pos >= offset {
                *updated += prefix.len();
                *updated -= skip.min(pos - offset);
            }
        };
        adjust(a, &mut new_a);
        adjust(c, &mut new_c);
        result.push_str(prefix);
        result.push_str(&text[offset + skip..end]);
        offset = end;
        if offset >= a.max(c) {
            break;
        }
    }
    result.push_str(&text[offset..]);
    (result, new_a as i32, new_c as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notebook_round_trip() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut book = Notebook::new(dir.path());
        book.refresh()?;
        assert!(book.up().is_none());
        for bad in ["../oops", "/", ".Trash", " ", "a/b"] {
            assert!(book.name(None, bad).is_err());
        }
        book.name(None, "计划/")?;
        book.refresh()?;
        book.open("计划/")?;
        book.name(None, "今天")?;
        book.refresh()?;
        assert_eq!(book.open("今天.txt")?.unwrap(), "");
        book.save("音乐\n🎧")?;
        assert!(book.name(None, "今天").is_err());
        book.name(None, "明天")?;
        assert!(book.name(Some("今天.txt"), "明天").is_err());
        book.name(Some("今天.txt"), "日记")?;
        book.refresh()?;
        assert_eq!(book.open("日记.txt")?.unwrap(), "音乐\n🎧");
        fs::write(book.folder.join("日记.txt"), "external")?;
        assert!(book.save("edit").is_err());
        book.trash("日记.txt")?;
        assert_eq!(book.up().unwrap(), "计划/");
        assert!(book.root.join(".Trash").read_dir()?.next().is_some());
        Ok(())
    }
    #[test]
    fn indent_selection_and_empty_lines() {
        let (text, a, c) = indent("你\nb\nc", 6, 0, false);
        assert_eq!((&*text, a, c), ("    你\n    b\nc", 14, 4));
        assert_eq!(indent(&text, a, c, true), ("你\nb\nc".into(), 6, 0));
        assert_eq!(indent("a\n", 2, 2, false), ("a\n    ".into(), 6, 6));
        assert_eq!(indent("\tx\n  y", 0, 6, true), ("x\ny".into(), 0, 3));
    }
    #[test]
    fn multiline_graphemes() {
        let s = "首行\ne\u{301}🎧\nx";
        for (key, expected) in [
            ("a", 7),
            ("b", 7),
            ("e", 14),
            ("f", 14),
            ("p", 3),
            ("n", 16),
        ] {
            assert_eq!(destination(s, 10, key), expected);
        }
    }
}

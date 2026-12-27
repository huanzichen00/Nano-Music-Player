//! Keep explicit searches on this device, separately for each search field.
use super::{
    navigation::{NetEasePage, Screen},
    state::{Row, Target},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::Path};

const LIMIT: usize = 20;
const FILE: &str = "search-history.json";

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct SearchHistory(BTreeMap<String, Vec<String>>);

fn scope(screen: &Screen) -> Option<&'static str> {
    Some(match screen {
        Screen::Search => "library",
        Screen::NetEase(NetEasePage::Search) => "songs",
        Screen::NetEase(NetEasePage::SearchArtists) => "artists",
        Screen::NetEase(NetEasePage::SearchAlbums) => "albums",
        Screen::NetEase(NetEasePage::SearchPlaylists) => "playlists",
        _ => return None,
    })
}

impl SearchHistory {
    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn items(&self, screen: &Screen) -> &[String] {
        scope(screen)
            .and_then(|s| self.0.get(s))
            .map_or(&[], Vec::as_slice)
    }

    pub fn rows(&self, screen: &Screen) -> Vec<Row> {
        self.items(screen)
            .iter()
            .map(|term| Row {
                title: term.clone(),
                subtitle: String::new(),
                artwork_id: None,
                target: Target::SearchHistory(term.clone()),
            })
            .collect()
    }

    pub fn update(
        &mut self,
        dir: &Path,
        screen: &Screen,
        term: &str,
        remove: bool,
    ) -> io::Result<()> {
        let Some(key) = scope(screen) else {
            return Ok(());
        };
        let term = term.trim();
        if term.is_empty() || term.len() > 2048 {
            return Ok(());
        }
        let list = self.0.entry(key.into()).or_default();
        let folded = term.to_lowercase();
        list.retain(|item| item.to_lowercase() != folded);
        if !remove {
            list.insert(0, term.into());
        }
        list.truncate(LIMIT);
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut tmp, self)?;
        tmp.persist(dir.join(FILE))?;
        Ok(())
    }
}

#[test]
fn search_history_is_bounded_scoped_and_removable_across_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = SearchHistory::default();
    for n in 0..25 {
        h.update(dir.path(), &Screen::Search, &format!("Mix {n}"), false)
            .unwrap();
    }
    h.update(dir.path(), &Screen::Search, " mix 8 ", false)
        .unwrap();
    let mut h = SearchHistory::load(dir.path());
    assert_eq!(h.items(&Screen::Search).len(), LIMIT);
    assert_eq!(h.items(&Screen::Search)[0], "mix 8");
    assert!(h.items(&Screen::NetEase(NetEasePage::Search)).is_empty());
    h.update(dir.path(), &Screen::Search, "mix 8", true)
        .unwrap();
    assert_eq!(
        SearchHistory::load(dir.path()).items(&Screen::Search).len(),
        LIMIT - 1
    );
}

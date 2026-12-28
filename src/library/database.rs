use super::{Track, lyrics::Lyrics};
use rusqlite::{Connection, params};
use std::path::Path;

pub struct Database(Connection);

// A canonical JSON prefix marks snapshots written before applying lyric overrides.
// Track's deserializer ignores this field, so old readers and exported databases
// keep the same metadata shape. Unmarked snapshots remain readable, but the
// scanner refreshes them once. Version 1 discarded enhanced LRC word cues.
const LINE_CACHE_PREFIX: &[u8] = b"{\"_scanner_source_version\":1,";
const SOURCE_CACHE_PREFIX: &[u8] = b"{\"_scanner_source_version\":2,";

#[derive(serde::Serialize)]
struct SourceMetadata<'a> {
    _scanner_source_version: u8,
    #[serde(flatten)]
    track: &'a Track,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LyricsAssociation {
    Automatic,
    Manual { source: String, lyrics: Lyrics },
    Removed,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let connection = Connection::open(path).map_err(|e| e.to_string())?;
        connection
            .busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| e.to_string())?;
        connection.execute_batch("CREATE TABLE IF NOT EXISTS tracks (path TEXT PRIMARY KEY, modified INTEGER NOT NULL, metadata BLOB NOT NULL);")
            .map_err(|e| e.to_string())?;
        connection.execute_batch("CREATE TABLE IF NOT EXISTS lyrics_override (audio_path TEXT PRIMARY KEY, source_path TEXT, lyrics BLOB, removed INTEGER NOT NULL DEFAULT 0);")
            .map_err(|e| e.to_string())?;
        connection.execute_batch("CREATE TABLE IF NOT EXISTS lyric_romaji (audio_path TEXT PRIMARY KEY, annotation BLOB NOT NULL);")
            .map_err(|e| e.to_string())?;
        Ok(Self(connection))
    }

    pub fn load_romaji(
        &self,
    ) -> Result<std::collections::HashMap<std::path::PathBuf, super::romaji::Romaji>, String> {
        let mut statement = self
            .0
            .prepare("SELECT audio_path, annotation FROM lyric_romaji")
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
            })
            .map_err(|e| e.to_string())?;
        let mut result = std::collections::HashMap::new();
        for row in rows {
            let (path, bytes) = row.map_err(|e| e.to_string())?;
            // A damaged or obsolete annotation must never prevent the music library from opening.
            if let Ok(romaji) = serde_json::from_slice::<super::romaji::Romaji>(&bytes)
                && romaji.validate().is_ok()
            {
                result.insert(path.into(), romaji);
            }
        }
        Ok(result)
    }

    pub fn save_romaji(&self, audio: &Path, romaji: &super::romaji::Romaji) -> Result<(), String> {
        romaji.validate()?;
        self.0
            .execute(
                "INSERT OR REPLACE INTO lyric_romaji(audio_path, annotation) VALUES (?, ?)",
                params![
                    audio.to_string_lossy(),
                    serde_json::to_vec(romaji).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_romaji(&self, audio: &Path) -> Result<(), String> {
        self.0
            .execute(
                "DELETE FROM lyric_romaji WHERE audio_path = ?",
                [audio.to_string_lossy()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load(&self) -> Result<Vec<Track>, String> {
        let mut statement = self
            .0
            .prepare("SELECT metadata FROM tracks ORDER BY path")
            .map_err(|e| e.to_string())?;
        let records = statement
            .query_map([], |row| row.get::<_, Vec<u8>>(0))
            .map_err(|e| e.to_string())?;
        records
            .map(|record| {
                serde_json::from_slice(&record.map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())
            })
            .collect()
    }

    pub fn cached(&self, path: &Path, modified: u64) -> Option<Track> {
        self.cached_metadata(path, modified, false)
    }

    pub(crate) fn cached_source(&self, path: &Path, modified: u64) -> Option<Track> {
        self.cached_metadata(path, modified, true)
    }

    fn cached_metadata(&self, path: &Path, modified: u64, source_only: bool) -> Option<Track> {
        let data: Vec<u8> = self
            .0
            .query_row(
                "SELECT metadata FROM tracks WHERE path = ? AND modified = ?",
                params![path.to_string_lossy(), modified],
                |row| row.get(0),
            )
            .ok()?;
        let track: Track = serde_json::from_slice(&data).ok()?;
        let valid_source = data.starts_with(SOURCE_CACHE_PREFIX)
            || (data.starts_with(LINE_CACHE_PREFIX) && track.lyrics.timed.is_empty());
        (!source_only || valid_source).then_some(track)
    }

    /// Generic cache writes do not claim to contain unmodified source lyrics.
    pub fn save(&self, track: &Track, modified: u64) -> Result<(), String> {
        self.save_metadata(
            &track.path,
            modified,
            serde_json::to_vec(track).map_err(|e| e.to_string())?,
        )
    }

    /// Called only after the scanner reads source metadata, before lyric overlays.
    pub(crate) fn save_source(&self, track: &Track, modified: u64) -> Result<(), String> {
        self.save_metadata(&track.path, modified, source_metadata(track)?)
    }

    fn save_metadata(&self, path: &Path, modified: u64, metadata: Vec<u8>) -> Result<(), String> {
        self.0
            .execute(
                "INSERT OR REPLACE INTO tracks VALUES (?, ?, ?)",
                params![path.to_string_lossy(), modified, metadata],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Artwork repair preserves source provenance and cannot replace a newer scan.
    pub(crate) fn update_cached_artwork(
        &self,
        path: &Path,
        modified: u64,
        artwork: &[u8],
    ) -> Result<(), String> {
        let previous: Option<Vec<u8>> = self
            .0
            .query_row(
                "SELECT metadata FROM tracks WHERE path=? AND modified=?",
                params![path.to_string_lossy(), modified],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        let Some(previous) = previous else {
            return Ok(());
        };
        let mut track: Track = match serde_json::from_slice(&previous) {
            Ok(track) => track,
            Err(_) => return Ok(()),
        };
        if track.artwork == artwork {
            return Ok(());
        }
        track.artwork = artwork.to_vec();
        let updated = if previous.starts_with(SOURCE_CACHE_PREFIX) {
            source_metadata(&track)?
        } else {
            serde_json::to_vec(&track).map_err(|e| e.to_string())?
        };
        self.0
            .execute(
                "UPDATE tracks SET metadata=? WHERE path=? AND modified=? AND metadata=?",
                params![updated, path.to_string_lossy(), modified, previous],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Evict only scanner metadata; user-authored path associations are deliberately retained.
    pub fn evict_track(&self, path: &Path) -> Result<(), String> {
        self.0
            .execute(
                "DELETE FROM tracks WHERE path = ?",
                [path.to_string_lossy()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_manual_lyrics(
        &self,
        audio: &Path,
        source: &Path,
        lyrics: &Lyrics,
    ) -> Result<(), String> {
        if lyrics.is_empty() {
            return Err("lyrics file is empty or invalid".into());
        }
        let bytes = serde_json::to_vec(lyrics).map_err(|e| e.to_string())?;
        self.0.execute("INSERT OR REPLACE INTO lyrics_override(audio_path, source_path, lyrics, removed) VALUES (?, ?, ?, 0)",
            params![audio.to_string_lossy(), source.to_string_lossy(), bytes]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_lyrics(&self, audio: &Path) -> Result<(), String> {
        self.0.execute("INSERT OR REPLACE INTO lyrics_override(audio_path, source_path, lyrics, removed) VALUES (?, NULL, NULL, 1)",
            [audio.to_string_lossy()]).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Explicit downloads use the existing durable association, with a source URL.
    /// A concurrent manual import or removal always wins over the download.
    pub fn set_online_lyrics(
        &self,
        audio: &Path,
        source: &str,
        lyrics: &Lyrics,
    ) -> Result<(), String> {
        if lyrics.is_empty() {
            return Err("No matching online lyrics found".into());
        }
        let bytes = serde_json::to_vec(lyrics).map_err(|e| e.to_string())?;
        let changed = self.0.execute(
            "INSERT OR IGNORE INTO lyrics_override(audio_path, source_path, lyrics, removed) VALUES (?, ?, ?, 0)",
            params![audio.to_string_lossy(), source, bytes]
        ).map_err(|e| e.to_string())?;
        if changed == 0 {
            return Err("Lyrics were edited or removed; online result discarded".into());
        }
        Ok(())
    }

    pub fn use_automatic_lyrics(&self, audio: &Path) -> Result<(), String> {
        self.0
            .execute(
                "DELETE FROM lyrics_override WHERE audio_path = ?",
                [audio.to_string_lossy()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Upgrade only the unchanged online plain-text association; manual edits win.
    pub fn upgrade_online_lyrics(
        &self,
        audio: &Path,
        previous: &Lyrics,
        source: &str,
        lyrics: &Lyrics,
    ) -> Result<(), String> {
        let discarded = "Lyrics were edited or removed; online result discarded";
        if previous.is_empty()
            || !previous.timed.is_empty()
            || lyrics.timed.is_empty()
            || !super::online_lyrics::is_lrclib_source(source)
        {
            return Err(discarded.into());
        }
        let row: Option<(String, Vec<u8>)> = self.0.query_row(
            "SELECT source_path,lyrics FROM lyrics_override WHERE audio_path=? AND removed=0 AND source_path IS NOT NULL AND lyrics IS NOT NULL",
            [audio.to_string_lossy()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional().map_err(|error| error.to_string())?;
        let Some((old_source, old_data)) = row else {
            return Err(discarded.into());
        };
        if !super::online_lyrics::is_lrclib_source(&old_source)
            || serde_json::from_slice::<Lyrics>(&old_data).map_err(|error| error.to_string())?
                != *previous
        {
            return Err(discarded.into());
        }
        let data = serde_json::to_vec(lyrics).map_err(|error| error.to_string())?;
        let changed = self.0.execute(
            "UPDATE lyrics_override SET source_path=?,lyrics=? WHERE audio_path=? AND source_path=? AND lyrics=? AND removed=0",
            params![source, data, audio.to_string_lossy(), old_source, old_data],
        ).map_err(|error| error.to_string())?;
        if changed != 1 {
            return Err(discarded.into());
        }
        Ok(())
    }

    pub fn lyrics_association(&self, audio: &Path) -> Result<LyricsAssociation, String> {
        let row: Option<(Option<String>, Option<Vec<u8>>, bool)> = self
            .0
            .query_row(
                "SELECT source_path, lyrics, removed FROM lyrics_override WHERE audio_path = ?",
                [audio.to_string_lossy()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match row {
            None => Ok(LyricsAssociation::Automatic),
            Some((_, _, true)) => Ok(LyricsAssociation::Removed),
            Some((source, Some(data), false)) => Ok(LyricsAssociation::Manual {
                source: source.unwrap_or_default(),
                lyrics: serde_json::from_slice(&data).map_err(|e| e.to_string())?,
            }),
            Some(_) => Ok(LyricsAssociation::Automatic),
        }
    }

    pub fn apply_lyrics(&self, track: &mut Track) -> Result<(), String> {
        match self.lyrics_association(&track.path)? {
            LyricsAssociation::Automatic => {}
            LyricsAssociation::Removed => track.lyrics = Lyrics::default(),
            LyricsAssociation::Manual { lyrics, .. } => track.lyrics = lyrics,
        }
        Ok(())
    }
}

fn source_metadata(track: &Track) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&SourceMetadata {
        _scanner_source_version: 2,
        track,
    })
    .map_err(|e| e.to_string())
}

use rusqlite::OptionalExtension;

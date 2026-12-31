//! Only queue metadata is durable. Playback always requests fresh media.
use super::{Effect, FIRST, NetEaseState, Screen, Song, State};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

const FILE: &str = "netease-queue.json";
const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub(super) struct SavedQueue {
    uid: u64,
    // One slot per occurrence, including repeated songs. Order indexes songs.
    songs: Vec<Song>,
    order: Vec<usize>,
    index: usize,
    #[serde(default)]
    pending_requests: usize,
    position: f64,
    shuffle: bool,
    fm: bool,
}

impl SavedQueue {
    fn capture(state: &State) -> Option<Self> {
        if !state.netease_active() || state.queue.current() != state.current {
            return None;
        }
        let uid = state.netease.uid?;
        let songs = state
            .queue
            .canonical()
            .iter()
            .map(|&id| state.netease.song(id).cloned())
            .collect::<Option<_>>()?;
        Self {
            uid,
            songs,
            order: state.queue.original_slots().collect(),
            index: state.queue.position,
            pending_requests: state.queue.pending_requests,
            position: state.position,
            shuffle: state.shuffle,
            fm: state.netease.fm,
        }
        .checked(uid)
    }

    fn checked(mut self, uid: u64) -> Option<Self> {
        if self.uid != uid
            || self.order.len() != self.songs.len()
            || self.songs.iter().any(|s| s.id == 0)
            || !self.position.is_finite()
            || self.position < 0.0
        {
            return None;
        }
        let mut seen = vec![false; self.songs.len()];
        for &slot in &self.order {
            if std::mem::replace(seen.get_mut(slot)?, true) {
                return None;
            }
        }
        let current = &self.songs[*self.order.get(self.index)?];
        // A restored request block must also be contiguous after unshuffling.
        let slot = self.order[self.index];
        if self.pending_requests > self.order.len() - self.index - 1
            || !(1..=self.pending_requests).all(|i| self.order[self.index + i] == slot + i)
        {
            return None;
        }
        if self.position >= current.ms as f64 / 1000.0 {
            self.position = 0.0;
        }
        Some(self)
    }

    fn read(directory: &Path, uid: u64) -> Option<Self> {
        let mut data = Vec::new();
        fs::File::open(directory.join(FILE))
            .ok()?
            .take(LIMIT + 1)
            .read_to_end(&mut data)
            .ok()?;
        if data.len() as u64 > LIMIT {
            return None;
        }
        serde_json::from_slice::<Self>(&data).ok()?.checked(uid)
    }

    fn write(&self, directory: &Path) -> io::Result<()> {
        let data = serde_json::to_vec(self)?;
        if data.len() as u64 > LIMIT {
            return Err(io::Error::other("NetEase queue exceeds the storage limit"));
        }
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(&data)?;
        file.persist(directory.join(FILE))?;
        Ok(())
    }

    pub(super) fn subtitle(&self) -> String {
        let secs = self.position as u64;
        format!(
            "{}:{:02} · {}",
            secs / 60,
            secs % 60,
            self.songs[self.order[self.index]].title
        )
    }
}

impl NetEaseState {
    pub(crate) fn load_resume(&mut self, directory: &Path, uid: u64) {
        // Zero belongs to a confirmed anonymous session. Older helpers may
        // omit the account ID on login, in which case persistence stays off.
        if self.uid != Some(uid) {
            self.latest_upload = None;
        }
        self.uid = (uid != 0 || self.user.is_none()).then_some(uid);
        self.resume = self.uid.and_then(|uid| SavedQueue::read(directory, uid));
        self.resume_dirty = false;
    }

    pub(crate) fn clear_resume(directory: &Path) -> io::Result<()> {
        match fs::remove_file(directory.join(FILE)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

impl State {
    pub(crate) fn set_local_queue_at(&mut self, ids: Vec<usize>, slot: usize, shuffle: bool) {
        if let Some(saved) = SavedQueue::capture(self) {
            self.netease.resume = Some(saved);
            self.netease.resume_dirty = true;
        }
        self.queue.set_at(ids, slot, shuffle);
    }

    pub(crate) fn save_netease_queue(&self, directory: &Path) -> io::Result<()> {
        if let Some(saved) = SavedQueue::capture(self) {
            saved.write(directory)?;
        } else if self.netease.resume_dirty
            && let Some(saved) = &self.netease.resume
        {
            saved.write(directory)?;
        }
        Ok(())
    }

    pub(crate) fn resume_netease(&mut self) -> Vec<Effect> {
        let Some(saved) = self.netease.resume.take() else {
            return Vec::new();
        };
        self.netease.resume_dirty = false;
        self.shuffle = saved.shuffle;
        self.netease.fm = saved.fm;
        self.netease.fm_pending = None;
        self.netease.queue = saved.songs;
        let id = FIRST + saved.order[saved.index];
        let canonical: Vec<_> = (FIRST..FIRST + self.netease.queue.len()).collect();
        self.queue =
            crate::audio::queue::Queue::from_permutation(&canonical, saved.order, saved.index);
        self.queue.pending_requests = saved.pending_requests;
        self.navigation.open(Screen::NowPlaying);
        self.navigation.select(1);
        let effects = self.start(id);
        self.position = saved.position;
        effects
    }
}

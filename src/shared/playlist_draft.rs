//! Shared Slint models for the playlist editor on desktop and mobile.
use crate::{services::playlists::PlaylistsService, ui::PlaylistCandidate};
use slint::{ModelRc, SharedString, VecModel};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub(crate) fn candidates(service: &PlaylistsService) -> Vec<PlaylistCandidate> {
    service
        .candidates()
        .iter()
        .map(|song| PlaylistCandidate {
            id: song.path.to_string_lossy().as_ref().into(),
            title: song.title.as_str().into(),
            artist: song.artist.as_str().into(),
            selected: false,
        })
        .collect()
}

pub(crate) fn models(
    mut candidates: Vec<PlaylistCandidate>,
    paths: &[PathBuf],
    unavailable: SharedString,
) -> (ModelRc<PlaylistCandidate>, ModelRc<PlaylistCandidate>) {
    // Index only draft paths. UI commands use the displayed path as the song ID.
    let mut selected: HashMap<&Path, Option<&PlaylistCandidate>> =
        paths.iter().map(|path| (path.as_path(), None)).collect();
    for song in &mut candidates {
        if let Some(slot) = selected.get_mut(Path::new(song.id.as_str())) {
            song.selected = true;
            *slot = Some(song);
        }
    }
    let draft = paths
        .iter()
        .map(|path| {
            selected[path.as_path()]
                .cloned()
                .unwrap_or_else(|| PlaylistCandidate {
                    id: path.to_string_lossy().as_ref().into(),
                    title: path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .as_ref()
                        .into(),
                    artist: unavailable.clone(),
                    selected: true,
                })
        })
        .collect::<Vec<_>>();
    (
        ModelRc::new(VecModel::from(candidates)),
        ModelRc::new(VecModel::from(draft)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::Model;

    #[test]
    fn draft_preserves_order_repeated_paths_and_unavailable_entries() {
        let candidates = ["a", "b", "c"].map(|id| PlaylistCandidate {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        });
        let paths = ["c", "missing/old.wav", "a", "c"].map(PathBuf::from);
        let (songs, draft) = models(candidates.into(), &paths, "Unavailable".into());
        assert_eq!(
            songs.iter().map(|song| song.selected).collect::<Vec<_>>(),
            [true, false, true]
        );
        assert_eq!(
            draft
                .iter()
                .map(|song| song.title.to_string())
                .collect::<Vec<_>>(),
            ["c", "old.wav", "a", "c"]
        );
        assert_eq!(draft.row_data(1).unwrap().artist.as_str(), "Unavailable");
        assert!(draft.iter().all(|song| song.selected));
    }
}

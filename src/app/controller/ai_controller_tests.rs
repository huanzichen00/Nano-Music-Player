use super::*;
use crate::{
    library::{Track, lyrics::Lyrics, playlists},
    translation::{Request, TargetLanguage},
};

fn make_track(path: PathBuf, title: &str, lyrics: Lyrics) -> Track {
    Track {
        path,
        title: title.into(),
        artist: "Artist".into(),
        album: "Album".into(),
        genre: "Indie".into(),
        number: 1,
        duration: 123.0,
        artwork: Vec::new(),
        lyrics,
    }
}

fn translation_request(track: &Track, request_id: u64, target: TargetLanguage) -> Request {
    Request {
        request_id,
        track_id: track.path.clone(),
        target,
        provider_version: format!(
            "{}:{}",
            crate::translation::PROMPT_VERSION,
            crate::ai::DEFAULT_MODEL
        ),
        source: Controller::translation_source(track),
    }
}

fn fixture_translation(
    request: &Request,
    answer: serde_json::Value,
) -> crate::translation::Translation {
    struct Fixture(serde_json::Value);
    impl crate::translation::JsonProvider for Fixture {
        fn json(&self, _: &str, _: &serde_json::Value) -> Result<serde_json::Value, String> {
            Ok(self.0.clone())
        }
    }
    crate::translation::generate(
        request,
        &Fixture(answer),
        &crate::translation::Cancellation::default(),
    )
    .unwrap()
}

#[test]
fn cached_translation_is_available_from_settings_without_a_provider_request() {
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = Controller::new(directory.path().to_owned());
    let track = make_track(
        directory.path().join("song.wav"),
        "Song",
        Lyrics::plain_text("hello"),
    );
    let request = translation_request(&track, 1, TargetLanguage::English);
    controller
        .lyrics
        .insert_cached_for_test(fixture_translation(
            &request,
            serde_json::json!({"translations":["hello translated"]}),
        ));
    controller.state.tracks = vec![track];
    controller.state.current = Some(0);
    let ui = AppWindow::new().unwrap();
    controller.translation_command(&ui, crate::translation::Command::Translate);
    assert!(controller.lyrics.visible());
    assert!(!controller.lyrics.translation_busy());
    assert!(!controller.lyrics.lookup_busy());
    assert_eq!(
        ui.get_translated_lines().row_data(0).unwrap(),
        "hello translated"
    );
    assert_eq!(
        ui.get_displayed_lyric_lines().row_data(0).unwrap(),
        "hello",
        "translation must stay below the original lyric"
    );
    assert!(!ui.get_romaji_displayed());
    assert!(
        controller.state.romaji_visible,
        "translation must preserve R's preference"
    );
    controller.translation_command(&ui, crate::translation::Command::Toggle);
    assert_eq!(ui.get_displayed_lyric_lines().row_data(0).unwrap(), "hello");
    assert!(ui.get_romaji_displayed());
    assert!(
        !Settings::load(&directory.path().join("settings.json"))
            .unwrap()
            .translation_visible
    );
    controller.state.romaji_visible = false;
    controller.execute(&ui, Action::ToggleTranslation);
    assert!(
        !controller.lyrics.translation_busy(),
        "T must reuse the cache offline"
    );
    assert!(!controller.lyrics.lookup_busy());
    controller.execute(&ui, Action::ToggleTranslation);
    assert!(
        !ui.get_romaji_displayed(),
        "T off cannot enable a disabled R preference"
    );
}

#[test]
fn t_starts_missing_translation_once_and_late_completion_keeps_it_hidden() {
    i_slint_backend_testing::init_no_event_loop();
    for initially_enabled in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        // Parsing fails before any provider can use an environment credential.
        std::fs::write(
            directory.path().join("deepseek.json"),
            "invalid test configuration",
        )
        .unwrap();
        let mut controller = Controller::new(directory.path().to_owned());
        let track = make_track(
            directory.path().join("song.wav"),
            "Song",
            Lyrics::plain_text("hello"),
        );
        controller.state.tracks = vec![track];
        controller.state.current = Some(0);
        controller.lyrics.set_visible(initially_enabled);
        let ui = AppWindow::new().unwrap();
        controller.execute(&ui, Action::ToggleTranslation);
        assert!(ui.get_translation_visible());
        assert!(controller.lyrics.translation_busy());
        assert!(!controller.lyrics.lookup_busy());
        let request = controller
            .lyrics
            .active_translation_for_test()
            .cloned()
            .unwrap();
        assert_eq!(request.source[0].text, "hello");
        assert!(ui.get_notice().contains("Generating translation"));
        assert!(!ui.get_romaji_displayed());
        assert!(controller.state.romaji_visible);

        controller.execute(&ui, Action::ToggleTranslation);
        assert!(!ui.get_translation_visible());
        assert!(ui.get_romaji_displayed());
        assert_eq!(
            controller.lyrics.translation_generation_for_test(),
            request.request_id
        );
        assert!(controller.lyrics.translation_busy());
        let translation =
            fixture_translation(&request, serde_json::json!({"translations":["translated"]}));
        assert_eq!(
            controller.apply_translation_result(request, Ok(translation)),
            "Translation ready"
        );
        controller.sync(&ui);
        assert!(!ui.get_translation_visible());
        assert!(
            !Settings::load(&directory.path().join("settings.json"))
                .unwrap()
                .translation_visible
        );
        assert_eq!(ui.get_displayed_lyric_lines().row_data(0).unwrap(), "hello");
    }
}

#[test]
fn t_without_source_lyrics_enters_the_existing_online_lookup_path() {
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("deepseek.json"),
        "invalid test configuration",
    )
    .unwrap();
    let mut controller = Controller::new(directory.path().to_owned());
    let track = make_track(directory.path().join("song.wav"), "Song", Lyrics::default());
    let path = track.path.clone();
    controller.state.tracks = vec![track];
    controller.state.current = Some(0);
    let ui = AppWindow::new().unwrap();
    controller.execute(&ui, Action::ToggleTranslation);
    assert!(ui.get_translation_visible());
    assert!(controller.state.lyrics_lookup_status.contains_key(&path));
    assert!(!controller.lyrics.translation_busy());
    assert!(
        !controller.lyrics.lookup_busy(),
        "invalid credentials must prevent HTTP"
    );
    controller.execute(&ui, Action::ToggleTranslation);
    assert!(!ui.get_translation_visible());
}

#[test]
fn translation_completion_cannot_override_a_later_t_off() {
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = Controller::new(directory.path().to_owned());
    let track = make_track(
        directory.path().join("song.wav"),
        "Song",
        Lyrics::plain_text("hello"),
    );
    let request = translation_request(&track, 8, TargetLanguage::English);
    let translation =
        fixture_translation(&request, serde_json::json!({"translations":["translated"]}));
    controller.state.tracks = vec![track];
    controller.state.current = Some(0);
    controller.lyrics.set_translation_generation_for_test(8);
    controller.lyrics.set_visible(true);
    let ui = AppWindow::new().unwrap();
    controller.translation_command(&ui, crate::translation::Command::Toggle);
    assert_eq!(
        controller.apply_translation_result(request, Ok(translation)),
        "Translation ready"
    );
    assert!(!controller.lyrics.visible());
    assert!(
        !Settings::load(&directory.path().join("settings.json"))
            .unwrap()
            .translation_visible
    );
    controller.sync(&ui);
    assert_eq!(ui.get_displayed_lyric_lines().row_data(0).unwrap(), "hello");
}

#[test]
fn manual_lyrics_own_the_dialog_and_notice_in_both_completion_orders() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = AppWindow::new().unwrap();
    for lookup_first in [false, true] {
        for outcome in ["saved", "cancelled", "error", "disconnect"] {
            let dir = tempfile::tempdir().unwrap();
            let mut c = Controller::new(dir.path().into());
            let track = make_track(dir.path().join("song.wav"), "Song", Lyrics::default());
            let request = crate::library::online_lyrics::Request::new(&track);
            c.state.tracks = vec![track.clone()];
            c.state.current = Some(0);
            c.lyrics.install_lookup_completion(
                request,
                Err("old search".into()),
                Default::default(),
            );
            let (tx, rx) = std::sync::mpsc::channel();
            c.begin_lyric_edit(rx);
            c.poll_lyric_write(&ui);
            assert!(c.dialog_open && c.lyrics.writing());
            if lookup_first {
                c.poll_online_lyrics(&ui);
            }
            let expected = match outcome {
                "saved" => {
                    tx.send(Ok(Some(scanner::LyricsUpdate {
                        path: track.path.clone(),
                        lyrics: Lyrics::plain_text("manual"),
                    })))
                    .unwrap();
                    "Lyrics updated"
                }
                "cancelled" => {
                    tx.send(Ok(None)).unwrap();
                    "Import cancelled"
                }
                "error" => {
                    tx.send(Err("test".into())).unwrap();
                    "Lyrics import failed: test"
                }
                _ => "Lyrics import failed: Lyrics worker stopped unexpectedly",
            };
            drop(tx);
            c.poll_lyric_write(&ui);
            if !lookup_first {
                c.poll_online_lyrics(&ui);
            }
            assert!(!c.dialog_open && !c.lyrics.writing() && !c.lyrics.lookup_busy());
            assert_eq!(c.state.notice, expected);
            assert_eq!(
                c.state.lyrics_lookup_status[&track.path],
                "Online lyric search cancelled"
            );
            if outcome == "saved" {
                assert_eq!(c.state.tracks[0].lyrics, Lyrics::plain_text("manual"));
            }
        }
    }
}

#[test]
fn online_lyrics_reject_skips_metadata_changes_edits_and_cancellation_before_storage() {
    use crate::library::{
        database::{Database, LyricsAssociation},
        online_lyrics::{Found, Request},
    };
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = Controller::new(directory.path().to_owned());
    let track = make_track(directory.path().join("song.wav"), "Song", Lyrics::default());
    let request = Request::new(&track);
    controller
        .lyrics
        .set_lookup_continuation_for_test(Some(track.path.clone()));
    controller.state.tracks = vec![track.clone()];
    controller.state.current = Some(0);
    assert!(controller.accepts_online_lyrics(&request));
    controller.state.current = None;
    assert!(!controller.accepts_online_lyrics(&request));
    controller.lyrics.set_lookup_continuation_for_test(None);
    assert!(
        controller.accepts_online_lyrics(&request),
        "explicit Find can target a song that is not playing"
    );
    controller
        .lyrics
        .set_lookup_continuation_for_test(Some(request.path.clone()));
    controller.state.current = Some(0);
    controller.state.tracks[0].title = "different recording".into();
    assert!(!controller.accepts_online_lyrics(&request));
    controller.state.tracks[0] = track.clone();
    controller.state.tracks[0].lyrics = Lyrics::plain_text("manual edit");
    assert!(!controller.accepts_online_lyrics(&request));
    controller.state.tracks[0] = track;
    let cancellation = crate::translation::Cancellation::default();
    cancellation.cancel();
    controller.lyrics.install_lookup_completion(
        request.clone(),
        Ok(Found {
            lyrics: Lyrics::plain_text("found online"),
            source_url: "https://lrclib.net/api/get/1".into(),
        }),
        cancellation,
    );
    let ui = AppWindow::new().unwrap();
    controller.poll_online_lyrics(&ui);
    assert!(!controller.lyrics.writing());
    assert!(controller.state.tracks[0].lyrics.is_empty());
    let db = Database::open(&directory.path().join("library.sqlite3")).unwrap();
    assert!(matches!(
        db.lyrics_association(&request.path).unwrap(),
        LyricsAssociation::Automatic
    ));
}

#[test]
fn downloaded_plain_lyrics_can_upgrade_without_overwriting_a_manual_edit() {
    use crate::library::{
        database::Database,
        online_lyrics::{Found, Request},
    };
    i_slint_backend_testing::init_no_event_loop();
    for manual_edit in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let db = Database::open(&directory.path().join("library.sqlite3")).unwrap();
        let previous = Lyrics::plain_text("original first");
        let track = make_track(directory.path().join("song.wav"), "Song", previous.clone());
        db.set_online_lyrics(&track.path, "https://lrclib.net/api/get/1", &previous)
            .unwrap();
        let mut controller = Controller::new(directory.path().to_owned());
        controller.state.tracks = vec![track.clone()];
        controller.state.current = Some(0);
        let synced = Lyrics::parse("[00:01]original first");
        controller.lyrics.install_lookup_completion(
            Request::new(&track),
            Ok(Found {
                lyrics: synced.clone(),
                source_url: "https://lrclib.net/api/get/2".into(),
            }),
            crate::translation::Cancellation::default(),
        );
        if manual_edit {
            db.set_manual_lyrics(&track.path, &directory.path().join("manual.txt"), &previous)
                .unwrap();
        }
        let ui = AppWindow::new().unwrap();
        controller.poll_online_lyrics(&ui);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while controller.lyrics.writing() && std::time::Instant::now() < deadline {
            controller.poll(&ui);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!controller.lyrics.writing());
        let expected = if manual_edit { previous } else { synced };
        assert_eq!(controller.state.tracks[0].lyrics, expected);
        let mut reloaded = track;
        db.apply_lyrics(&mut reloaded).unwrap();
        assert_eq!(reloaded.lyrics, expected);
        assert!(!controller.lyrics.translation_busy());
    }
}

#[test]
fn accepted_online_lyrics_publish_after_storage_and_survive_restart() {
    use crate::library::{
        database::Database,
        online_lyrics::{Found, Request},
    };
    i_slint_backend_testing::init_no_event_loop();
    let directory = tempfile::tempdir().unwrap();
    let mut controller = Controller::new(directory.path().to_owned());
    let track = make_track(directory.path().join("song.wav"), "Song", Lyrics::default());
    let request = Request::new(&track);
    controller.state.tracks = vec![track.clone()];
    controller.state.current = Some(0);
    let lyrics = Lyrics::parse("[00:01]original first\n[00:02]original second");
    controller.lyrics.install_lookup_completion(
        request,
        Ok(Found {
            lyrics: lyrics.clone(),
            source_url: "https://lrclib.net/api/get/1".into(),
        }),
        crate::translation::Cancellation::default(),
    );
    let ui = AppWindow::new().unwrap();
    controller.poll_online_lyrics(&ui);
    assert!(
        !controller.dialog_open,
        "background lyric storage must not block playback keys"
    );
    assert!(
        controller.state.tracks[0].lyrics.is_empty(),
        "publish only after durable storage"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while controller.lyrics.writing() && std::time::Instant::now() < deadline {
        controller.poll(&ui);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!controller.lyrics.writing());
    assert_eq!(controller.state.tracks[0].lyrics, lyrics);
    assert_eq!(ui.get_lyric_lines().row_count(), 2);
    assert!(
        !controller.lyrics.translation_busy(),
        "Find alone does not translate"
    );
    let mut reloaded = track;
    Database::open(&directory.path().join("library.sqlite3"))
        .unwrap()
        .apply_lyrics(&mut reloaded)
        .unwrap();
    assert_eq!(reloaded.lyrics, lyrics);
}

#[test]
fn genius_frozen_snapshot_rejects_in_place_metadata_edits_and_refresh_keeps_seed() {
    let dir = tempfile::tempdir().unwrap();
    let mut controller = Controller::new(dir.path().to_owned());
    let seed = dir.path().join("seed.flac");
    let song = dir.path().join("song.flac");
    std::fs::write(&seed, b"seed").unwrap();
    std::fs::write(&song, b"song").unwrap();
    controller.state.tracks = vec![
        make_track(seed.clone(), "Seed", Lyrics::default()),
        make_track(song.clone(), "Song", Lyrics::default()),
    ];
    controller.genius.set_seed(seed.clone());
    controller.state.current = Some(1);
    assert_eq!(controller.prepare_genius_seed(false), Some(seed.clone()));
    assert_eq!(controller.prepare_genius_seed(true), Some(seed.clone()));
    assert_eq!(controller.genius.variation(), 1);
    let request = crate::genius::Request {
        request_id: 4,
        seed_path: seed.clone(),
        library_revision: controller.library_revision(),
        variation: controller.genius.variation(),
        limit: 1,
        candidates: controller
            .state
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| crate::genius::Candidate {
                id: format!("c{i}"),
                path: t.path.clone(),
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                genre: t.genre.clone(),
                duration_seconds: t.duration,
            })
            .collect(),
    };
    assert!(controller.genius_context_matches(&request));
    struct Fixture;
    impl crate::genius::JsonProvider for Fixture {
        fn json(&self, _: &str, _: &serde_json::Value) -> Result<serde_json::Value, String> {
            Ok(serde_json::json!({"ids":["c1"]}))
        }
    }
    let generated =
        crate::genius::generate(&request, &Fixture, &crate::genius::Cancellation::default())
            .unwrap();
    assert_eq!(generated.ordered_paths, [song]);
    assert!(
        !controller
            .apply_genius_result(&request, Ok(generated))
            .unwrap()
    );
    assert_eq!(
        controller
            .genius
            .entries()
            .iter()
            .map(|row| row.title.as_str())
            .collect::<Vec<_>>(),
        ["Seed", "Song"]
    );
    let refreshed = crate::genius::Request {
        request_id: 5,
        variation: 3,
        ..request.clone()
    };
    assert_eq!(refreshed.seed_path, request.seed_path);
    assert_eq!(refreshed.candidates, request.candidates);
    let base_tracks = controller.state.tracks.clone();
    for edit in 0..5 {
        controller.state.tracks = base_tracks.clone();
        let changed = &mut controller.state.tracks[1];
        match edit {
            0 => changed.title.push('!'),
            1 => changed.artist.push('!'),
            2 => changed.album.push('!'),
            3 => changed.genre.push('!'),
            _ => changed.duration += 1.0,
        }
        assert!(
            !controller.genius_context_matches(&request),
            "metadata field {edit} was not revisioned"
        );
    }
}

#[test]
fn remove_translation_invalidates_pending_result_and_persists_removal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("song.mp3");
    std::fs::write(&path, b"fixture").unwrap();
    let mut controller = Controller::new(dir.path().to_owned());
    let track = make_track(path, "Song", Lyrics::parse("[00:01]hello\n[00:02]world"));
    controller.state.tracks = vec![track.clone()];
    controller.state.current = Some(0);
    let request = translation_request(&track, 21, TargetLanguage::English);
    let translation = fixture_translation(
        &request,
        serde_json::json!({"translations":["hola","mundo"]}),
    );
    controller
        .lyrics
        .insert_cached_for_test(translation.clone());
    controller.lyrics.save_cache_for_test().unwrap();
    let token = controller
        .lyrics
        .install_translation_completion(request.clone(), Ok(translation.clone()));

    controller.remove_translation_for_current().unwrap();
    assert_eq!(
        controller
            .lyrics
            .finish_translation_writes_for_test(Some(&track), TargetLanguage::English),
        Some("Translation removed")
    );
    assert!(token.is_cancelled());
    assert!(!controller.lyrics.cached_for_test(&request).is_some());
    let _ = controller
        .lyrics
        .take_translation_completion_for_test()
        .unwrap();
    let notice = controller.apply_translation_result(request.clone(), Ok(translation));
    assert_eq!(notice, "Lyrics or target changed; translation discarded");
    let persisted = crate::translation::Cache::load(&dir.path().join("translations.json")).unwrap();
    assert!(persisted.get(&request.cache_key()).is_none());
}

#[test]
fn translation_result_rejects_target_and_source_switches() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("song.mp3");
    let mut controller = Controller::new(dir.path().to_owned());
    let track = make_track(path, "Song", Lyrics::parse("[00:01]hello"));
    controller.state.tracks = vec![track.clone()];
    controller.state.current = Some(0);
    let request = translation_request(&track, 9, TargetLanguage::English);
    let translated = fixture_translation(&request, serde_json::json!({"translations":["hola"]}));
    controller.lyrics.set_translation_generation_for_test(9);
    controller.settings.translation_target = TargetLanguage::Japanese;
    assert_eq!(
        controller.apply_translation_result(request.clone(), Ok(translated.clone())),
        "Lyrics or target changed; translation discarded"
    );
    controller.settings.translation_target = TargetLanguage::English;
    controller.state.tracks[0].lyrics = Lyrics::parse("[00:01]changed");
    assert_eq!(
        controller.apply_translation_result(request, Ok(translated)),
        "Lyrics or target changed; translation discarded"
    );
    assert!(controller.lyrics.cache_is_empty_for_test());
}

#[test]
fn failed_translation_regeneration_preserves_the_previous_cached_value() {
    let dir = tempfile::tempdir().unwrap();
    let mut controller = Controller::new(dir.path().to_owned());
    let track = make_track(
        dir.path().join("song.flac"),
        "Song",
        Lyrics {
            plain: vec!["hello".into()],
            ..Default::default()
        },
    );
    let request = translation_request(&track, 2, TargetLanguage::English);
    let previous = fixture_translation(&request, serde_json::json!({"translations":["old"]}));
    let replacement = fixture_translation(&request, serde_json::json!({"translations":["new"]}));
    controller.state.tracks = vec![track];
    controller.state.current = Some(0);
    controller
        .lyrics
        .set_translation_generation_for_test(request.request_id);
    controller.lyrics.set_visible(true);
    controller.lyrics.insert_cached_for_test(previous.clone());
    std::fs::create_dir(dir.path().join("translations.json")).unwrap();
    assert_eq!(
        controller.apply_translation_result(request.clone(), Ok(replacement)),
        "Could not save translation cache"
    );
    assert_eq!(controller.lyrics.cached_for_test(&request), Some(&previous));
    assert!(controller.lyrics.visible());
}

#[test]
fn failed_translation_removal_reports_error_and_keeps_cached_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("song.mp3");
    let mut controller = Controller::new(dir.path().to_owned());
    let track = make_track(path, "Song", Lyrics::parse("[00:01]hello"));
    controller.state.tracks = vec![track.clone()];
    controller.state.current = Some(0);
    let request = translation_request(&track, 2, TargetLanguage::English);
    let value = fixture_translation(&request, serde_json::json!({"translations":["hola"]}));
    controller.lyrics.insert_cached_for_test(value);
    std::fs::create_dir(dir.path().join("translations.json")).unwrap();
    controller.remove_translation_for_current().unwrap();
    assert_eq!(
        controller
            .lyrics
            .finish_translation_writes_for_test(Some(&track), TargetLanguage::English),
        Some("Could not remove translation")
    );
    assert!(controller.lyrics.cached_for_test(&request).is_some());
}

#[test]
fn genius_queue_and_save_use_preview_order_and_retry_after_duplicate_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut controller = Controller::new(dir.path().to_owned());
    let seed = dir.path().join("seed.mp3");
    let next = dir.path().join("next.mp3");
    std::fs::write(&seed, b"seed").unwrap();
    std::fs::write(&next, b"next").unwrap();
    controller.state.tracks = vec![
        make_track(seed.clone(), "Seed", Lyrics::default()),
        make_track(next.clone(), "Next", Lyrics::default()),
    ];
    controller.state.current = Some(0);
    controller.state.position = 37.25;
    controller.state.status = PlaybackStatus::Paused;
    controller.state.paused = true;
    controller.state.shuffle = true;
    controller.genius.set_seed(seed.clone());
    controller.genius.set_preview(
        seed.clone(),
        vec![
            genius::PreviewEntry {
                title: "Seed".into(),
                artist: "Artist".into(),
                path: seed.clone(),
            },
            genius::PreviewEntry {
                title: "Next".into(),
                artist: "Artist".into(),
                path: next.clone(),
            },
        ],
    );
    let ids = controller.genius_playable_indices();
    let (start, kept, position) = controller.install_genius_queue(ids);
    assert_eq!(start, 0);
    assert_eq!(kept, Some(0));
    assert_eq!(position, 37.25);
    controller.state.queue.unshuffle();
    assert_eq!(controller.state.queue.order, [0, 1]);
    assert_eq!(controller.state.current, Some(0));
    assert_eq!(controller.state.position, 37.25);
    assert!(!controller.state.paused);
    assert_eq!(controller.state.status, PlaybackStatus::Playing);
    assert!(controller.save_genius_playlist().unwrap());
    controller.finish_genius_save_for_test().unwrap();
    assert_eq!(
        playlists::load(&dir.path().join("library.sqlite3")).unwrap()[0].tracks,
        [seed.clone(), next.clone()]
    );
    assert!(controller.save_genius_playlist().unwrap());
    assert!(controller.finish_genius_save_for_test().is_err());
    assert_eq!(
        playlists::load(&dir.path().join("library.sqlite3"))
            .unwrap()
            .len(),
        1
    );
    controller.state.current = Some(1);
    assert_eq!(controller.install_genius_queue(vec![0, 1]).1, None);
    controller.state.current = Some(0);
    controller.state.video_active = true;
    assert_eq!(controller.install_genius_queue(vec![0, 1]).1, None);
    std::fs::remove_file(next).unwrap();
    controller.state.tracks[0].title = "A different name".into();
    assert_eq!(
        controller.save_genius_playlist().unwrap_err(),
        "Some selected songs are unavailable"
    );
    assert_eq!(
        playlists::load(&dir.path().join("library.sqlite3"))
            .unwrap()
            .len(),
        1
    );
}

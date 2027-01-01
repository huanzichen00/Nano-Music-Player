use super::*;

fn buffered_song() -> tempfile::NamedTempFile {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(include_bytes!("../../../tests/fixtures/quiet.wav"))
        .unwrap();
    file
}

// Test the controller without opening an output device. Simulate the active
// file after load acknowledgement and inject the worker's first-sample event.
fn playing_cloud_pair() -> (
    tempfile::TempDir,
    AppWindow,
    TestController,
    Receiver<(u64, Request)>,
    u64,
) {
    let (dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let (active, _) = rx.try_recv().unwrap();
    {
        let mut controller = c.borrow_mut();
        controller.netease.file = Some(buffered_song());
        controller.state.status = PlaybackStatus::Playing;
        controller.schedule_gapless_prefetch();
    }
    (dir, ui, c, rx, active)
}

#[test]
fn gapless_cloud_buffers_metadata_and_adopts_the_file_only_at_first_sample() {
    let (_dir, ui, c, rx, active) = playing_cloud_pair();
    let (token, req) = rx.try_recv().unwrap();
    assert!(matches!(req, Request::Play { id: 2, .. }));
    let file = buffered_song();
    let path = file.path().to_owned();
    receive(&c, &ui, token, lines("[00:00]新译文", ""));
    receive(&c, &ui, token, Event::Audio(file, 128));
    receive(&c, &ui, active, lines("[00:00]旧译文", ""));
    let mut controller = c.borrow_mut();
    controller.schedule_gapless_prefetch();
    assert_eq!(controller.state.queue.position, 0);
    assert_eq!(ui.get_track_title(), "测试曲 1");
    assert_eq!(ui.get_translated_lines().row_data(0).unwrap(), "旧译文");
    let from = controller.state.current.unwrap();
    let to = controller.state.queue.order[1];
    let first = controller.prefetch_token;
    controller.send_music(AudioCommand::Seek(0.1));
    controller.schedule_gapless_prefetch();
    let second = controller.prefetch_token;
    assert_ne!(first, second);
    controller.handle_audio_event(
        &ui,
        AudioEvent::Transitioned {
            from,
            to,
            token: first,
        },
    );
    assert_eq!(controller.state.current, Some(from));
    controller.handle_audio_event(
        &ui,
        AudioEvent::Transitioned {
            from,
            to,
            token: second,
        },
    );
    controller.netease_event(&ui, active, Event::Failed("stale"));
    controller.sync(&ui);
    assert_eq!(controller.state.queue.position, 1);
    assert_eq!(controller.state.status, PlaybackStatus::Playing);
    assert_eq!(controller.netease.file.as_ref().unwrap().path(), path);
    assert_eq!(controller.netease.bitrate_kbps, 128);
    assert_eq!(ui.get_track_title(), "测试曲 2");
    assert_eq!(ui.get_translated_lines().row_data(0).unwrap(), "新译文");
    assert!(controller.pending_media.is_none());
    assert!(rx.try_recv().is_err());
    controller.leave_netease();
    assert!(!path.exists());
}

#[test]
fn gapless_cloud_cancels_superseded_downloads_and_reuses_repeat_file() {
    let (_dir, ui, c, rx, _) = playing_cloud_pair();
    let (old, _) = rx.try_recv().unwrap();
    let mut controller = c.borrow_mut();
    controller.state.enqueue_netease(song(3), true);
    controller.schedule_gapless_prefetch();
    let (token, request) = rx.try_recv().unwrap();
    assert!(matches!(request, Request::Play { id: 3, .. }));
    let late = buffered_song();
    let path = late.path().to_owned();
    controller.netease_event(&ui, old, Event::Audio(late, 128));
    assert!(!path.exists());
    let file = buffered_song();
    let path = file.path().to_owned();
    controller.netease_event(&ui, token, Event::Audio(file, 128));
    controller.schedule_gapless_prefetch();
    assert!(path.exists());
    controller.state.gapless_playback = false;
    controller.schedule_gapless_prefetch();
    assert!(!path.exists());
    controller.state.repeat = crate::audio::Repeat::One;
    controller.state.gapless_playback = true;
    controller.schedule_gapless_prefetch();
    let id = controller.state.current.unwrap();
    let token = controller.prefetch_token;
    controller.handle_audio_event(
        &ui,
        AudioEvent::Transitioned {
            from: id,
            to: id,
            token,
        },
    );
    assert_eq!(controller.state.queue.position, 0);
    assert!(controller.netease.file.is_some());
    assert_ne!(controller.prefetch_token, token);
    assert!(rx.try_recv().is_err());
}

#[test]
fn gapless_cloud_slow_download_continues_after_eof_without_a_second_request() {
    let (_dir, ui, c, rx, _) = playing_cloud_pair();
    let (next, _) = rx.try_recv().unwrap();
    let mut controller = c.borrow_mut();
    let id = controller.state.current.unwrap();
    controller.handle_audio_event(&ui, AudioEvent::Finished(id));
    assert_eq!(controller.state.queue.position, 1);
    assert!(controller.netease.buffering());
    assert_eq!(controller.netease.media, Some(next));
    assert!(rx.try_recv().is_err());
    controller.netease_event(&ui, next, Event::Failed("unavailable"));
    assert_eq!(controller.state.status, PlaybackStatus::Error);
}

#[test]
fn gapless_cloud_failed_prefetch_leaves_current_playing_and_retries_only_at_eof() {
    let (_dir, ui, c, rx, _) = playing_cloud_pair();
    let (next, _) = rx.try_recv().unwrap();
    let mut controller = c.borrow_mut();
    controller.netease_event(&ui, next, Event::Failed("unavailable"));
    controller.schedule_gapless_prefetch();
    controller.schedule_gapless_prefetch();
    assert!(rx.try_recv().is_err());
    assert_eq!(controller.state.status, PlaybackStatus::Playing);
    assert_eq!(controller.state.queue.position, 0);
    let id = controller.state.current.unwrap();
    controller.handle_audio_event(&ui, AudioEvent::Finished(id));
    assert!(matches!(
        rx.try_recv().unwrap().1,
        Request::Play { id: 2, .. }
    ));
}

#[test]
fn gapless_cloud_outputs_both_tracks_back_to_back_even_if_cancel_loses_the_race() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let (active, _) = rx.try_recv().unwrap();
    let mut controller = c.borrow_mut();
    let (engine, mut render) = Engine::offline();
    controller.engine = engine;
    controller.state.volume = 1.0;
    let file = buffered_song();
    let expected: Vec<_> = rodio::Decoder::try_from(file.reopen().unwrap())
        .unwrap()
        .collect();
    controller.netease_event(&ui, active, Event::Audio(file, 128));
    let handoff = controller.handoff;
    controller.finish_music_handoff(handoff);
    let (next, _) = rx.try_recv().unwrap();
    controller.netease_event(&ui, next, Event::Audio(buffered_song(), 128));
    controller.schedule_gapless_prefetch();
    // Rodio primes an empty mixer with silence when it first connects.
    // Align once at startup, then compare every sample across the join.
    let mut samples = render(1024);
    let onset = |data: &[f32]| data.iter().position(|&s| s != 0.0).unwrap();
    let start = onset(&samples) - onset(&expected);
    samples.extend(render(start + 2 * expected.len() - samples.len()));
    assert!(samples[start..start + expected.len()] == expected);
    assert!(samples[start + expected.len()..] == expected);
    controller.state.gapless_playback = false;
    controller.schedule_gapless_prefetch();
    controller.poll_audio_events(&ui);
    assert_eq!(controller.state.queue.position, 1);
    assert_eq!(controller.netease.media, Some(next));
    assert_eq!(controller.handoff, handoff);
    render(1);
    controller.poll_audio_events(&ui);
    assert_eq!(controller.state.status, PlaybackStatus::Stopped);
    assert!(rx.try_recv().is_err());
}

#[test]
fn gapless_cloud_manual_skip_reuses_ready_file_and_late_artwork() {
    let (_dir, ui, c, rx, _) = playing_cloud_pair();
    let (next, _) = rx.try_recv().unwrap();
    let file = buffered_song();
    let path = file.path().to_owned();
    let mut c = c.borrow_mut();
    c.netease_event(&ui, next, Event::Audio(file, 128));
    c.schedule_gapless_prefetch();
    let effects = c.state.advance(true);
    c.effects(&ui, effects);
    c.netease_event(&ui, next, Event::Artwork(vec![1, 2, 3]));
    assert_eq!(c.state.playing_track().unwrap().artwork, [1, 2, 3]);
    assert_eq!(c.netease.file.as_ref().unwrap().path(), path);
    assert!(matches!(c.pending_media, Some(PendingMedia::Music { .. })));
    assert!(rx.try_recv().is_err());
}

#[test]
fn gapless_cloud_decoder_failure_is_private_to_the_next_song() {
    let (_dir, ui, c, rx, _) = playing_cloud_pair();
    let (next, _) = rx.try_recv().unwrap();
    let mut c = c.borrow_mut();
    let file = buffered_song();
    let path = file.path().to_owned();
    c.netease_event(&ui, next, Event::Audio(file, 128));
    c.schedule_gapless_prefetch();
    let id = c.state.queue.order[1];
    let token = c.prefetch_token;
    c.handle_audio_event(
        &ui,
        AudioEvent::PrefetchFailed {
            id,
            token,
            message: "invalid".into(),
        },
    );
    c.schedule_gapless_prefetch();
    assert!(!path.exists());
    assert!(rx.try_recv().is_err());
    assert_eq!(c.state.status, PlaybackStatus::Playing);
    assert_eq!(c.state.queue.position, 0);
}

#[test]
fn rider_waits_for_current_cloud_audio_and_follows_gapless_switch() {
    let (_dir, ui, c, rx) = fixture();
    search(&ui, &c, &rx);
    ui.invoke_item_clicked(0);
    let (active, _) = rx.try_recv().unwrap();
    let games = ui.global::<crate::ui::Games>();
    c.borrow_mut().execute(&ui, Action::Home);
    ui.invoke_home_swipe(true);
    ui.invoke_item_clicked(5);
    games.invoke_input("select".into(), 2.);
    let tick = || games.invoke_input("tick".into(), 0.);
    tick();
    assert_eq!(games.get_rider_phase(), "loading");
    assert_eq!(games.get_track(), "测试曲 1 · 示例乐队");
    games.invoke_input("demo".into(), 1.);
    {
        let mut ctrl = c.borrow_mut();
        ctrl.netease.file = Some(buffered_song());
        ctrl.state.status = PlaybackStatus::Playing;
        ctrl.state.position = 0.05;
    }
    let wait_for_chart = || {
        let deadline = Instant::now() + Duration::from_secs(3);
        while games.get_rider_phase() == "loading" && Instant::now() < deadline {
            tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(games.get_rider_phase(), "running");
    };
    wait_for_chart();
    c.borrow_mut().execute(&ui, Action::TogglePlay);
    tick();
    assert!(games.get_paused());
    receive(&c, &ui, active, lines("", ""));
    tick();
    assert_eq!(games.get_rider_lyric(), "青い箱");
    games.invoke_input("go".into(), 1.);
    assert!(!c.borrow().state.paused);
    assert_eq!(c.borrow().state.position, 0.05);
    c.borrow_mut().schedule_gapless_prefetch();
    let (next, _) = rx.try_recv().unwrap();
    receive(&c, &ui, next, Event::Audio(buffered_song(), 128));
    {
        let mut ctrl = c.borrow_mut();
        ctrl.schedule_gapless_prefetch();
        let from = ctrl.state.current.unwrap();
        let to = ctrl.state.queue.order[1];
        let token = ctrl.prefetch_token;
        ctrl.handle_audio_event(&ui, AudioEvent::Transitioned { from, to, token });
    }
    tick();
    assert_eq!(games.get_rider_phase(), "finished");
    assert!(games.get_rider_lyric().is_empty());
    games.invoke_input("go".into(), 1.);
    wait_for_chart();
    assert_eq!(games.get_track(), "测试曲 2 · 示例乐队");
    assert!(games.get_rider_demo());
    assert!(
        rx.try_recv().is_err(),
        "analysis must not request another download"
    );
}

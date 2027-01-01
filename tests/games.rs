use nano_music_player::{
    app::controller::{Controller, connect},
    ui::{AppWindow, Games},
};
use slint::{
    ComponentHandle,
    platform::{Key, WindowEvent},
};
use std::{cell::RefCell, fs, rc::Rc};

fn tap(ui: &AppWindow, key: impl Into<slint::SharedString>) {
    let text = key.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
}

fn type_keys(ui: &AppWindow, keys: &str) {
    for c in keys.chars() {
        tap(ui, c.to_string());
    }
}

fn snapshot(ui: &AppWindow, name: &str) {
    let img = ui.window().take_snapshot().unwrap();
    let Some(directory) = std::env::var_os("NANO_GAMES_SNAPSHOTS") else {
        return;
    };
    image::save_buffer(
        std::path::PathBuf::from(directory).join(format!("nano-games-{name}.png")),
        img.as_bytes(),
        img.width(),
        img.height(),
        image::ColorType::Rgba8,
    )
    .unwrap();
}

#[test]
fn games_keyboard_workflow() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            renderer_name: Some("software".into()),
            mock_time: true,
            ..Default::default()
        },
    )))
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let ui = AppWindow::new().unwrap();
    fs::write(
        dir.path().join("settings.json"),
        r#"{"home_order":[1,0,2,3,4,5,6,7,8,9,10]}"#,
    )
    .unwrap();
    let controller = Rc::new(RefCell::new(Controller::new(dir.path().into())));
    assert_eq!(
        controller.borrow().state.home_order,
        [1, 0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
    );
    connect(&ui, &controller);
    controller.borrow_mut().initialize(&ui);
    ui.show().unwrap();
    ui.invoke_focus_screen();
    ui.set_smooth_slides(false);
    type_keys(&ui, "llljj");
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(500));
    assert_eq!(ui.get_selected(), 5);
    tap(&ui, Key::Return);
    let games = ui.global::<Games>();
    assert!(games.get_active());
    snapshot(&ui, "hub");
    tap(&ui, Key::Return);
    assert_eq!(games.get_page(), "breaker");
    snapshot(&ui, "breaker");
    tap(&ui, Key::LeftArrow);
    tap(&ui, " ");
    assert_eq!(games.get_prompt(), "");
    tap(&ui, "p");
    assert!(games.get_paused());
    tap(&ui, Key::Escape);
    assert_eq!(games.get_page(), "hub");
    type_keys(&ui, "jl");
    assert_eq!(games.get_page(), "modes");
    snapshot(&ui, "quiz");
    tap(&ui, "1");
    assert_eq!(games.get_prompt(), "Need 4 different song titles");
    let tracks: Vec<_> = (0..4)
        .map(|i| {
            let mut art = std::io::Cursor::new(vec![]);
            image::RgbImage::from_pixel(18, 18, image::Rgb([20 + i * 60, 99, 165]))
                .write_to(&mut art, image::ImageFormat::Png)
                .unwrap();
            nano_music_player::library::Track {
                path: dir.path().join(format!("{i}.wav")),
                title: format!("Song {i}"),
                album: format!("Album {i}"),
                artist: "Band".into(),
                number: 1,
                genre: String::new(),
                duration: 120.,
                artwork: art.into_inner(),
                lyrics: Default::default(),
            }
        })
        .collect();
    controller.borrow_mut().state.tracks = tracks;
    tap(&ui, "3");
    for _ in 0..4 {
        assert_eq!(games.get_page(), "question");
        snapshot(&ui, "question");
        tap(&ui, "1");
        assert_eq!(games.get_page(), "answer");
        tap(&ui, Key::Return);
    }
    assert_eq!(games.get_page(), "results");
    snapshot(&ui, "results");
    tap(&ui, Key::Escape);
    {
        let mut c = controller.borrow_mut();
        c.state.current = Some(2);
        c.state.position = 41.;
        c.state.status = nano_music_player::audio::PlaybackStatus::Playing;
        c.state.queue.set(vec![3, 2, 1], 2, false);
    }
    type_keys(&ui, "l2");
    assert!(controller.borrow().state.paused);
    tap(&ui, Key::Escape);
    {
        let c = controller.borrow();
        assert!(!c.state.paused);
        assert_eq!(c.state.position, 41.);
        assert_eq!(c.state.queue.current(), Some(2));
    }
    controller.borrow_mut().state.paused = true;
    type_keys(&ui, "l2");
    tap(&ui, Key::Escape);
    assert!(controller.borrow().state.paused);
    controller.borrow_mut().state.current = None;
    type_keys(&ui, "jl");
    assert_eq!(games.get_page(), "rider");
    assert_eq!(games.get_rider_phase(), "idle");
    snapshot(&ui, "rider");
    // Touch-only entry can also start a demo with no song selected.
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let scale = ui.get_display_scale();
    let display_top = size.height - ui.get_content_height() / 2.
        + if ui.get_device_mode() {
            36. - 296. * 76.5 / 39.6 / 2.
        } else {
            -216.
        } * scale;
    let position =
        slint::LogicalPosition::new(size.width / 2. + 56. * scale, display_top + 46. * scale);
    let button = slint::platform::PointerEventButton::Left;
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assert!(games.get_rider_demo());
    assert_eq!(games.get_rider_phase(), "running");
    tap(&ui, Key::Escape);
    tap(&ui, Key::Return);
    assert!(!games.get_rider_demo());
    tap(&ui, " ");
    assert!(games.get_ticking());
    assert_eq!(games.get_rider_phase(), "running");
    tap(&ui, "p");
    assert!(games.get_paused());
    tap(&ui, Key::RightArrow);
    assert_eq!(games.get_rider_offset(), 10);
    assert!(!games.get_rider_dense());
    assert_eq!(games.get_rider_samples(), 0);
    tap(&ui, "s");
    assert_eq!(games.get_rider_offset(), 10);
    snapshot(&ui, "rider-paused");
    tap(&ui, "r");
    assert_eq!(games.get_rider_offset(), 0);
    tap(&ui, Key::RightArrow);
    tap(&ui, "m");
    assert!(games.get_rider_dense());
    tap(&ui, "m");
    assert!(!games.get_rider_dense());
    tap(&ui, Key::LeftArrow);
    assert_eq!(games.get_rider_offset(), 0);
    tap(&ui, "p");
    assert!(!games.get_paused());
    tap(&ui, Key::Escape);

    // Join partway through a local WAV. Short impulses and a low-frequency
    // step exercise both inputs through the real decoder, without playback.
    let mut wav = include_bytes!("fixtures/quiet.wav")[..44].to_vec();
    let bytes = 22u32 * 44100 * 2;
    wav[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
    wav[40..44].copy_from_slice(&bytes.to_le_bytes());
    wav.resize(44 + bytes as usize, 0);
    for (ms, length, level) in [
        (18000, 1, 12000i16),
        (18400, 1, 11500),
        (19000, 882, 500),
        (19260, 1, 11000),
        (19500, 1, 11000),
        (20000, 1, 12000),
        (21000, 1, 12000),
    ] {
        let from = 44 + ms * 44100 / 1000 * 2;
        for sample in wav[from..from + length * 2].chunks_exact_mut(2) {
            sample.copy_from_slice(&level.to_le_bytes());
        }
    }
    {
        let mut c = controller.borrow_mut();
        fs::write(&c.state.tracks[2].path, wav).unwrap();
        c.state.tracks[2].lyrics = nano_music_player::library::lyrics::Lyrics::parse(
            "[00:17.00]从白圈出发，<00:17.50>跟上节拍\n[00:18.00]Across the sky, another little spark\n[00:19.00]",
        );
        c.state.current = Some(2);
        c.state.position = 16.4;
        c.state.paused = false;
        c.state.status = nano_music_player::audio::PlaybackStatus::Playing;
    }
    tap(&ui, Key::Return);
    let tick = |pos| {
        controller.borrow_mut().state.position = pos;
        games.invoke_input("tick".into(), 0.);
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while games.get_rider_phase() == "loading" && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
        tick(16.4);
    }
    assert_eq!(games.get_rider_phase(), "running");
    assert!(!games.get_rider_dense());
    assert_eq!(games.get_rider_lyric(), "");
    for t in [16.8, 17.2, 17.6] {
        tick(t);
    }
    assert_eq!(games.get_rider_lyric(), "从白圈出发，跟上节拍");
    assert_eq!(games.get_rider_highlight().current, "跟");
    snapshot(&ui, "rider-lyric");
    tick(17.8);
    assert_eq!(games.get_rider_highlight().current, "节");
    snapshot(&ui, "rider-song");
    tick(18.);
    tap(&ui, " ");
    tick(18.32);
    assert_eq!(games.get_prompt(), "Perfect");
    assert!(!games.get_rider_tail_ahead());
    assert_eq!(
        games.get_rider_lyric(),
        "Across the sky, another little spark"
    );
    assert!(!games.get_rider_highlight().current.is_empty());
    assert_eq!(games.get_rider_trick(), "Star");
    snapshot(&ui, "rider-jump");
    tick(18.4);
    tap(&ui, " ");
    assert_eq!(games.get_rider_stars(), 1);
    assert!(games.get_rider_tail_ahead());
    assert_eq!(games.get_rider_charge(), 2);
    assert_eq!(games.get_score(), 180);
    snapshot(&ui, "rider-star");
    tick(18.7);
    tick(19.);
    assert!(games.get_rider_lyric().is_empty());
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: " ".into() });
    tick(19.08);
    assert!(games.get_rider_tail_ahead());
    snapshot(&ui, "rider-hold");
    tick(19.26);
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: " ".into() });
    tick(19.4);
    assert_eq!(games.get_rider_releases(), 1);
    assert_eq!(games.get_prompt(), "Clean release");
    snapshot(&ui, "rider-release");
    tick(19.5);
    tap(&ui, " ");
    assert_eq!(games.get_rider_stars(), 2);
    tick(19.8);
    tick(20.);
    tap(&ui, " ");
    tick(20.35);
    assert_eq!(games.get_rider_double(), 5);
    snapshot(&ui, "rider-double");
    tick(20.7);
    tick(21.);
    tap(&ui, " ");
    tick(21.35);
    assert_eq!(games.get_rider_double(), 4);
    assert_eq!(games.get_rider_rounds(), 1);
    assert_eq!(games.get_rider_points(), 640);
    assert_eq!(games.get_score(), 1170);
    controller.borrow_mut().state.current = None;
    tick(0.);
    assert_eq!(games.get_rider_phase(), "finished");
    assert_eq!(games.get_rider_hits(), "4/4");
    assert_eq!(games.get_rider_accuracy(), "100.0%");
    snapshot(&ui, "rider-results");
    tap(&ui, Key::Escape);
    let best: [i32; 3] =
        serde_json::from_slice(&fs::read(dir.path().join("game-scores.json")).unwrap()).unwrap();
    assert_eq!(best[2], 1170);

    // Dense adds taps to the same head and release timings.
    {
        let mut c = controller.borrow_mut();
        c.state.current = Some(2);
        c.state.position = 16.4;
    }
    tap(&ui, Key::Return);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while games.get_rider_phase() == "loading" && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
        tick(16.4);
    }
    tap(&ui, "p");
    tap(&ui, "m");
    snapshot(&ui, "rider-dense");
    tap(&ui, "p");
    assert!(games.get_rider_dense());
    for t in [16.8, 17.2, 17.6, 18.] {
        tick(t);
    }
    tap(&ui, " ");
    tick(18.25);
    tap(&ui, " ");
    tick(18.32);
    assert_eq!(games.get_rider_progress(), 1);
    snapshot(&ui, "rider-relay");
    tick(18.4);
    tap(&ui, " ");
    tick(18.75);
    tap(&ui, " ");
    assert_eq!(games.get_rider_stars(), 2);
    tick(19.);
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: " ".into() });
    tick(19.26);
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: " ".into() });
    tick(19.4);
    assert_eq!(games.get_rider_releases(), 1);
    tick(19.5);
    tap(&ui, " ");
    assert_eq!(games.get_rider_stars(), 3);
    tick(19.75);
    tap(&ui, " ");
    assert_eq!(games.get_rider_stars(), 4);
    for t in [20., 21.] {
        tick(t - 0.2);
        tick(t);
        tap(&ui, " ");
        if t == 20. {
            tick(20.04);
            snapshot(&ui, "rider-air");
            tick(20.25);
            tap(&ui, " ");
            assert_eq!(games.get_rider_air_jumps(), 1);
            tick(20.38);
            snapshot(&ui, "rider-rebound");
            tick(20.50);
            tap(&ui, Key::DownArrow);
            assert_eq!(games.get_rider_dives(), 1);
            assert_eq!(games.get_rider_stars(), 6);
            tick(20.64);
            snapshot(&ui, "rider-dive");
        } else {
            tick(t + 0.38);
        }
    }
    assert_eq!(games.get_prompt(), "Perfect relay!");
    assert_eq!(games.get_rider_progress(), 4);
    assert_eq!(games.get_rider_rounds(), 1);
    assert_eq!(games.get_score(), 1585);
    tick(21.52);
    snapshot(&ui, "rider-relay-win");
    tap(&ui, Key::Escape);
    let manual_best = fs::read(dir.path().join("game-scores.json")).unwrap();

    // A full run without gameplay keys, including a seek, a paused hold,
    // an accidental release, and multiple cues in a single tick.
    controller.borrow_mut().state.position = 16.4;
    tap(&ui, Key::Return);
    tap(&ui, "a");
    let join = || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while games.get_rider_phase() == "loading" && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            tick(16.4);
        }
        assert_eq!(games.get_rider_phase(), "running");
        assert!(games.get_rider_demo());
    };
    join();
    tick(17.2);
    tick(16.4);
    join();
    for t in [17.2, 17.9, 18.45] {
        tick(t);
    }
    assert_eq!(games.get_rider_stars(), 1);
    assert!(!games.get_rider_lyric().is_empty());
    snapshot(&ui, "rider-auto-lyrics");
    tick(19.08);
    tap(&ui, "p");
    assert!(games.get_paused());
    tap(&ui, "p");
    assert!(!games.get_paused());
    tap(&ui, " ");
    tick(19.81);
    tick(20.39);
    snapshot(&ui, "rider-auto");
    tick(21.18);
    tick(21.49);
    assert_eq!(games.get_rider_releases(), 1);
    assert_eq!(games.get_rider_stars(), 7);
    assert_eq!(
        (games.get_rider_air_jumps(), games.get_rider_dives()),
        (1, 1)
    );
    assert!(games.get_score() > 1585);
    tap(&ui, "a");
    assert!(!games.get_rider_demo());
    controller.borrow_mut().state.current = None;
    tick(0.);
    assert_eq!(games.get_rider_hits(), "4/4");
    assert_eq!(games.get_rider_accuracy(), "100.0%");
    tap(&ui, Key::Escape);
    assert_eq!(
        fs::read(dir.path().join("game-scores.json")).unwrap(),
        manual_best
    );
    tap(&ui, Key::Escape);
    assert!(!games.get_active());
    assert_eq!(ui.get_selected(), 5);
}

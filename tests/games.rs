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
    tap(&ui, " ");
    assert!(games.get_ticking());
    assert_eq!(games.get_rider_phase(), "running");
    tap(&ui, "p");
    assert!(games.get_paused());
    tap(&ui, "p");
    assert!(!games.get_paused());
    games.set_score(325);
    tap(&ui, Key::Escape);
    let best: [i32; 3] =
        serde_json::from_slice(&fs::read(dir.path().join("game-scores.json")).unwrap()).unwrap();
    assert_eq!(best[2], 325);
    tap(&ui, Key::Escape);
    assert!(!games.get_active());
    assert_eq!(ui.get_selected(), 5);
}

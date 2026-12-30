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
    tap(&ui, Key::Escape);
    assert!(!games.get_active());
    assert_eq!(ui.get_selected(), 5);
}

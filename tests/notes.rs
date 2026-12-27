use nano_music_player::{
    app::controller::{Controller, connect},
    ui::{AppWindow, Notes},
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
    let Some(directory) = std::env::var_os("NANO_NOTES_SNAPSHOTS") else {
        return;
    };
    image::save_buffer(
        std::path::PathBuf::from(directory).join(format!("nano-notes-{name}.png")),
        img.as_bytes(),
        img.width(),
        img.height(),
        image::ColorType::Rgba8,
    )
    .unwrap();
}

#[test]
fn notes_keyboard_workflow() {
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
    let controller = Rc::new(RefCell::new(Controller::new(dir.path().into())));
    connect(&ui, &controller);
    controller.borrow_mut().initialize(&ui);
    ui.show().unwrap();
    ui.invoke_focus_screen();
    ui.set_smooth_slides(false);
    type_keys(&ui, "lljj");
    assert_eq!(ui.get_home_page(), 1);
    assert_eq!(ui.get_selected(), 4);
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(500));
    snapshot(&ui, "home");
    tap(&ui, Key::Return);
    let notes = ui.global::<Notes>();
    assert!(notes.get_active());
    snapshot(&ui, "empty");
    let size = ui.window().size().to_logical(ui.window().scale_factor());
    let scale = ui.get_display_scale();
    let position = slint::LogicalPosition::new(
        size.width / 2.0,
        size.height - ui.get_content_height() / 2.0
            + (36.0 + 26.0 + 330.0 - 296.0 * 76.5 / 79.2) * scale,
    );
    let button = slint::platform::PointerEventButton::Left;
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    assert_eq!(notes.get_mode(), "new");
    tap(&ui, Key::Escape);
    type_keys(&ui, "aideas/");
    snapshot(&ui, "create");
    tap(&ui, Key::Return);
    assert_eq!(notes.get_current(), "ideas/");
    type_keys(&ui, "laplan");
    tap(&ui, Key::Return);
    assert_eq!(notes.get_mode(), "edit");
    type_keys(&ui, "hello");
    tap(&ui, Key::Return);
    type_keys(&ui, "世界");
    tap(&ui, Key::Tab);
    assert_eq!(notes.get_body(), "hello\n    世界");
    tap(&ui, Key::Backtab);
    assert_eq!(notes.get_body(), "hello\n世界");
    let ctrl = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: ctrl.into() });
    tap(&ui, "a");
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: ctrl.into() });
    tap(&ui, "X");
    snapshot(&ui, "edit");
    assert_eq!(notes.get_body(), "hello\nX世界");
    tap(&ui, ":");
    assert_eq!(notes.get_body(), "hello\nX世界");
    type_keys(&ui, "qx");
    tap(&ui, Key::Return);
    assert_eq!(notes.get_mode(), "edit");
    tap(&ui, Key::Escape);
    assert_eq!(notes.get_body(), "hello\nX世界");
    type_keys(&ui, "::");
    assert_eq!(notes.get_body(), "hello\nX:世界");
    tap(&ui, Key::Backspace);
    type_keys(&ui, ":wq");
    snapshot(&ui, "command");
    assert_eq!(notes.get_body(), "hello\nX世界");
    tap(&ui, Key::Return);
    let file = dir.path().join("Notes/ideas/plan.txt");
    assert_eq!(fs::read_to_string(&file).unwrap(), "hello\nX世界");
    snapshot(&ui, "list");
    type_keys(&ui, "lno:q");
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Shift.into(),
    });
    tap(&ui, "!");
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Shift.into(),
    });
    tap(&ui, Key::Return);
    assert_eq!(notes.get_mode(), "list");
    assert_eq!(fs::read_to_string(&file).unwrap(), "hello\nX世界");
    type_keys(&ui, "lyes:q");
    tap(&ui, Key::Return);
    assert_eq!(fs::read_to_string(&file).unwrap(), "yeshello\nX世界");
    type_keys(&ui, "lchange");
    fs::write(&file, "outside").unwrap();
    tap(&ui, Key::Escape);
    assert_eq!(notes.get_mode(), "edit");
    assert!(!notes.get_error().is_empty());
    type_keys(&ui, ":q!");
    tap(&ui, Key::Return);
    assert_eq!(fs::read_to_string(&file).unwrap(), "outside");
    type_keys(&ui, "rupdated");
    tap(&ui, Key::Return);
    assert_eq!(notes.get_current(), "updated.txt");
    type_keys(&ui, "dyhh");
    assert!(!notes.get_active());
}

use nano_music_player::{
    app::{
        action::Action,
        controller::{Controller, connect},
        navigation::{Filter, Screen},
    },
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
    let control = |key: &str| {
        ui.window()
            .dispatch_event(WindowEvent::KeyPressed { text: ctrl.into() });
        tap(&ui, key);
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text: ctrl.into() });
    };
    type_keys(&ui, "12:30：:q");
    tap(&ui, Key::Return);
    type_keys(&ui, ":wq");
    tap(&ui, Key::Return);
    type_keys(&ui, ":q!");
    tap(&ui, Key::Return);
    let body = "hello\nX12:30：:q\n:wq\n:q!\n世界";
    assert_eq!(notes.get_body(), body);
    control("s");
    let file = dir.path().join("Notes/ideas/plan.txt");
    assert_eq!(fs::read_to_string(&file).unwrap(), body);
    type_keys(&ui, "unsaved");
    control("g");
    snapshot(&ui, "discard");
    tap(&ui, Key::Escape);
    assert_eq!(notes.get_mode(), "edit");
    assert!(notes.get_body().contains("unsaved"));
    control("g");
    tap(&ui, Key::Return);
    assert_eq!(notes.get_mode(), "list");
    assert_eq!(fs::read_to_string(&file).unwrap(), body);
    snapshot(&ui, "list");
    type_keys(&ui, "lyes");
    tap(&ui, Key::Escape);
    assert_eq!(fs::read_to_string(&file).unwrap(), format!("yes{body}"));
    type_keys(&ui, "lchange");
    fs::write(&file, "outside").unwrap();
    tap(&ui, Key::Escape);
    assert_eq!(notes.get_mode(), "edit");
    assert!(!notes.get_error().is_empty());
    control("g");
    tap(&ui, Key::Return);
    assert_eq!(fs::read_to_string(&file).unwrap(), "outside");
    type_keys(&ui, "rupdated");
    tap(&ui, Key::Return);
    assert_eq!(notes.get_current(), "updated.txt");
    type_keys(&ui, "dyhh");
    assert!(!notes.get_active());

    // Check immediately, before Home can reset focus or dismiss overlays.
    check_commands(&ui);
    for (action, screen) in [
        (Action::Home, Screen::Home),
        (Action::Activate, Screen::Music),
        (Action::NowPlaying, Screen::NowPlaying),
    ] {
        controller.borrow_mut().execute(&ui, action);
        assert_eq!(
            controller.borrow().state.navigation.current().screen,
            screen
        );
        check_commands(&ui);
    }
    controller
        .borrow_mut()
        .state
        .navigation
        .open(Screen::Songs(Filter::All));
    controller.borrow_mut().execute(&ui, Action::SelectNext);
    assert_eq!(
        controller.borrow().state.navigation.current().screen,
        Screen::Songs(Filter::All)
    );
    check_commands(&ui);
    controller.borrow_mut().execute(&ui, Action::Search);
    assert!(ui.get_search_focused());
    type_keys(&ui, "12:30：");
    assert!(!ui.get_command_open());
    assert_eq!(ui.get_search_text(), "12:30：");
}

fn check_commands(ui: &AppWindow) {
    for (text, shift) in [(":", true), (":", false), ("：", false), (";", true)] {
        if shift {
            ui.window().dispatch_event(WindowEvent::KeyPressed {
                text: Key::Shift.into(),
            });
        }
        tap(ui, text);
        if shift {
            ui.window().dispatch_event(WindowEvent::KeyReleased {
                text: Key::Shift.into(),
            });
        }
        assert!(
            ui.get_command_open(),
            "screen {} key {text} shift {shift}",
            ui.get_screen_title()
        );
        type_keys(ui, "help");
        tap(ui, Key::Return);
        assert!(ui.get_manual_open());
        tap(ui, "：");
        assert!(ui.get_command_open());
        tap(ui, "q");
        tap(ui, Key::Return);
        assert!(!ui.get_manual_open());
    }
    tap(ui, ";");
    assert!(!ui.get_command_open());
}

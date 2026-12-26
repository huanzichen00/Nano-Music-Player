#![cfg(not(any(target_os = "ios", feature = "mobile")))]

use nano_music_player::{
    app::{
        action::Action,
        controller::{Controller, connect},
        navigation::Screen,
    },
    ui::AppWindow,
};
use slint::{
    ComponentHandle,
    platform::{Key, WindowEvent},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

fn tick(ms: u64) {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(ms));
}

fn key(ui: &AppWindow, text: impl Into<slint::SharedString>) {
    let text = text.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    tick(0);
}

fn type_keys(ui: &AppWindow, text: &str) {
    for c in text.chars() {
        key(ui, c.to_string());
    }
}

#[test]
fn desktop_vim_modes() {
    slint::platform::set_platform(Box::new(i_slint_backend_testing::TestingBackend::new(
        i_slint_backend_testing::TestingBackendOptions {
            renderer_name: Some("software".into()),
            mock_time: true,
            ..Default::default()
        },
    )))
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let ui = AppWindow::new().unwrap();
    let controller = Rc::new(RefCell::new(Controller::new(directory.path().to_owned())));
    connect(&ui, &controller);
    controller.borrow_mut().initialize(&ui);
    ui.show().unwrap();
    let _ = ui.window().take_snapshot().unwrap();
    ui.invoke_focus_screen();
    tick(1);
    controller.borrow_mut().execute(&ui, Action::Search);
    tick(0);
    tick(400);
    let _ = ui.window().take_snapshot().unwrap();
    assert!(ui.get_search_focused());
    type_keys(&ui, "春:h");
    key(&ui, Key::LeftArrow);
    type_keys(&ui, "jk");
    assert!(!ui.get_search_focused());
    assert_eq!(ui.get_search_text(), "春:h");
    assert_eq!(controller.borrow().state.query, "春:h");
    key(&ui, "i");
    assert!(ui.get_search_focused());
    key(&ui, "j");
    tick(300);
    assert_eq!(
        controller.borrow().state.query,
        ui.get_search_text().as_str()
    );
    key(&ui, "k");
    assert!(ui.get_search_focused());
    assert!(ui.get_search_text().contains("jk"));
    type_keys(&ui, "jxk");
    assert!(ui.get_search_focused());
    let text = ui.get_search_text();
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(&ui, "a");
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
    type_keys(&ui, "jk");
    assert_eq!(ui.get_search_text(), text);
    assert_eq!(controller.borrow().state.query, text.as_str());
    key(&ui, "h");
    assert_eq!(
        controller.borrow().state.navigation.current().screen,
        Screen::Home
    );

    ui.set_podcast_subscribe_open(true);
    ui.invoke_focus_screen();
    type_keys(&ui, "https://example.org/jk");
    assert_eq!(ui.get_podcast_url(), "https://example.org/");
    key(&ui, "h");
    assert!(!ui.get_podcast_subscribe_open());
}

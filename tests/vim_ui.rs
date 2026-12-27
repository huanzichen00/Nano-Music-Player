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
    ComponentHandle, Model,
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

fn ctrl(ui: &AppWindow, letter: &str) {
    let modifier = if cfg!(target_os = "macos") {
        Key::Meta
    } else {
        Key::Control
    };
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: modifier.into(),
    });
    key(ui, letter);
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: modifier.into(),
    });
}

fn type_keys(ui: &AppWindow, text: &str) {
    for c in text.chars() {
        key(ui, c.to_string());
    }
}

fn command(ui: &AppWindow, name: &str) {
    key(ui, ":");
    assert!(ui.get_command_open());
    type_keys(ui, name);
    key(ui, Key::Return);
}

fn snapshot(ui: &AppWindow, name: &str) {
    let frame = ui.window().take_snapshot().unwrap();
    if let Ok(folder) = std::env::var("NANO_VIM_SNAPSHOTS") {
        image::save_buffer(
            std::path::Path::new(&folder).join(format!("{name}.png")),
            frame.as_bytes(),
            frame.width(),
            frame.height(),
            image::ColorType::Rgba8,
        )
        .unwrap();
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

    assert!(ui.get_search_focused());
    type_keys(&ui, "春e\u{301}夏");
    ctrl(&ui, "a");
    ctrl(&ui, "b");
    ctrl(&ui, "f");
    key(&ui, "1");
    ctrl(&ui, "e");
    ctrl(&ui, "f");
    ctrl(&ui, "b");
    ctrl(&ui, "b");
    key(&ui, "2");
    assert_eq!(ui.get_search_text(), "春12e\u{301}夏");
    ui.set_search_text("".into());
    ui.invoke_query_changed("".into());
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
    tick(350);

    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: Key::Shift.into(),
    });
    key(&ui, ":");
    ui.window().dispatch_event(WindowEvent::KeyReleased {
        text: Key::Shift.into(),
    });
    assert!(ui.get_command_open());
    snapshot(&ui, "command");
    type_keys(&ui, "elp");
    ctrl(&ui, "a");
    key(&ui, "h");
    ctrl(&ui, "e");
    key(&ui, Key::Return);
    assert!(ui.get_manual_open());
    assert!(!ui.get_command_open());
    snapshot(&ui, "help");
    for name in [":seamless", ":repeat", ":queue", ":details"] {
        assert!(ui.get_manual_rows().iter().any(|row| row.keys == name));
    }
    let selected = ui.get_selected();
    // Compare the list itself, excluding the changing progress footer.
    let list_pixels = || {
        let frame = ui.window().take_snapshot().unwrap();
        let bytes = frame.as_bytes();
        bytes[bytes.len() / 3..bytes.len() / 2].to_vec()
    };
    let top = list_pixels();
    ui.window().dispatch_event(WindowEvent::PointerScrolled {
        position: slint::LogicalPosition::new(150., 200.),
        delta_x: 0.,
        delta_y: -24.,
    });
    tick(16);
    assert!(list_pixels() != top, "wheel must move the visible rows");
    key(&ui, Key::Home);
    assert!(list_pixels() == top);
    ui.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(false));
    tick(200);
    ui.window()
        .dispatch_event(WindowEvent::WindowActiveChanged(true));
    key(&ui, "j");
    assert!(list_pixels() != top, "j must move the visible rows");
    assert!(ui.get_manual_scroll_y() < 0.0);
    key(&ui, "k");
    // Fractional display scales can leave a subpixel remainder after j then k.
    assert!(ui.get_manual_scroll_y().abs() < 0.01);
    assert!(list_pixels() == top, "k must restore the visible rows");
    key(&ui, Key::End);
    assert!(ui.get_manual_scroll_y() < -100.0);
    assert_eq!(ui.get_selected(), selected);
    key(&ui, "h");
    assert!(!ui.get_manual_open());
    assert_eq!(ui.get_search_text(), text);
    command(&ui, "invalid");
    assert!(ui.get_command_open() && ui.get_command_invalid());
    type_keys(&ui, "help");
    key(&ui, Key::Return);
    assert!(ui.get_manual_open());
    assert_eq!(ui.get_manual_scroll_y(), 0.0);
    command(&ui, "q");
    assert!(!ui.get_manual_open());
    type_keys(&ui, ":nowjk");
    assert!(!ui.get_command_open());
    type_keys(&ui, ":mute");
    key(&ui, Key::Escape);
    assert!(!controller.borrow().state.muted);
    for (prefix, tabs, family) in [
        (":font", 1, "Helvetica Neue"),
        (":font ", 2, "JetBrains Mono"),
        (":font", 3, "Maple Mono"),
        (":font j", 1, "JetBrains Mono"),
        (":font ", 4, "Helvetica Neue"),
    ] {
        type_keys(&ui, prefix);
        let before = ui.get_ui_font_family();
        for _ in 0..tabs {
            key(&ui, Key::Tab);
            assert!(ui.get_command_open());
            assert_eq!(ui.get_ui_font_family(), before);
        }
        key(&ui, Key::Return);
        assert!(!ui.get_command_open());
        assert_eq!(ui.get_ui_font_family(), family);
        let saved =
            nano_music_player::app::config::Settings::load(&directory.path().join("settings.json"))
                .unwrap();
        assert_eq!(saved.font.family(), family);
    }
    type_keys(&ui, ":font m");
    key(&ui, Key::Tab);
    snapshot(&ui, "font-completion");
    key(&ui, Key::Escape);
    assert_eq!(ui.get_ui_font_family(), "Helvetica Neue");
    for (enabled, notice) in [
        (false, "Gapless Playback: Off"),
        (true, "Gapless Playback: On"),
    ] {
        command(&ui, "seamless");
        assert!(!ui.get_command_open());
        assert_eq!(controller.borrow().state.gapless_playback, enabled);
        assert_eq!(ui.get_notice(), notice);
        let saved =
            nano_music_player::app::config::Settings::load(&directory.path().join("settings.json"))
                .unwrap();
        assert_eq!(saved.gapless_playback, enabled);
    }
    command(&ui, "repeat");
    assert_eq!(
        controller.borrow().state.repeat,
        nano_music_player::audio::Repeat::All
    );
    command(&ui, "mute");
    assert!(controller.borrow().state.muted);
    command(&ui, "search");
    assert!(ui.get_search_focused());
    type_keys(&ui, "jk");
    assert!(!ui.get_search_focused());
    command(&ui, "home");
    assert_eq!(
        controller.borrow().state.navigation.current().screen,
        Screen::Home
    );

    tick(350);
    assert!(!ui.get_black_mode());
    command(&ui, "black");
    assert!(ui.get_black_mode());
    snapshot(&ui, "black-home");
    command(&ui, "settings");
    tick(350);
    snapshot(&ui, "black-settings");
    command(&ui, "search");
    assert!(ui.get_search_focused());
    snapshot(&ui, "black-search");
    type_keys(&ui, "jk");
    command(&ui, "help");
    assert!(ui.get_manual_open());
    snapshot(&ui, "black-help");
    let settings_path = directory.path().join("settings.json");
    assert!(
        nano_music_player::app::config::Settings::load(&settings_path)
            .unwrap()
            .black_mode
    );
    command(&ui, "light");
    assert!(!ui.get_black_mode());
    assert!(ui.get_manual_open());
    assert!(
        !nano_music_player::app::config::Settings::load(&settings_path)
            .unwrap()
            .black_mode
    );
    key(&ui, "h");
    assert_eq!(ui.get_search_text(), text);
    command(&ui, "home");
    tick(350);
    controller.borrow_mut().state.language =
        nano_music_player::app::i18n::Language::SimplifiedChinese;
    controller.borrow_mut().initialize(&ui);
    controller.borrow_mut().execute(&ui, Action::ScreenMode);
    command(&ui, "black");
    command(&ui, "help");
    assert!(ui.get_manual_open());
    snapshot(&ui, "black-zh");
    key(&ui, Key::End);
    snapshot(&ui, "black-zh-end");

    // A new controller and window must pick up the saved preference.
    ui.hide().unwrap();
    drop(ui);
    drop(controller);
    let restored = AppWindow::new().unwrap();
    let mut player = Controller::new(directory.path().to_owned());
    player.initialize(&restored);
    assert!(restored.get_black_mode());
}

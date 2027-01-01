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
    platform::{Key, PointerEventButton, WindowEvent},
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

fn click(ui: &AppWindow, x: f32, y: f32) {
    let position = slint::LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    ui.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    ui.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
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
    ui.set_keyboard_navigation(true);
    controller.borrow_mut().execute(&ui, Action::Search);

    assert!(ui.get_search_focused());
    assert!(!ui.get_library_selection_visible());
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
    assert!(ui.get_library_selection_visible());
    assert_eq!(ui.get_search_text(), "春:h");
    assert_eq!(controller.borrow().state.query, "春:h");
    key(&ui, "i");
    assert!(ui.get_search_focused());
    assert!(!ui.get_library_selection_visible());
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
    let selected = ui.get_selected();
    assert!(!ui.get_manual_detail());
    assert_eq!(ui.get_manual_selection(), 0);
    let sections = ui.get_manual_sections();
    assert_eq!(sections.row_count(), 5);
    let nav = sections.row_data(0).unwrap();
    assert_eq!(nav.title, "Default navigation");
    for keys in ["[ / ]", "x / v", "Shift+X/V"] {
        assert!(nav.rows.iter().any(|row| row.keys == keys));
    }
    key(&ui, "j");
    assert_eq!(ui.get_manual_selection(), 1);
    let commands = sections.row_data(1).unwrap();
    assert_eq!(commands.title, "Commands");
    for name in [
        ":practice",
        ":mark",
        ":seamless",
        ":repeat",
        ":queue",
        ":details",
        ":device",
        ":font",
        ":playlist",
        ":nlist",
    ] {
        assert!(commands.rows.iter().any(|row| row.keys == name));
    }
    key(&ui, Key::Return);
    assert!(ui.get_manual_detail());
    snapshot(&ui, "commands");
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
    assert!(ui.get_manual_open() && !ui.get_manual_detail());
    assert_eq!(ui.get_manual_selection(), 1);
    key(&ui, "k");
    key(&ui, "l");
    assert!(ui.get_manual_detail());
    assert_eq!(ui.get_manual_scroll_y(), 0.);
    snapshot(&ui, "navigation");
    key(&ui, Key::Escape);
    assert!(!ui.get_manual_detail());
    click(&ui, 150., 350.);
    assert!(ui.get_manual_detail());
    assert_eq!(ui.get_manual_selection(), 2);
    snapshot(&ui, "playback");
    click(&ui, 55., 110.);
    assert!(ui.get_manual_open() && !ui.get_manual_detail());
    assert_eq!(ui.get_manual_selection(), 2);
    key(&ui, "h");
    assert!(!ui.get_manual_open());
    assert_eq!(ui.get_search_text(), text);
    command(&ui, "practice");
    assert!(ui.get_practice_open());
    type_keys(&ui, ":practice");
    key(&ui, Key::Tab);
    snapshot(&ui, "practice-choices");
    key(&ui, Key::Return);
    assert!(ui.get_practice_enabled());
    command(&ui, "practice off");
    assert!(!ui.get_practice_enabled());
    type_keys(&ui, ":practice de");
    key(&ui, Key::Tab);
    snapshot(&ui, "practice-delay");
    type_keys(&ui, "7");
    key(&ui, Key::Return);
    assert!(!ui.get_command_open());
    assert_eq!(ui.get_practice_delay(), 7.);
    type_keys(&ui, ":practice lead 4");
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(ui.get_practice_lead_in(), 4.);
    assert!(!ui.get_practice_enabled());
    type_keys(&ui, ":practice typo");
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert!(ui.get_command_invalid());
    assert!(!ui.get_practice_enabled());
    key(&ui, Key::Escape);
    command(&ui, "practice close");
    assert!(!ui.get_practice_open());
    command(&ui, "invalid");
    assert!(ui.get_command_open() && ui.get_command_invalid());
    type_keys(&ui, "help");
    key(&ui, Key::Return);
    assert!(ui.get_manual_open());
    assert_eq!(ui.get_manual_scroll_y(), 0.0);
    command(&ui, "q");
    assert!(!ui.get_manual_open());
    command(&ui, "device");
    assert!(!ui.get_command_open());
    assert!(ui.get_native_status_open());
    key(&ui, Key::Escape);
    assert!(!ui.get_native_status_open());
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
    command(&ui, "shuffle on");
    command(&ui, "shuffle on");
    assert!(controller.borrow().state.shuffle);
    command(&ui, "shuffle off");
    assert!(!controller.borrow().state.shuffle);
    command(&ui, "seamless off");
    command(&ui, "seamless off");
    assert!(!controller.borrow().state.gapless_playback);
    command(&ui, "seamless on");
    assert!(controller.borrow().state.gapless_playback);
    type_keys(&ui, ":REPEAT o");
    key(&ui, Key::Backtab);
    assert_eq!(
        controller.borrow().state.repeat,
        nano_music_player::audio::Repeat::All
    );
    key(&ui, Key::Return);
    assert_eq!(
        controller.borrow().state.repeat,
        nano_music_player::audio::Repeat::One
    );
    type_keys(&ui, ":repeat o");
    key(&ui, Key::Tab);
    key(&ui, Key::Tab);
    key(&ui, Key::Return);
    assert_eq!(
        controller.borrow().state.repeat,
        nano_music_player::audio::Repeat::One,
        "cycling the o prefix must skip all"
    );
    type_keys(&ui, ":mute");
    key(&ui, Key::Backtab);
    snapshot(&ui, "mute-choices");
    click(&ui, 100., 555.);
    assert!(ui.get_command_open());
    assert!(!controller.borrow().state.muted);
    click(&ui, 310., 600.);
    assert!(!ui.get_command_open());
    assert!(controller.borrow().state.muted);
    command(&ui, "volume 35%");
    assert_eq!(controller.borrow().state.volume, 0.35);
    command(&ui, "volume 101");
    assert!(ui.get_command_invalid());
    assert_eq!(controller.borrow().state.volume, 0.35);
    key(&ui, Key::Escape);
    command(&ui, "mute on");
    command(&ui, "mute on");
    assert!(controller.borrow().state.muted);
    command(&ui, "mute off");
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
    command(&ui, "search Live Mix");
    assert_eq!(ui.get_search_text(), "Live Mix");
    assert_eq!(controller.borrow().state.query, "Live Mix");
    assert!(ui.get_search_focused() && !ui.get_library_selection_visible());
    type_keys(&ui, "jk");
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
    assert_eq!(ui.get_manual_selection(), 4);
    assert_eq!(
        ui.get_manual_sections().row_data(4).unwrap().title,
        "练琴模式"
    );
    key(&ui, "k");
    assert_eq!(ui.get_manual_selection(), 3);
    key(&ui, Key::RightArrow);
    assert!(ui.get_manual_detail());
    snapshot(&ui, "black-zh-edit");
    key(&ui, Key::End);
    snapshot(&ui, "black-zh-end");
    key(&ui, Key::LeftArrow);
    key(&ui, Key::Home);
    key(&ui, "l");
    snapshot(&ui, "black-zh-navigation");

    // A new controller and window must pick up the saved preference.
    ui.hide().unwrap();
    drop(ui);
    drop(controller);
    let restored = AppWindow::new().unwrap();
    let mut player = Controller::new(directory.path().to_owned());
    player.initialize(&restored);
    assert!(restored.get_black_mode());
}

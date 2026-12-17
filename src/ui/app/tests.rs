//! Headless tests for menu actions and game launch checks.

use super::dialog::Dialog;
use super::menu::menu_rows;
use super::session::wrap_launch_message;
use super::*;
use crate::emulation::display::{HEIGHT, WIDTH};
use crate::emulation::input::{Binding, InputLayout, PhysicalKey};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{Model, Rgb8Pixel, SharedPixelBuffer};
use std::fs;

/// Minimal window platform for exercising menu actions without a display.
struct TestPlatform(Rc<MinimalSoftwareWindow>);

impl Platform for TestPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

/// Renders the active test window using the target software renderer.
fn render_window(window: &MinimalSoftwareWindow) -> SharedPixelBuffer<Rgb8Pixel> {
    let mut pixels = SharedPixelBuffer::new(WIDTH as u32, HEIGHT as u32);
    window.window().request_redraw();
    assert!(window.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), WIDTH);
    }));
    pixels
}

#[test]
fn launch_message_wraps_words_and_long_paths() {
    let lines = wrap_launch_message(
        "CUE track missing or unreadable: /a/very/long/path/containing/game-track.bin",
    );
    assert_eq!(lines[0], "CUE track missing or");
    assert_eq!(lines[1], "unreadable:");
    assert!(lines.iter().all(|line| line.chars().count() <= 28));
    assert_eq!(
        lines[2..].join(""),
        "/a/very/long/path/containing/game-track.bin"
    );
}

#[test]
fn input_reset_requires_confirmation_from_both_entry_points() {
    let platform_window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(TestPlatform(platform_window.clone()))).unwrap();
    let window = GameWindow::new().unwrap();
    platform_window.set_size(slint::PhysicalSize::new(WIDTH as u32, HEIGHT as u32));
    window.show().unwrap();
    let dir = std::env::temp_dir().join(format!("ps1-reset-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("game.profile");
    let mut profile = GameProfile::default();
    profile.input.set_binding(0, None).unwrap();
    profile.save(&path).unwrap();
    let mut state = State {
        paths: Paths {
            core: dir.join("core"),
            roms: dir.join("roms"),
            system: dir.join("system"),
            saves: dir.clone(),
        },
        games: vec![GameEntry {
            path: dir.join("game.cue"),
            title: "Game".into(),
            save_name_is_unique: true,
        }],
        profiles: vec![profile],
        profile_paths: vec![path.clone()],
        core_settings: Default::default(),
        core_settings_path: dir.join(".core.settings"),
        selected: 0,
        menu_selected: 3,
        reset_return_selection: 0,
        launch_lines: Vec::new(),
        launch_resume: false,
        launch_can_continue: false,
        launch_warning: String::new(),
        page: Page::Input,
        dialog: None,
        library_view: Default::default(),
        settings_return: (Page::Library, 0),
        capture_target: None,
        capture_ptt: false,
        test_buttons: None,
        notice: None,
        game: None,
        phase: Phase::Running,
        close_after_save: false,
        cast_mode: TransportMode::default(),
        network_mode: NetworkMode::default(),
        cast_resolution: crate::web_cast::config::ResolutionPreset::default(),
        launch_remote: false,
        cast: None,
        cast_cleanup: None,
        controller_buttons: None,
    };

    state.page = Page::Library;
    refresh_menu(&window, &mut state);
    assert_eq!(
        window.get_breadcrumb().as_str(),
        format!("FlipStation 1 - v{}", env!("CARGO_PKG_VERSION"))
    );
    handle_menu_key(&window, &mut state, Key::Escape);
    assert_eq!(state.dialog, Some(Dialog::MainMenu { selected: 0 }));
    assert!(window.get_showing_options());
    assert_eq!(window.get_options_items().row_data(2).unwrap(), "Quit");
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.dialog.is_none() && !window.get_showing_options());
    assert!(state.page == Page::CoreSettings);
    assert_eq!(window.get_breadcrumb().as_str(), "> Settings");
    handle_menu_key(&window, &mut state, Key::Right);
    assert_eq!(state.core_settings.value(0), 1);
    assert_eq!(
        crate::games::core_settings::CoreSettings::load(&state.core_settings_path).unwrap(),
        state.core_settings
    );
    handle_menu_key(&window, &mut state, Key::Edit);
    assert_eq!(state.core_settings, Default::default());
    handle_menu_key(&window, &mut state, Key::View);
    assert_eq!(state.dialog, Some(Dialog::Help));
    assert_eq!(
        window.get_dialog_lines().row_data(0).unwrap(),
        "Plays the PS1 boot animation"
    );
    handle_menu_key(&window, &mut state, Key::View);
    assert!(state.dialog.is_none());
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.page == Page::Library);
    handle_menu_key(&window, &mut state, Key::Back);
    handle_menu_key(&window, &mut state, Key::Down);
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.dialog == Some(Dialog::About) && window.get_showing_dialog());
    handle_menu_key(&window, &mut state, Key::Down);
    assert!(state.dialog.is_some() && state.page == Page::Library);
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.dialog.is_none() && !window.get_showing_dialog());
    state.page = Page::RemoteScreen;
    state.menu_selected = 3;
    handle_menu_key(&window, &mut state, Key::Escape);
    handle_menu_key(&window, &mut state, Key::Run);
    assert!(state.page == Page::CoreSettings);
    handle_menu_key(&window, &mut state, Key::Escape);
    assert!(state.page == Page::RemoteScreen);
    assert_eq!(state.menu_selected, 3);
    handle_menu_key(&window, &mut state, Key::Escape);
    handle_menu_key(&window, &mut state, Key::Escape);
    assert!(state.dialog.is_none() && state.page == Page::RemoteScreen);
    state.page = Page::Library;
    fs::remove_file(&state.core_settings_path).unwrap();
    state.notice = Some("Test notice".into());
    refresh_menu(&window, &mut state);
    assert_eq!(window.get_breadcrumb().as_str(), "> Test notice");
    state.notice = None;
    state.page = Page::Detail;
    refresh_menu(&window, &mut state);
    assert_eq!(window.get_breadcrumb().as_str(), "> Game");
    let original_game_path = state.games[0].path.clone();
    state.games[0].path = state.paths.roms.join("game.cue");
    for key in [Key::Back, Key::Escape] {
        for (page, count, return_selection) in [
            (Page::Detail, 5, None),
            (Page::RemoteScreen, 5, Some(2)),
            (Page::Input, 17, Some(0)),
            (Page::Saves, 4, Some(4)),
            (Page::Display, 4, Some(0)),
        ] {
            state.page = page;
            state.menu_selected = count - 1;
            refresh_menu(&window, &mut state);
            let rows = menu_rows(&state).unwrap();
            assert_eq!(rows.len(), count);
            assert!(rows.iter().all(|row| !row.label.starts_with("Back")));
            handle_menu_key(&window, &mut state, Key::Down);
            assert_eq!(state.menu_selected, count - 1);
            if key == Key::Escape && matches!(page, Page::Detail | Page::RemoteScreen) {
                handle_menu_key(&window, &mut state, key);
                assert_eq!(state.dialog, Some(Dialog::MainMenu { selected: 0 }));
                handle_menu_key(&window, &mut state, key);
                assert!(state.dialog.is_none() && state.page == page);
                continue;
            }
            handle_menu_key(&window, &mut state, key);
            if let Some(selection) = return_selection {
                assert!(state.page == Page::Detail);
                assert_eq!(state.menu_selected, selection);
            } else {
                assert!(state.page == Page::Library);
                assert_eq!(state.menu_selected, state.selected);
            }
        }
    }
    state.games[0].path = original_game_path;
    state.page = Page::Input;
    state.menu_selected = 3;

    handle_menu_key(&window, &mut state, Key::View);
    assert_eq!(state.dialog, Some(Dialog::Help));
    handle_menu_key(&window, &mut state, Key::Escape);
    assert!(state.dialog.is_none() && state.page == Page::Input);
    state.menu_selected = 16;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::ConfirmInputReset);
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::Input);
    assert_eq!(state.menu_selected, 16);
    assert_eq!(GameProfile::load(&path).unwrap().input, profile.input);

    state.menu_selected = 16;
    handle_menu_key(&window, &mut state, Key::Run);
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.page == Page::Input);
    assert_eq!(state.menu_selected, 16);
    assert_eq!(GameProfile::load(&path).unwrap().input, profile.input);

    handle_menu_key(&window, &mut state, Key::Run);
    handle_menu_key(&window, &mut state, Key::Down);
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::Input);
    assert_eq!(state.menu_selected, 16);
    assert_eq!(
        GameProfile::load(&path).unwrap().input,
        InputLayout::default()
    );

    state.profiles[0] = profile;
    state.profile_paths[0] = dir.clone();
    handle_menu_key(&window, &mut state, Key::Ok);
    handle_menu_key(&window, &mut state, Key::Down);
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::Input);
    assert_eq!(state.profiles[0].input, profile.input);
    assert!(state.notice.as_ref().unwrap().contains("cannot write"));
    state.profile_paths[0] = path.clone();

    state.page = Page::Detail;
    let rows = menu_rows(&state).unwrap();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[2].label.as_str(), "Play on Remote Screen");
    assert_eq!(rows[3].label.as_str(), "Test layout");
    assert_eq!(rows[4].label.as_str(), "Manage saves");
    state.menu_selected = 2;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::RemoteScreen);
    let rows = menu_rows(&state).unwrap();
    assert_eq!(rows[0].label.as_str(), "Continue");
    assert_eq!(rows[1].label.as_str(), "Start New Session");
    assert_eq!(rows[2].status.as_str(), TransportMode::default().label());
    assert_eq!(rows[3].status.as_str(), "LAN");
    assert_eq!(rows[4].status.as_str(), "Native");
    state.menu_selected = 4;
    handle_menu_key(&window, &mut state, Key::Right);
    assert_eq!(
        state.cast_resolution,
        crate::web_cast::config::ResolutionPreset::Enhanced
    );
    assert_eq!(menu_rows(&state).unwrap()[4].status.as_str(), "2x Enhanced");
    handle_menu_key(&window, &mut state, Key::Left);
    assert_eq!(
        state.cast_resolution,
        crate::web_cast::config::ResolutionPreset::Native
    );
    handle_menu_key(&window, &mut state, Key::Down);
    assert_eq!(state.menu_selected, 4);
    state.menu_selected = 2;
    let default_transport = state.cast_mode;
    handle_menu_key(&window, &mut state, Key::Right);
    assert_ne!(state.cast_mode, default_transport);
    state.menu_selected = 3;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert_eq!(state.network_mode, NetworkMode::HostAp);
    let (cast_mode, network_mode) = (state.cast_mode, state.network_mode);
    handle_menu_key(&window, &mut state, Key::Edit);
    assert_eq!(state.network_mode, NetworkMode::Lan);
    assert_eq!(state.cast_mode, TransportMode::default());
    (state.cast_mode, state.network_mode) = (cast_mode, network_mode);
    state.menu_selected = 0;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::LaunchCheck);
    assert!(state.launch_remote);
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.page == Page::RemoteScreen);
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.page == Page::Detail);
    assert_eq!(state.menu_selected, 2);
    assert!(!state.launch_remote);
    window.set_showing_game(true);
    window.set_showing_remote_screen(true);
    window.set_cast_address("192.168.100.100:18900".into());
    window.set_cast_telemetry("CPU 100% Bat 100% 12.5W".into());
    window.set_controller(crate::ui::controller::render(1).unwrap());
    render_window(&platform_window);
    let capture = std::sync::Arc::new(crate::web_cast::Capture::default());
    let mut cast_config = crate::web_cast::config::Config::from_env(
        TransportMode::WebSocket,
        NetworkMode::Lan,
        crate::web_cast::config::ResolutionPreset::Native,
    )
    .unwrap();
    cast_config.bind = std::net::Ipv4Addr::LOCALHOST;
    cast_config.advertised = Some(std::net::Ipv4Addr::LOCALHOST);
    cast_config.port = 0;
    state.cast = Some(Session::start(cast_config, capture.clone()).unwrap());
    state.launch_remote = true;
    state.cast_resolution = crate::web_cast::config::ResolutionPreset::Enhanced;
    let (game, stopped) = Game::input_test();
    state.game = Some(game);
    let shared = Rc::new(RefCell::new(state));
    handle_key(&window, &shared, Key::Ptt, true);
    handle_key(&window, &shared, Key::Back, false);
    assert!(shared.borrow().cast.is_some());
    handle_key(&window, &shared, Key::Back, true);
    let mut state = Rc::try_unwrap(shared).ok().unwrap().into_inner();
    assert!(state.phase == Phase::Saving);
    assert!(stopped.load(std::sync::atomic::Ordering::Acquire));
    assert!(!window.get_showing_remote_screen());
    assert!(window.get_showing_game());
    assert!(!capture.active.load(std::sync::atomic::Ordering::Acquire));
    state.cast_cleanup.take().unwrap().join().unwrap().unwrap();
    super::session::return_to_menu(&window, &mut state, "");
    assert!(state.game.is_none());
    assert!(state.phase == Phase::Running);
    assert!(state.page == Page::RemoteScreen);
    assert_eq!(state.menu_selected, 0);
    assert!(!state.launch_remote);
    let rows = menu_rows(&state).unwrap();
    assert_eq!(rows[2].status.as_str(), state.cast_mode.label());
    assert_ne!(state.cast_mode, TransportMode::default());
    assert_eq!(rows[3].status.as_str(), "Host AP");
    assert_eq!(rows[4].status.as_str(), "2x Enhanced");
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.page == Page::Detail);
    super::session::return_to_menu(&window, &mut state, "");
    assert!(state.page == Page::Detail);

    let game_path = state.games[0].path.clone();
    state.games[0].path = state.paths.roms.join("game.cue");
    state.menu_selected = 4;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::Saves);
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.page == Page::Detail);
    assert_eq!(state.menu_selected, 4);
    for (option, page) in [(0, Page::Input), (1, Page::Display)] {
        handle_menu_key(&window, &mut state, Key::Edit);
        assert_eq!(state.dialog, Some(Dialog::GameOptions { selected: 0 }));
        assert_eq!(
            window.get_options_items().row_data(option).unwrap(),
            ["Edit input layout", "Display settings"][option]
        );
        if option == 1 {
            handle_menu_key(&window, &mut state, Key::Down);
        }
        handle_menu_key(&window, &mut state, Key::Ok);
        assert!(state.dialog.is_none() && state.page == page);
        handle_menu_key(&window, &mut state, Key::Back);
        assert!(state.page == Page::Detail);
        assert_eq!(state.menu_selected, 0);
    }
    handle_menu_key(&window, &mut state, Key::Edit);
    handle_menu_key(&window, &mut state, Key::Escape);
    assert!(state.dialog.is_none() && state.page == Page::Detail);
    state.games[0].path = game_path;
    state.menu_selected = 3;
    let saved_profile = fs::read(&path).unwrap();
    state.profiles[0]
        .input
        .set_binding(
            9,
            Some(Binding {
                key: PhysicalKey::Escape,
                ptt: false,
            }),
        )
        .unwrap();
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(window.get_showing_layout_test());
    let idle = render_window(&platform_window);
    handle_layout_test_key(&window, &mut state, Key::Escape, true);
    assert_eq!(state.test_buttons.as_ref().unwrap().pressed(), 1 << 9);
    let pressed = render_window(&platform_window);
    assert_ne!(pressed.as_slice(), idle.as_slice());
    handle_layout_test_key(&window, &mut state, Key::Ptt, true);
    assert_eq!(state.test_buttons.as_ref().unwrap().pressed(), 1 << 10);
    handle_layout_test_key(&window, &mut state, Key::Ptt, false);
    assert_eq!(state.test_buttons.as_ref().unwrap().pressed(), 1 << 9);
    handle_layout_test_key(&window, &mut state, Key::Escape, false);
    assert_eq!(state.test_buttons.as_ref().unwrap().pressed(), 0);
    let released = render_window(&platform_window);
    assert_eq!(released.as_slice(), idle.as_slice());
    handle_layout_test_key(&window, &mut state, Key::Back, true);
    assert!(!window.get_showing_layout_test());
    assert!(state.test_buttons.is_none());
    assert!(state.page == Page::Detail);
    assert_eq!(state.menu_selected, 3);
    assert_eq!(fs::read(&path).unwrap(), saved_profile);

    state.page = Page::Detail;
    state.menu_selected = 0;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::LaunchCheck);
    assert!(!state.launch_can_continue);
    assert_eq!(GameProfile::load(&path).unwrap().last_played, None);
    handle_menu_key(&window, &mut state, Key::Back);
    assert!(state.page == Page::Detail);
    state.menu_selected = 1;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert_eq!(state.dialog, Some(Dialog::NewSession { remote: false }));
    assert_eq!(window.get_dialog_right(), "Start");
    handle_menu_key(&window, &mut state, Key::Escape);
    assert!(state.dialog.is_none() && state.page == Page::Detail);
    handle_menu_key(&window, &mut state, Key::Ok);
    handle_menu_key(&window, &mut state, Key::Run);
    assert!(state.page == Page::LaunchCheck && !state.launch_resume);
    handle_menu_key(&window, &mut state, Key::Back);
    assert_eq!(state.menu_selected, 1);
    handle_menu_key(&window, &mut state, Key::Run);
    assert!(state.page == Page::LaunchCheck && state.launch_resume);
    handle_menu_key(&window, &mut state, Key::Back);
    assert_eq!(state.menu_selected, 0);

    fs::write(&state.paths.core, []).unwrap();
    fs::write(&state.games[0].path, "FILE \"missing.bin\" BINARY\n").unwrap();
    fs::create_dir(&state.paths.system).unwrap();
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::LaunchCheck);
    assert!(!state.launch_can_continue);
    assert!(state.launch_lines.join("").contains("missing.bin"));

    fs::write(dir.join("missing.bin"), []).unwrap();
    handle_menu_key(&window, &mut state, Key::Back);
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::LaunchCheck);
    assert!(state.launch_can_continue);
    fs::write(&state.games[0].path, "CD_ROM_XA\n").unwrap();
    state.menu_selected = state.launch_lines.len() + 1;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::LaunchCheck);
    assert!(state.launch_warning.contains("CUE tracks"));
    fs::remove_file(&state.paths.core).unwrap();
    state.menu_selected = state.launch_lines.len() + 1;
    handle_menu_key(&window, &mut state, Key::Ok);
    assert!(state.page == Page::LaunchCheck);
    assert!(!state.launch_can_continue);
    assert_eq!(GameProfile::load(&path).unwrap().last_played, None);

    let second_path = dir.join("second.profile");
    state.games.insert(
        0,
        GameEntry {
            path: dir.join("a-first.cue"),
            title: "A First".into(),
            save_name_is_unique: true,
        },
    );
    state.profiles.insert(0, GameProfile::default());
    state.profile_paths.insert(0, second_path.clone());
    state.page = Page::Library;
    state.selected = 1;
    refresh_menu(&window, &mut state);
    assert_eq!(window.get_button_labels().row_data(3).unwrap(), "Fav");
    handle_menu_key(&window, &mut state, Key::Edit);
    assert_eq!(state.games[0].title, "Game");
    assert_eq!(state.selected, 0);
    assert!(GameProfile::load(&path).unwrap().favorite);
    let rows = menu_rows(&state).unwrap();
    assert_eq!(rows[0].picture.size().width, 14);
    assert_eq!(rows[1].picture.size().width, 0);
    handle_menu_key(&window, &mut state, Key::View);
    assert_eq!(window.get_button_labels().row_data(1).unwrap(), "Favs");
    assert_eq!(menu_rows(&state).unwrap().len(), 1);
    handle_menu_key(&window, &mut state, Key::View);
    assert_eq!(
        menu_rows(&state).unwrap()[0].label.as_str(),
        "No recently played games"
    );
    assert_eq!(window.get_selected(), -1);
    assert_eq!(window.get_button_labels().row_data(3).unwrap(), "");
    assert_eq!(window.get_button_labels().row_data(4).unwrap(), "");
    handle_menu_key(&window, &mut state, Key::Edit);
    assert!(GameProfile::load(&path).unwrap().favorite);
    state.profiles[1].last_played = Some(5);
    state.profiles[0].last_played = Some(9);
    refresh_menu(&window, &mut state);
    assert_eq!(menu_rows(&state).unwrap()[0].label.as_str(), "Game");
    assert_eq!(state.selected, 0);
    state.profiles[0].last_played = None;
    state.profiles[1].last_played = None;
    handle_menu_key(&window, &mut state, Key::View);
    assert_eq!(window.get_button_labels().row_data(3).unwrap(), "Unfav");
    handle_menu_key(&window, &mut state, Key::Edit);
    assert_eq!(state.games[0].title, "A First");
    assert_eq!(state.selected, 1);
    assert!(!GameProfile::load(&path).unwrap().favorite);

    fs::remove_file(path).unwrap();
    fs::remove_file(&state.games[1].path).unwrap();
    fs::remove_file(dir.join("missing.bin")).unwrap();
    fs::remove_dir(&state.paths.system).unwrap();
    fs::remove_dir(dir).unwrap();
}

//! Application state, window setup, and input dispatch.

mod core_settings;
mod dialog;
mod input;
mod menu;
mod session;
mod settings;
#[cfg(test)]
mod tests;

use self::dialog::Dialog;
use self::input::{handle_capture_key, handle_layout_test_key, refresh_layout_test};
use self::menu::{LibraryView, handle_menu_key, refresh_menu, sort_library};
use self::session::{blank_frame, close_or_quit, poll_game, request_save, return_to_menu};
use crate::GameWindow;
use crate::PanelStatus;
use crate::emulation::game::Game;
use crate::emulation::input::Buttons;
use crate::games::core_settings::{CoreSettings, settings_path};
use crate::games::library::{GameEntry, scan_games};
use crate::games::profile::{GameProfile, profile_path};
use crate::web_cast::{
    Session,
    config::{NetworkMode, TransportMode},
};
use flipctl_app::{Key, StatusSource};
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
/// Visible menu page while no game is running.
enum Page {
    Library,
    Detail,
    Input,
    ConfirmInputReset,
    LaunchCheck,
    Display,
    CoreSettings,
    Saves,
    ConfirmDelete,
    RemoteScreen,
}

#[derive(Clone, Copy, PartialEq, Eq)]
/// UI state of the currently selected game.
enum Phase {
    Running,
    Saving,
    SaveFailed,
}

/// Top-level paths used to scan and launch the game library.
pub struct Paths {
    /// Shared library containing the libretro core.
    pub core: PathBuf,
    /// Directory recursively scanned for supported game images.
    pub roms: PathBuf,
    /// Directory containing BIOS and core system data.
    pub system: PathBuf,
    /// Directory where game save files and profiles are stored.
    pub saves: PathBuf,
}

/// Shared UI state, selection, profiles, and active game lifecycle.
struct State {
    paths: Paths,
    games: Vec<GameEntry>,
    profiles: Vec<GameProfile>,
    profile_paths: Vec<PathBuf>,
    core_settings: CoreSettings,
    core_settings_path: PathBuf,
    selected: usize,
    menu_selected: usize,
    reset_return_selection: usize,
    launch_lines: Vec<String>,
    launch_resume: bool,
    launch_can_continue: bool,
    launch_warning: String,
    page: Page,
    dialog: Option<Dialog>,
    library_view: LibraryView,
    settings_return: (Page, usize),
    capture_target: Option<usize>,
    capture_ptt: bool,
    test_buttons: Option<Buttons>,
    notice: Option<String>,
    game: Option<Game>,
    phase: Phase,
    close_after_save: bool,
    cast_mode: TransportMode,
    network_mode: NetworkMode,
    cast_resolution: crate::web_cast::config::ResolutionPreset,
    launch_remote: bool,
    cast: Option<Session>,
    cast_cleanup: Option<std::thread::JoinHandle<Result<(), String>>>,
    controller_buttons: Option<u16>,
}

impl Drop for State {
    /// Waits for owned cast teardown before the application process exits.
    fn drop(&mut self) {
        if let Some(cleanup) = self.cast_cleanup.take() {
            match cleanup.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("Remote Screen teardown: {error}"),
                Err(_) => eprintln!("Remote Screen teardown thread panicked"),
            }
        }
    }
}

/// Creates the Slint window, wires input and polling, and runs the event loop.
///
/// `paths` supplies the emulator core, ROM library, BIOS, and save directories.
pub fn run(paths: Paths) -> Result<(), Box<dyn std::error::Error>> {
    let games = scan_games(&paths.roms).map_err(std::io::Error::other)?;
    let profile_paths = games
        .iter()
        .map(|game| profile_path(&game.path, &paths.roms, &paths.saves))
        .collect::<Result<Vec<_>, _>>()
        .map_err(std::io::Error::other)?;
    let profiles = profile_paths
        .iter()
        .map(|path| GameProfile::load(path).map_err(std::io::Error::other))
        .collect::<Result<Vec<_>, _>>()?;
    let core_settings_path = settings_path(&paths.saves);
    let core_settings = CoreSettings::load(&core_settings_path).map_err(std::io::Error::other)?;
    let window = GameWindow::new()?;
    window.set_frame(blank_frame());
    window.set_message("".into());

    let state = Rc::new(RefCell::new(State {
        paths,
        games,
        profiles,
        profile_paths,
        core_settings,
        core_settings_path,
        selected: 0,
        menu_selected: 0,
        reset_return_selection: 0,
        launch_lines: Vec::new(),
        launch_resume: false,
        launch_can_continue: false,
        launch_warning: String::new(),
        page: Page::Library,
        dialog: None,
        library_view: LibraryView::All,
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
    }));
    sort_library(&mut state.borrow_mut());
    refresh_menu(&window, &mut state.borrow_mut());

    let close_state = Rc::clone(&state);
    let close_window = window.as_weak();
    window.window().on_close_requested(move || {
        if let Some(window) = close_window.upgrade() {
            close_or_quit(&window, &close_state);
        }
        CloseRequestResponse::KeepWindowShown
    });

    let weak = window.as_weak();
    let key_state = Rc::clone(&state);
    window.on_keyed(move |text, down| {
        let Some(key) = Key::from_slint(text.as_str()) else {
            return;
        };
        let Some(window) = weak.upgrade() else {
            return;
        };
        handle_key(&window, &key_state, key, down);
    });

    let focus_state = Rc::clone(&state);
    let focus_window = window.as_weak();
    window.on_input_focus_lost(move || {
        let mut state = focus_state.borrow_mut();
        if let Some(buttons) = state.test_buttons.as_mut() {
            buttons.clear();
            if let Some(window) = focus_window.upgrade() {
                refresh_layout_test(&window, &mut state);
            }
            return;
        }
        if let Some(game) = state.game.as_ref() {
            match game.buttons.lock() {
                Ok(mut buttons) => buttons.clear(),
                Err(_) => eprintln!("PS1 preview input state is poisoned"),
            }
        } else if state.capture_target.is_some() {
            state.capture_target = None;
            state.capture_ptt = false;
            state.notice = Some("Input capture cancelled".into());
            if let Some(window) = focus_window.upgrade() {
                refresh_menu(&window, &mut state);
            }
        }
    });

    let status_timer = start_status_bar(&window);

    let timer = Timer::default();
    let weak = window.as_weak();
    let timer_state = Rc::clone(&state);
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        let Some(window) = weak.upgrade() else {
            return;
        };
        poll_game(&window, &timer_state);
    });
    let result = window.run();
    timer.stop();
    drop(timer);
    drop(status_timer);
    drop(state);
    Ok(result?)
}

/// Fills the panel status bar (battery, Wi-Fi, Ethernet, modem) and refreshes it
/// every second while the returned timer is kept alive.
///
/// `window` is the application window whose `PanelStatus` global is updated.
fn start_status_bar(window: &GameWindow) -> Timer {
    let mut source = StatusSource::new(Duration::from_secs(2));
    flipctl_app::apply_status!(window, PanelStatus, source.current());
    let weak = window.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        if let (Some(now), Some(window)) = (source.poll(), weak.upgrade()) {
            flipctl_app::apply_status!(window, PanelStatus, now);
        }
    });
    timer
}

/// Routes menu navigation or forwards key state to a running game.
///
/// `window` is the active view, `state` is the mutable UI/game state, `key` is
/// the translated FlipCTL key, and `down` distinguishes presses from releases.
fn handle_key(window: &GameWindow, state: &Rc<RefCell<State>>, key: Key, down: bool) {
    let mut state = state.borrow_mut();
    if state.game.is_none() {
        if state.test_buttons.is_some() {
            handle_layout_test_key(window, &mut state, key, down);
        } else if state.capture_target.is_some() {
            handle_capture_key(window, &mut state, key, down);
        } else if down {
            state.notice = None;
            handle_menu_key(window, &mut state, key);
        }
        return;
    }

    if down && state.cast.is_none() {
        window.set_cast_error("".into());
    }
    match (state.phase, key, down) {
        (Phase::Running, Key::Back, true) => request_save(window, &mut state),
        (Phase::SaveFailed, Key::Back, true) => {
            let result = state.game.as_ref().map(Game::retry_save);
            match result {
                Some(Ok(())) => {
                    state.phase = Phase::Saving;
                    window.set_message("Saving...".into());
                }
                Some(Err(error)) => {
                    window.set_message(
                        format!("Save retry failed: {error}\nBack: retry  Esc: discard").into(),
                    );
                }
                None => return_to_menu(window, &mut state, "Game is no longer running."),
            }
        }
        (Phase::SaveFailed, Key::Escape, true) => {
            if let Some(game) = state.game.as_ref()
                && let Err(error) = game.discard()
            {
                window.set_message(format!("Cannot discard game: {error}").into());
                return;
            }
            return_to_menu(window, &mut state, "Returned without saving.");
        }
        (Phase::Running, Key::Back, false) => {}
        (Phase::Running, key, down) => {
            if let Some(game) = state.game.as_ref() {
                match game.buttons.lock() {
                    Ok(mut buttons) => buttons.update(key, down),
                    Err(_) => {
                        eprintln!("PS1 preview input state is poisoned");
                        window.set_message("Error: input state is poisoned".into());
                    }
                }
            }
        }
        (Phase::SaveFailed | Phase::Saving, _, _) => {}
    }
}

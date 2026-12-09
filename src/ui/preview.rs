//! FlipCTL game library, per-game settings pages, and fullscreen libretro preview.

use super::controller;
use crate::emulation::display::{Settings, HEIGHT, WIDTH};
use crate::emulation::game::{Game, Paths as GamePaths, Status};
use crate::emulation::input::{Binding, Buttons, InputLayout, PhysicalKey, BUTTON_LABELS};
use crate::games::library::{scan_games, GameEntry};
use crate::games::preflight;
use crate::games::profile::{profile_path, GameProfile};
use crate::games::save::{self, SavePaths};
use crate::{GameWindow, ListItem};
use flipctl_app::Key;
use slint::{
    CloseRequestResponse, ComponentHandle, Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, Timer,
    TimerMode, VecModel,
};
use std::cell::RefCell;
use std::fs;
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
    Saves,
    ConfirmDelete,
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
    selected: usize,
    menu_selected: usize,
    reset_return_selection: usize,
    launch_lines: Vec<String>,
    launch_resume: bool,
    launch_can_continue: bool,
    launch_warning: String,
    page: Page,
    capture_target: Option<usize>,
    capture_ptt: bool,
    test_buttons: Option<Buttons>,
    notice: Option<String>,
    game: Option<Game>,
    phase: Phase,
    close_after_save: bool,
}

/// Creates the Slint window, wires input and polling, and runs the preview loop.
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
    let window = GameWindow::new()?;
    window.set_frame(blank_frame());
    window.set_message("".into());

    let state = Rc::new(RefCell::new(State {
        paths,
        games,
        profiles,
        profile_paths,
        selected: 0,
        menu_selected: 0,
        reset_return_selection: 0,
        launch_lines: Vec::new(),
        launch_resume: false,
        launch_can_continue: false,
        launch_warning: String::new(),
        page: Page::Library,
        capture_target: None,
        capture_ptt: false,
        test_buttons: None,
        notice: None,
        game: None,
        phase: Phase::Running,
        close_after_save: false,
    }));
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
    drop(state);
    Ok(result?)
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
            if let Some(game) = state.game.as_ref() {
                if let Err(error) = game.discard() {
                    window.set_message(format!("Cannot discard game: {error}").into());
                    return;
                }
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

/// Handles navigation and actions for the current menu page.
///
/// `window` receives the updated page, `state` owns menu and profile data, and
/// `key` is the pressed FlipCTL key.
fn handle_menu_key(window: &GameWindow, state: &mut State, key: Key) {
    match state.page {
        Page::Library => match key {
            Key::Up | Key::Down if !state.games.is_empty() => {
                move_selection(window, state, key, state.games.len());
            }
            Key::Ok | Key::Run if !state.games.is_empty() => {
                state.page = Page::Detail;
                state.menu_selected = 0;
                refresh_menu(window, state);
            }
            Key::Back | Key::Escape => hide(window),
            _ => {}
        },
        Page::Detail => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 7),
            Key::Back | Key::Escape => {
                state.page = Page::Library;
                state.menu_selected = state.selected;
                refresh_menu(window, state);
            }
            Key::Ok | Key::Run => match state.menu_selected {
                0 => launch_selected(window, state, true, false),
                1 => launch_selected(window, state, false, false),
                2 => enter_page(window, state, Page::Input),
                3 => start_layout_test(window, state),
                4 => enter_page(window, state, Page::Saves),
                5 => enter_page(window, state, Page::Display),
                6 => {
                    state.page = Page::Library;
                    state.menu_selected = state.selected;
                    refresh_menu(window, state);
                }
                _ => {}
            },
            _ => {}
        },
        Page::Input => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 18),
            Key::Back | Key::Escape => return_to_detail_page(window, state, 2),
            Key::Ok | Key::Run if state.menu_selected < 16 => {
                state.capture_target = Some(state.menu_selected);
                state.capture_ptt = false;
                state.notice = None;
                refresh_menu(window, state);
            }
            Key::Ok | Key::Run if state.menu_selected == 16 => confirm_input_reset(window, state),
            Key::Ok | Key::Run if state.menu_selected == 17 => {
                return_to_detail_page(window, state, 2);
            }
            Key::View => confirm_input_reset(window, state),
            Key::Edit if state.menu_selected < 16 => {
                let old = state.profiles[state.selected];
                if let Err(error) = state.profiles[state.selected]
                    .input
                    .set_binding(state.menu_selected, None)
                {
                    set_notice(window, state, error);
                } else if let Err(error) = save_profile(state, state.selected) {
                    state.profiles[state.selected] = old;
                    set_notice(window, state, error);
                } else {
                    refresh_menu(window, state);
                }
            }
            _ => {}
        },
        Page::ConfirmInputReset => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 2),
            Key::Back | Key::Escape => return_to_input(window, state),
            Key::Ok | Key::Run if state.menu_selected == 0 => return_to_input(window, state),
            Key::Ok | Key::Run if state.menu_selected == 1 => {
                state.page = Page::Input;
                state.menu_selected = state.reset_return_selection;
                reset_input(window, state);
            }
            _ => {}
        },
        Page::LaunchCheck => match key {
            Key::Up | Key::Down => {
                let count = state.launch_lines.len() + 1 + usize::from(state.launch_can_continue);
                move_selection(window, state, key, count);
            }
            Key::Back | Key::Escape => {
                return_to_detail_page(window, state, usize::from(!state.launch_resume))
            }
            Key::Ok | Key::Run if state.menu_selected == state.launch_lines.len() => {
                return_to_detail_page(window, state, usize::from(!state.launch_resume));
            }
            Key::Ok | Key::Run
                if state.launch_can_continue
                    && state.menu_selected == state.launch_lines.len() + 1 =>
            {
                launch_selected(window, state, state.launch_resume, true);
            }
            _ => {}
        },
        Page::Display => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 5),
            Key::Back | Key::Escape => return_to_detail_page(window, state, 5),
            Key::Edit => reset_display(window, state),
            Key::Left | Key::Right if state.menu_selected < 4 => {
                adjust_display(window, state, key == Key::Right);
            }
            Key::Ok | Key::Run if state.menu_selected == 4 => {
                return_to_detail_page(window, state, 5);
            }
            _ => {}
        },
        Page::Saves => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 5),
            Key::Back | Key::Escape => return_to_detail_page(window, state, 4),
            Key::Ok | Key::Run if state.menu_selected == 3 => {
                state.page = Page::ConfirmDelete;
                state.menu_selected = 0;
                refresh_menu(window, state);
            }
            Key::Ok | Key::Run if state.menu_selected == 4 => {
                return_to_detail_page(window, state, 4);
            }
            _ => {}
        },
        Page::ConfirmDelete => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 2),
            Key::Back | Key::Escape => {
                state.page = Page::Saves;
                state.menu_selected = 3;
                refresh_menu(window, state);
            }
            Key::Ok | Key::Run if state.menu_selected == 0 => {
                delete_selected_saves(window, state);
            }
            Key::Ok | Key::Run => {
                state.page = Page::Saves;
                state.menu_selected = 3;
                refresh_menu(window, state);
            }
            _ => {}
        },
    }
}

/// Opens a controller preview using the selected game's saved input layout.
fn start_layout_test(window: &GameWindow, state: &mut State) {
    match controller::render(0) {
        Ok(image) => {
            state.test_buttons = Some(Buttons::with_layout(state.profiles[state.selected].input));
            window.set_controller(image);
            window.set_showing_layout_test(true);
        }
        Err(error) => set_notice(window, state, error),
    }
}

/// Updates the controller preview or returns to the game page when Back is pressed.
fn handle_layout_test_key(window: &GameWindow, state: &mut State, key: Key, down: bool) {
    if key == Key::Back {
        if down {
            state.test_buttons = None;
            return_to_detail_page(window, state, 3);
        }
        return;
    }
    if let Some(buttons) = state.test_buttons.as_mut() {
        let previous = buttons.pressed();
        buttons.update(key, down);
        if buttons.pressed() != previous {
            refresh_layout_test(window, state);
        }
    }
}

/// Refreshes the illustration, returning to the game page if rendering fails.
fn refresh_layout_test(window: &GameWindow, state: &mut State) {
    let Some(buttons) = state.test_buttons.as_ref() else {
        return;
    };
    match controller::render(buttons.pressed()) {
        Ok(image) => window.set_controller(image),
        Err(error) => {
            state.test_buttons = None;
            return_to_detail_page(window, state, 3);
            set_notice(window, state, error);
        }
    }
}

/// Captures a selected control's physical key, optionally with the PTT modifier.
///
/// `window` receives capture feedback, `state` stores the pending target,
/// `key` is the changed physical key, and `down` distinguishes press from release.
fn handle_capture_key(window: &GameWindow, state: &mut State, key: Key, down: bool) {
    if key == Key::Ptt {
        state.capture_ptt = down;
        return;
    }
    if !down {
        return;
    }
    if key == Key::Back {
        state.capture_target = None;
        state.capture_ptt = false;
        state.notice = Some("Input capture cancelled".into());
        refresh_menu(window, state);
        return;
    }
    let Some(physical_key) = PhysicalKey::from_key(key) else {
        return;
    };
    let Some(target) = state.capture_target.take() else {
        return;
    };
    let old = state.profiles[state.selected];
    let binding = Some(Binding {
        key: physical_key,
        ptt: state.capture_ptt,
    });
    state.capture_ptt = false;
    match state.profiles[state.selected]
        .input
        .set_binding(target, binding)
    {
        Ok(()) => match save_profile(state, state.selected) {
            Ok(()) => {
                state.notice = Some(format!(
                    "{} mapped to {}",
                    BUTTON_LABELS[target],
                    physical_key.label()
                ));
                refresh_menu(window, state);
            }
            Err(error) => {
                state.profiles[state.selected] = old;
                set_notice(window, state, error);
            }
        },
        Err(error) => {
            state.profiles[state.selected] = old;
            set_notice(window, state, error);
        }
    }
}

/// Starts the selected game in Continue or Start-from-beginning mode.
///
/// `window` displays launch status, `state` provides the selected game and
/// profile, `resume` controls savestate restore, and `allow_warnings` records
/// whether the user accepted the preflight warnings.
fn launch_selected(window: &GameWindow, state: &mut State, resume: bool, allow_warnings: bool) {
    let Some(entry) = state.games.get(state.selected).cloned() else {
        return;
    };
    match preflight::check(&state.paths.core, &entry.path, &state.paths.system) {
        Err(error) => {
            show_launch_check(window, state, resume, false, &error);
            return;
        }
        Ok(warnings) if !warnings.is_empty() => {
            let message = warnings.join(" ");
            if !allow_warnings || state.launch_warning != message {
                show_launch_check(window, state, resume, true, &message);
                return;
            }
        }
        Ok(_) => {}
    }
    let old_profile = state.profiles[state.selected];
    let mut profile = old_profile;
    if let Err(error) = profile.mark_played() {
        set_notice(window, state, error);
        return;
    }
    if let Err(error) = profile.save(&state.profile_paths[state.selected]) {
        set_notice(window, state, error);
        return;
    }
    state.profiles[state.selected] = profile;
    let paths = GamePaths {
        core: state.paths.core.clone(),
        rom: entry.path.clone(),
        roms: state.paths.roms.clone(),
        system: state.paths.system.clone(),
        saves: state.paths.saves.clone(),
        save_name_is_unique: entry.save_name_is_unique,
        input: profile.input,
        display: profile.display,
        resume,
    };
    match Game::start(paths) {
        Ok(game) => {
            state.game = Some(game);
            state.phase = Phase::Running;
            window.set_showing_game(true);
            let action = if resume { "Continuing" } else { "Starting" };
            window.set_message(format!("{action} {}...", entry.title).into());
        }
        Err(error) => {
            state.profiles[state.selected] = old_profile;
            if let Err(restore_error) = old_profile.save(&state.profile_paths[state.selected]) {
                set_notice(
                    window,
                    state,
                    format!(
                        "Cannot start {}: {error}; cannot restore profile: {restore_error}",
                        entry.title
                    ),
                );
            } else {
                set_notice(
                    window,
                    state,
                    format!("Cannot start {}: {error}", entry.title),
                );
            }
        }
    }
}

/// Opens a menu page and resets its cursor to the first row.
///
/// `window` receives the new page, `state` stores navigation state, and `page`
/// selects which menu to show.
fn enter_page(window: &GameWindow, state: &mut State, page: Page) {
    state.page = page;
    state.menu_selected = 0;
    state.notice = None;
    refresh_menu(window, state);
}

/// Returns from an editor or save page to the corresponding game-page action.
///
/// `window` receives the detail page, `state` stores navigation state, and
/// `selection` is the detail-page row to highlight.
fn return_to_detail_page(window: &GameWindow, state: &mut State, selection: usize) {
    state.page = Page::Detail;
    state.menu_selected = selection;
    state.capture_target = None;
    state.capture_ptt = false;
    refresh_menu(window, state);
}

/// Moves the selected row while preserving the library and page selections.
///
/// `window` receives the updated selection, `state` stores it, `key` indicates
/// the direction, and `count` is the current page's row count.
fn move_selection(window: &GameWindow, state: &mut State, key: Key, count: usize) {
    let selected = if state.page == Page::Library {
        &mut state.selected
    } else {
        &mut state.menu_selected
    };
    if key == Key::Up {
        *selected = selected.saturating_sub(1);
    } else {
        *selected = (*selected + 1).min(count.saturating_sub(1));
    }
    refresh_menu(window, state);
}

/// Builds the current menu model and updates the FlipCTL list view.
///
/// `window` is the FlipCTL view to update, and `state` supplies menu content.
fn refresh_menu(window: &GameWindow, state: &mut State) {
    let rows = match menu_rows(state) {
        Ok(rows) => rows,
        Err(error) => {
            state.notice = Some(error);
            vec![ListItem {
                label: "Unable to load game data".into(),
                frames: 1,
                ..Default::default()
            }]
        }
    };
    let selected = if state.page == Page::Library {
        if state.games.is_empty() {
            -1
        } else {
            state.selected.min(state.games.len() - 1) as i32
        }
    } else {
        state.menu_selected = state.menu_selected.min(rows.len().saturating_sub(1));
        state.menu_selected as i32
    };
    let index = selected.max(0) as usize;
    window.set_items(ModelRc::new(VecModel::from(rows)));
    window.set_selected(selected);
    window.set_scroll(scroll_for(index));
    window.set_breadcrumb(breadcrumb(state).into());
    window.set_button_labels(button_labels(state.page));
    window.set_showing_game(false);
    window.set_showing_layout_test(false);
    window.set_message("".into());
}

/// Creates all visible rows for the current page.
///
/// `state` supplies the active page, game profile, and save paths.
fn menu_rows(state: &State) -> Result<Vec<ListItem>, String> {
    let mut rows = match state.page {
        Page::Library => {
            if state.games.is_empty() {
                vec![row("No supported games found", "")]
            } else {
                state
                    .games
                    .iter()
                    .map(|game| row(&game.title, ""))
                    .collect()
            }
        }
        Page::Detail => {
            let profile = &state.profiles[state.selected];
            vec![
                row("Continue", &profile.last_played_label()),
                row("Start New Session", "SRAM only"),
                row("Edit input layout", ""),
                row("Test layout", ""),
                row("Manage saves", ""),
                row("Display settings", ""),
                row("Back to Games", ""),
            ]
        }
        Page::Input => {
            let profile = &state.profiles[state.selected];
            let mut rows = BUTTON_LABELS
                .iter()
                .enumerate()
                .map(|(index, label)| row(label, &profile.input.binding_label(index)))
                .collect::<Vec<_>>();
            rows.push(row("Restore default layout", ""));
            rows.push(row("Back to game", ""));
            rows
        }
        Page::ConfirmInputReset => vec![row("Cancel", ""), row("Reset input layout", "")],
        Page::LaunchCheck => {
            let mut rows = state
                .launch_lines
                .iter()
                .map(|line| row(line, ""))
                .collect::<Vec<_>>();
            rows.push(row("Back to game", ""));
            if state.launch_can_continue {
                rows.push(row("Start anyway", ""));
            }
            rows
        }
        Page::Display => {
            let settings = state.profiles[state.selected].display;
            vec![
                adjustable_row("Gamma", settings.gamma, 0.5, 2.0),
                adjustable_row("Contrast", settings.contrast, 0.5, 2.0),
                adjustable_row("Brightness", settings.brightness, -0.25, 0.25),
                adjustable_row("Sharpen", settings.sharpen, 0.0, 1.5),
                row("Back to game", ""),
            ]
        }
        Page::Saves => {
            let paths = game_save_paths(state)?;
            vec![
                row("Memory card", file_status(&paths.sram)?),
                row("Save state", file_status(&paths.state)?),
                row(
                    "Last played",
                    &state.profiles[state.selected].last_played_label(),
                ),
                row("Delete saves...", ""),
                row("Back to game", ""),
            ]
        }
        Page::ConfirmDelete => vec![row("Delete SRAM + save state", ""), row("Cancel", "")],
    };
    if let Some(target) = state.capture_target {
        if let Some(row) = rows.get_mut(target) {
            row.status = if state.capture_ptt {
                "PTT held".into()
            } else {
                "Press key".into()
            };
        }
    }
    Ok(rows)
}

/// Creates a plain FlipCTL list row with right-aligned status text.
///
/// `label` is the row title and `status` is its optional right-aligned value.
fn row(label: &str, status: &str) -> ListItem {
    ListItem {
        label: label.into(),
        status: status.into(),
        frames: 1,
        ..Default::default()
    }
}

/// Creates a row whose value can be adjusted with left and right.
///
/// `label` names the setting, `value` is its current value, and `minimum` and
/// `maximum` define the ends of its adjustment range.
fn adjustable_row(label: &str, value: f32, minimum: f32, maximum: f32) -> ListItem {
    ListItem {
        label: label.into(),
        value: format!("{value:.2}").into(),
        chevrons: 2,
        at_start: value <= minimum,
        at_end: value >= maximum,
        frames: 1,
        ..Default::default()
    }
}

/// Returns the current page breadcrumb or a transient visible error notice.
///
/// `state` supplies the selected game, current page, and optional notice.
fn breadcrumb(state: &State) -> String {
    if let Some(notice) = &state.notice {
        return format!("> {notice}");
    }
    let title = state
        .games
        .get(state.selected)
        .map_or("Game", |game| game.title.as_str());
    match state.page {
        Page::Library => "> Games".into(),
        Page::Detail => format!("> {title}"),
        Page::Input => match state.capture_target {
            Some(target) => format!("> Bind {}", BUTTON_LABELS[target]),
            None => format!("> {title} / Controls"),
        },
        Page::ConfirmInputReset => "> Reset input layout?".into(),
        Page::LaunchCheck => {
            if state.launch_can_continue {
                "> Launch warning".into()
            } else {
                "> Cannot start game".into()
            }
        }
        Page::Display => format!("> {title} / Display"),
        Page::Saves => format!("> {title} / Saves"),
        Page::ConfirmDelete => "> Delete this game's saves?".into(),
    }
}

/// Returns soft-key labels appropriate for the active page.
///
/// `page` determines the labels shown beneath the corresponding physical keys.
fn button_labels(page: Page) -> ModelRc<slint::SharedString> {
    let labels: [&str; 5] = match page {
        Page::Library => ["Quit", "", "", "", "Open"],
        Page::Detail => ["Back", "", "", "", "Select"],
        Page::Input => ["Back", "Reset", "", "Clear", "Capture"],
        Page::ConfirmInputReset => ["Cancel", "", "", "", "Select"],
        Page::LaunchCheck => ["Back", "", "", "", "Select"],
        Page::Display => ["Back", "", "", "Reset", "Adjust"],
        Page::Saves => ["Back", "", "", "", "Select"],
        Page::ConfirmDelete => ["Cancel", "", "", "", "Delete"],
    };
    ModelRc::new(VecModel::from(
        labels
            .iter()
            .map(|label| slint::SharedString::from(*label))
            .collect::<Vec<_>>(),
    ))
}

/// Displays a preflight issue with scrollable text and an optional override.
///
/// `window` displays the result, `state` stores it, `resume` retains the launch
/// mode, `can_continue` permits an override, and `message` describes the issue.
fn show_launch_check(
    window: &GameWindow,
    state: &mut State,
    resume: bool,
    can_continue: bool,
    message: &str,
) {
    eprintln!("PS1 launch check: {message}");
    state.launch_lines = wrap_launch_message(message);
    state.launch_resume = resume;
    state.launch_can_continue = can_continue;
    state.launch_warning = if can_continue {
        message.to_owned()
    } else {
        String::new()
    };
    state.page = Page::LaunchCheck;
    state.menu_selected = 0;
    state.notice = None;
    refresh_menu(window, state);
}

/// Wraps `message` into menu-sized rows, splitting only words that are too long.
fn wrap_launch_message(message: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in message.split_whitespace() {
        let chars = word.chars().collect::<Vec<_>>();
        for (index, chunk) in chars.chunks(28).enumerate() {
            let space = usize::from(!line.is_empty() && index == 0);
            if line.chars().count() + space + chunk.len() > 28 {
                lines.push(std::mem::take(&mut line));
            } else if space != 0 {
                line.push(' ');
            }
            line.extend(chunk);
            if index + 1 < chars.len().div_ceil(28) {
                lines.push(std::mem::take(&mut line));
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Opens the input reset confirmation, retaining the current editor selection.
///
/// `window` displays the confirmation and `state` stores the editor position.
fn confirm_input_reset(window: &GameWindow, state: &mut State) {
    state.reset_return_selection = state.menu_selected;
    state.page = Page::ConfirmInputReset;
    state.menu_selected = 0;
    refresh_menu(window, state);
}

/// Returns from reset confirmation without changing the selected game's layout.
///
/// `window` displays the editor and `state` restores its previous selection.
fn return_to_input(window: &GameWindow, state: &mut State) {
    state.page = Page::Input;
    state.menu_selected = state.reset_return_selection;
    refresh_menu(window, state);
}

/// Restores and persists the default input layout for the selected game.
///
/// `window` displays the result and `state` owns the selected game's profile.
fn reset_input(window: &GameWindow, state: &mut State) {
    let index = state.selected;
    let old = state.profiles[index];
    state.profiles[index].input = InputLayout::default();
    if let Err(error) = save_profile(state, index) {
        state.profiles[index] = old;
        set_notice(window, state, error);
    } else {
        set_notice(window, state, "Default input layout restored");
    }
}

/// Adjusts the selected per-game display setting and saves it atomically.
///
/// `window` displays errors, `state` owns the profile, and `increase` selects
/// the adjustment direction.
fn adjust_display(window: &GameWindow, state: &mut State, increase: bool) {
    let index = state.selected;
    let old = state.profiles[index];
    let settings = &mut state.profiles[index].display;
    let direction = if increase { 1.0 } else { -1.0 };
    match state.menu_selected {
        0 => settings.gamma = stepped(settings.gamma, direction, 0.05, 0.5, 2.0),
        1 => settings.contrast = stepped(settings.contrast, direction, 0.05, 0.5, 2.0),
        2 => settings.brightness = stepped(settings.brightness, direction, 0.01, -0.25, 0.25),
        3 => settings.sharpen = stepped(settings.sharpen, direction, 0.05, 0.0, 1.5),
        _ => return,
    }
    if let Err(error) = save_profile(state, index) {
        state.profiles[index] = old;
        set_notice(window, state, error);
    } else {
        refresh_menu(window, state);
    }
}

/// Restores and persists the default display pipeline settings for this game.
///
/// `window` displays the result and `state` owns the selected game's profile.
fn reset_display(window: &GameWindow, state: &mut State) {
    let index = state.selected;
    let old = state.profiles[index];
    state.profiles[index].display = Settings::default();
    if let Err(error) = save_profile(state, index) {
        state.profiles[index] = old;
        set_notice(window, state, error);
    } else {
        set_notice(window, state, "Display defaults restored");
    }
}

/// Applies a bounded, two-decimal adjustment to one display value.
///
/// `value` is the current setting, `direction` is -1 or 1, `step` is the
/// adjustment size, and `minimum` and `maximum` bound the returned value.
fn stepped(value: f32, direction: f32, step: f32, minimum: f32, maximum: f32) -> f32 {
    ((value + direction * step) * 100.0)
        .round()
        .clamp(minimum * 100.0, maximum * 100.0)
        / 100.0
}

/// Saves one in-memory game profile to its matching profile path.
///
/// `state` owns the profiles and `index` selects the matching game.
fn save_profile(state: &State, index: usize) -> Result<(), String> {
    let profile = state
        .profiles
        .get(index)
        .ok_or_else(|| format!("no profile for game index {index}"))?;
    let path = state
        .profile_paths
        .get(index)
        .ok_or_else(|| format!("no profile path for game index {index}"))?;
    profile.save(path)
}

/// Derives save paths for the currently selected game.
///
/// `state` supplies the selected ROM, library root, and save directory.
fn game_save_paths(state: &State) -> Result<SavePaths, String> {
    let entry = state
        .games
        .get(state.selected)
        .ok_or("no selected game for save management")?;
    SavePaths::new(
        &entry.path,
        &state.paths.roms,
        &state.paths.saves,
        entry.save_name_is_unique,
    )
}

/// Reports whether a save path is a regular file, missing, or invalid.
///
/// `path` is the save file whose presence is displayed.
fn file_status(path: &std::path::Path) -> Result<&'static str, String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok("Present"),
        Ok(_) => Ok("Invalid"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok("Missing"),
        Err(error) => Err(format!("cannot inspect {}: {error}", path.display())),
    }
}

/// Deletes only the selected game's SRAM and serialized-state files.
///
/// `window` displays the result and `state` supplies the selected game.
fn delete_selected_saves(window: &GameWindow, state: &mut State) {
    match game_save_paths(state).and_then(|paths| save::remove_game_saves(&paths)) {
        Ok(()) => {
            state.page = Page::Saves;
            state.menu_selected = 3;
            state.notice = Some("Game saves removed".into());
            refresh_menu(window, state);
        }
        Err(error) => set_notice(window, state, error),
    }
}

/// Shows a notice in the menu breadcrumb until the next key press.
///
/// `window` receives the refreshed menu, `state` owns the message, and `notice`
/// is the status or error to display.
fn set_notice(window: &GameWindow, state: &mut State, notice: impl Into<String>) {
    let notice = notice.into();
    eprintln!("PS1 preview: {notice}");
    state.notice = Some(notice);
    refresh_menu(window, state);
}

/// Starts the selected game and transitions the UI to the saving state.
fn request_save(window: &GameWindow, state: &mut State) {
    if let Some(game) = state.game.as_ref() {
        game.request_stop();
        state.phase = Phase::Saving;
        state.close_after_save = false;
        window.set_message("Saving...".into());
    }
}

/// Handles window close requests and save-before-close behavior.
fn close_or_quit(window: &GameWindow, state: &Rc<RefCell<State>>) {
    let mut state = state.borrow_mut();
    if state.game.is_some() {
        match state.phase {
            Phase::Running => {
                request_save(window, &mut state);
                state.close_after_save = true;
            }
            Phase::SaveFailed => {
                state.close_after_save = true;
                if let Some(game) = state.game.as_ref() {
                    if let Err(error) = game.retry_save() {
                        window.set_message(format!("Save retry failed: {error}").into());
                        return;
                    }
                }
                state.phase = Phase::Saving;
                window.set_message("Saving...".into());
            }
            Phase::Saving => {}
        }
    } else {
        hide(window);
    }
}

/// Copies the latest game frame and status into the Slint window.
fn poll_game(window: &GameWindow, state: &Rc<RefCell<State>>) {
    let mut state = state.borrow_mut();
    let Some(game) = state.game.as_ref() else {
        return;
    };
    let update = match game.take_update() {
        Ok(update) => update,
        Err(error) => {
            eprintln!("PS1 preview: {error}");
            return_to_menu(window, &mut state, &format!("Preview error: {error}"));
            return;
        }
    };

    if let Some(frame) = update.frame {
        window.set_frame(image(&frame));
        if state.phase == Phase::Running {
            window.set_message("".into());
        }
    }
    match update.status {
        Some(Status::Saved) => {
            if state.close_after_save {
                state.game.take();
                hide(window);
            } else {
                return_to_menu(window, &mut state, "");
            }
        }
        Some(Status::SaveFailed(error)) => {
            state.phase = Phase::SaveFailed;
            window.set_message(format!("Save failed: {error}\nBack: retry  Esc: discard").into());
        }
        Some(Status::Error(error)) => {
            eprintln!("PS1 preview: {error}");
            return_to_menu(window, &mut state, &format!("Game stopped: {error}"));
        }
        None => {}
    }
}

/// Releases the active game and restores its detail page with an optional notice.
fn return_to_menu(window: &GameWindow, state: &mut State, notice: &str) {
    state.game.take();
    state.phase = Phase::Running;
    state.close_after_save = false;
    state.page = Page::Detail;
    state.notice = (!notice.is_empty()).then(|| notice.to_owned());
    refresh_menu(window, state);
}

/// Returns a stable four-row-overscroll offset for a selected menu index.
fn scroll_for(selected: usize) -> i32 {
    selected.saturating_sub(4) as i32
}

/// Hides the preview window, reporting any close failure.
fn hide(window: &GameWindow) {
    if let Err(error) = window.hide() {
        eprintln!("Cannot close PS1 preview: {error}");
    }
}

/// Creates a blank 256×144 RGB image.
fn blank_frame() -> Image {
    let buffer = SharedPixelBuffer::<Rgb8Pixel>::new(WIDTH as u32, HEIGHT as u32);
    Image::from_rgb8(buffer)
}

/// Converts a 6-bit grayscale level buffer into an RGB Slint image.
fn image(levels: &[u8]) -> Image {
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(WIDTH as u32, HEIGHT as u32);
    for (pixel, &level) in buffer.make_mut_slice().iter_mut().zip(levels) {
        let gray = u16::from(level) * 255 / 63;
        *pixel = Rgb8Pixel {
            r: gray as u8,
            g: gray as u8,
            b: gray as u8,
        };
    }
    Image::from_rgb8(buffer)
}

#[cfg(test)]
/// Tests menu actions using a headless Slint window.
mod tests {
    use super::*;
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, PlatformError, WindowAdapter};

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
            selected: 0,
            menu_selected: 3,
            reset_return_selection: 0,
            launch_lines: Vec::new(),
            launch_resume: false,
            launch_can_continue: false,
            launch_warning: String::new(),
            page: Page::Input,
            capture_target: None,
            capture_ptt: false,
            test_buttons: None,
            notice: None,
            game: None,
            phase: Phase::Running,
            close_after_save: false,
        };

        handle_menu_key(&window, &mut state, Key::View);
        assert!(state.page == Page::ConfirmInputReset);
        handle_menu_key(&window, &mut state, Key::Ok);
        assert!(state.page == Page::Input);
        assert_eq!(state.menu_selected, 3);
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
        handle_menu_key(&window, &mut state, Key::View);
        handle_menu_key(&window, &mut state, Key::Down);
        handle_menu_key(&window, &mut state, Key::Ok);
        assert!(state.page == Page::Input);
        assert_eq!(state.profiles[0].input, profile.input);
        assert!(state.notice.as_ref().unwrap().contains("cannot write"));
        state.profile_paths[0] = path.clone();

        state.page = Page::Detail;
        let rows = menu_rows(&state).unwrap();
        assert_eq!(rows[2].label.as_str(), "Edit input layout");
        assert_eq!(rows[3].label.as_str(), "Test layout");
        assert_eq!(rows[4].label.as_str(), "Manage saves");
        assert_eq!(rows[5].label.as_str(), "Display settings");

        let game_path = state.games[0].path.clone();
        state.games[0].path = state.paths.roms.join("game.cue");
        for (selection, page) in [(4, Page::Saves), (5, Page::Display)] {
            state.menu_selected = selection;
            handle_menu_key(&window, &mut state, Key::Ok);
            assert!(state.page == page);
            handle_menu_key(&window, &mut state, Key::Back);
            assert!(state.page == Page::Detail);
            assert_eq!(state.menu_selected, selection);
        }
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
        handle_menu_key(&window, &mut state, Key::Run);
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

        fs::remove_file(path).unwrap();
        fs::remove_file(&state.games[0].path).unwrap();
        fs::remove_file(dir.join("missing.bin")).unwrap();
        fs::remove_dir(&state.paths.system).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

//! FlipCTL game library and fullscreen libretro preview.

use crate::display::{HEIGHT, WIDTH};
use crate::game::{Game, Paths as GamePaths, Status};
use crate::library::{scan_games, GameEntry};
use crate::{GameWindow, ListItem};
use flipctl_app::Key;
use slint::{
    CloseRequestResponse, ComponentHandle, Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, Timer,
    TimerMode, VecModel,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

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
    /// Directory where game save files are stored.
    pub saves: PathBuf,
}

/// Shared UI state, selection, and active game lifecycle.
struct State {
    paths: Paths,
    games: Vec<GameEntry>,
    selected: usize,
    game: Option<Game>,
    phase: Phase,
    close_after_save: bool,
}

/// Creates the Slint window, wires input and polling, and runs the preview loop.
///
/// `paths` supplies the emulator core, ROM library, BIOS, and save directories.
pub fn run(paths: Paths) -> Result<(), Box<dyn std::error::Error>> {
    let games = scan_games(&paths.roms).map_err(std::io::Error::other)?;
    let selected = 0;
    let window = GameWindow::new()?;
    let rows = if games.is_empty() {
        vec![ListItem {
            label: "No supported games found".into(),
            frames: 1,
            ..Default::default()
        }]
    } else {
        games
            .iter()
            .map(|game| ListItem {
                label: game.title.as_str().into(),
                frames: 1,
                ..Default::default()
            })
            .collect()
    };
    window.set_games(ModelRc::new(VecModel::from(rows)));
    window.set_selected(if games.is_empty() {
        -1
    } else {
        selected as i32
    });
    window.set_scroll(scroll_for(selected));
    window.set_showing_game(false);
    window.set_frame(blank_frame());
    window.set_message("".into());

    let state = Rc::new(RefCell::new(State {
        paths,
        games,
        selected,
        game: None,
        phase: Phase::Running,
        close_after_save: false,
    }));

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
    window.on_input_focus_lost(move || {
        if let Some(game) = focus_state.borrow().game.as_ref() {
            match game.buttons.lock() {
                Ok(mut buttons) => buttons.clear(),
                Err(_) => eprintln!("PS1 preview input state is poisoned"),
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

/// Routes library navigation or forwards key state to a running game.
///
/// `window` is the active view, `state` is the mutable UI/game state, `key` is
/// the translated FlipCTL key, and `down` distinguishes presses from releases.
fn handle_key(window: &GameWindow, state: &Rc<RefCell<State>>, key: Key, down: bool) {
    let mut state = state.borrow_mut();
    if state.game.is_none() {
        if !down {
            return;
        }
        match key {
            Key::Up if !state.games.is_empty() => {
                state.selected = state.selected.saturating_sub(1);
                update_selection(window, &state);
            }
            Key::Down if !state.games.is_empty() => {
                state.selected = (state.selected + 1).min(state.games.len() - 1);
                update_selection(window, &state);
            }
            Key::Ok | Key::Run if !state.games.is_empty() => launch_selected(window, &mut state),
            Key::Back | Key::Escape => hide(window),
            _ => {}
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
                None => return_to_library(window, &mut state, "Game is no longer running."),
            }
        }
        (Phase::SaveFailed, Key::Escape, true) => {
            if let Some(game) = state.game.as_ref() {
                if let Err(error) = game.discard() {
                    window.set_message(format!("Cannot discard game: {error}").into());
                    return;
                }
            }
            return_to_library(window, &mut state, "Returned to Games without saving.");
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

/// Starts the currently selected library entry in the game worker.
///
/// `window` receives startup feedback, and `state` supplies the selected game
/// and configured paths.
fn launch_selected(window: &GameWindow, state: &mut State) {
    let Some(entry) = state.games.get(state.selected) else {
        return;
    };
    let paths = GamePaths {
        core: state.paths.core.clone(),
        rom: entry.path.clone(),
        roms: state.paths.roms.clone(),
        system: state.paths.system.clone(),
        saves: state.paths.saves.clone(),
        save_name_is_unique: entry.save_name_is_unique,
    };
    match Game::start(paths) {
        Ok(game) => {
            state.game = Some(game);
            state.phase = Phase::Running;
            window.set_showing_game(true);
            let message = if entry.save_name_is_unique {
                format!("Starting {}...", entry.title)
            } else {
                format!(
                    "Starting {} with a separate save slot for its duplicate filename...",
                    entry.title
                )
            };
            window.set_message(message.into());
        }
        Err(error) => {
            eprintln!("Cannot start {}: {error}", entry.title);
            window.set_message(format!("Cannot start {}", entry.title).into());
        }
    }
}

/// Stops emulation and transitions the UI to the saving state.
///
/// `window` displays progress, and `state` owns the running game.
fn request_save(window: &GameWindow, state: &mut State) {
    if let Some(game) = state.game.as_ref() {
        game.request_stop();
        state.phase = Phase::Saving;
        state.close_after_save = false;
        window.set_message("Saving...".into());
    }
}

/// Handles window close requests and return-to-library behavior.
///
/// `window` is kept open while a running game is saved; `state` tracks the
/// close-after-save transition.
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
///
/// `window` receives the display update, and `state` provides the active game.
fn poll_game(window: &GameWindow, state: &Rc<RefCell<State>>) {
    let mut state = state.borrow_mut();
    let Some(game) = state.game.as_ref() else {
        return;
    };
    let update = match game.take_update() {
        Ok(update) => update,
        Err(error) => {
            eprintln!("PS1 preview: {error}");
            return_to_library(window, &mut state, &format!("Preview error: {error}"));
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
                return_to_library(window, &mut state, "Game saved. Choose a game.");
            }
        }
        Some(Status::SaveFailed(error)) => {
            state.phase = Phase::SaveFailed;
            window.set_message(format!("Save failed: {error}\nBack: retry  Esc: discard").into());
        }
        Some(Status::Error(error)) => {
            eprintln!("PS1 preview: {error}");
            return_to_library(window, &mut state, &format!("Game stopped: {error}"));
        }
        None => {}
    }
}

/// Releases the active game and restores the library view with a message.
///
/// `window` is the view to restore, `state` owns the game and library entries,
/// and `message` is shown to the user.
fn return_to_library(window: &GameWindow, state: &mut State, message: &str) {
    state.game.take();
    state.phase = Phase::Running;
    state.close_after_save = false;
    window.set_showing_game(false);
    update_selection(window, state);
    window.set_message(if message.starts_with("Game saved") {
        "".into()
    } else {
        message.into()
    });
}

/// Updates the library's selected row and scrolling position.
///
/// `window` receives the selection, and `state` provides the selected index.
fn update_selection(window: &GameWindow, state: &State) {
    window.set_selected(if state.games.is_empty() {
        -1
    } else {
        state.selected as i32
    });
    window.set_scroll(scroll_for(state.selected));
}

/// Returns a stable four-row-overscroll offset for a selected library index.
///
/// `selected` is the zero-based row index.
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
///
/// `levels` must contain one 0–63 intensity value for each display pixel.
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

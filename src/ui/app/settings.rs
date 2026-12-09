//! Per-game display settings and save-management actions.

use super::menu::{refresh_menu, set_notice};
use super::{GameWindow, Page, State};
use crate::emulation::display::Settings;
use crate::games::save::{self, SavePaths};
use std::fs;

/// Adjusts the selected per-game display setting and saves it atomically.
///
/// `window` displays errors, `state` owns the profile, and `increase` selects
/// the adjustment direction.
pub(super) fn adjust_display(window: &GameWindow, state: &mut State, increase: bool) {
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
pub(super) fn reset_display(window: &GameWindow, state: &mut State) {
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
pub(super) fn save_profile(state: &State, index: usize) -> Result<(), String> {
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
pub(super) fn game_save_paths(state: &State) -> Result<SavePaths, String> {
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
pub(super) fn file_status(path: &std::path::Path) -> Result<&'static str, String> {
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
pub(super) fn delete_selected_saves(window: &GameWindow, state: &mut State) {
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

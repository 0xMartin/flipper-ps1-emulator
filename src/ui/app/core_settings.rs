//! Global emulator settings page reached from the game library.

use super::dialog::Dialog;
use super::menu::{refresh_menu, set_notice};
use super::{GameWindow, State};
use crate::ListItem;
use crate::games::core_settings::{CoreSettings, SETTINGS};
use flipctl_app::Key;

/// Row index of the About entry below the settings.
pub(super) const ABOUT_ROW: usize = SETTINGS.len();

/// Handles navigation and changes on the settings page.
///
/// `window` receives the refreshed page, `state` owns the settings and
/// selection, and `key` is the pressed FlipCTL key.
pub(super) fn handle_key(window: &GameWindow, state: &mut State, key: Key) {
    let row = state.menu_selected;
    match key {
        Key::Ok | Key::Run if row == ABOUT_ROW => {
            state.dialog = Some(Dialog::About);
            refresh_menu(window, state);
        }
        Key::Ok | Key::Run if row < ABOUT_ROW => {
            let next = (state.core_settings.value(row) + 1) % SETTINGS[row].choices.len();
            change(window, state, |settings| settings.set(row, next));
        }
        Key::Left | Key::Right if row < ABOUT_ROW => {
            let value = state.core_settings.value(row);
            let value = if key == Key::Right {
                value + 1
            } else {
                value.saturating_sub(1)
            };
            change(window, state, |settings| settings.set(row, value));
        }
        Key::Edit => {
            change(window, state, |settings| {
                *settings = CoreSettings::default()
            });
            if state.notice.is_none() {
                set_notice(window, state, "Default settings restored");
            }
        }
        _ => {}
    }
}

/// Applies `update` to the settings and persists them, reverting on failure.
///
/// `window` shows the result and `state` owns the settings and their path.
fn change(window: &GameWindow, state: &mut State, update: impl FnOnce(&mut CoreSettings)) {
    let old = state.core_settings;
    update(&mut state.core_settings);
    if state.core_settings == old {
        return;
    }
    if let Err(error) = state.core_settings.save(&state.core_settings_path) {
        state.core_settings = old;
        set_notice(window, state, error);
    } else {
        refresh_menu(window, state);
    }
}

/// Builds one adjustable row per setting followed by the About entry.
///
/// `settings` supplies the selected choice of each row.
pub(super) fn rows(settings: &CoreSettings) -> Vec<ListItem> {
    let mut rows = SETTINGS
        .iter()
        .enumerate()
        .map(|(index, setting)| {
            let value = settings.value(index);
            ListItem {
                label: setting.label.into(),
                value: setting.choices[value].1.into(),
                chevrons: 2,
                at_start: value == 0,
                at_end: value + 1 == setting.choices.len(),
                frames: 1,
                ..Default::default()
            }
        })
        .collect::<Vec<_>>();
    rows.push(ListItem {
        label: "About".into(),
        frames: 1,
        ..Default::default()
    });
    rows
}

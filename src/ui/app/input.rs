//! Input binding editor, reset confirmation, and controller layout test.

use super::super::controller;
use super::menu::{refresh_menu, return_to_detail_page, set_notice};
use super::settings::save_profile;
use super::{GameWindow, Page, State};
use crate::emulation::input::{Binding, Buttons, InputLayout, PhysicalKey, BUTTON_LABELS};
use flipctl_app::Key;

/// Opens a controller preview using the selected game's saved input layout.
pub(super) fn start_layout_test(window: &GameWindow, state: &mut State) {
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
pub(super) fn handle_layout_test_key(window: &GameWindow, state: &mut State, key: Key, down: bool) {
    if key == Key::Back {
        if down {
            state.test_buttons = None;
            return_to_detail_page(window, state, 4);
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
pub(super) fn refresh_layout_test(window: &GameWindow, state: &mut State) {
    let Some(buttons) = state.test_buttons.as_ref() else {
        return;
    };
    match controller::render(buttons.pressed()) {
        Ok(image) => window.set_controller(image),
        Err(error) => {
            state.test_buttons = None;
            return_to_detail_page(window, state, 4);
            set_notice(window, state, error);
        }
    }
}

/// Captures a selected control's physical key, optionally with the PTT modifier.
///
/// `window` receives capture feedback, `state` stores the pending target,
/// `key` is the changed physical key, and `down` distinguishes press from release.
pub(super) fn handle_capture_key(window: &GameWindow, state: &mut State, key: Key, down: bool) {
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

/// Opens the input reset confirmation, retaining the current editor selection.
///
/// `window` displays the confirmation and `state` stores the editor position.
pub(super) fn confirm_input_reset(window: &GameWindow, state: &mut State) {
    state.reset_return_selection = state.menu_selected;
    state.page = Page::ConfirmInputReset;
    state.menu_selected = 0;
    refresh_menu(window, state);
}

/// Returns from reset confirmation without changing the selected game's layout.
///
/// `window` displays the editor and `state` restores its previous selection.
pub(super) fn return_to_input(window: &GameWindow, state: &mut State) {
    state.page = Page::Input;
    state.menu_selected = state.reset_return_selection;
    refresh_menu(window, state);
}

/// Restores and persists the default input layout for the selected game.
///
/// `window` displays the result and `state` owns the selected game's profile.
pub(super) fn reset_input(window: &GameWindow, state: &mut State) {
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

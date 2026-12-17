//! Modal dialogs, per-row help, and the library Options popup.

use super::core_settings::ABOUT_ROW;
use super::menu::{enter_page, library_order, refresh_menu, toggle_favorite};
use super::session::{launch_selected, wrap_text};
use super::{GameWindow, Page, State};
use crate::games::core_settings::SETTINGS;
use flipctl_app::Key;
use slint::{ModelRc, SharedString, VecModel};

/// Characters per help line; fits the dialog frame in the HaxrCorp face.
const LINE_WIDTH: usize = 32;

/// Dialog drawn over the current menu page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Dialog {
    /// App name, version, author, and repository.
    About,
    /// Explanation of the highlighted row.
    Help,
    /// Confirmation before starting from the beginning; `remote` selects the
    /// Remote Screen launch.
    NewSession { remote: bool },
    /// Library Options popup with the highlighted entry.
    Options { selected: usize },
}

/// One entry of the library Options popup.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OptionItem {
    Favorite,
    GameMenu,
    Settings,
    About,
}

/// Handles a key press while `state.dialog` is open.
///
/// `window` receives the refreshed page and `state` owns the dialog.
pub(super) fn handle_dialog_key(window: &GameWindow, state: &mut State, key: Key) {
    let Some(dialog) = state.dialog else {
        return;
    };
    match dialog {
        Dialog::About | Dialog::Help => {
            if matches!(
                key,
                Key::Back | Key::Escape | Key::Ok | Key::Run | Key::View
            ) {
                close(window, state);
            }
        }
        Dialog::NewSession { remote } => match key {
            Key::Back | Key::Escape => close(window, state),
            Key::Ok | Key::Run => {
                state.dialog = None;
                state.launch_remote = remote;
                launch_selected(window, state, false, false);
            }
            _ => {}
        },
        Dialog::Options { selected } => {
            let items = option_items(state);
            match key {
                Key::Up => {
                    state.dialog = Some(Dialog::Options {
                        selected: selected.saturating_sub(1),
                    });
                    refresh_menu(window, state);
                }
                Key::Down => {
                    state.dialog = Some(Dialog::Options {
                        selected: (selected + 1).min(items.len() - 1),
                    });
                    refresh_menu(window, state);
                }
                Key::Back | Key::Escape | Key::Edit => close(window, state),
                Key::Ok | Key::Run => {
                    state.dialog = None;
                    match items[selected.min(items.len() - 1)] {
                        OptionItem::Favorite => toggle_favorite(window, state),
                        OptionItem::GameMenu => enter_page(window, state, Page::Detail),
                        OptionItem::Settings => enter_page(window, state, Page::CoreSettings),
                        OptionItem::About => {
                            state.dialog = Some(Dialog::About);
                            refresh_menu(window, state);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Opens the help dialog when the highlighted row has an explanation.
///
/// `window` receives the dialog and `state` supplies the page and row.
pub(super) fn show_help(window: &GameWindow, state: &mut State) {
    if help_text(state).is_some() {
        state.dialog = Some(Dialog::Help);
        refresh_menu(window, state);
    }
}

/// Closes the open dialog and redraws the page beneath it.
fn close(window: &GameWindow, state: &mut State) {
    state.dialog = None;
    refresh_menu(window, state);
}

/// Lists the library Options entries available for the current selection.
fn option_items(state: &State) -> Vec<OptionItem> {
    let mut items = Vec::new();
    if library_order(state).contains(&state.selected) {
        items.extend([OptionItem::Favorite, OptionItem::GameMenu]);
    }
    items.extend([OptionItem::Settings, OptionItem::About]);
    items
}

/// Publishes the open dialog, or hides every overlay, on `window`.
///
/// `state` supplies the dialog and the data its text is built from.
pub(super) fn render(window: &GameWindow, state: &State) {
    let modal = match state.dialog {
        Some(Dialog::About) => Some((about_lines(), "Close", "OK")),
        Some(Dialog::Help) => {
            help_text(state).map(|text| (wrap_text(text, LINE_WIDTH), "Close", "OK"))
        }
        Some(Dialog::NewSession { .. }) => Some((
            std::iter::once("Start a new session?".to_owned())
                .chain(wrap_text(
                    "The Continue save state is replaced on exit. Memory card saves are kept.",
                    LINE_WIDTH,
                ))
                .collect(),
            "Cancel",
            "Start",
        )),
        _ => None,
    };
    window.set_showing_dialog(modal.is_some());
    if let Some((lines, left, right)) = modal {
        window.set_dialog_lines(strings(lines));
        window.set_dialog_left(left.into());
        window.set_dialog_right(right.into());
    }

    let options = match state.dialog {
        Some(Dialog::Options { selected }) => Some(selected),
        _ => None,
    };
    window.set_showing_options(options.is_some());
    if let Some(selected) = options {
        let favorite = state
            .profiles
            .get(state.selected)
            .is_some_and(|profile| profile.favorite);
        let labels = option_items(state)
            .into_iter()
            .map(|item| match item {
                OptionItem::Favorite if favorite => "Remove from favorites",
                OptionItem::Favorite => "Add to favorites",
                OptionItem::GameMenu => "Game menu",
                OptionItem::Settings => "Emulator settings",
                OptionItem::About => "About",
            })
            .map(str::to_owned)
            .collect();
        window.set_options_items(strings(labels));
        window.set_options_selected(selected as i32);
        window.set_options_title(
            state
                .games
                .get(state.selected)
                .map_or("Options", |game| game.title.as_str())
                .into(),
        );
    }
}

/// Returns the text lines shown in the About dialog.
pub(super) fn about_lines() -> Vec<String> {
    vec![
        "FlipStation 1".into(),
        concat!("Version ", env!("CARGO_PKG_VERSION")).into(),
        "Author: 0xM4R71N (0xMartin)".into(),
        "github.com/0xMartin/flipstation-1".into(),
    ]
}

/// Returns the explanation of the highlighted row, if the page has one.
///
/// `state` supplies the page and the highlighted row.
pub(super) fn help_text(state: &State) -> Option<&'static str> {
    let row = state.menu_selected;
    Some(match (state.page, row) {
        (Page::Detail, 0) => "Resumes from the save state stored when you last left the game.",
        (Page::Detail | Page::RemoteScreen, 1) => {
            "Boots the game from the start. Memory card saves are kept."
        }
        (Page::Detail, 2) => {
            "Streams the game to a web browser on another device. Pick the connection first."
        }
        (Page::Detail, 3) => "Maps each PS1 button to a Flipper key, separately for this game.",
        (Page::Detail, 4) => "Shows the controller and lights up each button you press.",
        (Page::Detail, 5) => "Shows or deletes this game's memory card and save state.",
        (Page::Detail, 6) => "Tunes the grayscale picture of this game on the Flipper screen.",
        (Page::RemoteScreen, 0) => "Resumes on the remote screen from the last save state.",
        (Page::RemoteScreen, 2) => {
            "WebRTC streams low-latency H.264 video. WebSocket sends JPEG frames and works in more browsers."
        }
        (Page::RemoteScreen, 3) => {
            "LAN uses the current network. Host AP makes the Flipper its own Wi-Fi hotspot."
        }
        (Page::RemoteScreen, 4) => {
            "Native keeps the PS1 resolution. 2x Enhanced is sharper but needs more CPU."
        }
        (Page::Input, 16) => "Restores the default key layout of this game.",
        (Page::Input, _) => {
            "Capture, then press a key to bind it. Hold PTT while pressing for a second layer. Edit clears it."
        }
        (Page::Display, 0) => "Gamma brightens or darkens the mid-tones.",
        (Page::Display, 1) => "Contrast sets the difference between light and dark areas.",
        (Page::Display, 2) => "Brightness shifts the whole picture lighter or darker.",
        (Page::Display, 3) => "Sharpen restores edges lost when scaling to the small screen.",
        (Page::Saves, 0) => "The memory card used by the game's own save menu.",
        (Page::Saves, 1) => "The snapshot used by Continue, written when you leave the game.",
        (Page::Saves, 2) => "When this game was last started.",
        (Page::Saves, 3) => "Deletes both the memory card and the save state of this game.",
        (Page::CoreSettings, ABOUT_ROW) => "App version, author, and source repository.",
        (Page::CoreSettings, row) if row < SETTINGS.len() => SETTINGS[row].help,
        _ => return None,
    })
}

/// Converts owned strings into a Slint string model.
fn strings(lines: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        lines
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

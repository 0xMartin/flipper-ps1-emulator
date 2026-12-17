//! Menu navigation and construction of FlipCTL list models.

use super::core_settings;
use super::dialog::{self, Dialog, show_help};
use super::input::{confirm_input_reset, reset_input, return_to_input, start_layout_test};
use super::session::launch_selected;
use super::settings::{
    adjust_display, delete_selected_saves, file_status, game_save_paths, reset_display,
    save_profile,
};
use super::{GameWindow, Page, State};
use crate::ListItem;
use crate::emulation::input::BUTTON_LABELS;
use crate::games::core_settings::SETTINGS;
use flipctl_app::Key;
use slint::{ComponentHandle, ModelRc, VecModel};

/// Handles navigation and actions for the current menu page.
///
/// `window` receives the updated page, `state` owns menu and profile data, and
/// `key` is the pressed FlipCTL key.
pub(super) fn handle_menu_key(window: &GameWindow, state: &mut State, key: Key) {
    if state.dialog.is_some() {
        dialog::handle_dialog_key(window, state, key);
        return;
    }
    match state.page {
        Page::Library => {
            let has_games = !library_order(state).is_empty();
            match key {
                Key::View => {
                    state.library_view = state.library_view.next();
                    refresh_menu(window, state);
                }
                Key::Up | Key::Down if has_games => move_selection(window, state, key, 0),
                Key::Ok if has_games => enter_page(window, state, Page::Detail),
                Key::Run if has_games => play(window, state, false),
                Key::Edit if has_games => toggle_favorite(window, state),
                Key::Back | Key::Escape => open_main_menu(window, state),
                _ => {}
            }
        }
        Page::Detail => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 7),
            Key::Escape => open_main_menu(window, state),
            Key::Back => {
                state.page = Page::Library;
                state.menu_selected = state.selected;
                refresh_menu(window, state);
            }
            Key::View => show_help(window, state),
            Key::Edit => {
                state.menu_selected = if state.menu_selected < 3 { 3 } else { 0 };
                refresh_menu(window, state);
            }
            Key::Run => play(window, state, false),
            Key::Ok => match state.menu_selected {
                0 => play(window, state, false),
                1 => open_dialog(window, state, Dialog::NewSession { remote: false }),
                2 => enter_page(window, state, Page::RemoteScreen),
                3 => enter_page(window, state, Page::Input),
                4 => start_layout_test(window, state),
                5 => enter_page(window, state, Page::Saves),
                6 => enter_page(window, state, Page::Display),
                _ => {}
            },
            _ => {}
        },
        Page::RemoteScreen => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 5),
            Key::Escape => open_main_menu(window, state),
            Key::Back => {
                state.launch_remote = false;
                return_to_detail_page(window, state, 2);
            }
            Key::View => show_help(window, state),
            Key::Edit => {
                state.cast_mode = Default::default();
                state.network_mode = Default::default();
                state.cast_resolution = Default::default();
                set_notice(window, state, "Remote defaults restored");
            }
            Key::Run => play(window, state, true),
            Key::Ok if state.menu_selected == 0 => play(window, state, true),
            Key::Ok if state.menu_selected == 1 => {
                open_dialog(window, state, Dialog::NewSession { remote: true });
            }
            Key::Ok | Key::Left | Key::Right => {
                if state.menu_selected == 2 {
                    state.cast_mode = match state.cast_mode {
                        crate::web_cast::config::TransportMode::WebSocket => {
                            crate::web_cast::config::TransportMode::WebRtc
                        }
                        crate::web_cast::config::TransportMode::WebRtc => {
                            crate::web_cast::config::TransportMode::WebSocket
                        }
                    };
                } else if state.menu_selected == 3 {
                    state.network_mode = match state.network_mode {
                        crate::web_cast::config::NetworkMode::Lan => {
                            crate::web_cast::config::NetworkMode::HostAp
                        }
                        crate::web_cast::config::NetworkMode::HostAp => {
                            crate::web_cast::config::NetworkMode::Lan
                        }
                    };
                } else if state.menu_selected == 4 {
                    state.cast_resolution = match state.cast_resolution {
                        crate::web_cast::config::ResolutionPreset::Native => {
                            crate::web_cast::config::ResolutionPreset::Enhanced
                        }
                        crate::web_cast::config::ResolutionPreset::Enhanced => {
                            crate::web_cast::config::ResolutionPreset::Native
                        }
                    };
                }
                refresh_menu(window, state);
            }
            _ => {}
        },
        Page::Input => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 17),
            Key::Back | Key::Escape => return_to_detail_page(window, state, 3),
            Key::Ok | Key::Run if state.menu_selected < 16 => {
                state.capture_target = Some(state.menu_selected);
                state.capture_ptt = false;
                state.notice = None;
                refresh_menu(window, state);
            }
            Key::Ok | Key::Run if state.menu_selected == 16 => confirm_input_reset(window, state),
            Key::View => show_help(window, state),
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
            Key::Back | Key::Escape => return_from_launch_check(window, state),
            Key::Ok | Key::Run if state.menu_selected == state.launch_lines.len() => {
                return_from_launch_check(window, state);
            }
            Key::Ok | Key::Run
                if state.launch_can_continue
                    && state.menu_selected == state.launch_lines.len() + 1 =>
            {
                launch_selected(window, state, state.launch_resume, true);
            }
            _ => {}
        },
        Page::CoreSettings => match key {
            Key::Up | Key::Down => move_selection(window, state, key, SETTINGS.len()),
            Key::Back | Key::Escape => {
                let (page, selection) = state.settings_return;
                state.page = page;
                state.menu_selected = selection;
                refresh_menu(window, state);
            }
            Key::View => show_help(window, state),
            _ => core_settings::handle_key(window, state, key),
        },
        Page::Display => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 4),
            Key::Back | Key::Escape => return_to_detail_page(window, state, 6),
            Key::View => show_help(window, state),
            Key::Edit => reset_display(window, state),
            Key::Run => play(window, state, false),
            Key::Left | Key::Right if state.menu_selected < 4 => {
                adjust_display(window, state, key == Key::Right);
            }
            _ => {}
        },
        Page::Saves => match key {
            Key::Up | Key::Down => move_selection(window, state, key, 4),
            Key::Back | Key::Escape => return_to_detail_page(window, state, 5),
            Key::View => show_help(window, state),
            Key::Edit => {
                state.page = Page::ConfirmDelete;
                state.menu_selected = 0;
                refresh_menu(window, state);
            }
            Key::Ok | Key::Run if state.menu_selected == 3 => {
                state.page = Page::ConfirmDelete;
                state.menu_selected = 0;
                refresh_menu(window, state);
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

/// Library filter and ordering selected with the View soft key.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum LibraryView {
    /// Every game, favorites first.
    #[default]
    All,
    /// Only favorite games.
    Favorites,
    /// Played games, most recent first.
    Recent,
}

impl LibraryView {
    /// Returns the view selected by the next View key press.
    fn next(self) -> Self {
        match self {
            Self::All => Self::Favorites,
            Self::Favorites => Self::Recent,
            Self::Recent => Self::All,
        }
    }

    /// Returns the short soft-key label naming this view.
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Favorites => "Favs",
            Self::Recent => "Recent",
        }
    }
}

/// Returns the game indices listed by the current library view, in list order.
///
/// `state` supplies the games, their profiles, and the selected view.
pub(super) fn library_order(state: &State) -> Vec<usize> {
    let profiles = &state.profiles;
    let mut order = (0..state.games.len())
        .filter(|&index| match state.library_view {
            LibraryView::All => true,
            LibraryView::Favorites => profiles[index].favorite,
            LibraryView::Recent => profiles[index].last_played.is_some(),
        })
        .collect::<Vec<_>>();
    if state.library_view == LibraryView::Recent {
        order.sort_by_key(|&index| std::cmp::Reverse(profiles[index].last_played));
    }
    order
}

/// Starts the selected game from its last save state.
///
/// `window` shows the launch, `state` owns the selection, and `remote`
/// selects the Remote Screen setup instead of the local screen.
fn play(window: &GameWindow, state: &mut State, remote: bool) {
    state.launch_remote = remote;
    launch_selected(window, state, true, false);
}

/// Opens the FlipStation main menu (Settings, About, Quit) over the page.
fn open_main_menu(window: &GameWindow, state: &mut State) {
    open_dialog(window, state, Dialog::MainMenu { selected: 0 });
}

/// Opens the global Settings page, remembering the page to return to.
///
/// `window` receives the page and `state` stores the return position.
pub(super) fn open_settings(window: &GameWindow, state: &mut State) {
    let selection = if state.page == Page::Library {
        state.selected
    } else {
        state.menu_selected
    };
    state.settings_return = (state.page, selection);
    enter_page(window, state, Page::CoreSettings);
}

/// Opens `dialog` over the current page.
fn open_dialog(window: &GameWindow, state: &mut State, dialog: Dialog) {
    state.dialog = Some(dialog);
    refresh_menu(window, state);
}

/// Pins or unpins the selected game, persists it, and keeps it selected.
///
/// `window` receives the reordered library and `state` owns the game lists.
fn toggle_favorite(window: &GameWindow, state: &mut State) {
    let index = state.selected;
    state.profiles[index].favorite = !state.profiles[index].favorite;
    if let Err(error) = save_profile(state, index) {
        state.profiles[index].favorite = !state.profiles[index].favorite;
        set_notice(window, state, error);
        return;
    }
    let path = state.games[index].path.clone();
    sort_library(state);
    state.selected = state
        .games
        .iter()
        .position(|game| game.path == path)
        .unwrap_or(0);
    refresh_menu(window, state);
}

/// Moves favorite games to the top; both groups keep the library scan order.
///
/// `state` owns the parallel game, profile, and profile-path lists.
pub(super) fn sort_library(state: &mut State) {
    let mut entries = std::mem::take(&mut state.games)
        .into_iter()
        .zip(std::mem::take(&mut state.profiles))
        .zip(std::mem::take(&mut state.profile_paths))
        .collect::<Vec<_>>();
    entries.sort_by_cached_key(|((game, profile), _)| {
        (
            !profile.favorite,
            game.path.to_string_lossy().to_lowercase(),
        )
    });
    for ((game, profile), path) in entries {
        state.games.push(game);
        state.profiles.push(profile);
        state.profile_paths.push(path);
    }
}

/// Returns a launch warning to the originating local or remote setup page.
fn return_from_launch_check(window: &GameWindow, state: &mut State) {
    if state.launch_remote {
        state.page = Page::RemoteScreen;
        state.menu_selected = usize::from(!state.launch_resume);
        refresh_menu(window, state);
    } else {
        return_to_detail_page(window, state, usize::from(!state.launch_resume));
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
pub(super) fn return_to_detail_page(window: &GameWindow, state: &mut State, selection: usize) {
    state.page = Page::Detail;
    state.menu_selected = selection;
    state.capture_target = None;
    state.capture_ptt = false;
    refresh_menu(window, state);
}

/// Moves the selected row while preserving the library and page selections.
///
/// `window` receives the updated selection, `state` stores it, `key` indicates
/// the direction, and `count` is the current page's row count. The library
/// moves through its view order and ignores `count`.
fn move_selection(window: &GameWindow, state: &mut State, key: Key, count: usize) {
    if state.page == Page::Library {
        let order = library_order(state);
        let row = order
            .iter()
            .position(|&index| index == state.selected)
            .unwrap_or(0);
        let row = if key == Key::Up {
            row.saturating_sub(1)
        } else {
            (row + 1).min(order.len().saturating_sub(1))
        };
        if let Some(&index) = order.get(row) {
            state.selected = index;
        }
    } else if key == Key::Up {
        state.menu_selected = state.menu_selected.saturating_sub(1);
    } else {
        state.menu_selected = (state.menu_selected + 1).min(count.saturating_sub(1));
    }
    refresh_menu(window, state);
}

/// Builds the current menu model and updates the FlipCTL list view.
///
/// `window` is the FlipCTL view to update, and `state` supplies menu content.
pub(super) fn refresh_menu(window: &GameWindow, state: &mut State) {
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
        let order = library_order(state);
        match order.iter().position(|&index| index == state.selected) {
            Some(row) => row as i32,
            None if order.is_empty() => -1,
            None => {
                state.selected = order[0];
                0
            }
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
    window.set_button_labels(button_labels(state));
    window.set_showing_game(false);
    window.set_showing_layout_test(false);
    window.set_showing_remote_screen(false);
    window.set_message("".into());
    dialog::render(window, state);
}

/// Creates all visible rows for the current page.
///
/// `state` supplies the active page, game profile, and save paths.
pub(super) fn menu_rows(state: &State) -> Result<Vec<ListItem>, String> {
    let mut rows = match state.page {
        Page::Library => {
            let order = library_order(state);
            if order.is_empty() {
                vec![row(
                    match state.library_view {
                        LibraryView::All => "No supported games found",
                        LibraryView::Favorites => "No favorite games",
                        LibraryView::Recent => "No recently played games",
                    },
                    "",
                )]
            } else {
                order
                    .into_iter()
                    .map(|index| {
                        let mut item = row(&state.games[index].title, "");
                        if state.profiles[index].favorite {
                            item.picture = star_icon();
                        }
                        item
                    })
                    .collect()
            }
        }
        Page::Detail => {
            let profile = &state.profiles[state.selected];
            vec![
                row("Continue", &profile.last_played_label()),
                row("Start New Session", "SRAM only"),
                row("Play on Remote Screen", ""),
                row("Edit input layout", ""),
                row("Test layout", ""),
                row("Manage saves", ""),
                row("Display settings", ""),
            ]
        }
        Page::RemoteScreen => vec![
            row(
                "Continue",
                &state.profiles[state.selected].last_played_label(),
            ),
            row("Start New Session", "SRAM only"),
            row("Transport", state.cast_mode.label()),
            row("Network", state.network_mode.label()),
            row("Resolution", state.cast_resolution.label()),
        ],
        Page::Input => {
            let profile = &state.profiles[state.selected];
            let mut rows = BUTTON_LABELS
                .iter()
                .enumerate()
                .map(|(index, label)| row(label, &profile.input.binding_label(index)))
                .collect::<Vec<_>>();
            rows.push(row("Restore default layout", ""));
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
            ]
        }
        Page::CoreSettings => core_settings::rows(&state.core_settings),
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
            ]
        }
        Page::ConfirmDelete => vec![row("Delete SRAM + save state", ""), row("Cancel", "")],
    };
    if let Some(target) = state.capture_target
        && let Some(row) = rows.get_mut(target)
    {
        row.status = if state.capture_ptt {
            "PTT held".into()
        } else {
            "Press key".into()
        };
    }
    Ok(rows)
}

/// Returns the 14px favorite star drawn before pinned library rows.
fn star_icon() -> slint::Image {
    thread_local! {
        static STAR: slint::Image =
            slint::Image::load_from_svg_data(include_bytes!("../assets/star.svg"))
                .unwrap_or_default();
    }
    STAR.with(Clone::clone)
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
        Page::Library => match state.library_view {
            LibraryView::All => concat!("FlipStation 1 - v", env!("CARGO_PKG_VERSION")).into(),
            LibraryView::Favorites => "> Favorites".into(),
            LibraryView::Recent => "> Recently played".into(),
        },
        Page::Detail => format!("> {title}"),
        Page::RemoteScreen => "> Remote Screen".into(),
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
        Page::CoreSettings => "> Settings".into(),
        Page::Saves => format!("> {title} / Saves"),
        Page::ConfirmDelete => "> Delete this game's saves?".into(),
    }
}

/// Returns soft-key labels appropriate for the active page.
///
/// `state` supplies the page and the selected game's favorite flag, which
/// determine the labels shown beneath the corresponding physical keys.
fn button_labels(state: &State) -> ModelRc<slint::SharedString> {
    let labels: [&str; 5] = match state.page {
        Page::Library => {
            let visible = library_order(state).contains(&state.selected);
            let favorite = match state.profiles.get(state.selected) {
                Some(profile) if visible && profile.favorite => "Unfav",
                Some(_) if visible => "Fav",
                _ => "",
            };
            let play = if visible { "Play" } else { "" };
            ["Menu", state.library_view.label(), "", favorite, play]
        }
        Page::Detail => ["Menu", "Help", "", "Options", "Play"],
        Page::RemoteScreen => ["Menu", "Help", "", "Reset", "Play"],
        Page::Input => ["Back", "Help", "", "Clear", "Capture"],
        Page::ConfirmInputReset => ["Cancel", "", "", "", "Select"],
        Page::LaunchCheck => ["Back", "", "", "", "Select"],
        Page::Display => ["Back", "Help", "", "Reset", "Play"],
        Page::CoreSettings => ["Back", "Help", "", "Reset", "Change"],
        Page::Saves => ["Back", "Help", "", "Delete", "Select"],
        Page::ConfirmDelete => ["Cancel", "", "", "", "Delete"],
    };
    ModelRc::new(VecModel::from(
        labels
            .iter()
            .map(|label| slint::SharedString::from(*label))
            .collect::<Vec<_>>(),
    ))
}

/// Shows a notice in the menu breadcrumb until the next key press.
///
/// `window` receives the refreshed menu, `state` owns the message, and `notice`
/// is the status or error to display.
pub(super) fn set_notice(window: &GameWindow, state: &mut State, notice: impl Into<String>) {
    let notice = notice.into();
    eprintln!("PS1 preview: {notice}");
    state.notice = Some(notice);
    refresh_menu(window, state);
}

/// Returns a stable four-row-overscroll offset for a selected menu index.
fn scroll_for(selected: usize) -> i32 {
    selected.saturating_sub(4) as i32
}

/// Hides the application window, reporting any close failure.
pub(super) fn hide(window: &GameWindow) {
    if let Err(error) = window.hide() {
        eprintln!("Cannot close PS1 preview: {error}");
    }
}

//! Game launch, lifecycle, save requests, and frame conversion.

use super::menu::{hide, refresh_menu, set_notice};
use super::{GameWindow, Page, Phase, State};
use crate::emulation::display::{HEIGHT, WIDTH};
use crate::emulation::game::{Game, Paths as GamePaths, Status};
use crate::games::preflight;
use crate::web_cast::{Capture, Session, config::Config};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// Starts the selected game in Continue or Start-from-beginning mode.
///
/// `window` displays launch status, `state` provides the selected game and
/// profile, `resume` controls savestate restore, and `allow_warnings` records
/// whether the user accepted the preflight warnings.
pub(super) fn launch_selected(
    window: &GameWindow,
    state: &mut State,
    resume: bool,
    allow_warnings: bool,
) {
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
    let capture = if state.launch_remote {
        if state.cast_cleanup.is_some() {
            set_notice(
                window,
                state,
                "Previous cast is still disconnecting; try again shortly",
            );
            return;
        }
        let config =
            match Config::from_env(state.cast_mode, state.network_mode, state.cast_resolution) {
                Ok(config) => config,
                Err(error) => {
                    set_notice(window, state, error);
                    return;
                }
            };
        let capture = Arc::new(Capture::default());
        match Session::start(config, capture.clone()) {
            Ok(session) => state.cast = Some(session),
            Err(error) => {
                set_notice(window, state, error);
                return;
            }
        }
        Some(capture)
    } else {
        None
    };
    let old_profile = state.profiles[state.selected];
    let mut profile = old_profile;
    if let Err(error) = profile.mark_played() {
        disconnect_cast(window, state);
        set_notice(window, state, error);
        return;
    }
    if let Err(error) = profile.save(&state.profile_paths[state.selected]) {
        disconnect_cast(window, state);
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
        capture,
        core_options: state.core_settings.core_options(),
        remote_options: if state.launch_remote
            && state.cast_resolution == crate::web_cast::config::ResolutionPreset::Enhanced
        {
            vec![(
                "pcsx_rearmed_neon_enhancement_enable".into(),
                "enabled".into(),
            )]
        } else {
            Vec::new()
        },
        show_fps: state.core_settings.show_fps(),
    };
    match Game::start(paths) {
        Ok(game) => {
            state.game = Some(game);
            state.phase = Phase::Running;
            window.set_fps_text("".into());
            window.set_showing_game(true);
            window.set_showing_remote_screen(state.cast.is_some());
            state.controller_buttons = None;
            window.set_cast_error("".into());
            let action = if resume { "Continuing" } else { "Starting" };
            window.set_message(format!("{action} {}...", entry.title).into());
        }
        Err(error) => {
            disconnect_cast(window, state);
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
pub(super) fn wrap_launch_message(message: &str) -> Vec<String> {
    wrap_text(message, 28)
}

/// Wraps `message` into rows of at most `width` characters.
///
/// Words are kept whole unless a single word is longer than `width`.
pub(super) fn wrap_text(message: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in message.split_whitespace() {
        let chars = word.chars().collect::<Vec<_>>();
        for (index, chunk) in chars.chunks(width).enumerate() {
            let space = usize::from(!line.is_empty() && index == 0);
            if line.chars().count() + space + chunk.len() > width {
                lines.push(std::mem::take(&mut line));
            } else if space != 0 {
                line.push(' ');
            }
            line.extend(chunk);
            if index + 1 < chars.len().div_ceil(width) {
                lines.push(std::mem::take(&mut line));
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Starts the selected game and transitions the UI to the saving state.
pub(super) fn request_save(window: &GameWindow, state: &mut State) {
    disconnect_cast(window, state);
    if let Some(game) = state.game.as_ref() {
        game.request_stop();
        state.phase = Phase::Saving;
        state.close_after_save = false;
        window.set_message("Saving...".into());
    }
}

/// Handles window close requests and save-before-close behavior.
pub(super) fn close_or_quit(window: &GameWindow, state: &Rc<RefCell<State>>) {
    let mut state = state.borrow_mut();
    if state.game.is_some() {
        match state.phase {
            Phase::Running => {
                request_save(window, &mut state);
                state.close_after_save = true;
            }
            Phase::SaveFailed => {
                state.close_after_save = true;
                if let Some(game) = state.game.as_ref()
                    && let Err(error) = game.retry_save()
                {
                    window.set_message(format!("Save retry failed: {error}").into());
                    return;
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
pub(super) fn poll_game(window: &GameWindow, state: &Rc<RefCell<State>>) {
    let mut state = state.borrow_mut();
    poll_cast(window, &mut state);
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

    if let Some(fps) = update.fps {
        window.set_fps_text(format!("{fps:.0} FPS").into());
    }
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
                disconnect_cast(window, &mut state);
                hide(window);
            } else {
                return_to_menu(window, &mut state, "");
            }
        }
        Some(Status::SaveFailed(error)) => {
            disconnect_cast(window, &mut state);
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

/// Releases the game and restores its launch menu with an optional notice.
pub(super) fn return_to_menu(window: &GameWindow, state: &mut State, notice: &str) {
    disconnect_cast(window, state);
    state.game.take();
    state.phase = Phase::Running;
    state.close_after_save = false;
    state.page = if state.launch_remote {
        state.menu_selected = 0;
        Page::RemoteScreen
    } else {
        Page::Detail
    };
    state.launch_remote = false;
    state.notice = (!notice.is_empty()).then(|| notice.to_owned());
    refresh_menu(window, state);
}

/// Stops casting only, restoring the latest local video and audio without exiting the game.
pub(super) fn disconnect_cast(window: &GameWindow, state: &mut State) {
    window.set_showing_remote_screen(false);
    state.controller_buttons = None;
    if let Some(mut cast) = state.cast.take() {
        cast.capture.stop();
        match std::thread::Builder::new()
            .name("cast-teardown".into())
            .spawn(move || cast.stop())
        {
            Ok(cleanup) => state.cast_cleanup = Some(cleanup),
            Err(error) => {
                eprintln!("Cannot start Remote Screen teardown: {error}");
                window.set_cast_error(format!("Cast teardown failed: {error}").into());
            }
        }
    }
}

/// Updates the live companion view using the same controller renderer as Test layout.
fn poll_cast(window: &GameWindow, state: &mut State) {
    if state
        .cast_cleanup
        .as_ref()
        .is_some_and(|cleanup| cleanup.is_finished())
    {
        let result = state
            .cast_cleanup
            .take()
            .unwrap()
            .join()
            .map_err(|_| "Cast teardown thread panicked".to_string())
            .and_then(|result| result);
        if let Err(error) = result {
            eprintln!("Remote Screen teardown: {error}");
            if state.game.is_some() {
                window.set_cast_error(format!("Cast teardown failed: {error}").into());
            } else {
                set_notice(window, state, format!("Cast teardown failed: {error}"));
            }
        }
    }
    let Some(cast) = state.cast.as_ref() else {
        return;
    };
    match cast.status() {
        Ok(status) if status.error.is_none() => {
            let address = status.addresses.first().map_or("", String::as_str);
            window.set_cast_address(
                address
                    .trim_start_matches("http://")
                    .trim_end_matches('/')
                    .into(),
            );
            window.set_cast_telemetry(status.telemetry.into());
        }
        result => {
            let error = match result {
                Ok(status) => status.error.unwrap(),
                Err(error) => error,
            };
            disconnect_cast(window, state);
            eprintln!("Remote Screen: {error}");
            window.set_cast_error(format!("Cast stopped: {error}").into());
            return;
        }
    }
    let buttons = match state.game.as_ref() {
        Some(game) => match game.buttons.lock() {
            Ok(buttons) => buttons.pressed(),
            Err(_) => {
                eprintln!("Remote controller input state is poisoned");
                return;
            }
        },
        None => return,
    };
    if state.controller_buttons != Some(buttons) {
        match super::super::controller::render(buttons) {
            Ok(image) => {
                window.set_controller(image);
                state.controller_buttons = Some(buttons);
            }
            Err(error) => {
                disconnect_cast(window, state);
                eprintln!("Remote Screen: {error}");
                window.set_cast_error(error.into());
            }
        }
    }
}

/// Creates a blank 256×144 RGB image.
pub(super) fn blank_frame() -> Image {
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

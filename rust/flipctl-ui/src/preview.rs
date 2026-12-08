//! Experimental fullscreen preview.

use crate::display::{HEIGHT, WIDTH};
use crate::game::{Game, Paths, Status};
use crate::GameWindow;
use flipctl_app::Key;
use slint::{
    CloseRequestResponse, ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer, Timer, TimerMode,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    Saving,
    SaveFailed,
    Error,
}

pub fn run(paths: Paths) -> Result<(), Box<dyn std::error::Error>> {
    let game = Rc::new(Game::start(paths).map_err(std::io::Error::other)?);
    let window = GameWindow::new()?;
    window.set_message("Starting PS1 preview\nBack to save and exit".into());
    let phase = Rc::new(Cell::new(Phase::Running));
    let close_phase = Rc::clone(&phase);
    let close_game = Rc::clone(&game);
    let close_window = window.as_weak();
    window.window().on_close_requested(move || {
        if let Some(window) = close_window.upgrade() {
            request_close(&window, &close_game, &close_phase);
        }
        CloseRequestResponse::KeepWindowShown
    });
    let weak = window.as_weak();
    let game_buttons = game.buttons.clone();
    let key_game = Rc::clone(&game);
    let key_phase = Rc::clone(&phase);
    let focus_buttons = game.buttons.clone();
    window.on_input_focus_lost(move || match focus_buttons.lock() {
        Ok(mut buttons) => buttons.clear(),
        Err(_) => eprintln!("PS1 preview input state is poisoned"),
    });
    window.on_keyed(move |text, down| {
        let Some(key) = Key::from_slint(text.as_str()) else {
            return;
        };
        if key == Key::Back {
            if down {
                if let Some(window) = weak.upgrade() {
                    request_close(&window, &key_game, &key_phase);
                }
            }
            return;
        }
        if key_phase.get() == Phase::SaveFailed && key == Key::Escape && down {
            if let Some(window) = weak.upgrade() {
                match key_game.discard() {
                    Ok(()) => hide(&window),
                    Err(error) => {
                        window.set_message(format!("Error: {error}\nBack to retry").into())
                    }
                }
            }
            return;
        }
        if key_phase.get() != Phase::Running {
            return;
        }
        match game_buttons.lock() {
            Ok(mut buttons) => buttons.update(key, down),
            Err(_) => {
                eprintln!("PS1 preview input state is poisoned");
                if let Some(window) = weak.upgrade() {
                    window.set_message("Error: input state is poisoned\nBack to exit".into());
                }
            }
        }
    });

    let timer = Timer::default();
    let weak = window.as_weak();
    let timer_game = Rc::clone(&game);
    let timer_phase = Rc::clone(&phase);
    let failed = Cell::new(false);
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        if failed.get() {
            return;
        }
        let Some(window) = weak.upgrade() else { return };
        match timer_game.take_update() {
            Ok(update) => {
                if let Some(frame) = update.frame {
                    window.set_frame(image(&frame));
                    if timer_phase.get() == Phase::Running {
                        window.set_message("".into());
                    }
                }
                if let Some(status) = update.status {
                    match status {
                        Status::Saved => hide(&window),
                        Status::SaveFailed(error) => {
                            timer_phase.set(Phase::SaveFailed);
                            window.set_message(
                                format!(
                                    "Save failed: {error}\nBack: retry\nEsc: exit without saving"
                                )
                                .into(),
                            );
                        }
                        Status::Error(error) => {
                            timer_phase.set(Phase::Error);
                            window.set_message(
                                format!("Error: {error}\nProgress not saved\nBack to exit").into(),
                            );
                        }
                    }
                }
            }
            Err(error) => {
                eprintln!("PS1 preview: {error}");
                window.set_message(format!("Error: {error}\nBack to exit").into());
                failed.set(true);
            }
        }
    });
    let result = window.run();
    timer.stop();
    drop(timer);
    drop(game);
    Ok(result?)
}

fn request_close(window: &GameWindow, game: &Game, phase: &Cell<Phase>) {
    match phase.get() {
        Phase::Running => {
            game.request_stop();
            phase.set(Phase::Saving);
            window.set_message("Saving...".into());
        }
        Phase::SaveFailed => match game.retry_save() {
            Ok(()) => {
                phase.set(Phase::Saving);
                window.set_message("Saving...".into());
            }
            Err(error) => {
                window.set_message(format!("Error: {error}\nEsc: exit without saving").into())
            }
        },
        Phase::Error => hide(window),
        Phase::Saving => {}
    }
}

fn hide(window: &GameWindow) {
    if let Err(error) = window.hide() {
        eprintln!("Cannot close PS1 preview: {error}");
    }
}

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

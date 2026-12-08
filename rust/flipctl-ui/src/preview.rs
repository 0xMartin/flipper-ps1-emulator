//! Experimental fullscreen preview; audio and save persistence are not wired up.

use crate::display::{HEIGHT, WIDTH};
use crate::game::{Game, Paths};
use crate::GameWindow;
use flipctl_app::Key;
use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer, Timer, TimerMode};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

pub fn run(paths: Paths) -> Result<(), Box<dyn std::error::Error>> {
    let game = Rc::new(Game::start(paths).map_err(std::io::Error::other)?);
    let window = GameWindow::new()?;
    window.set_message("Starting PS1 preview\nNo audio or saves\nBack to exit".into());
    let weak = window.as_weak();
    let game_buttons = game.buttons.clone();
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
                    if let Err(error) = window.hide() {
                        eprintln!("Cannot close PS1 preview: {error}");
                    }
                }
            }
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
                    window.set_message("".into());
                }
                if let Some(message) = update.message {
                    window.set_message(message.into());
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

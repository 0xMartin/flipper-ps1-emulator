mod audio;
mod display;
mod game;
mod input;
mod library;
mod libretro;
mod preview;
mod save;

use flipctl_app::Key;
use slint::{ComponentHandle, Image, Rgb8Pixel, SharedPixelBuffer};
use std::path::Path;

slint::include_modules!();

#[derive(Default)]
struct State {
    selected: i32,
    showing_frame: bool,
}

enum Action {
    Update,
    Close,
    Ignore,
}

impl State {
    fn key(&mut self, key: Key) -> Action {
        if self.showing_frame {
            return if key == Key::Back {
                self.showing_frame = false;
                Action::Update
            } else {
                Action::Ignore
            };
        }
        match key {
            Key::Up => self.selected = (self.selected + 1) % 2,
            Key::Down => self.selected = (self.selected + 1) % 2,
            Key::Ok | Key::Run if self.selected == 0 => self.showing_frame = true,
            Key::Ok | Key::Run | Key::Escape => return Action::Close,
            _ => return Action::Ignore,
        }
        Action::Update
    }
}

fn test_frame() -> Image {
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(256, 144);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let level = (((i % 256) / 4) * 255 / 63) as u8;
        *pixel = Rgb8Pixel {
            r: level,
            g: level,
            b: level,
        };
    }
    Image::from_rgb8(buffer)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !args.is_empty() {
        if args.len() == 5 && args[0] == "--preview-games" {
            return preview::run(preview::Paths {
                core: args[1].clone().into(),
                roms: args[2].clone().into(),
                system: args[3].clone().into(),
                saves: args[4].clone().into(),
                initial_rom: None,
            });
        }
        if args.len() == 5 && args[0] == "--preview-core" {
            return preview::run_single(game::Paths {
                core: args[1].clone().into(),
                rom: args[2].clone().into(),
                system: args[3].clone().into(),
                saves: args[4].clone().into(),
            });
        }
        if args.len() != 5 || args[0] != "--probe-core" {
            return Err(
                "usage: --probe-core CORE ROM SYSTEM_DIR SAVE_DIR\n       --preview-games CORE ROMS_DIR SYSTEM_DIR SAVE_DIR\n       --preview-core CORE ROM SYSTEM_DIR SAVE_DIR"
                    .into(),
            );
        }
        let mut core = libretro::Core::load(
            Path::new(&args[1]),
            Path::new(&args[2]),
            Path::new(&args[3]),
            Path::new(&args[4]),
        )
        .map_err(std::io::Error::other)?;
        let result = core.run_frame(0).map_err(std::io::Error::other)?;
        println!("Core: {} fps, {} Hz", core.fps, core.sample_rate);
        match result.video {
            Some(frame) => println!(
                "Frame: {}x{}, pitch {}, format {}, {} bytes",
                frame.width,
                frame.height,
                frame.pitch,
                frame.format,
                frame.pixels.len()
            ),
            None => println!("Frame: not produced"),
        }
        println!(
            "Audio: {} samples; shutdown: {}",
            result.audio.len(),
            result.shutdown
        );
        return Ok(());
    }
    let window = AppWindow::new()?;
    window.set_frame(test_frame());
    let weak = window.as_weak();
    let state = std::cell::RefCell::new(State::default());
    window.on_keyed(move |text, down| {
        let Some(window) = weak.upgrade() else { return };
        let Some(key) = Key::from_slint(text.as_str()) else {
            return;
        };
        if !down {
            return;
        }
        let mut state = state.borrow_mut();
        match state.key(key) {
            Action::Update => {
                window.set_selected(state.selected);
                window.set_showing_frame(state.showing_frame);
            }
            Action::Close => {
                if let Err(error) = window.hide() {
                    eprintln!("Cannot close prototype window: {error}");
                }
            }
            Action::Ignore => {}
        }
    });
    Ok(window.run()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_test_returns_to_menu() {
        let mut state = State::default();
        assert!(matches!(state.key(Key::Ok), Action::Update));
        assert!(state.showing_frame);
        assert!(matches!(state.key(Key::Back), Action::Update));
        assert!(!state.showing_frame);
    }

    #[test]
    fn quit_and_navigation_are_separate_from_frame_test() {
        let mut state = State::default();
        assert!(matches!(state.key(Key::Down), Action::Update));
        assert_eq!(state.selected, 1);
        assert!(matches!(state.key(Key::Ok), Action::Close));
        assert!(matches!(state.key(Key::Up), Action::Update));
        assert_eq!(state.selected, 0);
    }
}

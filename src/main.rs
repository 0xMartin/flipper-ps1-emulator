//! Native entry point for the FlipCTL PS1 emulator.

mod audio;
mod display;
mod game;
mod input;
mod library;
mod libretro;
mod preview;
mod save;

slint::include_modules!();

/// Parses emulator directories from the command line and starts the preview.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 5 || args[0] != "--games" {
        return Err("usage: flipper-ps1 --games CORE ROMS_DIR SYSTEM_DIR SAVE_DIR".into());
    }
    preview::run(preview::Paths {
        core: args[1].clone().into(),
        roms: args[2].clone().into(),
        system: args[3].clone().into(),
        saves: args[4].clone().into(),
    })
}

//! Native entry point for the FlipCTL PS1 emulator.

mod emulation;
mod games;
mod ui;

slint::include_modules!();

/// Parses the command line and starts the game library preview.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 5 {
        return Err(usage().into());
    }
    match args[0].to_str() {
        Some("--games") => ui::preview::run(ui::preview::Paths {
            core: args[1].clone().into(),
            roms: args[2].clone().into(),
            system: args[3].clone().into(),
            saves: args[4].clone().into(),
        }),
        _ => Err(usage().into()),
    }
}

/// Returns the supported command-line forms.
fn usage() -> &'static str {
    "usage:\n  flipper-ps1 --games CORE ROMS_DIR SYSTEM_DIR SAVE_DIR"
}

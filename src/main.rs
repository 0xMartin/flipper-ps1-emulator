//! Native entry point for the FlipCTL PS1 emulator.

mod emulation;
mod games;
mod ui;
mod web_cast;

slint::include_modules!();

/// Parses the command line and starts the application.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Ok([core, roms, system, saves]) =
        <[_; 4]>::try_from(std::env::args_os().skip(1).collect::<Vec<_>>())
    else {
        return Err(usage().into());
    };
    ui::run(ui::Paths {
        core: core.into(),
        roms: roms.into(),
        system: system.into(),
        saves: saves.into(),
    })
}

/// Returns the supported command-line form.
fn usage() -> &'static str {
    "usage:\n  flipstation1 CORE ROMS_DIR SYSTEM_DIR SAVE_DIR"
}

//! Native entry point for the FlipCTL PS1 emulator.

mod audio;
mod display;
mod game;
mod input;
mod library;
mod libretro;
mod preview;
mod profile;
mod save;
mod setup;

slint::include_modules!();

/// Parses the command line and starts the preview or initializes data directories.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 5 {
        return Err(usage().into());
    }
    match args[0].to_str() {
        Some("--games") => preview::run(preview::Paths {
            core: args[1].clone().into(),
            roms: args[2].clone().into(),
            system: args[3].clone().into(),
            saves: args[4].clone().into(),
        }),
        Some("--init") => {
            let core = std::path::PathBuf::from(args[1].clone());
            let roms = std::path::PathBuf::from(args[2].clone());
            let system = std::path::PathBuf::from(args[3].clone());
            let saves = std::path::PathBuf::from(args[4].clone());
            setup::initialize_directories(&core, &roms, &system, &saves)
                .map_err(std::io::Error::other)?;
            println!("PS1 data directories are ready:");
            println!(
                "  Core directory: {}",
                setup::core_directory(&core).display()
            );
            println!("  ROMs: {}", roms.display());
            println!("  System: {}", system.display());
            println!("  Saves: {}", saves.display());
            println!("Core file expected at: {}", core.display());
            Ok(())
        }
        _ => Err(usage().into()),
    }
}

/// Returns the supported command-line forms.
fn usage() -> &'static str {
    "usage:\n  flipper-ps1 --games CORE ROMS_DIR SYSTEM_DIR SAVE_DIR\n  flipper-ps1 --init CORE ROMS_DIR SYSTEM_DIR SAVE_DIR"
}

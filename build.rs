//! Build script for generating the Slint application UI.

/// Compiles the application UI description during the Cargo build.
fn main() {
    flipctl_app::build::compile("src/ui/app.slint");
}

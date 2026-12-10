//! Write the game's icon (drawn in code, `src/icon.rs`) as files, for the
//! release packages and the store pages.
//!
//! ```sh
//! cargo run --example icons -- out/
//! # or without building the game (as the release workflow does):
//! rustc -O --edition 2024 examples/icons.rs -o make-icons && ./make-icons out/
//! ```
//!
//! Writes into the folder:
//!
//! - `icon_<size>.png` at 16, 32, 48, 64, 128, 256, 512 and 1024 pixels;
//! - `gatequest.ico` (Windows; `build.rs` makes the same one for the
//!   executable);
//! - `GateQuest.iconset/`, for macOS: `iconutil -c icns GateQuest.iconset`
//!   makes the `.app` bundle's `GateQuest.icns`.

use std::path::PathBuf;

/// The icon module on its own (only `std`), so this file also builds with
/// plain `rustc`.
#[path = "../src/icon.rs"]
mod icon;

fn main() -> std::io::Result<()> {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "icons".into()));
    std::fs::create_dir_all(&dir)?;
    for size in [16, 32, 48, 64, 128, 256, 512, 1024] {
        std::fs::write(dir.join(format!("icon_{size}.png")), icon::icon_png(size))?;
    }
    std::fs::write(dir.join("gatequest.ico"), icon::ico())?;
    let iconset = dir.join("GateQuest.iconset");
    std::fs::create_dir_all(&iconset)?;
    for (name, png) in icon::iconset() {
        std::fs::write(iconset.join(name), png)?;
    }
    println!("Icons written to {}", dir.display());
    Ok(())
}

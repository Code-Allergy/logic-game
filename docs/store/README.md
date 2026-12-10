# Store pages: checklist

What GateQuest needs to go on a storefront (itch.io first, Steam later),
and where each piece is.

| Piece | Where | State |
|---|---|---|
| Builds for Windows, macOS, Linux and the web | `.github/workflows/release.yml` on a `v1.2.3` tag | Workflow written; first tagged run not yet made |
| Upload to itch.io | `publish-itch` job, [publishing.md](publishing.md) | Needs the `BUTLER_API_KEY` secret and `ITCH_GAME` variable |
| Steam | [publishing.md](publishing.md#steam) | Checklist only |
| Short and long description, tags | [descriptions.md](descriptions.md) | Drafted |
| Capsule, cover, header and banner images | [images.md](images.md) | Sizes and content specified; art not made |
| Screenshots | [images.md](images.md#screenshots), [screenshots/](screenshots/README.md) | 7 draft captures (1920 x 1080), retake before publishing |
| Trailer (optional) | [images.md](images.md#trailer-optional) | Shot list |
| Icon | `src/icon.rs` (drawn in code); `cargo run --example icons -- out/` writes PNGs at 16 to 1024 px, an `.ico` and a macOS `.iconset` | Done |
| Privacy and data | [descriptions.md](descriptions.md#privacy-and-data) | Drafted: no network, no accounts, no telemetry |
| Licences of bundled third-party content | [descriptions.md](descriptions.md#third-party-content) | To confirm before publishing |

## What the game itself does for a store build

- Title menu with Start, Demo map, Theme and Exit (Exit is hidden in the
  web build); Quit in the Library drawer (desktop).
- Settings kept between runs in the player's data folder: UI size, theme,
  sound (volumes, mutes, "Reduce sound") and the window (fullscreen and
  vsync; F11 or Alt+Enter switch fullscreen).
- Saves in the platform's data folder (`%APPDATA%\GateQuest`,
  `~/Library/Application Support/GateQuest`, `~/.local/share/gatequest`),
  and the open workspace is saved on exit.
- Window title "GateQuest" and the game's icon (the Windows executable's
  icon and version from `build.rs`; the macOS bundle's `.icns` from the
  workflow).
- No console window on Windows in release builds.
- Runs without an audio device (the sound is simply off).
- No developer UI in release builds: the world inspector is behind the
  `dev`/`inspector` features and the MCP server behind `mcp`, none of them
  built by the release workflow.
- The version (the tag, without `v`) on the title menu, in the log, the
  Windows file properties and the macOS bundle.

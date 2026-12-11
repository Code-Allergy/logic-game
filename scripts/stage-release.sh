#!/usr/bin/env bash
# Put what a native release ships beside the executable into a folder:
#
#   scripts/stage-release.sh <dest>
#
# - assets/audio: the sound files, the only assets the game reads at run
#   time (fonts, demos and the gallery are compiled in). They are in Git
#   LFS: the checkout must have them (`lfs: true`), which is checked here.
# - assets/workspaces: the built-in console workspaces (nes, gb, riscv and riscv-os; the
#   list is NATIVE_BUILTINS in src/editor/workspace.rs), which the game
#   lists read-only beside the player's (builtin_workspaces_dir).
# - licenses/: THIRD-PARTY.txt (what ships and under which licence) and
#   the fonts' licences (SIL OFL; they are embedded in the executable).
#   With CRATE_LICENSES set (the release workflow), that file too: the
#   Rust crates' licences, from `cargo about generate --fail --locked
#   about.hbs -o CRATE-LICENSES.txt` (about.toml); without it, a note.
#
# The executable itself is copied by the caller (its name and place differ
# per platform; on macOS this folder is the bundle's Contents/Resources).
set -euo pipefail

dest="${1:?usage: stage-release.sh <dest>}"
root="$(cd "$(dirname "$0")/.." && pwd)"

"$root/scripts/check-audio-assets.sh" "$root/assets/audio"

mkdir -p "$dest/assets/workspaces" "$dest/licenses"
cp -R "$root/assets/audio" "$dest/assets/"
for name in nes gb riscv riscv-os; do
    manifest="$root/$name/workspace/manifest.json"
    # A Git LFS pointer, or anything that is not a workspace, never ships.
    start="$(head -c 200 "$manifest")"
    if [[ "$start" != *'"gatequest-workspace"'* ]]; then
        echo "stage-release: $manifest is not a workspace manifest" >&2
        exit 1
    fi
    mkdir -p "$dest/assets/workspaces/$name"
    cp "$manifest" "$dest/assets/workspaces/$name/manifest.json"
done
cp "$root/THIRD-PARTY.txt" "$dest/licenses/"
# NuttX, in the riscv-os workspace's ROM (see THIRD-PARTY.txt).
cp "$root"/riscv-os/nuttx/licenses/NuttX-*.txt "$dest/licenses/"
if [ -n "${CRATE_LICENSES:-}" ]; then
    if [ ! -s "$CRATE_LICENSES" ]; then
        echo "stage-release: no crate licences at $CRATE_LICENSES" >&2
        exit 1
    fi
    cp "$CRATE_LICENSES" "$dest/licenses/CRATE-LICENSES.txt"
else
    echo "stage-release: CRATE_LICENSES not set: the Rust crates' licences are not included" >&2
fi
cp "$root"/assets/fonts/OFL-*.txt "$dest/licenses/"
echo "Staged release files in $dest"

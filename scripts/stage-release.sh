#!/usr/bin/env bash
# Put what a native release ships beside the executable into a folder:
#
#   scripts/stage-release.sh <dest>
#
# - assets/audio: the sound files, the only assets the game reads at run
#   time (fonts, demos and the gallery are compiled in). They are in Git
#   LFS: the checkout must have them (`lfs: true`), which is checked here.
# - licenses/: the fonts' licences (SIL OFL; they are embedded in the
#   executable) and a short notice.
#
# The executable itself is copied by the caller (its name and place differ
# per platform; on macOS this folder is the bundle's Contents/Resources).
set -euo pipefail

dest="${1:?usage: stage-release.sh <dest>}"
root="$(cd "$(dirname "$0")/.." && pwd)"

"$root/scripts/check-audio-assets.sh" "$root/assets/audio"

mkdir -p "$dest/assets" "$dest/licenses"
cp -R "$root/assets/audio" "$dest/assets/"
cp "$root"/assets/fonts/OFL-*.txt "$dest/licenses/"
cat > "$dest/licenses/README.txt" <<'TXT'
GateQuest bundles these fonts, under the SIL Open Font License 1.1:
- Nunito (OFL-Nunito.txt)
- JetBrains Mono (OFL-JetBrainsMono.txt)
TXT
echo "Staged release files in $dest"

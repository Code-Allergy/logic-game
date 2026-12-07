#!/usr/bin/env bash
# Build the sound audition page: a static folder with index.html, each
# sound's .wav and .png, report.md and report.json (docs/audio.md,
# "Auditioning and reviewing sounds").
#
#   scripts/build-sound-site.sh [out-dir]   (default: sound_report/site)
#
# The folder is self-contained (relative links, nothing fetched from
# elsewhere), so it can be opened from disk or served from any path; the
# Pages deploy publishes it as <site>/sounds/. It holds the registered
# sounds as their specs render now and the candidates
# (src/audio/candidates.rs). Prints the folder on its last line.
set -euo pipefail

cd "$(dirname "$0")/.."
out="${1:-sound_report/site}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

# The page and its files; --check fails the build if a committed sound
# file is missing or no longer matches its spec.
cargo run --quiet --example sound_report -- --site "$out" --check >/dev/null
scripts/check-audio-assets.sh "$out" >&2
test -s "$out/index.html"
echo "$out"

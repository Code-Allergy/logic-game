#!/usr/bin/env bash
# Check that every .wav under a folder is a real WAV file, not a Git LFS
# pointer (a checkout made without LFS leaves a small text file in its
# place) and not something else.
#
#   scripts/check-audio-assets.sh [dir]     (default: assets/audio)
#
# The web deploy runs it on the built page (dist/assets/audio and
# dist/sounds), so a pointer can never be published; GitHub Pages serves
# the files in the branch as they are, it does not resolve LFS.
# Exits 1 and names the files when any is not a WAV, or when there is none.
set -euo pipefail

dir="${1:-assets/audio}"
if [ ! -d "$dir" ]; then
    echo "check-audio-assets: no folder $dir" >&2
    exit 1
fi

count=0
bad=0
while IFS= read -r -d '' file; do
    count=$((count + 1))
    # RIFF....WAVE: bytes 0-3 and 8-11.
    riff="$(head -c 4 "$file")"
    wave="$(head -c 12 "$file" | tail -c 4)"
    if [ "$riff" = "RIFF" ] && [ "$wave" = "WAVE" ]; then
        continue
    fi
    bad=$((bad + 1))
    if [ "$(head -c 7 "$file")" = "version" ] && grep -q "git-lfs" "$file"; then
        echo "check-audio-assets: $file is a Git LFS pointer (check out with LFS: git lfs pull)" >&2
    else
        echo "check-audio-assets: $file is not a WAV file" >&2
    fi
done < <(find "$dir" -type f -name '*.wav' -print0 | sort -z)

if [ "$count" -eq 0 ]; then
    echo "check-audio-assets: no .wav files under $dir" >&2
    exit 1
fi
if [ "$bad" -ne 0 ]; then
    echo "check-audio-assets: $bad of $count file(s) under $dir are not audio" >&2
    exit 1
fi
echo "check-audio-assets: $count WAV file(s) under $dir"

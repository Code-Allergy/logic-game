#!/usr/bin/env bash
# Copy the licences every build of the game ships into DEST (the release
# packages' and the web site's licenses/): THIRD-PARTY.txt, the fonts' OFL
# texts, NuttX's LICENSE and NOTICE files (the riscv-os workspace's ROM
# holds NuttX), and, when given, the Rust crates' licences (cargo-about's
# output, as CRATE-LICENSES.txt).
#
#   scripts/copy-licenses.sh DEST [CRATE-LICENSES file]
#
# Then checks that every licenses/ file THIRD-PARTY.txt names is in DEST,
# so a notice that names a file never ships without it. Without the
# crates' file it says so, and does not ask for it.
set -euo pipefail

dest="${1:?usage: copy-licenses.sh DEST [CRATE-LICENSES file]}"
crates="${2:-}"
root="$(cd "$(dirname "$0")/.." && pwd)"

mkdir -p "$dest"
cp "$root/THIRD-PARTY.txt" "$dest/"
cp "$root"/assets/fonts/OFL-*.txt "$dest/"
cp "$root"/riscv-os/nuttx/licenses/NuttX-*.txt "$dest/"
if [ -n "$crates" ]; then
    if [ ! -s "$crates" ]; then
        echo "copy-licenses: no crate licences at $crates" >&2
        exit 1
    fi
    cp "$crates" "$dest/CRATE-LICENSES.txt"
else
    echo "copy-licenses: no crate licences given: the Rust crates' licences are not included" >&2
fi

missing=0
for name in $(grep -o 'licenses/[A-Za-z0-9_.-]*[A-Za-z0-9_-]' "$root/THIRD-PARTY.txt" | sort -u); do
    file="${name#licenses/}"
    if [ "$file" = CRATE-LICENSES.txt ] && [ -z "$crates" ]; then
        continue
    fi
    if [ ! -s "$dest/$file" ]; then
        echo "copy-licenses: THIRD-PARTY.txt names licenses/$file, which is not in $dest" >&2
        missing=1
    fi
done
exit "$missing"

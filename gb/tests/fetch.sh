#!/bin/sh
# Download the test programs into gb/roms/ (ignored by git; none of them
# is committed). Run from the repository root: gb/tests/fetch.sh
#
#   gb/roms/sm83/     SingleStepTests/sm83 (MIT): per-opcode vectors
#   gb/roms/suites/   from the c-sp/game-boy-test-roms v7.0 release bundle:
#     blargg/              Shay Green's test ROMs (no licence stated;
#                          freely distributed)
#     mooneye-test-suite/  Gekkio's mooneye-test-suite (MIT)
#     dmg-acid2/           Matt Currie's dmg-acid2 (MIT)
set -e
mkdir -p gb/roms
cd gb/roms
if [ ! -d sm83/v1 ]; then
  git clone --depth 1 https://github.com/SingleStepTests/sm83 sm83
  rm -rf sm83/.git
fi
if [ ! -d suites/blargg ]; then
  curl -fsSL -o suites.zip \
    https://github.com/c-sp/game-boy-test-roms/releases/download/v7.0/game-boy-test-roms-v7.0.zip
  mkdir -p suites
  (cd suites && unzip -q -o ../suites.zip 'blargg/*' 'dmg-acid2/*' 'mooneye-test-suite/*' README.md)
  rm suites.zip
fi
echo ok

#!/bin/sh
# Fetch or build the ROM images the console scenes (perf/scenes/{nes,gb,riscv,riscv-os}.json)
# load. None is committed; every directory is gitignored. A scene whose
# image is missing is skipped with a note, so this is optional.
#
#   sh perf/roms.sh            from anywhere
#
# NES: nestest (christopherpow/nes-test-roms) and a seeded APU register-script
#      ROM (nes/model/apu_rom.py) in nes/roms/.
# GB:  blargg cpu_instrs 01-special in gb/roms/blargg/ (retrio/gb-test-roms).
# RISC-V: plasma and tune, and riscv-os's echo, built with clang + lld
#         (riscv/sw/build.sh, riscv-os/sw/build.sh).
# Libbet and snake are already inside the committed workspaces.
set -e
cd "$(dirname "$0")/.."
sh nes/tests/fetch_roms.sh other/nestest || echo "perf/roms.sh: nestest not fetched" >&2
[ -s nes/roms/apu_script.nes ] || python3 nes/model/apu_rom.py nes/roms/apu_script.nes --seed 1 --frames 40 \
  || echo "perf/roms.sh: apu_script.nes not built" >&2
mkdir -p gb/roms/blargg
B=https://raw.githubusercontent.com/retrio/gb-test-roms/master
[ -s gb/roms/blargg/cpu_instrs-01-special.gb ] || curl -fsSL -o gb/roms/blargg/cpu_instrs-01-special.gb \
  "$B/cpu_instrs/individual/01-special.gb" || echo "perf/roms.sh: blargg 01-special not fetched" >&2
sh riscv/sw/build.sh plasma tune || echo "perf/roms.sh: riscv programs not built (clang, ld.lld, llvm-objcopy)" >&2
sh riscv-os/sw/build.sh echo || echo "perf/roms.sh: riscv-os echo not built (clang, ld.lld, llvm-objcopy)" >&2

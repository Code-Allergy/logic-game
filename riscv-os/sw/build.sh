#!/bin/sh
# Build the programs of riscv-os/sw/programs into flat ROM images, with the
# `riscv` runtime (riscv/sw/rt: crt0, gq.h, the small libc, the linker
# script) and riscv-os/sw/rt/os.h (CSRs, CLINT, UART).
#
#   riscv-os/sw/build.sh            every program
#   riscv-os/sw/build.sh echo       one
#
# Output: riscv-os/sw/build/<name>.bin, .elf and .lst. Built for RV32IM
# with Zicsr. Needs clang, ld.lld and llvm-objcopy, as riscv/sw/build.sh.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
rt="$here/../../riscv/sw/rt"
out="$here/build"
mkdir -p "$out"
: "${CC:=clang}" "${LD:=ld.lld}" "${OBJCOPY:=llvm-objcopy}" "${OBJDUMP:=llvm-objdump}"
ARCH=rv32im_zicsr
FLAGS="--target=riscv32-unknown-elf -march=$ARCH -mabi=ilp32 -mno-relax -Os -ffreestanding -fno-builtin
  -nostdlib -ffunction-sections -fdata-sections -Wall -Wextra -I$rt -I$here/rt"
for f in crt0.S gq.c libc.c; do
  $CC $FLAGS -c "$rt/$f" -o "$out/rt_${f%.*}.o"
done
build() {
  src="$1"
  name="$(basename "${src%.*}")"
  $CC $FLAGS -c "$src" -o "$out/$name.o"
  $LD -T "$rt/link.ld" --gc-sections -o "$out/$name.elf" \
    "$out/rt_crt0.o" "$out/$name.o" "$out/rt_gq.o" "$out/rt_libc.o"
  $OBJCOPY -O binary "$out/$name.elf" "$out/$name.bin"
  $OBJDUMP -d "$out/$name.elf" > "$out/$name.lst"
  echo "$name.bin: $(wc -c < "$out/$name.bin") bytes"
}
if [ $# -eq 0 ]; then
  for src in "$here"/programs/*.c; do build "$src"; done
else
  for arg in "$@"; do build "$here/programs/$arg.c"; done
fi

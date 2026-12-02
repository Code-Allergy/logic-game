#!/bin/sh
# Build the programs of riscv/sw/programs into flat ROM images.
#
#   riscv/sw/build.sh            every program
#   riscv/sw/build.sh snake      one (programs/snake.c or programs/snake.rs)
#   riscv/sw/build.sh my/game.c  a file of your own
#
# Output: riscv/sw/build/<name>.bin (the ROM from address 0, little-endian
# words), <name>.elf and <name>.lst (a disassembly).
#
# Needs clang, ld.lld and llvm-objcopy (any recent LLVM: `apt install
# clang lld llvm`, `brew install llvm`), and for the .rs programs rustc
# with `rustup target add riscv32i-unknown-none-elf`.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
out="$here/build"
mkdir -p "$out"
: "${CC:=clang}" "${LD:=ld.lld}" "${OBJCOPY:=llvm-objcopy}" "${OBJDUMP:=llvm-objdump}"
ARCH="${ARCH:-rv32i}"
CFLAGS="--target=riscv32-unknown-elf -march=$ARCH -mabi=ilp32 -mno-relax -Os -ffreestanding -fno-builtin \
-nostdlib -ffunction-sections -fdata-sections -Wall -Wextra -I$here/rt"

for f in crt0.S gq.c libc.c; do
  $CC $CFLAGS -c "$here/rt/$f" -o "$out/rt_${f%.*}.o"
done

build() {
  src="$1"
  name="$(basename "${src%.*}")"
  case "$src" in
    *.rs) rustc --edition 2021 --target riscv32i-unknown-none-elf -C opt-level=s -C panic=abort \
            -C relocation-model=static --emit obj -o "$out/$name.o" "$src" ;;
    *) $CC $CFLAGS -c "$src" -o "$out/$name.o" ;;
  esac
  $LD -T "$here/rt/link.ld" --gc-sections -o "$out/$name.elf" \
    "$out/rt_crt0.o" "$out/$name.o" "$out/rt_gq.o" "$out/rt_libc.o"
  $OBJCOPY -O binary "$out/$name.elf" "$out/$name.bin"
  $OBJDUMP -d "$out/$name.elf" > "$out/$name.lst"
  echo "$name.bin: $(wc -c < "$out/$name.bin") bytes"
}

if [ $# -eq 0 ]; then
  for src in "$here"/programs/*.c "$here"/programs/*.rs; do
    [ -e "$src" ] && build "$src"
  done
else
  for arg in "$@"; do
    if [ -e "$arg" ]; then build "$arg"
    elif [ -e "$here/programs/$arg.c" ]; then build "$here/programs/$arg.c"
    else build "$here/programs/$arg.rs"
    fi
  done
fi

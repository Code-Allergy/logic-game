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
# A program is built for RV32I unless its first lines say `arch: rv32im`
# (or ARCH is set in the environment), and then uses the M extension's
# multiply and divide instructions.
#
# Needs clang, ld.lld and llvm-objcopy (any recent LLVM: `apt install
# clang lld llvm`, `brew install llvm`), and for the .rs programs rustc
# with `rustup target add riscv32i-unknown-none-elf`.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
out="$here/build"
mkdir -p "$out"
: "${CC:=clang}" "${LD:=ld.lld}" "${OBJCOPY:=llvm-objcopy}" "${OBJDUMP:=llvm-objdump}"

# Compile the runtime for one architecture into rt_<arch>_*.o.
runtime() {
  for f in crt0.S gq.c libc.c; do
    $CC --target=riscv32-unknown-elf -march=$1 -mabi=ilp32 -mno-relax -Os -ffreestanding -fno-builtin \
      -nostdlib -ffunction-sections -fdata-sections -Wall -Wextra -I"$here/rt" \
      -c "$here/rt/$f" -o "$out/rt_${1}_${f%.*}.o"
  done
}

build() {
  src="$1"
  name="$(basename "${src%.*}")"
  arch="${ARCH:-$(sed -n '1,5s/.*arch: *\(rv32[a-z]*\).*/\1/p' "$src" | head -n 1)}"
  arch="${arch:-rv32i}"
  runtime "$arch"
  case "$src" in
    *.rs) rustc --edition 2021 --target riscv32i-unknown-none-elf -C opt-level=s -C panic=abort \
            -C relocation-model=static --emit obj -o "$out/$name.o" "$src" ;;
    *) $CC --target=riscv32-unknown-elf -march=$arch -mabi=ilp32 -mno-relax -Os -ffreestanding -fno-builtin \
         -nostdlib -ffunction-sections -fdata-sections -Wall -Wextra -I"$here/rt" -c "$src" -o "$out/$name.o" ;;
  esac
  $LD -T "$here/rt/link.ld" --gc-sections -o "$out/$name.elf" \
    "$out/rt_${arch}_crt0.o" "$out/$name.o" "$out/rt_${arch}_gq.o" "$out/rt_${arch}_libc.o"
  $OBJCOPY -O binary "$out/$name.elf" "$out/$name.bin"
  $OBJDUMP -d "$out/$name.elf" > "$out/$name.lst"
  echo "$name.bin ($arch): $(wc -c < "$out/$name.bin") bytes"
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

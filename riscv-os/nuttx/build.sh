#!/bin/sh
# Build NuttX with NSH for the riscv-os computer: the image its program ROM
# holds (riscv-os/nuttx/README.md).
#
#   riscv-os/nuttx/build.sh            the nsh config
#   riscv-os/nuttx/build.sh CONFIG     another of board/configs
#
# Clones apache/nuttx and apache/nuttx-apps at $NUTTX_TAG into
# riscv-os/nuttx/build/ (once), configures them with the chip and board of
# this folder, and builds. Output: riscv-os/nuttx/build/nuttx.elf, .bin (the
# flat ROM image, from address 0) and .lst. Needs riscv64-unknown-elf-gcc
# (with the rv32im multilib), make, kconfig-frontends, genromfs and xxd.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
config="${1:-nsh}"
: "${NUTTX_TAG:=nuttx-12.13.0}"
build="$here/build"
mkdir -p "$build"
for repo in nuttx nuttx-apps; do
  dir="$build/${repo#nuttx-}"
  [ "$repo" = nuttx ] && dir="$build/nuttx"
  if [ ! -d "$dir" ]; then
    git clone -q --depth 1 --branch "$NUTTX_TAG" "https://github.com/apache/$repo.git" "$dir"
  fi
done
cd "$build/nuttx"
# The chip and board directories are given relative to this tree.
[ -f .config ] && make -s distclean >/dev/null 2>&1 || true
./tools/configure.sh -a ../apps "$here/board/configs/$config" >/dev/null
make -s olddefconfig >/dev/null
make -s -j"$(nproc)" >"$build/make.log" 2>&1 || { tail -30 "$build/make.log"; exit 1; }
cp nuttx "$build/nuttx.elf"
riscv64-unknown-elf-objcopy -O binary nuttx "$build/nuttx.bin"
riscv64-unknown-elf-objdump -d nuttx >"$build/nuttx.lst"
riscv64-unknown-elf-size nuttx
ls -l "$build/nuttx.bin" | awk '{print "nuttx.bin: " $5 " bytes"}'

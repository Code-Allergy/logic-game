#!/bin/sh
# Build NuttX with NSH for the riscv-os computer: the image its program ROM
# holds (riscv-os/nuttx/README.md).
#
#   riscv-os/nuttx/build.sh            the nsh config
#   riscv-os/nuttx/build.sh CONFIG     another of board/configs
#
# Clones apache/nuttx and apache/nuttx-apps at NUTTX_TAG into
# riscv-os/nuttx/build/ (once), configures them with the chip and board of
# this folder, and builds. Output: riscv-os/nuttx/build/nuttx.elf, .bin (the
# flat ROM image, from address 0) and .lst.
#
# The build is reproducible: with the tag and the toolchain below, the image
# is byte for byte the one the workspace ships, whose SHA-256 is in
# riscv-os/nuttx/nuttx.sha256 (checked at the end).
set -e
here="$(cd "$(dirname "$0")" && pwd)"
config="${1:-nsh}"
: "${NUTTX_TAG:=nuttx-12.13.0}"
CROSS=riscv64-unknown-elf-
TOOLCHAIN="13.2.0"  # riscv64-unknown-elf-gcc (Ubuntu 24.04's gcc-riscv64-unknown-elf)

missing=""
for tool in git make "${CROSS}gcc" "${CROSS}objcopy" "${CROSS}objdump" "${CROSS}size" kconfig-conf genromfs xxd; do
  command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
done
if [ -n "$missing" ]; then
  echo "build.sh: missing:$missing" >&2
  echo "  on Ubuntu: apt-get install gcc-riscv64-unknown-elf kconfig-frontends genromfs xxd make git" >&2
  exit 1
fi
# (macOS has neither sha256sum nor nproc, and its sed -i takes an argument.)
if command -v sha256sum >/dev/null 2>&1; then sha256() { sha256sum "$1" | cut -d' ' -f1; }
else sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }; fi
jobs="$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
version="$("${CROSS}gcc" -dumpversion)"
[ "$version" = "$TOOLCHAIN" ] || \
  echo "build.sh: ${CROSS}gcc is $version, not $TOOLCHAIN: the image will differ from the shipped one" >&2

build="$here/build"
mkdir -p "$build"
[ -d "$build/nuttx" ] || git clone -q --depth 1 --branch "$NUTTX_TAG" https://github.com/apache/nuttx.git "$build/nuttx"
[ -d "$build/apps" ] || git clone -q --depth 1 --branch "$NUTTX_TAG" https://github.com/apache/nuttx-apps.git "$build/apps"
# Our demo programs (nuttx/apps/gq) join the apps' games.
rm -rf "$build/apps/games/gq"
cp -R "$here/apps/gq" "$build/apps/games/gq"
rm -f "$build/apps/games/Kconfig"  # NuttX writes it again with gq in it
cd "$build/nuttx"
# The chip and board directories are given relative to this tree.
[ -f .config ] && make -s distclean >/dev/null 2>&1 || true
./tools/configure.sh -a ../apps "$here/board/configs/$config" >/dev/null
make -s olddefconfig >/dev/null
# Its name, not where this checkout is (the image keeps it).
sed "s|^CONFIG_BASE_DEFCONFIG=.*|CONFIG_BASE_DEFCONFIG=\"riscv-os:$config\"|" .config >.config.new
mv .config.new .config
make -s -j"$jobs" >"$build/make.log" 2>&1 || { tail -30 "$build/make.log"; exit 1; }
cp nuttx "$build/nuttx.elf"
"${CROSS}objcopy" -O binary nuttx "$build/nuttx.bin"
"${CROSS}objdump" -d nuttx >"$build/nuttx.lst"
"${CROSS}size" nuttx
sum="$(sha256 "$build/nuttx.bin")"
echo "nuttx.bin: $(wc -c <"$build/nuttx.bin") bytes, sha256 $sum"
# The licence files that ship with the image are the tag's.
for f in nuttx/LICENSE:NuttX-LICENSE.txt nuttx/NOTICE:NuttX-NOTICE.txt apps/NOTICE:NuttX-apps-NOTICE.txt; do
  cmp -s "$build/${f%%:*}" "$here/licenses/${f#*:}" || \
    echo "build.sh: riscv-os/nuttx/licenses/${f#*:} is not $NUTTX_TAG's ${f%%:*}" >&2
done
if [ "$config" = nsh ] && [ -f "$here/nuttx.sha256" ]; then
  if [ "$sum" = "$(cat "$here/nuttx.sha256")" ]; then
    echo "the same image as the shipped one"
  else
    echo "build.sh: not the shipped image (riscv-os/nuttx/nuttx.sha256)" >&2
  fi
fi

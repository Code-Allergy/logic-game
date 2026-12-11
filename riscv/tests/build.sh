#!/bin/sh
# Fetch the official riscv-tests (BSD 3-clause; not kept in this
# repository) and build the rv32ui programs for the `riscv` computer.
#
#   riscv/tests/build.sh          rv32ui
#   riscv/tests/build.sh rv32um   another set
#
# Output: riscv/tests/build/<set>-<test>.bin and one suite config per
# test, riscv/tests/build/<set>-<test>.json (riscv/tests/README.md).
set -e
here="$(cd "$(dirname "$0")" && pwd)"
src="$here/riscv-tests"
out="$here/build"
set_name="${1:-rv32ui}"
COMMIT=fbf2e99730936310d54ed356467d2178d05d3328
if [ ! -d "$src/isa" ]; then
  git clone -q https://github.com/riscv-software-src/riscv-tests.git "$src"
  git -C "$src" checkout -q "$COMMIT"
fi
mkdir -p "$out"
case "$set_name" in
  rv32um) ARCH=rv32im ;;
  *) ARCH=rv32i ;;
esac
# Not built: fence_i modifies its own code (Zifencei), ma_data reads and
# writes across word boundaries; neither is part of RV32I without traps.
for s in "$src/isa/$set_name"/*.S; do
  t="$(basename "$s" .S)"
  case "$t" in fence_i|ma_data) continue ;; esac
  clang --target=riscv32-unknown-elf -march=$ARCH -mabi=ilp32 -mno-relax -nostdlib \
    -I"$here/env" -I"$src/isa/macros/scalar" -c "$s" -o "$out/$set_name-$t.o"
  ld.lld -T "$here/../sw/rt/link.ld" -o "$out/$set_name-$t.elf" "$out/$set_name-$t.o"
  llvm-objcopy -O binary "$out/$set_name-$t.elf" "$out/$set_name-$t.bin"
  cat > "$out/$set_name-$t.json" <<EOF
{
  "kind": "klaus",
  "signals": {"ready": "program.ready", "busy": "cpu/mul_div.busy"},
  "registers": {"pc": "cpu/pc"},
  "boundary": "ready == 1 && busy == 0",
  "timing": {"ticks_per_cycle": 1, "sample": 0},
  "pc": "pc",
  "success": 8,
  "max_cycles": 200000,
  "start": [{"load": {"part": "program/rom", "file": "$set_name-$t.bin"}}]
}
EOF
done
# Co-simulation: the reference model's PC trace of whole programs
# (riscv/sw/build.sh builds them), which the circuit must follow
# instruction for instruction.
if [ "$set_name" = rv32ui ]; then
  for p in selftest hello hello_rs mtest primes; do
    [ -e "$here/../sw/build/$p.bin" ] || continue
    cp "$here/../sw/build/$p.bin" "$out/cosim-$p.bin"
    python3 "$here/../model/rv32.py" "$out/cosim-$p.bin" --trace "$out/cosim-$p.log" > /dev/null
    cat > "$out/cosim-$p.json" <<EOF
{
  "kind": "nestest",
  "signals": {"ready": "program.ready", "busy": "cpu/mul_div.busy"},
  "registers": {"pc": "cpu/pc"},
  "boundary": "ready == 1 && busy == 0",
  "timing": {"ticks_per_cycle": 1, "sample": 0},
  "log": "cosim-$p.log",
  "record": ["pc"],
  "compare": {"columns": ["pc"], "radix": 16, "context": 8},
  "max_cycles": 2000000,
  "start": [{"load": {"part": "program/rom", "file": "cosim-$p.bin"}}]
}
EOF
  done
fi
echo "built $(ls "$out"/$set_name-*.bin | wc -l) $set_name tests"

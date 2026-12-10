#!/bin/sh
# Fetch the official riscv-tests (BSD 3-clause; not kept in this
# repository) and build them for the `riscv-os` computer with the
# environment in env/ (riscv-os/tests/README.md).
#
#   riscv-os/tests/build.sh                 rv32ui, rv32um, rv32mi and hand
#   riscv-os/tests/build.sh rv32mi          one set
#
# `hand` is ours: riscv-os/tests/hand/*.S, the interrupts and the illegal
# instructions the riscv-tests do not cover on a machine without S-mode.
#
# Output, in riscv-os/tests/build/: <set>-<test>.bin, and for each test a
# suite config <set>-<test>.json; each test is also run on the reference
# model (riscv-os/model/rv32os.py), which must pass it.
set -e
here="$(cd "$(dirname "$0")" && pwd)"
src="$here/riscv-tests"
out="$here/build"
COMMIT=fbf2e99730936310d54ed356467d2178d05d3328
if [ ! -d "$src/isa" ]; then
  git clone -q https://github.com/riscv-software-src/riscv-tests.git "$src"
  git -C "$src" checkout -q "$COMMIT"
fi
# encoding.h comes from the environment submodule.
[ -f "$src/env/encoding.h" ] || git -C "$src" submodule update --init -q env
mkdir -p "$out"
sets="${*:-rv32ui rv32um rv32mi hand}"
for set_name in $sets; do
  case "$set_name" in
    rv32um|hand) ARCH=rv32im_zicsr_zifencei ;;
    *) ARCH=rv32i_zicsr_zifencei ;;
  esac
  dir="$src/isa/$set_name"
  [ "$set_name" = hand ] && dir="$here/hand"
  for s in "$dir"/*.S; do
    t="$(basename "$s" .S)"
    # Not built:
    # - fence_i rewrites its own code, and the code is in a ROM;
    # - ma_data reads and writes across word boundaries, which this
    #   machine traps (as rv32mi's *-misaligned and ma_addr check);
    # - pmpaddr needs PMP, and breakpoint the debug triggers: neither
    #   exists here (their CSRs are illegal instructions).
    case "$set_name-$t" in rv32ui-fence_i|rv32ui-ma_data|rv32mi-pmpaddr|rv32mi-breakpoint) continue ;; esac
    clang --target=riscv32-unknown-elf -march=$ARCH -mabi=ilp32 -mno-relax -nostdlib \
      -I"$here/env" -I"$src/env" -I"$src/isa/macros/scalar" -c "$s" -o "$out/$set_name-$t.o"
    ld.lld -T "$here/env/link.ld" -o "$out/$set_name-$t.elf" "$out/$set_name-$t.o"
    llvm-objcopy -O binary "$out/$set_name-$t.elf" "$out/$set_name-$t.bin"
    # A test whose first line says `# irq: TICK:LEVEL,...` needs the external
    # interrupt line driven: the model does it; the suite runner cannot, so
    # it gets no suite config (the workspace's stored tests run it).
    irq="$(sed -n '1s/^# irq: *//p' "$s")"
    result="$(python3 "$here/../model/rv32os.py" "$out/$set_name-$t.bin" --max 300000 ${irq:+--irq "$irq"} | tail -1)"
    case "$result" in
      *"stopped at pc=00000008"*) ;;
      *) echo "model fails $set_name-$t: $result"; exit 1 ;;
    esac
    [ -n "$irq" ] && continue
    cat > "$out/$set_name-$t.json" <<EOF
{
  "kind": "klaus",
  "signals": {"ready": "program.ready", "busy": "cpu/mul_div.busy"},
  "registers": {"pc": "cpu/pc"},
  "boundary": "ready == 1 && busy == 0",
  "timing": {"ticks_per_cycle": 1, "sample": 0},
  "pc": "pc",
  "success": 8,
  "max_cycles": 300000,
  "start": [{"load": {"part": "program/rom", "file": "$set_name-$t.bin"}}]
}
EOF
  done
  # Co-simulation of the sets with traps: the model's PC at the end of every
  # instruction (or the trap it takes), which the circuit must follow.
  case "$set_name" in rv32mi|hand)
    for b in "$out"/$set_name-*.bin; do
      t="$(basename "$b" .bin)"
      [ -e "$out/$t.json" ] || continue
      python3 "$here/../model/rv32os.py" "$b" --max 300000 --trace "$out/cosim-$t.log" > /dev/null
      cat > "$out/cosim-$t.json" <<EOF
{
  "kind": "nestest",
  "signals": {"ready": "program.ready", "busy": "cpu/mul_div.busy"},
  "registers": {"pc": "cpu/pc"},
  "boundary": "ready == 1 && busy == 0",
  "timing": {"ticks_per_cycle": 1, "sample": 0},
  "log": "cosim-$t.log",
  "record": ["pc"],
  "compare": {"columns": ["pc"], "radix": 16, "context": 8},
  "max_cycles": 300000,
  "start": [{"load": {"part": "program/rom", "file": "$t.bin"}}]
}
EOF
    done ;;
  esac
  echo "built $(ls "$out"/$set_name-*.bin | wc -l) $set_name tests (all pass on the model)"
done

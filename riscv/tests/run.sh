#!/bin/sh
# Run every built suite (riscv/tests/build.sh: the ISA tests and the
# co-simulation traces) on the committed
# workspace through the native suite runner (docs/suite-runner.md).
#
#   riscv/tests/run.sh [workspace] [-- options of nes_suite]
#
# Prints one line per test and the count; exits 1 if any failed. Reports
# go to riscv/tests/build/<test>.report/. Set NES_SUITE to a built
# `nes_suite` example to skip `cargo run`.
here="$(cd "$(dirname "$0")" && pwd)"
ws="${1:-$here/../workspace}"
[ $# -gt 0 ] && shift
[ "$1" = "--" ] && shift
ls "$here"/build/*.json >/dev/null 2>&1 || { echo "no tests built: run riscv/tests/build.sh"; exit 2; }
pass=0
total=0
failed=""
for cfg in "$here"/build/*.json; do
  name="$(basename "$cfg" .json)"
  total=$((total + 1))
  if [ -n "$NES_SUITE" ]; then
    line="$("$NES_SUITE" "$ws" "$cfg" "$@" 2>&1 | head -1)"
  else
    line="$(cd "$here/../.." && cargo run -q --release --example nes_suite -- "$ws" "$cfg" "$@" 2>&1 | head -1)"
  fi
  case "$line" in
    *PASSED*) pass=$((pass + 1)) ;;
    *) failed="$failed $name" ;;
  esac
  echo "$name: $line"
done
# The games, played on the reference model (riscv/tests/games.py).
total=$((total + 1))
if python3 "$here/games.py"; then pass=$((pass + 1)); else failed="$failed games"; fi
echo "$pass of $total suites passed"
[ -z "$failed" ] || { echo "failed:$failed"; exit 1; }

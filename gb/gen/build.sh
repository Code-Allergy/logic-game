#!/bin/sh
# Build the `gb` workspace from scratch through the MCP server: import the
# Verilog, add the chips made of primitives and the root, run the stored
# tests, save. The server works in the generator's own data folder,
# gb/build/data (ignored by git), whatever GATEQUEST_DATA_DIR says: the
# build starts by deleting the workspace it made last time, and that must
# never be one of the player's. The result is
# gb/build/data/workspaces/gb/manifest.json.
# Needs: yosys on PATH, and the server built
#   cargo build --release --features mcp --bin gatequest-mcp
# Run from the repository root: gb/gen/build.sh
set -e
export PYTHONDONTWRITEBYTECODE=1
export GATEQUEST_DATA_DIR="$PWD/gb/build/data"
mkdir -p gb/build/tmp "$GATEQUEST_DATA_DIR"
# `workspace new` does not replace a saved workspace.
rm -rf "$GATEQUEST_DATA_DIR/workspaces/gb"
cat gb/rtl/sm83.v gb/rtl/apu.v gb/rtl/gb.v > gb/build/gameboy.v
python3 gb/gen/console.py > gb/build/console.json
cat > gb/build/calls.json <<JSON
[
 ["workspace", {"action": "new", "name": "gb", "discard": true}],
 ["import_rtl", {"file": "gb/build/gameboy.v", "top": "gameboy", "into": "open"}],
 ["import_rtl", {"file": "gb/rtl/mbc.v", "top": "gb_mbc1", "into": "open"}],
 ["import_rtl", {"file": "gb/rtl/mbc.v", "top": "gb_mbc3", "into": "open"}],
 ["import_rtl", {"file": "gb/rtl/mbc.v", "top": "gb_mbc5", "into": "open"}],
 ["edit", {"file": "gb/build/console.json"}],
 ["view", {"what": "diagnostics"}],
 ["test", {}],
 ["workspace", {"action": "save"}]
]
JSON
# yowasp's Yosys cannot write to /tmp: keep the server's netlist here.
# The log goes to a file first: a pipe would hide the client's exit status.
status=0
TMPDIR="$PWD/gb/build/tmp" python3 gb/gen/mcp.py gb/build/calls.json > gb/build/build.log 2>&1 || status=$?
grep -v -E '^(unconnected inputs|advice:|warning: .*(global tick|x/z bit))' gb/build/build.log || true
if [ "$status" -ne 0 ]; then
  echo "gb/gen/build.sh: the build FAILED (a tool call above reported an error); nothing was saved" >&2
  exit "$status"
fi
test -f "$GATEQUEST_DATA_DIR/workspaces/gb/manifest.json"

#!/bin/sh
# Build the `gb` workspace from scratch into $GATEQUEST_DATA_DIR (default
# .gatequest) through the MCP server: import the Verilog, add the chips
# made of primitives and the root, run the stored tests, save.
# Needs: yosys on PATH, and the server built
#   cargo build --release --features mcp --bin gatequest-mcp
# Run from the repository root: gb/gen/build.sh
set -e
export PYTHONDONTWRITEBYTECODE=1
mkdir -p gb/build
# `workspace new` does not replace a saved workspace.
rm -rf "${GATEQUEST_DATA_DIR:-.gatequest}/workspaces/gb"
cat gb/rtl/sm83.v gb/rtl/gb.v > gb/build/gameboy.v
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
 ["workspace", {"action": "save"}]
]
JSON
# yowasp's Yosys cannot write to /tmp: keep the server's netlist here.
mkdir -p gb/build/tmp
TMPDIR="$PWD/gb/build/tmp" python3 gb/gen/mcp.py gb/build/calls.json \
  | grep -v -E '^(unconnected inputs|advice:|warning: .*(global tick|x/z bit))' 

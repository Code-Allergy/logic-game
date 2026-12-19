#!/usr/bin/env python3
"""A minimal MCP client for `gatequest-mcp` (stdio, newline-delimited
JSON-RPC), so the workspace can be built from a shell.

    python3 gb/gen/mcp.py calls.json          # a list of [tool, arguments]
    python3 gb/gen/mcp.py - <<< '[["workspace", {"action": "list"}]]'

Environment: `GATEQUEST_MCP` (the server binary; default
`$CARGO_TARGET_DIR/release/gatequest-mcp`, else `target/release/...`),
`GATEQUEST_DATA_DIR` (default `.gatequest`). Every call's text is printed;
the first tool error stops the run with exit code 1.
"""

import json
import os
import subprocess
import sys


class Server:
    def __init__(self):
        target = os.environ.get("CARGO_TARGET_DIR", "target")
        exe = os.environ.get("GATEQUEST_MCP", os.path.join(target, "release", "gatequest-mcp"))
        env = dict(os.environ)
        env.setdefault("GATEQUEST_DATA_DIR", ".gatequest")
        self.p = subprocess.Popen([exe], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env)
        self.n = 0
        self.rpc("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                                "clientInfo": {"name": "gb-build", "version": "1"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, msg):
        self.p.stdin.write((json.dumps(msg) + "\n").encode())
        self.p.stdin.flush()

    def rpc(self, method, params):
        self.n += 1
        self.send({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params})
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise SystemExit("the server closed its output")
            msg = json.loads(line)
            if msg.get("id") == self.n:
                if "error" in msg:
                    raise SystemExit(f"{method}: {msg['error']}")
                return msg["result"]

    def call(self, tool, args):
        """Returns (text, is_error)."""
        r = self.rpc("tools/call", {"name": tool, "arguments": args})
        text = "\n".join(c.get("text", "") for c in r.get("content", []))
        return text, bool(r.get("isError"))

    def close(self):
        self.p.stdin.close()
        self.p.wait()


def run(calls, quiet=False):
    s = Server()
    ok = True
    for tool, args in calls:
        text, err = s.call(tool, args)
        if not quiet or err:
            print(f"== {tool} {json.dumps(args)[:100]}\n{text}")
        if err:
            ok = False
            break
    s.close()
    return ok


if __name__ == "__main__":
    src = sys.stdin if sys.argv[1] == "-" else open(sys.argv[1])
    sys.exit(0 if run(json.load(src)) else 1)

"""A minimal client of the gatequest MCP server (docs/mcp-server.md): it
starts `gatequest-mcp` and calls its tools over stdio.

    with Server() as gq:
        print(gq.call("workspace", action="new", name="riscv"))

The server binary is `$GATEQUEST_MCP`, else the release or debug build in
`$CARGO_TARGET_DIR` (or `target/`). Build it first:

    cargo build --release -p gate_quest --features mcp --bin gatequest-mcp

Workspaces go in the `data_dir` given to `Server`, else in
`$GATEQUEST_DATA_DIR` (default `.gatequest` at the repository root, which
git ignores). A script that deletes or overwrites workspaces must give a
folder of its own, as riscv/gen/build.py does.
"""

import json
import os
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


class ToolError(Exception):
    pass


def binary():
    if os.environ.get("GATEQUEST_MCP"):
        return os.environ["GATEQUEST_MCP"]
    target = os.environ.get("CARGO_TARGET_DIR", os.path.join(ROOT, "target"))
    for profile in ("release", "debug"):
        path = os.path.join(target, profile, "gatequest-mcp")
        if os.path.exists(path):
            return path
    raise SystemExit("gatequest-mcp is not built: cargo build --release -p gate_quest "
                     "--features mcp --bin gatequest-mcp")


class Server:
    def __init__(self, data_dir=None):
        env = dict(os.environ)
        env["GATEQUEST_DATA_DIR"] = data_dir or env.get("GATEQUEST_DATA_DIR") or os.path.join(ROOT, ".gatequest")
        self.data_dir = env["GATEQUEST_DATA_DIR"]
        self.proc = subprocess.Popen([binary()], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.DEVNULL, env=env, cwd=ROOT, text=True)
        self.next_id = 0
        self._request("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                                     "clientInfo": {"name": "riscv-gen", "version": "1"}})
        self._send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def _send(self, message):
        self.proc.stdin.write(json.dumps(message) + "\n")
        self.proc.stdin.flush()

    def _request(self, method, params):
        self.next_id += 1
        self._send({"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params})
        while True:
            line = self.proc.stdout.readline()
            if not line:
                raise SystemExit("gatequest-mcp closed the connection")
            reply = json.loads(line)
            if reply.get("id") == self.next_id:
                if "error" in reply:
                    raise ToolError(json.dumps(reply["error"]))
                return reply["result"]

    def call(self, tool, **arguments):
        """Call a tool; returns its text. A tool error raises ToolError."""
        result = self._request("tools/call", {"name": tool, "arguments": arguments})
        text = "\n".join(c.get("text", "") for c in result.get("content", []))
        if result.get("isError"):
            raise ToolError(text)
        return text

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.proc.stdin.close()
        self.proc.wait(timeout=30)

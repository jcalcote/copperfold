#!/usr/bin/env python3
"""Compare a desktop-generated output set with CLI and stdio MCP in its live session."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

EDA = Path(__file__).resolve().parents[1] / "target/debug/copperfold"


def compare(project, desktop):
    manifest = json.loads((desktop / "output_manifest.json").read_bytes())
    revision = manifest["project_revision"]
    names = {f["path"] for f in manifest["files"]} | {"output_manifest.json"}
    with tempfile.TemporaryDirectory(prefix="eda-adapter-check-") as folder:
        cli, mcp = (Path(folder) / name for name in ("cli", "mcp"))
        response = json.loads(subprocess.check_output([EDA, "cli", project, "export", cli]))
        assert response["error_code"] is None and response["project_revision"] == revision, response
        messages = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18",
             "capabilities": {}, "clientInfo": {"name": "cam-verifier", "version": "1"}}},
            {"method": "notifications/initialized"},
            {"id": 2, "method": "tools/call", "params": {"name": "eda.outputs_generate",
             "arguments": {"expected_revision": revision, "destination": str(mcp)}}},
        ]
        data = "".join(json.dumps({"jsonrpc": "2.0", **msg}) + "\n" for msg in messages)
        log = subprocess.run([EDA, "mcp", project], input=data, text=True, capture_output=True,
                             check=True, timeout=30)
        answer = next(reply for line in log.stdout.splitlines()
                      if (reply := json.loads(line)).get("id") == 2)
        result = answer["result"]["structuredContent"]
        assert result["error_code"] is None and result["project_revision"] == revision, result
        baseline = {}
        for output in (desktop, cli, mcp):
            assert {p.name for p in output.iterdir()} == names, output
            hashes = {n: hashlib.sha256((output / n).read_bytes()).hexdigest() for n in names}
            for item in manifest["files"]:
                assert hashes[item["path"]] == item["sha256"]
            if baseline:
                assert hashes == baseline, output
            baseline = hashes
        print(f"{len(names)} identical files across desktop, CLI and MCP; "
              f"revision {revision}; manifest SHA-256 {baseline['output_manifest.json']}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("desktop_output", type=Path)
    args = parser.parse_args()
    compare(args.project.resolve(), args.desktop_output.resolve())

#!/usr/bin/env python3
"""Compare a desktop-generated output set with CLI and stdio MCP in its live session."""
import argparse
import hashlib
import json
from pathlib import Path
import re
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
        def normalized(data):
            # A rerun gets a new revision subdirectory. All other fields must match.
            if "container" not in data:
                return data
            container = data["container"]
            directory = Path(container["directory"])
            if re.fullmatch(rf"revision-{revision['sequence']}-[1-9][0-9]*", directory.name):
                directory = directory.parent
            return {**data, "container": {**container, "directory": str(directory)}}

        def published(root, reply):
            directory = Path(reply["result"].get("container", {}).get("directory", ""))
            assert not directory.is_absolute() and ".." not in directory.parts, directory
            path = root / directory
            assert path.resolve().is_relative_to(root.resolve()), path
            return path

        for output in (desktop, published(cli, response), published(mcp, result)):
            assert {p.name for p in output.iterdir()} == names, output
            raw = (output / "output_manifest.json").read_bytes()
            current = json.loads(raw)
            assert normalized(manifest) == normalized(current), output
            if manifest.get("container", {}).get("directory") == current.get("container", {}).get("directory"):
                assert raw == (desktop / "output_manifest.json").read_bytes(), output
            for item in current["files"]:
                data = (output / item["path"]).read_bytes()
                assert len(data) == item["size"], item
                assert hashlib.sha256(data).hexdigest() == item["sha256"], item
        print(f"{len(manifest['files'])} identical outputs and matching manifests across "
              f"desktop, CLI and MCP at revision {revision}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("desktop_output", type=Path)
    args = parser.parse_args()
    compare(args.project.resolve(), args.desktop_output.resolve())

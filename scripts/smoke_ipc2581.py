"""Check direct CLI and stdio MCP exchange against the same live project owner."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
binary = root / "target/debug" / ("copperfold.exe" if os.name == "nt" else "copperfold")


def check(folder, process):
    def request(method, params, notification=False):
        message = dict(jsonrpc="2.0", method=method, params=params)
        if not notification:
            message["id"] = 1
        process.stdin.write(json.dumps(message) + "\n")
        process.stdin.flush()
        if not notification:
            return json.loads(process.stdout.readline())["result"]

    request("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                               clientInfo=dict(name="exchange", version="1")))
    request("notifications/initialized", {}, True)

    def call(name, **args):
        return request("tools/call", dict(name=name, arguments=args))["structuredContent"]

    revision = call("eda.project_get")["project_revision"]
    relative = request("tools/call", dict(name="eda.ipc2581", arguments=dict(
        expected_revision=revision, destination="relative.cvg", units="mm", precision=6)))
    assert relative["isError"] and not (folder.parent / "relative.cvg").exists()
    stale = dict(revision, sequence=revision["sequence"] + 1)
    cli_file, mcp_file = folder / "cli.cvg", folder / "mcp.cvg"
    for rev, precision, error in [(stale, 6, "StaleRevision"), (revision, 7, "OutputFailed"),
                                  (revision, 6, None)]:
        result = call("eda.ipc2581", expected_revision=rev, destination=str(mcp_file),
                      units="mm", precision=precision)
        assert result["project_revision"] == revision and result["error_code"] == error, result
        cli = subprocess.run([binary, "cli", folder / "power_io.edaproj", "ipc2581", cli_file.name,
                              "mm", str(precision), json.dumps(rev)], cwd=folder, capture_output=True, check=False)
        response = json.loads(cli.stdout)
        assert response["project_revision"] == revision and response["error_code"] == error
        assert (cli.returncode == 0) == (error is None)
        if error:
            assert not cli_file.exists() and not mcp_file.exists()
    assert result["result"]["coincident_drills"] == 2
    assert Path(response["result"]["path"]) == cli_file
    assert not (folder.parent / cli_file.name).exists()
    assert cli_file.read_bytes() == mcp_file.read_bytes()
    print("IPC-2581 CLI and MCP agree on revision, errors and bytes")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "board"
        shutil.copytree(root / "fixtures/power_io_routed", copy)
        with subprocess.Popen([binary, "mcp", copy / "power_io.edaproj"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, cwd=copy.parent, encoding="utf-8") as owner:
            try:
                check(copy, owner)
            finally:
                owner.stdin.close()

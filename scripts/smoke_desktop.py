#!/usr/bin/env python3
"""Start a real desktop owner, attach from a second process, save and reopen."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
EDA = ROOT / "target/debug" / ("copperfold.exe" if os.name == "nt" else "copperfold")


def visible_session(project):
    messages = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18",
         "capabilities": {}, "clientInfo": {"name": "desktop-smoke", "version": "1"}}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/call", "params": {"name": "eda.project_open", "arguments": {}}},
    ]
    request = "".join(json.dumps({"jsonrpc": "2.0", **m}) + "\n" for m in messages)
    result = subprocess.run([EDA, "mcp", project, "attach"], input=request, capture_output=True,
                            timeout=10, text=True)
    if result.returncode:
        return None
    reply = next(m for line in result.stdout.splitlines() if (m := json.loads(line)).get("id") == 2)
    session = reply["result"]["structuredContent"]
    assert session["mode"] == "visible", session
    return session["session_id"]


def cli(project, action):
    reply = json.loads(subprocess.check_output([EDA, "cli", project, action], timeout=15))
    assert reply["error_code"] is None, reply
    return reply


def main():
    with tempfile.TemporaryDirectory(prefix="eda-desktop-") as directory:
        folder = Path(directory)
        for document in (ROOT / "fixtures/power_io_routed").glob("*.eda*"):
            if document.is_file():
                shutil.copy2(document, folder)
        project = folder / "power_io.edaproj"
        with (folder / "desktop.log").open("w+") as log:
            desktop = subprocess.Popen([EDA, "desktop", project], stdout=log, stderr=log)
            try:
                deadline = time.monotonic() + 30
                while desktop.poll() is None and time.monotonic() < deadline:
                    session = visible_session(project)
                    if session:
                        break
                    time.sleep(0.2)
                else:
                    log.seek(0)
                    raise RuntimeError(f"Desktop failed to start: {log.read()}")
                checked = cli(project, "drc")
                assert checked["project_revision"]["session_id"] == session
                assert checked["result"] == [], checked
                assert cli(project, "save")["project_revision"]["session_id"] == session
                assert desktop.poll() is None
            finally:
                if desktop.poll() is None:
                    desktop.terminate()
                desktop.wait(timeout=10)
        if os.name == "posix":
            # Reproduce an exiting owner whose lock outlives its local listener.
            import fcntl
            with (folder / ".eda/owner.lock").open("r+b") as retiring, (folder / "restart.log").open("w+") as log:
                fcntl.flock(retiring, fcntl.LOCK_EX)
                successor = subprocess.Popen([EDA, "desktop", project], stdout=log, stderr=log)
                try:
                    time.sleep(.2)
                    fcntl.flock(retiring, fcntl.LOCK_UN)
                    deadline = time.monotonic() + 15
                    while time.monotonic() < deadline and successor.poll() is None:
                        replacement = visible_session(project)
                        if replacement and replacement != session:
                            break
                        time.sleep(.1)
                    else:
                        log.seek(0)
                        raise RuntimeError(f"Replacement visible owner failed: {log.read()}")
                    assert cli(project, "drc")["project_revision"]["session_id"] == replacement
                finally:
                    if successor.poll() is None:
                        successor.terminate()
                    successor.wait(timeout=10)
        assert cli(project, "project")["project_revision"]["session_id"] != session
        print("Visible desktop session, native IPC, clean routed DRC, save and fresh reopen passed")


if __name__ == "__main__":
    main()

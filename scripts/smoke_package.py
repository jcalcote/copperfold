#!/usr/bin/env python3
"""Check the checksum, executable and example designs in an extracted native package."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def verify(archive):
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    assert archive.with_name(archive.name + ".sha256").read_text().strip() == f"{digest}  {archive.name}"
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        shutil.unpack_archive(archive, folder)
        exe, = [p for p in folder.rglob("*") if p.name in ("copperfold", "copperfold.exe") and p.is_file()]
        assert hashlib.sha256(exe.read_bytes()).hexdigest() in (folder / "BUILD.txt").read_text()
        for design in ("Power IO/power_io.edaproj", "Catalog Power IO/design.edaproj"):
            for action in ("erc", "drc", "save", "eco"):
                raw = subprocess.check_output([exe, "cli", design, action], cwd=folder, timeout=45)
                reply = json.loads(raw)
                assert reply["error_code"] is None, reply
                if action in ("erc", "drc"):
                    assert reply["result"] == [], (design, action, reply)
                if action == "eco":
                    assert reply["result"]["rows"] == [], (design, reply)
    print("Both packaged designs passed ERC, DRC, save and reopen with an empty ECO.")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))

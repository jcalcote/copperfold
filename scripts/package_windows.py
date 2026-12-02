#!/usr/bin/env python3
"""Package the local x64 Windows release and a writable routed Power IO fixture."""
import argparse
import hashlib
import pathlib
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
LAUNCH = """@echo off
"%~dp0copperfold.exe" desktop "%~dp0Power IO\\power_io.edaproj"
if errorlevel 1 pause
"""
README = """Copperfold Windows x64 desktop preview

Extract the entire ZIP into a writable folder. Open Catalog Power IO.cmd launches the
new catalog board with its embedded LED, headers and resistor. Open Power IO.cmd
launches the original routed example.
The example opens on its schematic sheet. Click power_io.edapcb to see the routed
board. In the PCB editor, Ctrl+W starts interactive routing and Esc cancels it.
To reopen the project, use the same launcher. Your edits are saved in Power IO.

The executable also supports CLI and stdio MCP. For example, in PowerShell in
the extracted folder, run .\\copperfold.exe cli ".\\Power IO\\power_io.edaproj" drc
The supplied routed fixture starts with zero design-rule findings.
"""


def package(executable, destination):
    with executable.open("rb") as source:
        assert source.read(2) == b"MZ"
        source.seek(0x3c)
        header = int.from_bytes(source.read(4), "little")
        source.seek(header)
        if source.read(6) != b"PE\0\0\x64\x86":
            raise ValueError("expected an x86-64 Windows PE executable")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(destination, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.write(executable, "copperfold.exe")
        for path in sorted((ROOT / "fixtures/power_io_routed").glob("*.eda*")):
            if path.is_file():
                archive.write(path, f"Power IO/{path.name}")
        for path in sorted((ROOT / "fixtures/catalog_power_io").glob("*.eda*")):
            archive.write(path, f"Catalog Power IO/{path.name}")
        catalog_launch = LAUNCH.replace("Power IO", "Catalog Power IO").replace("power_io.edaproj", "design.edaproj")
        archive.writestr("Open Catalog Power IO.cmd", catalog_launch.replace("\n", "\r\n"))
        archive.writestr("Open Power IO.cmd", LAUNCH.replace("\n", "\r\n"))
        archive.writestr("README.txt", README.replace("\n", "\r\n"))
    with zipfile.ZipFile(destination) as archive:
        assert archive.testzip() is None
        assert archive.read("copperfold.exe") == executable.read_bytes()
    print(f"{hashlib.sha256(destination.read_bytes()).hexdigest()}  {destination}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=pathlib.Path)
    parser.add_argument("destination", type=pathlib.Path)
    args = parser.parse_args()
    package(args.executable, args.destination)

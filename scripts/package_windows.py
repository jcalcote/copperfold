#!/usr/bin/env python3
"""Package the local x64 Windows release and a writable routed Power IO fixture."""
import argparse
import hashlib
import os
import pathlib
import tomllib
import subprocess
import tempfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
LAUNCH = """@echo off
start "" "%~dp0copperfold.exe" "%~dp0Power IO\\power_io.cfproj"
if errorlevel 1 pause
"""
README = """Copperfold Windows x64 desktop preview

Extract the entire ZIP into a writable folder. Double-click copperfold.exe for the
Projects window. Open Catalog Power IO.cmd launches the
new catalog board with its embedded LED, headers and resistor. Open Power IO.cmd
launches the routed preview example.
The example opens on its schematic sheet. Click power_io.cfpcb to see the routed
board. In the PCB editor, Ctrl+W starts interactive routing and Esc cancels it.
To reopen the project, use the same launcher. Your edits are saved in Power IO.

The executable also supports CLI and stdio MCP. For example, in PowerShell in
the extracted folder, run .\\copperfold.exe cli ".\\Power IO\\power_io.cfproj" drc | Out-Host
The supplied routed fixture starts with zero design-rule findings.
"""


def example_documents(fixture):
    """Adapt only the project-owned sample manifest and its document names."""
    manifest, = (ROOT / "fixtures" / fixture).glob("*.edaproj")
    text = manifest.read_text(encoding="utf-8")
    documents = tomllib.loads(text)["document"]
    for doc in documents.values():
        source = manifest.parent / doc["path"]
        assert source.parent == manifest.parent and source.suffix.startswith(".eda")
        name = source.with_suffix(".cf" + source.suffix[4:]).name
        field = f'path = "{source.name}"'
        assert text.count(field) == 1
        text = text.replace(field, f'path = "{name}"')
        yield name, source.read_bytes()
    yield manifest.with_suffix(".cfproj").name, text.encode("utf-8")


def examples():
    for fixture, folder in (("power_io_preview", "Power IO"),
                            ("catalog_power_io", "Catalog Power IO"),
                            ("generic_rc", "Generic RC")):
        for name, content in example_documents(fixture):
            yield f"{folder}/{name}", content
    yield "Power IO/power_io.cfsim", (ROOT / "fixtures/simulation/power-io-bypass.edasim").read_bytes()
    yield "Generic RC/rc.cfsim", (ROOT / "fixtures/generic_rc/rc.edasim").read_bytes()
    # Use the same circuits that pass the numerical integration tests. Only
    # emit project documents, never local sessions, history or solver output.
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, COPPERFOLD_REPLAY_DIR=str(pathlib.Path(tmp).resolve()))
        subprocess.run(["cargo", "test", "--locked", "-q", "-p", "eda-engine",
                        "--test", "simulation_replay", "replay_projects", "--", "--exact"],
                       cwd=ROOT, env=env, check=True)
        for name in ("Filter", "Relay"):
            directory = pathlib.Path(tmp) / name
            for extension in ("cfproj", "cfsim"):
                if not (directory / f"{name}.{extension}").is_file():
                    raise ValueError(f"Missing generated {name}.{extension}")
            for document in sorted(directory.glob("*.cf*")):
                if document.is_file():
                    yield f"{name}/{document.name}", document.read_bytes()
    # Generate outside staging so session metadata cannot enter the archive.
    for demo, example, flags in (("Bus Demo", "bus_reference", []),
                                 ("Hierarchical Bus", "bus_reference", ["--hierarchical"]),
                                 ("Channel Demo", "controller", [])):
        with tempfile.TemporaryDirectory() as tmp:
            source = pathlib.Path(tmp) / "demo"
            subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                            "--example", example, "--", source, *flags], cwd=ROOT, check=True)
            for document in source.glob("*.cf*"):
                if document.is_file():
                    yield f"{demo}/{document.name}", document.read_bytes()


def package(executable, destination, report=True):
    with executable.open("rb") as source:
        assert source.read(2) == b"MZ"
        source.seek(0x3c)
        header = int.from_bytes(source.read(4), "little")
        source.seek(header)
        if source.read(6) != b"PE\0\0\x64\x86":
            raise ValueError("expected an x86-64 Windows PE executable")
        # PE32+ optional header begins after the signature and 20-byte COFF header.
        source.seek(header + 24)
        if source.read(2) != b"\x0b\x02":
            raise ValueError("expected a PE32+ optional header")
        source.seek(header + 24 + 68)
        if int.from_bytes(source.read(2), "little") != 2:
            raise ValueError("expected Windows GUI subsystem for console-free desktop launch")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(destination, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.write(executable, "copperfold.exe")
        for name, content in examples():
            archive.writestr(name, content)
        catalog_launch = LAUNCH.replace("Power IO", "Catalog Power IO").replace("power_io.cfproj", "design.cfproj")
        archive.writestr("Open Catalog Power IO.cmd", catalog_launch.replace("\n", "\r\n"))
        archive.writestr("Open Power IO.cmd", LAUNCH.replace("\n", "\r\n"))
        archive.writestr("README.txt", README.replace("\n", "\r\n"))
    with zipfile.ZipFile(destination) as archive:
        assert archive.testzip() is None
        assert archive.read("copperfold.exe") == executable.read_bytes()
    if report:
        print(f"{hashlib.sha256(destination.read_bytes()).hexdigest()}  {destination}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=pathlib.Path)
    parser.add_argument("destination", type=pathlib.Path)
    args = parser.parse_args()
    package(args.executable, args.destination)

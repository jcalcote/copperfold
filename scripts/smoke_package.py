#!/usr/bin/env python3
"""Check the checksum, executable and example designs in an extracted native package."""
import hashlib
from html.parser import HTMLParser
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
from urllib.parse import unquote


class Atlas(HTMLParser):
    """Check package destinations independently of the surrounding card markup."""

    def __init__(self):
        super().__init__()
        self.ids = set()
        self.links = set()
        self.options = set()

    def handle_starttag(self, tag, attrs):
        attributes = dict(attrs)
        if "id" in attributes:
            self.ids.add(attributes["id"])
        if tag == "a" and attributes.get("href", "").startswith("#"):
            self.links.add(attributes["href"][1:])
        if tag == "option" and attributes.get("value"):
            self.options.add(attributes["value"])


def verify_notices(notices):
    vendor = Path(__file__).resolve().parents[1] / "vendor/egui-winit"
    package = tomllib.loads((vendor / "Cargo.toml").read_text(encoding="utf-8"))["package"]
    header = f"\n egui-winit {package['version']} {package['license']} "
    _, found, section = notices.partition(header)
    if not found:
        raise ValueError("Missing egui-winit notice")
    # Keep the licenses tied to this crate, even when other crates share their text.
    section = section.partition("\n")[2]
    for name in ("COPPERFOLD.md", "LICENSE-APACHE", "LICENSE-MIT"):
        text = (vendor / name).read_text(encoding="utf-8")
        expected = f"{name}\n{text}\n"
        if not text.strip() or not section.startswith(expected):
            raise ValueError(f"Missing or incorrect egui-winit {name}")
        section = section[len(expected):]


def verify_guide_links(folder, guide):
    for image, target in re.findall(r"(!?)\[[^\]]*\]\(([^)]+)\)", guide):
        if not image and target.startswith(("https://", "http://", "#")):
            continue
        path = (folder / unquote(target.partition("#")[0])).resolve()
        if not path.is_relative_to(folder.resolve()) or not path.is_file():
            raise ValueError(f"Missing offline guide target: {target}")


def verify_documents(folder, version):
    guide = (folder / "Copperfold for Altium users.md").read_text(encoding="utf-8")
    if "https://www.altium.com/documentation/altium-designer" not in guide:
        raise ValueError("Missing Altium documentation reference")
    if "](filter-expressions.md)" not in guide:
        raise ValueError("Missing relative filter-expressions.md link")
    verify_guide_links(folder, guide)
    filters = (folder / "filter-expressions.md").read_text(encoding="utf-8")
    anchor = "find-similar-objects-and-reuse-filters"
    if (f"](Copperfold%20for%20Altium%20users.md#{anchor})" not in filters
            or "## Find similar objects and reuse filters" not in guide.splitlines()):
        raise ValueError("Missing return link to Find similar objects")
    verify_guide_links(folder, filters)
    notes = (folder / "Release notes.md").read_text(encoding="utf-8")
    if not notes.startswith(f"# Copperfold {version} "):
        raise ValueError("Incorrect release notes version")
    verify_guide_links(folder, notes)


def verify(archive):
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    checksum = archive.with_name(archive.name + ".sha256").read_text().strip()
    if checksum != f"{digest}  {archive.name}":
        raise ValueError(f"Archive checksum or filename mismatch for {archive}")
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        shutil.unpack_archive(archive, folder)
        verify_notices((folder / "Third-party notices.txt").read_text(encoding="utf-8"))
        index, = folder.rglob("COPPERFOLD.json")
        inventory = json.loads(index.read_text(encoding="utf-8"))
        assert archive.name.startswith(f"copperfold-{inventory['version']}-{inventory['target']}.")
        for name, expected in inventory["files"].items():
            assert hashlib.sha256((folder / name).read_bytes()).hexdigest() == expected, name
        version = inventory["version"].split("-")[0]
        verify_documents(folder, version)
        if index.parent != folder:
            verify_documents(index.parent, version)
        exe, = [p for p in folder.rglob("*") if p.name in ("copperfold", "copperfold.exe") and p.is_file()]
        build = (folder / "BUILD.txt").read_text(encoding="utf-8")
        assert hashlib.sha256(exe.read_bytes()).hexdigest() in build
        fixture = "Update trust disposable-fixture" in build
        if os.environ.get("GITHUB_ACTIONS") == "true" and fixture:
            raise ValueError("Disposable build cannot be a CI release artifact")
        if not fixture:
            trust = (Path(__file__).resolve().parents[1] / "apps/copperfold/update-key.hex").read_text().strip()
            if not re.fullmatch("[0-9a-f]{64}", trust) or trust.encode("ascii") not in exe.read_bytes():
                raise ValueError("Missing embedded release verification key")
            assert build.splitlines()[-1] == f"Update trust {trust}"
        # No system solver or developer override can mask a broken installation.
        env = dict(os.environ, PATH="")
        env.pop("COPPERFOLD_NGSPICE", None)
        identity = subprocess.check_output([exe, "--installation-probe"], cwd=folder,
                                           env=env, timeout=15, text=True).strip()
        assert identity == f"Copperfold {inventory['version'].split('-')[0]} {inventory['target']}", identity
        solver = exe.parent / "simulation" / ("ngspice" + exe.suffix)
        check = subprocess.run([solver, "--version"], cwd=folder, env=env,
                               capture_output=True, timeout=15)
        if check.returncode:
            raise RuntimeError(f"Bundled ngspice failed to start (0x{check.returncode & 0xffffffff:08x})")
        data = json.loads(subprocess.check_output(
            [exe, "cli", "Power IO/power_io.cfproj", "simulate"],
            cwd=folder, env=env, timeout=45))
        volts = next(t for t in data["traces"] if t["label"] == "+5V [V]")
        assert abs(volts["values"][30] - 0.84673) < 0.00001
        print("Bundled ngspice passed the Power IO AC sweep.")
        atlas = (folder / "Generic Components.html").read_text(encoding="utf8")
        assert build.splitlines()[0] == f"Copperfold {inventory['version']}"
        assert f"COPPERFOLD / {version}<" in atlas
        catalog = Atlas()
        catalog.feed(atlas)
        catalog.close()
        assert {"nand", "wizard"} <= catalog.ids
        assert {"SOT23-5", "Row12"} <= catalog.options
        assert catalog.options <= catalog.links, catalog.options - catalog.links
        assert catalog.links <= catalog.ids, catalog.links - catalog.ids
        rc = "Generic RC/rc.cfproj"
        data = json.loads(subprocess.check_output(
            [exe, "cli", rc, "simulate"], cwd=folder, env=env, timeout=45))
        volts = next(t for t in data["traces"] if t["label"] == "OUT [V]")
        i = min(range(len(data["axis"])), key=lambda j: abs(data["axis"][j] - 1000))
        assert abs(data["axis"][i] - 1000) < 0.01
        assert abs(volts["values"][i] - 0.84673) < 0.00001
        def simulate(name):
            return json.loads(subprocess.check_output(
                [exe, "cli", f"{name}/{name}.cfproj", "simulate"],
                cwd=folder, env=env, timeout=90))

        def at(plot, label, point):
            i = min(range(len(plot["axis"])), key=lambda j: abs(plot["axis"][j] - point))
            return next(t for t in plot["traces"] if t["label"] == label)["values"][i]

        studies = simulate("Filter")["studies"]
        ac = studies["Ac"]["plot"]
        transient = studies["Transient"]["plot"]
        assert len(ac["axis"]) == 701 and abs(at(ac, "OUT [V]", 20000) - 0.71) < 0.02
        assert abs(at(transient, "IN [V]", 5e-6) - 5) < 0.02
        relay = simulate("Relay")
        for feed, plot in zip((10, 12, 14), [relay, *relay["more"]], strict=True):
            for net in ("LOAD", "LOAD_Two"):
                assert abs(at(plot, net + " [V]", 0.035) - feed * 240 / 240.1) < 1e-5
                assert abs(at(plot, net + " [V]", 0.070)) < 1e-5
        print("Bundled ngspice passed the filter and both relay channels.")
        for design in ("Power IO/power_io.cfproj", "Catalog Power IO/design.cfproj", rc):
            for action in ("erc", "drc", "save", "eco"):
                raw = subprocess.check_output([exe, "cli", design, action], cwd=folder, timeout=45)
                reply = json.loads(raw)
                assert reply["error_code"] is None, reply
                if action in ("erc", "drc"):
                    assert reply["result"] == [], (design, action, reply)
                if action == "eco":
                    assert reply["result"]["rows"] == [], (design, reply)
        # The channel exercise starts before its first PCB update.
        controller = "Channel Demo/controller.cfproj"
        for sheet in ("Bank", "IO", "Interfaces"):
            assert (folder / "Channel Demo" / f"{sheet}.cfsch").is_file()
        for action in ("save", "erc", "eco"):
            reply = json.loads(subprocess.check_output(
                [exe, "cli", controller, action], cwd=folder, timeout=45))
            assert reply["error_code"] is None, reply
            if action == "erc":
                assert not reply["result"], reply
            if action == "eco":
                rows = reply["result"]["rows"]
                assert len(rows) == 42 and all(row["valid"] for row in rows), rows
        print("Channel Demo reopened with clean ERC and 42 valid ECO rows.")
        # Both bus projects intentionally start with four open connections.
        for demo in ("Bus Demo", "Hierarchical Bus"):
            assert (folder / demo / "Receiver.cfsch").is_file() == (demo == "Hierarchical Bus")
            for action in ("erc", "save", "eco", "drc"):
                raw = subprocess.check_output(
                    [exe, "cli", f"{demo}/bus.cfproj", action], cwd=folder, timeout=45)
                reply = json.loads(raw)
                assert reply["error_code"] is None, reply
                if action == "drc":
                    assert [f["rule_id"] for f in reply["result"]] == ["DRC_UNROUTED"] * 4, reply
                if action == "erc":
                    assert not reply["result"], reply
                if action == "eco":
                    assert not reply["result"]["rows"], reply
            print(f"{demo} reopened with four open connections, clean ERC and empty ECO.")
        cam = folder / "rc-outputs"
        result = json.loads(subprocess.check_output(
            [exe, "cli", rc, "export", cam], cwd=folder, timeout=45))
        assert result["error_code"] is None, result
        for filename in ("top_copper.gbr", "plated.drl", "output_manifest.json"):
            assert (cam / filename).stat().st_size > 0
    print("All three pre-routed designs passed ERC, DRC, save and reopen with an empty ECO.")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))

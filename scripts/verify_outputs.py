#!/usr/bin/env python3
"""Check the generated reference-board files with an independent CAM parser.

Install gerbonara==1.6.3 in a Python environment, then run this script from the
repository. The Power IO profile compares parsed CAM primitives against saved native geometry.
"""

import argparse
from collections import Counter
import csv
import math
import hashlib
import importlib.metadata
import json
import pathlib
import shutil
import subprocess
import tempfile

from power_io_cam import verify_geometry
from gerbonara.excellon import ExcellonFile
from gerbonara.rs274x import GerberFile


ROOT = pathlib.Path(__file__).resolve().parents[1]


def cli(*arguments):
    result = subprocess.run(
        [str(ROOT / "target" / "debug" / "copperfold"), *map(str, arguments)],
        check=True,
        capture_output=True,
        text=True,
    )
    response = json.loads(result.stdout)
    assert response["error_code"] is None, response
    return response["result"]


def close(actual, expected):
    return abs(actual - expected) <= 0.001


def native_reference(project, new_hole_project=None, profile=None):
    binary = ROOT / "target/debug/examples/cam_reference"
    args = [binary, project]
    if new_hole_project is not None:
        args.append(new_hole_project)
    if profile:
        args.append(profile)
    return json.loads(subprocess.check_output(args))


def build_verifiers():
    subprocess.run(["cargo", "build", "-q", "-p", "eda-engine", "--example", "cam_reference"],
                   cwd=ROOT, check=True)
    subprocess.run(["cargo", "build", "-q", "-p", "copperfold"], cwd=ROOT, check=True)


def verify_kicad_rules(folder):
    """Import a synthetic KiCad project and sample actual manufactured copper."""
    from gerbonara.graphic_objects import Line, Region

    source = folder / "ki-source"
    shutil.copytree(ROOT / "fixtures" / "kicad_rules", source)
    native = folder / "ki-native"
    subprocess.run([ROOT / "target/debug/copperfold", "project", "import-kicad",
                    source / "Dual.kicad_pro", native], check=True, capture_output=True)
    output = native / "cam"
    assert cli("cli", native / "Dual.cfproj", "export", output)["validation_status"] == "passed"
    top = GerberFile.open(output / "top_copper.gbr").objects
    inner = GerberFile.open(output / "inner_1_copper.gbr").objects
    # Read the arc back as physical chords. Check both endpoints, direction,
    # diameter of the stroke and every intermediate point against the circle.
    chords = [o for o in top if isinstance(o, Line) and 13 <= o.x1 < 17]
    assert len(chords) >= 24
    assert (chords[0].x1, chords[0].y1, chords[-1].x2, chords[-1].y2) == (13, 9, 17, 9)
    assert close(max(c.y2 for c in chords), 11)
    for c in chords:
        assert close(c.aperture.diameter, 0.2)
        assert close(math.hypot(c.x2 - 15, c.y2 - 9), 2) and c.y2 >= 9

    def copper(objects, x, y):
        # Apply dark and clear Gerber regions in plot order at hatch samples.
        dark = False
        for obj in objects:
            if not isinstance(obj, Region):
                continue
            points = obj.outline
            crossings = sum((a[1] > y) != (b[1] > y) and
                            x < a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1])
                            for a, b in zip(points, points[1:] + points[:1]))
            if crossings % 2:
                dark = obj.polarity_dark
        return dark

    # Outside the pad and track, only the saved teardrop reaches this point.
    assert copper(top, 11.7, 9.18) and not copper(top, 11.7, 9.33)
    # Dual uses the KiCad page origin, with a 1 mm pitch and 0.75 mm
    # openings starting half the minimum thickness (0.05 mm) into each cell.
    # The plot origin is (40,60) on that page and the plot Y axis is up.
    # Sample interior cells on either side of the top-only keepout.
    for x in (8, 14):
        observed = set()
        for i in range(32):
            y = 3.5 + i * 0.0625
            a, b = 40 + x, 60 - y
            phase = [(a + sign * b) / math.sqrt(2) % 1 for sign in (-1, 1)]
            if any(abs(t - edge) < 0.025 for t in phase for edge in (0.05, 0.80)):
                continue
            metal = not all(0.05 < t < 0.80 for t in phase)
            observed.add(metal)
            assert copper(inner, x, y) == metal, (x, y, phase, "inner")
            assert copper(top, x, y) == (metal and x == 8), (x, y, phase, "top")
        assert observed == {False, True}
    drill = ExcellonFile.open(output / "plated-L1-L2.drl")
    assert len(drill.objects) == 1
    via = drill.objects[0]
    assert (via.x, via.y) == (18, 9) and close(via.aperture.diameter, 0.3)
    print("KiCad import: verified routed arc, teardrop, hatch, layer-selective keepout and L1–L2 drill")


def main():
    with tempfile.TemporaryDirectory(prefix="eda-output-check-") as folder:
        verify_kicad_rules(pathlib.Path(folder))
        project = pathlib.Path(folder) / "project"
        shutil.copytree(
            ROOT / "fixtures" / "power_io",
            project,
            ignore=shutil.ignore_patterns("outputs", ".eda"),
        )
        manifest = project / "power_io.edaproj"
        cli("cli", manifest, "apply-eco")
        output = project / "generated"
        result = cli("cli", manifest, "export", output)
        assert result["validation_status"] == "validation_failed", result

        verify_geometry(output, native_reference(manifest))
        layers = {}
        for path in sorted(output.glob("*.gbr")):
            layers[path.name] = GerberFile.open(path)
        expected_layers = {
            "board_outline.gbr", "top_copper.gbr", "bottom_copper.gbr",
            "top_mask.gbr", "bottom_mask.gbr", "top_silkscreen.gbr",
        }
        assert set(layers) == expected_layers, sorted(layers)
        assert len(layers["board_outline.gbr"].objects) == 4
        assert len(layers["top_copper.gbr"].objects) == 35
        assert len(layers["bottom_copper.gbr"].objects) == 11
        outline_min, outline_max = layers["board_outline.gbr"].bounding_box(unit="mm")
        assert all(close(actual, expected) for actual, expected in zip(
            (*outline_min, *outline_max), (-0.05, -0.05, 50.05, 30.05)
        )), (outline_min, outline_max)

        drill = ExcellonFile.open(output / "plated.drl")
        assert len(drill.objects) == 11, len(drill.objects)
        expected = json.loads((output / "output_manifest.json").read_text())
        for item in expected["files"]:
            data = (output / item["path"]).read_bytes()
            assert len(data) == item["size"], item["path"]
            assert hashlib.sha256(data).hexdigest() == item["sha256"], item["path"]
        print(
            f"gerbonara {importlib.metadata.version('gerbonara')}: "
            f"parsed {len(layers)} Gerbers and {len(drill.objects)} plated holes; "
            "outline and manifest checks passed (unrouted fixture)"
        )

        golden = ROOT / "fixtures/power_io_routed"
        source = golden / "power_io.edaproj"
        verify_routed(golden / "outputs", golden=True, state=native_reference(source))
        variant = pathlib.Path(folder) / "mounting-hole"
        state = native_reference(source, variant)
        output = variant / "generated"
        cli("cli", variant / source.name, "export", output)
        verify_routed(output, state=state)
        assembly = pathlib.Path(folder) / "two-sided"
        assembly_state = native_reference(source, assembly, "assembly")
        generated = assembly / "generated"
        cli("cli", assembly / source.name, "export", generated)
        counts = verify_geometry(generated, assembly_state)
        assert counts["bottom_paste.gbr"] == 2 and counts["top_paste.gbr"] > 2
        assert counts["bottom_silkscreen.gbr"] > 0
        with (generated / "drill-report.csv").open(newline="") as f:
            tools = list(csv.DictReader(f))
        for program in ("plated", "nonplated"):
            hits = ExcellonFile.open(generated / f"{program}.drl").objects
            diameters = Counter(round(h.tool.diameter, 3) for h in hits)
            rows = [r for r in tools if r["Program"] == program]
            assert [(r["Tool"], float(r["Diameter (mm)"]), int(r["Hits"])) for r in rows] == [
                (f"T{i:02}", size, diameters[size]) for i, size in enumerate(sorted(diameters), 1)]
            for r in rows:
                path = [(h.x, h.y) for h in hits if round(h.tool.diameter, 3) == float(r["Diameter (mm)"])]
                travel = sum(math.dist(a, b) for a, b in zip(path, path[1:]))
                assert abs(travel - float(r["Travel between hits (mm)"])) <= 0.00051
        print("Two-sided stencil, mirrored legend and NC tool report match independently decoded geometry")
        # A shifted hit preserves the tool and hit counts but must fail comparison.
        drill = output / "nonplated.drl"
        shifted = drill.read_bytes().replace(b"X0003000", b"X0003002")
        assert shifted != drill.read_bytes()
        drill.write_bytes(shifted)
        try:
            verify_geometry(output, state)
        except AssertionError as error:
            assert "nonplated.drl: missing" in str(error), error
        else:
            raise AssertionError("accepted a mounting hole displaced by 0.002 mm")


def verify_routed(routed, golden=False, state=None, *, archived_y_down=False, clip_legend=True):
    manifest = json.loads((routed / "output_manifest.json").read_text())
    assert manifest["validation_status"] == "passed", manifest
    report = json.loads((routed / "drc.json").read_text())
    assert report["findings"] == [], report
    layers = {path.name: GerberFile.open(path) for path in sorted(routed.glob("*.gbr"))}
    expected_layers = {f"{layer}.gbr" for layer in state["gerber_layers"]} if state is not None else {
        "top_copper.gbr", "bottom_copper.gbr", "board_outline.gbr",
        "top_mask.gbr", "bottom_mask.gbr", "top_silkscreen.gbr",
    }
    assert set(layers) == expected_layers
    if golden or state is None:
        extents = layers["board_outline.gbr"].bounding_box(unit="mm")
        assert all(close(actual, expected) for actual, expected in zip(
            (*extents[0], *extents[1]), (-0.05, -0.05, 50.05, 30.05)
        ))
        assert len(layers["board_outline.gbr"].objects) == 4
    top = len(layers["top_copper.gbr"].objects)
    bottom = len(layers["bottom_copper.gbr"].objects)
    assert top > 35 and bottom > 11
    if golden:
        assert (top, bottom) == (101, 30)
    if state is not None:
        pcb = state["pcb"]
        assert manifest["document_revisions"][pcb["id"]] == pcb["revision"]
        verify_geometry(routed, state, archived_y_down=golden or archived_y_down,
                        clip_legend=clip_legend and not (golden or archived_y_down))
    assert {entry["path"] for entry in manifest["files"]} | {"output_manifest.json"} == {
        path.name for path in routed.iterdir() if path.is_file()
    }
    drill = ExcellonFile.open(routed / "plated.drl")
    assert len(drill.objects) > 11, len(drill.objects)
    if golden:
        assert len(drill.objects) == 19
    for item in manifest["files"]:
        data = (routed / item["path"]).read_bytes()
        assert len(data) == item["size"], item["path"]
        assert hashlib.sha256(data).hexdigest() == item["sha256"], item["path"]
    print(
        f"gerbonara {importlib.metadata.version('gerbonara')}: "
        f"parsed routed board with {len(layers)} Gerbers, "
        f"{top} top and {bottom} bottom copper objects, {len(drill.objects)} plated holes, clean DRC, and matching hashes"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--desktop-output", type=pathlib.Path, help="Check a completed two-layer Power IO export")
    parser.add_argument("--project", type=pathlib.Path, help="Saved native project for the desktop output")
    args = parser.parse_args()
    build_verifiers()
    if args.desktop_output:
        project = args.project or args.desktop_output.parent / "power_io.edaproj"
        if args.project or project.is_file():
            verify_routed(args.desktop_output, state=native_reference(project))
        else:
            verify_routed(args.desktop_output)
            print("Supply --project for the native geometry comparison.")
    else:
        main()

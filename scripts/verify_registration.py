#!/usr/bin/env python3
"""Run from repo root with Gerbonara 1.6.3. No Copperfold readers used."""
import csv
import json
import math
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from gerbonara import GerberFile, ExcellonFile
from gerbonara.graphic_objects import Line
from gerbonara.utils import MM

# Fixture coordinates in hundredths of an inch. No measurements taken
# from the output under test. Spans are 1-based physical foil numbers.
OUTER = [(-40, -30), (61, -30), (61, 48), (-40, 48)]
CUT = [(42, 15), (49, 15), (49, 21), (42, 21)]
ORIGIN = (.254, -.508)


def rows(path):
    with path.open() as stream:
        return list(csv.DictReader(stream))


def mm(obj, *values):
    return tuple(MM(value, obj.unit) for value in values)


def verify(root):
    count, grid, mode = root.name.split("-")
    n = int(count)
    i, d = map(int, grid[-2:])
    step = (1 if i == 4 else 25.4) * 10**-d
    header = ("METRIC" if i == 4 else "INCH") + {
        "Keep": "", "SuppressLeading": ",TZ", "SuppressTrailing": ",LZ"}[mode]
    manifest = json.loads((root / "output_manifest.json").read_text())["fabrication"]
    assert manifest["grid_nm"] == round(step * 1e6)
    assert manifest["registration"]["origin_nm"] == [254000, -508000]
    pair = manifest["programs"]
    expected = {
        "plated": (1, n, [(-18.5, 19, -15.5, 19), (1, -2), (1, -2), (-3, -15)]),
        "nonplated": (1, n, [(22, -13)])}
    if n == 4:
        expected.update({"micro-L1-L2": (1, 2, [(-12, 2)]),
                         "plated-L2-L3": (2, 3, [(14, 4)]),
                         "plated-L3-L4": (3, 4, [(35, 9)])})
    assert set(expected) == {p.stem for p in root.glob("*.drl")}
    assert set(pair) == {name + ".drl" for name in expected}

    def check(actual, native):
        for j, (a, v) in enumerate(zip(actual, native, strict=True)):
            assert abs(a + ORIGIN[j % 2] - v * .254) <= step/2 + 1e-8, (root, a, v)

    def size(actual, v):
        assert abs(actual - v * .254) <= step/2 + 1e-8, (root, actual, v)

    hits = rows(root / "drill-coordinates.csv")
    report = rows(root / "drill-report.csv")
    guide = ET.parse(root / "drill-guide.svg").findall("{*}g")
    assert len(guide) == len(hits) == sum(len(p[2]) for p in expected.values())
    assert len(report) == len(expected)
    for name, (start, end, coords) in expected.items():
        program = pair[name + ".drl"]
        assert (program["first"], program["last"]) == (start, end)
        assert program["laser"] == name.startswith("micro")
        assert program["plated"] == (name != "nonplated")
        path = root / (name + ".drl")
        lines = path.read_text().splitlines()
        assert header in lines and f";FILE_FORMAT={i}:{d}" in lines
        for line in lines:
            if line.startswith("X"):
                assert re.fullmatch(r"X-?\d+Y-?\d+(G85X-?\d+Y-?\d+)?", line)
                for field in re.findall(r"[XY]-?(\d+)", line):
                    assert 1 <= len(field) <= i+d
                    if mode == "Keep":
                        assert len(field) == i+d
                    elif field != "0":
                        assert field[0 if mode == "SuppressLeading" else -1] != "0"
        centers = []
        for obj, xy in zip(ExcellonFile.open(path).objects, coords, strict=True):
            diam, = mm(obj.aperture, obj.aperture.diameter)
            size(diam, 3 if name == "nonplated" else 2)
            if isinstance(obj, Line):
                x, y, u, v = mm(obj, obj.x1, obj.y1, obj.x2, obj.y2)
                check((x, y, u, v), xy)
                x, y = (x+u)/2, (y+v)/2
            else:
                x, y = mm(obj, obj.x, obj.y)
                check((x, y), xy)
            centers.append((x + ORIGIN[0], y + ORIGIN[1]))
        assert program["tools"] == [dict(number=1, diameter_nm=round(diam*1e6), hits=len(coords))]
        entry, = [r for r in report if r["Program"] == name]
        assert int(entry["Hits"]) == len(coords) and entry["Tool"] == "T01"
        assert math.isclose(float(entry["Diameter (mm)"]), diam)
        travel = sum(math.dist(a, b) for a, b in zip(centers, centers[1:]))
        assert abs(float(entry["Travel between hits (mm)"]) - travel) < 5.01e-7
        table = [r for r in hits if r["Program"] == name]
        symbols = [r for r in guide if r.get("data-program") == name]
        for (x, y), r, g in zip(centers, table, symbols, strict=True):
            assert math.dist([float(r[k + " (mm)"]) for k in ("X", "Y", "Diameter")],
                             (x, y, diam)) < 1e-7
            assert g.get("data-tool") == "1"
            assert math.dist([float(g.get(f"data-{k}-um"))/1000 for k in "xy"], (x, y)) < 1e-7
            tx, ty = map(float, g.get("transform")[10:-1].split())
            assert math.dist((tx, ty), (x + 40*.254 + 4, 48*.254 - y + 8)) <= step + 1e-7

    layers = ["top_copper"] + (["inner_2_copper", "inner_1_copper"] if n == 4 else []) + ["bottom_copper"]
    assert [r["Plot"] for r in rows(root / "stackup.csv")] == layers
    for path in root.glob("*.gbr"):
        key = path.stem
        g = GerberFile.open(path)
        attrs = g.file_attrs
        assert f"%FSLAX{i}6Y{i}6*%" in path.read_text()
        assert attrs[".Part"] == ("Single",)
        assert attrs[".FilePolarity"] == (("Negative" if key.endswith("mask") else "Positive"),)
        side = "Top" if key.startswith("top") else "Bot"
        if key in layers:
            layer = layers.index(key) + 1
            function = ("Copper", f"L{layer}", side if layer in (1, n) else "Inr")
        elif key == "board_outline":
            function = ("Profile", "NP")
            edges = [(*a, *b) for ring in (OUTER, CUT) for a, b in zip(ring, ring[1:]+ring[:1])]
            for obj, edge in zip(g.objects, edges, strict=True):
                check(mm(obj, obj.x1, obj.y1, obj.x2, obj.y2), edge)
        elif key == "mechanical_1":
            function = ("Other", "Mechanical")
        elif key.endswith("silkscreen"):
            function = ("Legend", side)
            void, = [o for o in g.objects if not o.polarity_dark]
            for point, native in zip(void.outline, CUT + CUT[:1], strict=True):
                check(mm(void, *point), native)
        elif key.endswith("paste"):
            function = ("Paste", side)
            assert not g.objects
        else:
            function = ("Soldermask", side)
            layer = 1 if side == "Top" else n
        assert attrs[".FileFunction"] == function
        if key in layers or key.endswith("mask"):
            flashes = [(-17, 19), (1, -2), (1, -2), (-3, -15)]
            for name, (a, b, coords) in expected.items():
                if "-" in name and a <= layer <= b:
                    flashes.extend(coords)
            if key == "top_mask":
                flashes.append((22, -13))
            for obj, xy in zip(g.objects, flashes, strict=True):
                assert obj.polarity_dark
                check(mm(obj, obj.x, obj.y), xy)
                ap = obj.aperture
                if xy == (-17, 19):
                    w, h = mm(ap, ap.w, ap.h)
                    size(w, 9)
                    size(h, 6)
                else:
                    size(mm(ap, ap.diameter)[0], 3 if xy == (22, -13) else 4)
    assert {p.stem for p in root.glob("*.gbr")} == set(layers + [
        "board_outline", "mechanical_1", "top_mask", "bottom_mask",
        "top_paste", "bottom_paste", "top_silkscreen", "bottom_silkscreen"])


def main():
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["cargo", "run", "--locked", "-p", "eda-engine", "--example",
                        "registration_reference", "--", tmp], check=True)
        folders = list(Path(tmp).iterdir())
        assert len(folders) == 36
        for folder in folders:
            verify(folder)
        folder = Path(tmp) / "4-Inch23-SuppressLeading"
        for file, before, after in [("output_manifest.json", '"first": 1', '"first": 2'),
                                    ("plated.drl", "X0Y0\n", ""), ("plated.drl", "X-40Y", "X-60Y")]:
            path = folder / file
            clean = path.read_text()
            assert before in clean
            path.write_text(clean.replace(before, after, 1))
            try:
                verify(folder)
            except AssertionError:
                pass
            else:
                raise AssertionError(f"Undetected change in {file}: {before}")
            path.write_text(clean)
        print("36 decoded board/format/zero combinations and 3 negative controls passed")


if __name__ == "__main__":
    main()

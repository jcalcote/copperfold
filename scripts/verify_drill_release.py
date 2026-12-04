#!/usr/bin/env python3
"""Read a Power IO drill drawing and electrical test release using Gerbonara 1.6.3."""
import argparse
from collections import Counter
import csv
from pathlib import Path
import re
from xml.etree import ElementTree as XML

from gerbonara import ExcellonFile
from gerbonara.ipc356 import Netlist
from verify_outputs import build_verifiers, native_reference

SVG = "{http://www.w3.org/2000/svg}"


def verify(project, directory):
    native = native_reference(project)
    pcb = native["pcb"]
    nets = {n["id"]: n["name"] for n in pcb["nets"]}
    components = {c["id"]: c for c in pcb["components"]}
    lands = {p["id"]: p for f in native["footprints"] for p in f["pads"]}

    # Normalize inch-mode IPC dimensions to 0.1 mil units.
    def quant(v):
        return (1 if v >= 0 else -1) * ((abs(v) + 500) // 1000)

    def record(p, c, pad):
        x, y = pad["position"]["x"], pad["position"]["y"]
        layers = pad["layer_mask"]
        if c["bottom"]:
            x, layers = -x, (layers & 1) * 2 + (layers & 2) // 2
        for _ in range(c["rotation"] // 90):
            x, y = -y, x
        return (c["designator"], p["number"], nets.get(p["net_id"]), {1: 1, 2: 2, 3: 0}[layers],
                quant(c["position"]["x"] + x), quant(c["position"]["y"] + y), quant(pad["drill"]),
                quant(pad["width"]), quant(0 if pad["shape"] == "circle" else pad["height"]))

    expected = Counter(record(p, components[p["component_id"]], lands[p["footprint_pad_id"]]) for p in pcb["pads"])
    for via in pcb["vias"]:
        expected[(None, None, nets[via["net_id"]], 0, quant(via["position"]["x"]), quant(via["position"]["y"]),
                  quant(via["drill"]), quant(via["diameter"]), 0)] += 1
    ipc = Netlist.open(directory / "electrical-test.ipc")
    def value(v):
        return round((v or 0) * 10000)
    actual = Counter((r.ref_des, r.pin, r.net_name, r.access_layer, value(r.x), value(r.y), value(r.hole_dia),
                      value(r.w), value(r.h)) for r in ipc.test_records)
    assert actual == expected, (actual - expected, expected - actual)

    with (directory / "drill-coordinates.csv").open(newline="") as f:
        rows = list(csv.DictReader(f))
    unit = "mil" if "X (mil)" in rows[0] else "mm"
    scale = 25.4 if unit == "mil" else 1000
    expected_hits = []
    for program in ("plated", "nonplated"):
        file = directory / f"{program}.drl"
        if file.exists():
            hits = ExcellonFile.open(file).objects
            sizes = sorted({round(h.aperture.diameter * 1000) for h in hits})
            for h in hits:
                expected_hits.append((program, sizes.index(round(h.aperture.diameter * 1000)) + 1,
                                      round(h.x * 1000), round(h.y * 1000), round(h.aperture.diameter * 1000)))
    actual_hits = [(r["Program"], int(r["Tool"][1:]), *(round(float(r[f"{axis} ({unit})"]) * scale)
                   for axis in ("X", "Y", "Diameter"))) for r in rows]
    assert actual_hits == expected_hits
    locations = [entry[:4] for entry in expected_hits]
    transforms = {}
    for filename in ("drill-drawing-top.svg", "drill-drawing-bottom.svg", "drill-guide.svg"):
        svg = XML.parse(directory / filename)
        hits = svg.findall(f"{SVG}g[@class='hit']")
        assert [(n.get("data-program"), int(n.get("data-tool")), int(n.get("data-x-um")),
                 int(n.get("data-y-um"))) for n in hits] == locations
        transforms[filename] = [tuple(map(float, re.fullmatch(r"translate\(([-.\d]+) ([-.\d]+)\)", n.get("transform")).groups())) for n in hits]
    top, bottom, guide = transforms.values()
    assert guide == top
    assert len({round(x + mx, 3) for (x, y), (mx, my) in zip(top, bottom)}) == 1
    assert all(y == my for (_, y), (_, my) in zip(top, bottom))
    print(f"{len(ipc.test_records)} electrical records, {len(rows)} NC hits, both drawing faces and drill guide agree.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    build_verifiers()
    verify(args.project, args.directory)

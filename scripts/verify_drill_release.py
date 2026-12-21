#!/usr/bin/env python3
"""Read a Power IO drill drawing and electrical test release using Gerbonara 1.6.3."""
import argparse
from collections import Counter
import csv
import hashlib
import json
import math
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

    def pad_position(c, pad):
        x, y = pad["position"]["x"], pad["position"]["y"]
        layers = pad["layer_mask"]
        if c["bottom"]:
            x, layers = -x, (layers & 1) * 2 + (layers & 2) // 2
        for _ in range(c["rotation"] // 90):
            x, y = -y, x
        return c["position"]["x"] + x, c["position"]["y"] + y, layers

    def record(p, c, pad):
        x, y, layers = pad_position(c, pad)
        return (c["designator"], p["number"], nets.get(p["net_id"]), {1: 1, 2: 2, 3: 0}[layers],
                quant(x), quant(y), quant(pad["drill"]),
                quant(pad["width"]), quant(0 if pad["shape"] == "circle" else pad["height"]),
                True if pad["drill"] else None, 1 if pad["drill"] else 2,
                -c["rotation"] % 360, 3 ^ layers)

    expected = Counter(record(p, components[p["component_id"]], lands[p["footprint_pad_id"]]) for p in pcb["pads"])
    for via in pcb["vias"]:
        expected[(None, None, nets[via["net_id"]], 0, quant(via["position"]["x"]), quant(via["position"]["y"]),
                  quant(via["drill"]), quant(via["diameter"]), 0, True, 1, 0,
                  int(via["tented"][0]) + 2 * int(via["tented"][1]))] += 1
    ipc = Netlist.open(directory / "electrical-test.ipc")
    def value(v):
        return round((v or 0) * 10000)
    actual = Counter((r.ref_des, r.pin, r.net_name, r.access_layer, value(r.x), value(r.y), value(r.hole_dia),
                      value(r.w), value(r.h), r.is_plated, r.pad_type.value, round(math.degrees(r.rotation)),
                      r.solder_mask.value) for r in ipc.test_records)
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
    def csv_rows(name):
        with (directory / name).open(newline="") as f:
            return list(csv.DictReader(f))

    expected_sites = {}
    for p in pcb["pads"]:
        c = components[p["component_id"]]
        x, y, _ = pad_position(c, lands[p["footprint_pad_id"]])
        expected_sites[p["id"]] = (p, x, y)
    for v in pcb["vias"]:
        expected_sites[v["id"]] = (v, v["position"]["x"], v["position"]["y"])

    coverage_path = directory / "testpoint-coverage.csv"
    coverage = csv_rows(coverage_path.name) if coverage_path.exists() else []
    if coverage_path.exists():
        assert len(coverage) == len(pcb["nets"]) * 2
    for index, stage in enumerate(("Fabrication", "Assembly")):
        rows_by_site = csv_rows(f"{stage.lower()}-testpoints.csv")
        expected = Counter((ident, face) for ident, (site, _, _) in expected_sites.items()
                           for i, face in enumerate(("Top", "Bottom"))
                           if site["testpoints"][2 * index + i])
        assert Counter((r["Object ID"], r["Side"]) for r in rows_by_site) == expected
        for r in rows_by_site:
            obj, x, y = expected_sites[r["Object ID"]]
            assert (r["Net"], r["Access"]) == (nets[obj["net_id"]], "Exposed")
            for col, val in [("X (mm)", x), ("Y (mm)", y)]:
                assert abs(float(r[col]) - val * 0.00000254) < 0.00000051
        for n in pcb["nets"]:
            if not coverage:
                break
            row, = [r for r in coverage if r["Stage"] == stage and r["Net"] == n["name"]]
            entries = [r for r in rows_by_site if r["Net"] == n["name"]]
            count = len({r["Object ID"] for r in entries})
            usage_key = ("TESTPOINT_FAB_USAGE", "TESTPOINT_ASSY_USAGE")[index]
            rules = [rule for rule in pcb["applied_constraints"] if rule["rule_id"] == usage_key]
            limit = next((r["value"] for r in rules if r["scope_id"] == n["id"]),
                         next((r["value"] for r in rules if r["scope_kind"] == "project"), ""))
            assert (row["Required sites"], row["Valid sites"], row["Illegal sites"]) == (limit, str(count), "0")
            for side in ("Top", "Bottom"):
                assert int(row[f"{side} assignments"]) == sum(r["Side"] == side for r in entries)
            assert row["Status"] == ("Prohibited" if limit == "0" else
                                     "Complete" if count >= int(limit or 1) else "Incomplete")
        print(f"{stage} assignments agree with {len(rows_by_site)} saved site/face pairs.")
    manifest = json.loads((directory / "output_manifest.json").read_bytes())
    assert {p.name for p in directory.iterdir()} == {f["path"] for f in manifest["files"]} | {"output_manifest.json"}
    for item in manifest["files"]:
        contents = (directory / item["path"]).read_bytes()
        assert item["size"] == len(contents) and item["sha256"] == hashlib.sha256(contents).hexdigest()
    print(f"{len(coverage)} coverage rows and {len(manifest['files'])} manifest entries verified.")
    print(f"{len(ipc.test_records)} electrical records, {len(rows)} NC hits, both drawing faces and drill guide agree.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    build_verifiers()
    verify(args.project, args.directory)

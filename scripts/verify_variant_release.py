#!/usr/bin/env python3
"""Check the two saved Power IO desktop assembly releases and regenerate them through the CLI."""
import csv
import json
import math
import re
from html.parser import HTMLParser
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree
from zipfile import ZipFile

from verify_outputs import ROOT, build_verifiers, cli, native_reference, verify_routed

SVG = "{http://www.w3.org/2000/svg}"


class ReportRows(HTMLParser):
    def __init__(self):
        super().__init__()
        self.rows = []
        self.row = []
        self.cell = None

    def handle_starttag(self, tag, attrs):
        if tag == "tr":
            self.row = []
        elif tag == "td":
            self.cell = ""

    def handle_data(self, data):
        if self.cell is not None:
            self.cell += data

    def handle_endtag(self, tag):
        if tag == "td":
            self.row.append(self.cell)
            self.cell = None
        elif tag == "tr" and self.row:
            self.rows.append(self.row)


def table(folder, name):
    with (folder / name).open(newline="", encoding="utf-8") as stream:
        return list(csv.DictReader(stream))


def check_drawings(folder, native, absent):
    footprints = {f["id"]: f for f in native["footprints"]}
    for face in ("top", "bottom"):
        svg = ElementTree.parse(folder / f"assembly-{face}.svg")
        groups = {g.attrib["id"]: g for g in svg.findall(f"{SVG}g")}
        side = [c for c in native["pcb"]["components"] if c["bottom"] == (face == "bottom")]
        assert set(groups) == {f'p-{c["id"]}' for c in side}
        for part in side:
            g = groups[f'p-{part["id"]}']
            omitted = part["designator"] in absent
            assert g.attrib["data-fitted"] == str(not omitted).lower()
            assert (g.find(f"{SVG}path") is not None) == omitted
            pads = footprints[part["footprint_id"]]["pads"]
            # The current SVG nests rotated lands inside local transform groups.
            lands = g.findall(f".//{SVG}rect[@data-pad]")
            assert sorted(r.attrib["data-pad"] for r in lands) == sorted(p["number"] for p in pads)
            assert len(g.findall(f"{SVG}circle[@class='bore']")) == sum(bool(p["drill"]) for p in pads)
            assert len(g.findall(f"{SVG}circle[@class='pin-one']")) == sum(p["number"] == "1" for p in pads)


def check_placements(folder, native, absent):
    footprints = {f["id"]: f for f in native["footprints"]}
    rows = table(folder, "pick-place.csv")
    by_name = {r["Designator"]: r for r in rows}
    parts = [c for c in native["pcb"]["components"] if c["designator"] not in absent]
    assert len(rows) == len(parts) == len(by_name)
    for p in parts:
        row = by_name[p["designator"]]
        origin = [p["position"][k] / 10_000 for k in ("x", "y")]
        flipped = -1 if p["bottom"] else 1
        angle = math.radians(p["rotation"])
        centers = {}
        for pad in footprints[p["footprint_id"]]["pads"]:
            dx = flipped * pad["position"]["x"] / 10_000
            dy = pad["position"]["y"] / 10_000
            centers[pad["number"]] = (origin[0] + dx * math.cos(angle) - dy * math.sin(angle),
                                      origin[1] + dx * math.sin(angle) + dy * math.cos(angle))
        bounds = list(zip(*centers.values()))
        mid = [(min(axis) + max(axis)) / 2 for axis in bounds]
        pad1 = centers["1"]
        for name, values in (("Ref", (origin[0], flipped * origin[1])),
                             ("Center", mid), ("Pad", (pad1[0], flipped * pad1[1]))):
            for axis, expected in zip(("X", "Y"), values):
                assert abs(float(row[f"{name} {axis} (mil)"]) - expected) <= 0.000001, (p["designator"], name)
        assert row["Side"] == ("Bottom" if p["bottom"] else "Top") and int(row["Rotation (deg)"]) == p["rotation"]


def comparable_drawing(data):
    """The archive predates pad frames. Only unwrap centered square quarter turns."""
    def unrotate(match):
        x, y, element = match.groups()
        pad = ElementTree.fromstring(element)
        assert "data-pad" in pad.attrib and "transform" not in pad.attrib
        width = float(pad.attrib["width"])
        assert width == float(pad.attrib["height"])
        for axis, pivot in (("x", x), ("y", y)):
            # Coordinates and sizes in the rectangle are rounded to six places.
            assert abs(float(pad.attrib[axis]) + width / 2 - float(pivot)) < 1e-6
        return element + b"\n"

    return re.sub(rb'<g transform="rotate\(-90 ([^ ]+) ([^)]+)\)">\n(<rect [^>]+/>)\n</g>',
                  unrotate, data)


def check_population(folder, variant):
    project, outputs = folder / "power_io.edaproj", folder / "outputs"
    native = native_reference(project)
    absent = {"R1", "D2"} if variant == "economy" else set()
    assert native["variant"]["name"] == variant
    verify_routed(outputs, state=native, clip_legend=False)
    check_placements(outputs, native, absent)
    check_drawings(outputs, native, absent)
    bom = {d: row for row in table(outputs, "bill-of-materials.csv") for d in row["Designators"].split(", ")}
    assert len(bom) == 17 and {d for d, r in bom.items() if r["Fitted"] == "Not Fitted"} == absent
    assert bom["R1"]["Comment"] == ("1k" if absent else "4.7k")
    report = ReportRows()
    report.feed((outputs / "variant-report.html").read_text())
    assert len(report.rows) == len(bom)
    for designator, base, comment, fitted in report.rows:
        assert (comment, fitted) == (bom[designator]["Comment"], bom[designator]["Fitted"])
    matrix = table(outputs, "consolidated-bom.csv")
    assert [sum(int(row[col]) for row in matrix) for col in ("Base design", "dim", "economy")] == [17, 17, 15]
    archived = json.loads((outputs / "output_manifest.json").read_text())
    fresh = folder / "new"
    result = cli("cli", project, "export", fresh)
    assert result["assembly_variant"] == archived["assembly_variant"]
    verify_routed(fresh, state=native)
    # The archived reports predate per-occurrence identity and source columns.
    # Preserve the full baseline and derive the two additions from this flat fixture.
    paths = {entry["path"] for entry in result["files"]}
    assert paths == {entry["path"] for entry in archived["files"]} | {"variant-occurrences.json"}
    expected_html = (outputs / "variant-report.html").read_bytes().replace(
        b"</tr></thead>", b"<th>Source path</th><th>Parameters</th></tr></thead>"
    ).replace(b"</td></tr>", b"</td><td>Power IO</td><td></td></tr>")
    assert (fresh / "variant-report.html").read_bytes() == expected_html
    sources = {part["designator"]: part["source_component_id"] for part in native["pcb"]["components"]}
    rows = json.loads((fresh / "variant-occurrences.json").read_bytes())
    assert len(rows) == len(bom) and {row["designator"] for row in rows} == set(bom)
    for row in rows:
        name = row["designator"]
        assert row == {
            "designator": name, "id": sources[name], "path": "Power IO",
            "fitted": name not in absent, "comment": bom[name]["Comment"],
            "override": native["variant"]["parts"].get(sources[name]),
            "parameters": {}, "manufacturer": "", "mpn": "", "supplier": "", "order_code": "",
        }, name
    for entry in result["files"]:
        if entry["path"] in ("variant-report.html", "variant-occurrences.json"):
            continue
        if entry["path"] == "bill-of-materials.csv":
            expected = table(outputs, entry["path"])
            for row in expected:
                assert int(row["Quantity"]) == len(row["Designators"].split(", "))
                if row["Fitted"] == "Not Fitted":
                    row["Quantity"] = "0"
            assert table(fresh, entry["path"]) == expected
            continue
        if entry["path"] in ("assembly-top.svg", "assembly-bottom.svg"):
            drawing = (fresh / entry["path"]).read_bytes()
            assert comparable_drawing(drawing) == (outputs / entry["path"]).read_bytes(), entry["path"]
            continue
        # The DRC envelope and release manifest carry the new session revision.
        # The archived top legend predates edge clipping. Both plots are checked above.
        if entry["path"] not in ("drc.json", "top_silkscreen.gbr"):
            assert (fresh / entry["path"]).read_bytes() == (outputs / entry["path"]).read_bytes(), entry["path"]


def main():
    build_verifiers()
    with TemporaryDirectory(prefix="copperfold-variants-") as scratch:
        root = Path(scratch)
        with ZipFile(ROOT / "docs/verification/power-io-variants/desktop-releases.zip") as bundle:
            bundle.extractall(root)
        for name in ("economy", "dim"):
            check_population(root / name, name)
        base = root / "dim/outputs"
        economy = root / "economy/outputs"
        for path in [*base.glob("*.gbr"), *base.glob("*.drl")]:
            same = (economy / path.name).read_bytes() == path.read_bytes()
            assert same == (path.name != "top_paste.gbr"), path.name
        print("Two Power IO releases verified. Economy has 15 placements and dim has 17. Only top paste differs in CAM.")


if __name__ == "__main__":
    main()

"""Independent routed Power IO film connectivity probe. Requires Gerbonara and Shapely 2."""

import json
import subprocess
from collections import defaultdict
from shutil import copytree
from pathlib import Path

from gerbonara import GerberFile, ExcellonFile
from gerbonara.utils import MM
from gerbonara.graphic_primitives import Circle, Rectangle, Line
from shapely import Point, LineString, box, union_all


def outline(p):
    assert p.polarity_dark
    if isinstance(p, Circle):
        return Point(p.x, p.y).buffer(p.r, quad_segs=64)
    if isinstance(p, Rectangle):
        assert p.rotation == 0
        return box(p.x - p.w / 2, p.y - p.h / 2, p.x + p.w / 2, p.y + p.h / 2)
    assert isinstance(p, Line)
    return LineString([(p.x1, p.y1), (p.x2, p.y2)]).buffer(p.width / 2, quad_segs=64)


def read(path, reader):
    return [
        outline(p) for o in reader.open(path).objects for p in o.to_primitives(unit=MM)
    ]


def partition(folder):
    fixture = Path("fixtures/power_io_routed")
    board = json.loads((fixture / "board_layout.json").read_text())
    fps = {
        f["id"]: f
        for f in json.loads((fixture / "footprint_geometry.json").read_text())
    }
    holes = read(folder / "plated.drl", ExcellonFile)
    assert len(holes) == 19
    bores = union_all(holes)
    voids = folder / "nonplated.drl"
    cut = union_all(read(voids, ExcellonFile)) if voids.exists() else None
    pieces = []
    for side in ["top", "bottom"]:
        land = union_all(read(folder / (side + "_copper.gbr"), GerberFile))
        assert land.contains(bores)
        if cut is not None:
            land = land.difference(cut)
        pieces.append(list(land.difference(bores).geoms))
    islands = pieces[0] + pieces[1]
    group = list(range(len(islands)))
    for bore in holes:
        contacts = []
        for side in pieces:
            (hit,) = [p for p in side if p.distance(bore) < 1e-7]
            contacts.append(group[islands.index(hit)])
        a, b = contacts
        group = [a if i == b else i for i in group]
    actual = {}
    expected = {
        (pad["component"], pad["number"]): net["name"]
        for net in board["nets"]
        for pad in net["pads"]
    }
    for c in board["components"]:
        assert not c["bottom"]
        for pad in fps[c["footprint_id"]]["pads"]:
            x, y = pad["x_mm"], pad["y_mm"]
            for _ in range(c["rotation_degrees"] // 90):
                x, y = -y, x
            p = Point(c["x_mm"] + x, c["y_mm"] + y)
            key = c["designator"], pad["number"]
            (idx,) = [
                j
                for j, o in enumerate(pieces[0])
                if o.distance(p) <= min(pad["width_mm"], pad["height_mm"]) / 2
            ]
            actual.setdefault(group[idx], set()).add(key)
    assert len(actual) == len(set(group))
    expected[("U2", "1")] = None
    names = defaultdict(set)
    for key, net in expected.items():
        names[net].add(key)
    return list(actual.values()), names


def cam(folder):
    return json.loads(
        subprocess.check_output(["target/debug/copperfold", "cam", "check", folder])
    )


def verify(folder):
    actual, expected = partition(folder)
    assert len(actual) == len(expected) == 8 and all(
        g in actual for g in expected.values()
    )
    report = cam(folder)
    assert report["comparison"]["status"] == "Compared sites agree"
    terms = report["reference"]["terminals"]
    groups = report["comparison"]["terminals"]
    assert (
        sorted(i for g in groups for i in g)
        == list(range(len(terms)))
        == list(range(43))
    )
    for group in groups:
        (net,) = {terms[i]["net"] for i in group}
        assert {
            (terms[i]["reference"], terms[i]["pin"])
            for i in group
            if terms[i]["reference"] != "VIA"
        } == expected[net]

    def case(name, file, before, after):
        copy = copytree(folder, folder.parent / name)
        path = copy / file
        data = path.read_bytes()
        assert before in data
        path.write_bytes(data.replace(before, after, 1))
        return copy

    top = "top_copper.gbr"
    ipc = "electrical-test.ipc"
    end = b"M02*"
    for name, gap, bridge in [
        ("gap", True, False),
        ("bridge", False, True),
        ("both", True, True),
    ]:
        data = (folder / top).read_bytes()
        if gap:
            data = data.replace(b"X0008000Y0012000D01*", b"X0005500Y0012000D01*", 1)
        if bridge:
            start = b"0008000" if gap else b"0003000"
            data = data.replace(
                end, b"D10*\nX" + start + b"Y0012000D02*\nX0003000Y0014540D01*\nM02*"
            )
        copy = case(name, top, (folder / top).read_bytes(), data)
        actual, _ = partition(copy)
        co = cam(copy)["comparison"]
        assert len(actual) == len(co["terminals"]) == 8 + gap - bridge
        assert bool(co["split_nets"]) == gap and bool(co["shorted_groups"]) == bridge
        assert any(("J1", "1") in g and ("F1", "1") not in g for g in actual) == gap
        assert any(("J1", "2") in g and ("F1", "1") in g for g in actual) == bridge
    for key in [b"J1    -1", b"N/C"]:
        line = next(l for l in (folder / ipc).read_bytes().splitlines(True) if key in l)
        copy = case("omit" + str(len(key)), ipc, line, b"")
        assert cam(copy)["comparison"]["status"].startswith("Incomplete")
    for copy in [
        case("extra", top, end, b"D14*\nX0003000Y0003000D03*\nM02*"),
        case("no-pad", top, b"X0003000Y0012000D03*\n", b""),
        case("duplicate", "plated.drl", b"X0033500Y0012000\n", b""),
        case("offset", ipc, b"X+001181", b"X+001681"),
    ]:
        assert cam(copy)["comparison"]["status"].startswith("Incomplete")
    copy = copytree(folder, folder.parent / "npth")
    (copy / "nonplated.drl").write_text(
        "M48\nMETRIC,TZ\n;FILE_FORMAT=4:3\nFMAT,2\nG90\nT01C1.000\n%\nT01\nX0005500Y0012000\nM30\n"
    )
    groups, _ = partition(copy)
    assert len(groups) == 9 and any(g == {("J1", "1")} for g in groups)
    assert "VIN12" in cam(copy)["comparison"]["split_nets"]
    print(
        "Routed pin partitions and open, short, combined, NPTH, bore and site controls passed"
    )


def clearance(root):
    # Parallel 0.250 mm tracks. 1 um grid, 2 um combined separation uncertainty.
    f = root / "pair.gbr"
    for distance, want in [
        (446, "below"),
        (450, "uncertain"),
        (454, "above"),
        (240, "overlap"),
    ]:
        f.write_text(
            "%FSLAX43Y43*%\n%MOMM*%\n%LPD*%\n%ADD10C,0.250*%\nD10*\n"
            + "".join(f"X0Y{y}D02*\nX2000Y{y}D01*\n" for y in [0, distance])
            + "M02*\n"
        )
        a, b = read(f, GerberFile)
        gap = a.distance(b)
        assert abs(gap - max(0, distance - 250) / 1000) < 1e-9
        result = (
            "overlap"
            if a.intersection(b).area
            else "above" if gap > 0.202 else "below" if gap < 0.198 else "uncertain"
        )
        assert result == want
    print(
        "Clearance at 200 +/- 2 um: 196 below, 200 uncertain, 204 above, 10 um overlap"
    )

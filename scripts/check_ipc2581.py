"""Independent IPC-2581 A review against JSON serialized from native ProjectState.

Run python3 scripts/check_ipc2581.py snapshot.json file.cvg 6 [--power-io].
Also validate the file using the independently supplied XSD (see intelligent-exchange.md).
"""
import argparse
import json
import xml.etree.ElementTree as ET
from collections import Counter
from decimal import Decimal as D, ROUND_HALF_UP
from pathlib import Path
from uuid import UUID


def decode(key, prefix):
    assert key.startswith(prefix), key
    return bytes.fromhex(key[1:]).decode()


def pin(ref):
    return decode(ref.attrib["componentRef"], "C"), decode(ref.attrib["pin"], "P")


def xy(node):
    return D(node.attrib["x"]), D(node.attrib["y"])


def native(point):
    return point["x"], point["y"]


def move(origin, offset, angle, bottom):
    x, y = offset
    x = -x if bottom else x
    dx, dy = {0: (x, y), 90: (-y, x), 180: (-x, -y), 270: (y, -x)}[angle]
    return origin[0] + dx, origin[1] + dy


def shape(node):
    land = node[1]
    if land.tag == "Circle":
        d = D(land.attrib["diameter"])
        return "circle", d, d, None
    w, h = D(land.attrib["width"]), D(land.attrib["height"])
    if land.tag == "RectCenter":
        return "rectangle", w, h, None
    assert land.tag == "RectRound"
    for corner in ["upperLeft", "lowerLeft", "upperRight", "lowerRight"]:
        assert land.get(corner) == "true"
    return "rounded_rectangle", w, h, D(land.attrib["radius"])


def check(state, path, precision, power):
    root = ET.parse(path).getroot()
    for node in root.iter():
        ns, node.tag = node.tag.split("}")
        assert ns == "{http://webstds.ipc.org/2581"
    assert root.tag == "IPC-2581" and root.get("revision") == "A"
    mode = root.find("Content/FunctionMode")
    assert mode.get("mode") == "DESIGN" and mode.get("level") == "1"
    for word in ("unspecified", "envelopes", "UUID", "hex", "mask", "paste"):
        assert word in mode.get("comment")
    unit = root.find("Ecad/CadHeader").attrib["units"]
    mm = {"MILLIMETER": D(1), "INCH": D("25.4")}[unit]
    tick = D(10) ** -precision

    def quantize(millimeters):
        return (millimeters / mm).quantize(tick, rounding=ROUND_HALF_UP)

    def length(value):
        return quantize(value * D("0.00000254"))

    def point(pair):
        return tuple(map(length, pair))

    pcb = state["pcb"]
    board = pcb["board"]
    data = root.find("Ecad/CadData")
    step = data.find("Step")
    assert decode(step.get("name"), "B") == pcb["id"]
    assert root.find("Content/StepRef").get("name") == step.get("name")
    assert xy(step.find("Datum")) == (0, 0)
    boundary = [point(native(p)) for p in board["outline"]]
    assert list(map(xy, step.find("Profile/Polygon"))) == boundary + boundary[:1]
    rows = board.get("stack") or [
        dict(name="Top Layer", copper_um=35, dielectric_um=1530, material="FR-4"),
        dict(name="Bottom Layer", copper_um=35),
    ]
    layers = data.findall("Layer")
    assert all(layer.get("polarity") == "POSITIVE" for layer in layers)
    names = [layer.attrib["name"] for layer in layers]
    assert [e.get("name") for e in root.findall("Content/LayerRef")] == names
    top, core, bottom, drill = names
    assert [decode(k, "L") for k in (top, bottom)] == [r["name"] for r in rows]
    assert [layer.get("side") for layer in layers] == ["TOP", "INTERNAL", "BOTTOM", "ALL"]
    assert [layer.get("layerFunction") for layer in layers] == ["SIGNAL", "DIELBASE", "SIGNAL", "DRILL"]
    assert layers[-1].find("Span").attrib == dict(fromLayer=top, toLayer=bottom)
    stack = data.find("Stackup")
    group = stack.find("StackupGroup")
    assert stack.get("whereMeasured") == "OTHER"
    assert [r.get("layerOrGroupRef") for r in group] == names[:3]
    assert [r.get("materialType") for r in group] == ["Copper", rows[0]["material"], "Copper"]
    sizes = [rows[0]["copper_um"], rows[0]["dielectric_um"], rows[1]["copper_um"]]
    dimensions = [D(r.get("thickness")) for r in group]
    assert dimensions == [quantize(D(d) / 1000) for d in sizes]
    assert sum(dimensions) == D(stack.get("overallThickness")) == D(group.get("thickness"))
    for node in (stack, group):
        assert node.get("tolPlus") == node.get("tolMinus") == "0"

    footprints = {f["id"]: f for f in state["footprints"]["footprints"]}
    packages = {}
    local = {}
    for package in step.findall("Package"):
        key = package.get("name")
        uid, label = key[1:].split("_")
        fp = footprints[str(UUID(uid))]
        assert key.startswith("F") and bytes.fromhex(label).decode() == fp["name"]
        assert key not in packages
        packages[key] = fp["id"]
        pins = package.findall("Pin")
        assert len(pins) == len(fp["pads"])
        bounds = list(map(xy, package.find("Outline/Polygon")))
        assert len(bounds) == 5 and bounds[0] == bounds[-1]
        for node in pins:
            number = decode(node.get("number"), "P")
            pad, = [p for p in fp["pads"] if p["number"] == number]
            assert (key, number) not in local
            x, y = xy(node.find("Location"))
            assert (x, y) == point(native(pad["position"]))
            assert node.get("type") == ("THRU" if pad["drill"] else "SURFACE")
            w, h = pad["width"], pad["height"]
            r = None
            if pad["shape"] == "rounded_rectangle":
                r = length(pad.get("corner_radius") or D(min(w, h)) / 4)
            assert shape(node) == (pad["shape"], length(w), length(h), r)
            for axis, center, size in [(0, x, w), (1, y, h)]:
                assert bounds[0][axis] <= center - length(size) / 2
                assert bounds[2][axis] >= center + length(size) / 2
            local[key, number] = (x, y)

    components = {c["designator"]: c for c in pcb["components"]}
    assert Counter(packages.values()) == Counter(set(c["footprint_id"] for c in components.values()))
    assert Counter(decode(c.get("refDes"), "C") for c in step.findall("Component")) == Counter(components.keys())
    nets = {n["id"]: n["name"] for n in pcb["nets"]}
    pads = {(p["component_id"], p["footprint_pad_id"]): p for p in pcb["pads"]}
    expected, actual = Counter(), Counter()
    membership = {}
    for node in step.findall("Component"):
        label = decode(node.get("refDes"), "C")
        c = components[label]
        key = node.get("packageRef")
        assert packages[key] == c["footprint_id"] and node.get("part") == c["source_component_id"]
        back, angle = c["bottom"], c["rotation"]
        assert node.get("layerRef") == (bottom if back else top)
        assert node.find("Xform").attrib == dict(rotation=str(angle), mirror=str(back).lower())
        origin = native(c["position"])
        assert xy(node.find("Location")) == point(origin)
        for land in footprints[c["footprint_id"]]["pads"]:
            number = land["number"]
            pad = pads.pop((c["id"], land["id"]))
            assert number == pad["number"]
            membership[pad["id"]] = (label, number)
            net = nets.get(pad["net_id"])
            pos = point(move(origin, native(land["position"]), angle, back))
            composed = move(point(origin), local[key, number], angle, back)
            assert max(abs(a-b) for a, b in zip(pos, composed)) <= tick
            w, h = land["width"], land["height"]
            if angle % 180:
                w, h = h, w
            r = None
            if land["shape"] == "rounded_rectangle":
                r = length(land.get("corner_radius") or D(min(w, h)) / 4)
            for bit, foil in enumerate((bottom, top) if back else (top, bottom)):
                if land["layer_mask"] & (1 << bit):
                    expected[foil, net, "TERMINATION", pos, (label, number),
                             (land["shape"], length(w), length(h), r)] += 1
            if land["drill"]:
                expected[drill, net, pad["id"], pos, length(land["drill"])] += 1
    assert not pads
    assert len(step.findall("LogicalNet")) == len(nets)
    for n in pcb["nets"]:
        logical, = [e for e in step.findall("LogicalNet") if decode(e.get("name"), "N") == n["name"]]
        assert Counter(map(pin, logical)) == Counter(membership[k] for k in n["member_pad_ids"])
    for v in pcb["vias"]:
        net, pos, d = nets[v["net_id"]], point(native(v["position"])), length(v["diameter"])
        assert v["layer_mask"] == 3
        for foil in (top, bottom):
            expected[foil, net, "VIA", pos, None, ("circle", d, d, None)] += 1
        expected[drill, net, v["id"], pos, length(v["drill"])] += 1
    for t in pcb["tracks"]:
        foil = {"top_copper": top, "bottom_copper": bottom}[t["layer"]]
        pts = [point(native(v)) for v in t["vertices"]]
        for a, b in zip(pts, pts[1:]):
            assert a != b
            expected[foil, nets[t["net_id"]], a, b, length(t["width"])] += 1

    for layer in step.findall("LayerFeature"):
        foil = layer.attrib["layerRef"]
        for item in layer:
            assert item.get("polarity", "POSITIVE") == "POSITIVE"
            net = decode(item.get("net"), "N") if "net" in item.attrib else None
            obj, = item
            if obj.tag == "Pad":
                ref = obj.find("PinRef")
                actual[foil, net, item.get("padUsage"), xy(obj.find("Location")),
                       pin(ref) if ref is not None else None, shape(obj)] += 1
            elif obj.tag == "Hole":
                assert obj.get("platingStatus") == "PLATED"
                assert obj.get("plusTol") == obj.get("minusTol") == "0"
                actual[foil, net, str(UUID(obj.get("name")[1:])), xy(obj), D(obj.get("diameter"))] += 1
            else:
                line, = obj
                assert line.tag == "Line" and line.find("LineDesc").get("lineEnd") == "ROUND"
                x, y, u, v = [D(line.attrib[k]) for k in ("startX", "startY", "endX", "endY")]
                actual[foil, net, (x, y), (u, v), D(line.find("LineDesc").get("lineWidth"))] += 1
    assert actual == expected, (actual - expected, expected - actual)
    hits = step.findall(".//Hole")
    if power:
        assert [len(components), len(nets), len(packages), len(membership), len(hits)] == [17, 7, 10, 35, 19]
        assert len(pcb["vias"]) == 8 and len(set(map(xy, hits))) == 17
    print(unit, len(components), "components,", len(nets), "nets,", len(hits), "drills,", actual.total(), "features")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization to enable checks")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("file", type=Path)
    parser.add_argument("precision", type=int, choices=range(3, 7))
    parser.add_argument("--power-io", action="store_true")
    args = parser.parse_args()
    check(json.loads(args.snapshot.read_text(encoding="utf-8")), args.file, args.precision, args.power_io)

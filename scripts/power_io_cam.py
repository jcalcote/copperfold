"""Compare decoded Power IO Gerber and Excellon geometry to the saved native board."""
from collections import Counter
from itertools import pairwise
import math

from gerbonara import ExcellonFile, GerberFile
from gerbonara.apertures import ApertureMacroInstance, CircleAperture, RectangleAperture, ObroundAperture
from gerbonara.graphic_objects import Flash, Line
from gerbonara.graphic_primitives import Circle, Rectangle
from gerbonara.utils import MM


# The project-owned Power IO legend. Each integer encodes a five-pixel scanline.
GLYPHS = {
    "C": [14, 17, 16, 16, 16, 17, 14], "D": [30, 17, 17, 17, 17, 17, 30],
    "F": [31, 16, 16, 30, 16, 16, 16], "J": [7, 2, 2, 2, 18, 18, 12],
    "P": [30, 17, 17, 30, 16, 16, 16], "R": [30, 17, 17, 30, 20, 18, 17],
    "T": [31, 4, 4, 4, 4, 4, 4], "U": [17, 17, 17, 17, 17, 17, 14],
    "1": [4, 12, 4, 4, 4, 4, 14], "2": [14, 17, 1, 2, 4, 8, 31],
    "3": [30, 1, 1, 14, 1, 1, 30], "4": [2, 6, 10, 18, 31, 2, 2],
    "5": [31, 16, 16, 30, 1, 1, 30], "6": [14, 16, 16, 30, 17, 17, 14],
}


def mm(native):
    return native * 127 / 50_000_000


def point(p):
    return mm(p["x"]), mm(p["y"])


def micron(mm_value):
    return int(math.copysign(math.floor(abs(mm_value) * 1000 + 0.5), mm_value))


def item(kind, *dimensions):
    return (kind, *map(micron, dimensions))


def stroke(start, end, width):
    a, b = sorted((start, end))
    return item("line", *a, *b, width)


def expected_geometry(state, *, archived_y_down=False):
    pcb = state["pcb"]
    images = {name: Counter() for name in (
        "top_copper", "bottom_copper", "top_mask", "bottom_mask", "board_outline",
        "top_silkscreen", "bottom_silkscreen", "top_paste", "bottom_paste", "plated", "nonplated")}
    components = {c["id"]: c for c in pcb["components"]}
    variant = state.get("variant") or {}
    absent = {key for key, part in variant.get("parts", {}).items() if part["not_fitted"] and variant.get("vary_paste")}
    lands = {(f["id"], p["id"]): p for f in state["footprints"] for p in f["pads"]}

    radial_offsets = {(kind, side): 0.0 for kind in ("mask", "paste") for side in ("top", "bottom")}
    for rule in pcb["applied_constraints"]:
        for kind, side in radial_offsets:
            if rule["scope_kind"] == "project" and rule["rule_id"] == f"{kind.upper()}_EXPANSION_{side.upper()}":
                radial_offsets[kind, side] = float(rule["value"]) * {"mm": 1.0, "mil": 0.0254}[rule["unit"]]

    def flash(shape, center, dimensions, layers, paste=False, pad=None, tented=(False,False), process=None, rotated=False):
        for bit, side in ((1, "top"), (2, "bottom")):
            if not layers & bit:
                continue
            images[f"{side}_copper"][item(shape, *center, *dimensions)] += 1
            for kind in ("mask", "paste") if paste else ("mask",):
                if kind == "mask" and tented[bit-1]:
                    continue
                aperture = (process or {}).get(kind)
                if aperture == "Closed":
                    continue
                if isinstance(aperture, dict):
                    window = aperture["Window"]
                    w, h, r = (mm(window[key]) for key in ("width", "height", "radius"))
                    if rotated:
                        w, h = h, w
                    opening = item("rounded_rectangle", *center, w, h, r) if r else item("rectangle", *center, w, h)
                    images[f"{side}_{kind}"][opening] += 1
                    continue
                local = (pad or {}).get(f"{kind}_expansion")
                radial = radial_offsets[kind, side] if local is None else mm(local)
                spans = [length + 2 * radial for length in dimensions[:2]]
                if min(spans) <= 0:
                    continue
                opening = shape
                if shape == "rounded_rectangle":
                    radius = dimensions[2] + radial
                    if radius > 0:
                        spans.append(radius)
                    else:
                        opening = "rectangle"
                images[f"{side}_{kind}"][item(opening, *center, *spans)] += 1

    for binding in pcb["pads"]:
        c = components[binding["component_id"]]
        p = lands[c["footprint_id"], binding["footprint_pad_id"]]
        x, y = point(p["position"])
        w, h = mm(p["width"]), mm(p["height"])
        mask = p["layer_mask"]
        if c["bottom"]:
            x = -x
            mask = (mask & 1) * 2 + (mask & 2) // 2
        assert c["rotation"] in (0, 90, 180, 270)
        for _ in range(c["rotation"] // 90):
            x, y, w, h = -y, x, h, w
        x += mm(c["position"]["x"])
        y += mm(c["position"]["y"])
        shape = p["shape"]
        dims = {"circle": (w,), "rectangle": (w, h), "obround": (w, h), "rounded_rectangle": (w, h, mm(p["corner_radius"]) if "corner_radius" in p else min(w, h)/4)}
        flash(shape, (x, y), dims[shape], mask, paste=not p["drill"] and mask in (1, 2) and c["source_component_id"] not in absent, pad=binding, process=p.get("process"), rotated=c["rotation"] in (90, 270))
        if p["drill"]:
            images["plated"][item("hole", x, y, mm(p["drill"]))] += 1
    for via in pcb["vias"]:
        center = point(via["position"])
        flash("circle", center, (mm(via["diameter"]),), via["layer_mask"], tented=via.get("tented",(False,False)))
        images["plated"][item("hole", *center, mm(via["drill"]))] += 1
    for hole in pcb["board"]["mounting_holes"]:
        images["nonplated"][item("hole", *point(hole["position"]), mm(hole["diameter"]))] += 1
    for track in pcb["tracks"]:
        for a, b in pairwise(map(point, track["vertices"])):
            images[track["layer"]][stroke(a, b, mm(track["width"]))] += 1
    outline = list(map(point, pcb["board"]["outline"]))
    for a, b in pairwise(outline + outline[:1]):
        images["board_outline"][stroke(a, b, 0.1)] += 1
    for c in components.values():
        side = "bottom" if c["bottom"] else "top"
        direction = -1 if c["bottom"] else 1
        ox, oy = point(c["position"])
        fp = next(f for f in state["footprints"] if f["id"] == c["footprint_id"])
        for line in fp.get("legend", []):
            vertices = []
            for x, y in map(point, line["vertices"]):
                x *= direction
                for _ in range(c["rotation"] // 90):
                    x, y = -y, x
                vertices.append((ox + x, oy + y))
            for a, b in pairwise(vertices):
                images[f"{side}_silkscreen"][stroke(a, b, mm(line["width"]))] += 1
        style = c.get("legend")
        if style and not style["visible"]:
            continue
        width = mm(style["stroke"]) if style else 0.12
        pixel = (mm(style["height"]) - width) / 6 if style else 0.28

        def label_point(x, y):
            if not style:
                return ox + direction*(2 + x), oy + 2 + y
            for _ in range(style["rotation"] // 90):
                x, y = -y, x
            dx, dy = point(style["offset"])
            x, y = direction*(dx+x), dy+y
            for _ in range(c["rotation"] // 90):
                x, y = -y, x
            return ox+x, oy+y

        for i, char in enumerate(c["designator"]):
            for row, bits in enumerate(GLYPHS[char]):
                for col in range(5):
                    if bits & (16 >> col):
                        x, y = (6*i + col)*pixel, (row if archived_y_down else 6-row)*pixel
                        images[f"{side}_silkscreen"][stroke(label_point(x,y), label_point(x+0.75*pixel,y),width)] += 1
    return images


def verify_rounded_macro(aperture):
    # Check the expanded Gerber geometry too. Correct parameters alone cannot
    # detect a missing corner or an incorrectly sized rectangle in the macro.
    w, h, r = aperture.parameters
    parts = list(aperture.flash(0, 0, MM, True))
    assert len(parts) == 6 and all(p.polarity_dark for p in parts)
    circles = Counter(item("corner", p.x, p.y, p.r) for p in parts if isinstance(p, Circle))
    rects = Counter(item("rect", p.x, p.y, p.w, p.h) for p in parts if isinstance(p, Rectangle))
    assert all(p.rotation == 0 for p in parts if isinstance(p, Rectangle))
    assert circles == Counter(item("corner", sx*(w/2-r), sy*(h/2-r), r)
                              for sx in (-1, 1) for sy in (-1, 1))
    assert rects == Counter([item("rect", 0, 0, w, h-2*r), item("rect", 0, 0, w-2*r, h)])


def gerber_objects(path):
    for o in GerberFile.open(path).objects:
        ap = o.aperture
        assert o.polarity_dark and o.unit == MM and ap.unit == MM
        if isinstance(o, Line):
            assert isinstance(ap, CircleAperture) and not ap.hole_dia
            yield stroke((o.x1, o.y1), (o.x2, o.y2), ap.diameter)
        elif isinstance(o, Flash):
            if isinstance(ap, ApertureMacroInstance):
                verify_rounded_macro(ap)
                yield item("rounded_rectangle", o.x, o.y, *ap.parameters)
            elif isinstance(ap, CircleAperture) and not ap.hole_dia:
                yield item("circle", o.x, o.y, ap.diameter)
            elif isinstance(ap, ObroundAperture) and not ap.hole_dia:
                yield item("obround", o.x, o.y, ap.w, ap.h)
            elif isinstance(ap, RectangleAperture) and not ap.hole_dia:
                yield item("rectangle", o.x, o.y, ap.w, ap.h)
            else:
                raise AssertionError(f"{path}: unexpected aperture {ap}")
        else:
            raise AssertionError(f"{path}: unexpected Gerber object {o}")


def verify_geometry(folder, state, *, archived_y_down=False):
    expected = expected_geometry(state, archived_y_down=archived_y_down)
    files = {}
    for name, objects in expected.items():
        drill = name in ("plated", "nonplated")
        if not drill and name not in state["gerber_layers"]:
            continue
        if drill and not objects:
            continue
        path = folder / (name + (".drl" if drill else ".gbr"))
        files[path.name] = objects.total()
        if drill:
            actual = Counter()
            for hit in ExcellonFile.open(path).objects:
                assert isinstance(hit, Flash) and hit.unit == MM and hit.tool.unit == MM
                actual[item("hole", hit.x, hit.y, hit.tool.diameter)] += 1
        else:
            actual = Counter(gerber_objects(path))
        if objects != actual:
            raise AssertionError(f"{path.name}: missing {list((objects-actual).items())[:3]}, "
                                 f"unexpected {list((actual-objects).items())[:3]}")
    assert set(files) == {p.name for p in folder.iterdir() if p.suffix in (".drl", ".gbr")}
    print(f"Native geometry matched at 0.001 mm in {folder}: {files}")
    return files

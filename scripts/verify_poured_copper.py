#!/usr/bin/env python3
"""Check two-layer CAM connectivity from a saved project and its output folder.

Run with gerbonara 1.6.3 and shapely 2.2.0. Curved regions and non-orthogonal
apertures are outside this profile. This is a terminal connectivity test only.
"""
import argparse
from collections import defaultdict
import json
from pathlib import Path
import subprocess

from gerbonara import ExcellonFile, GerberFile
from gerbonara.graphic_primitives import ArcPoly, Circle, Line, Rectangle
from shapely import LineString, Point, Polygon, STRtree, box, union_all

from power_io_cam import point


def shape(p):
    if isinstance(p, ArcPoly) and not any(p.arc_centers):
        return Polygon(p.outline).buffer(0)
    if isinstance(p, Circle):
        return Point(p.x, p.y).buffer(p.r)
    if isinstance(p, Line):
        return LineString([(p.x1, p.y1), (p.x2, p.y2)]).buffer(p.width / 2)
    if isinstance(p, Rectangle) and not p.rotation:
        return box(p.x - p.w/2, p.y - p.h/2, p.x + p.w/2, p.y + p.h/2)
    raise ValueError(f"Unsupported Gerber primitive {p!r}")


def bores(path):
    if path.exists():
        for obj in ExcellonFile.open(path).objects:
            axis = (LineString([(obj.x1, obj.y1), (obj.x2, obj.y2)])
                    if hasattr(obj, "x1") else Point(obj.x, obj.y))
            yield axis.buffer(obj.aperture.diameter / 2)


def layer(path, holes):
    body = Polygon()
    dark = []
    for obj in GerberFile.open(path).objects:
        for p in obj.to_primitives():
            if p.polarity_dark:
                dark.append(shape(p))
            else:
                if dark:
                    body = body.union(union_all(dark))
                    dark.clear()
                body = body.difference(shape(p))
    copper = body.union(union_all(dark)).difference(holes)
    return STRtree(list(getattr(copper, "geoms", [copper])))


def terminals(state):
    pcb = state["pcb"]
    components = {c["id"]: c for c in pcb["components"]}
    lands = {(f["id"], p["id"]): p for f in state["footprints"] for p in f["pads"]}
    for pad in pcb["pads"]:
        if not pad.get("net_id"):
            continue
        c = components[pad["component_id"]]
        land = lands[c["footprint_id"], pad["footprint_pad_id"]]
        x, y = point(land["position"])
        mask = land["layer_mask"] & 3
        if c["bottom"]:
            x = -x
            mask = (mask & 1) * 2 + (mask & 2) // 2
        for _ in range(c["rotation"] // 90):
            x, y = -y, x
        cx, cy = point(c["position"])
        yield pad, mask, Point(x + cx, y + cy)
    for via in pcb["vias"]:
        yield via, via["layer_mask"] & 3, Point(*point(via["position"]))


def verify(state, folder):
    plated = list(bores(folder / "plated.drl"))
    holes = union_all(plated + list(bores(folder / "nonplated.drl")))
    drills = STRtree(plated)
    layers = [layer(folder / f"{side}_copper.gbr", holes) for side in ("top", "bottom")]
    links = defaultdict(set)
    nets = defaultdict(set)
    count = 0
    for obj, mask, location in terminals(state):
        # A via in a surface land also removes the copper at its exact center.
        hits = drills.query(location, predicate="intersects")
        if mask == 3 or len(hits):
            if len(hits) != 1:
                raise ValueError(f"Expected one plated bore at {obj['id']}")
            location = plated[hits[0]].buffer(0.001)
        nodes = {(side, i) for side, tree in enumerate(layers) if mask & (1 << side)
                 for i in tree.query(location, predicate="intersects")}
        if not mask or len(nodes) != mask.bit_count():
            raise ValueError(f"Missing or ambiguous copper at {obj['id']}")
        for node in nodes:
            links[node].update(nodes)
        nets[obj["net_id"]].update(nodes)
        count += 1
    owners = {}
    for net, nodes in nets.items():
        todo = [next(iter(nodes))]
        seen = set()
        while todo:
            node = todo.pop()
            if node in seen:
                continue
            seen.add(node)
            if owners.setdefault(node, net) != net:
                raise ValueError(f"Short between {net} and {owners[node]}")
            todo.extend(links[node] - seen)
        if nodes - seen:
            raise ValueError(f"Disconnected copper on {net}")
    if not nets:
        raise ValueError("No assigned terminals")
    print(f"Verified {count} terminals on {len(nets)} nets")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    native = subprocess.check_output([
        "cargo", "run", "--locked", "--quiet", "-p", "eda-engine",
        "--example", "cam_reference", "--", args.project.resolve(),
    ], cwd=Path(__file__).resolve().parents[1])
    verify(json.loads(native), args.folder)

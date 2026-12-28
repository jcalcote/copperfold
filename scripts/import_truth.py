"""Independent CM5 IO Rev 2 and multichannel mixer measurements for qualify_imports.py."""

from collections import Counter, defaultdict
from functools import partial
from dataclasses import replace
from copy import deepcopy
import math
import csv
import json
import xml.etree.ElementTree as ET

from audit_kicad_013_compare import children, field, exclusion_rows, parse_sexp, plot_origin_nm
from gerbonara.excellon import ExcellonFile
from gerbonara.apertures import CircleAperture
from gerbonara.graphic_objects import Flash, Line, Region
from gerbonara.rs274x import GerberFile

LAYERS = {"F.Cu": "top_copper", "In1.Cu": "inner_1", "In2.Cu": "inner_2", "B.Cu": "bottom_copper"}


def native(origin, x, y, *_):
    # Edge.Cuts lower left in the source's down-positive frame, mm.
    return (
        round(x * 1e6 / 2.54) - round(origin[0] * 1e6 / 2.54),
        round(origin[1] * 1e6 / 2.54) - round(y * 1e6 / 2.54),
    )


def point(p):
    return p["x"], p["y"]


def delta(a, b):
    return [a.total(), b.total(), (a & b).total(), list((a - b).items())[:1], list((b - a).items())[:1]]


def source(root, b):
    mixer = root.name == "multichannel"
    stem = "multichannel_mixer" if mixer else "CM5IO"
    position = partial(native, (89.46, 154.66) if mixer else (79, 160))
    raw = root / "oracle-retired"
    pcb = parse_sexp((raw / (stem + ".kicad_pcb")).read_text())
    pro = json.loads((raw / (stem + ".kicad_pro")).read_text())
    settings = pro["board"]["design_settings"]
    assert sorted(settings["drc_exclusions"]) == sorted(exclusion_rows(b["board"]["routing"]["import_notes"]))
    if mixer:
        assert not children(field(pcb, "setup"), "stackup")
        assert [r["layer"] for r in b["board"]["stack"]] == ["top_copper", "bottom_copper"]
        assert sum(r["copper_um"] + r["dielectric_um"] for r in b["board"]["stack"]) == round(
            field(field(pcb, "general"), "thickness")[0] * 1000
        )
    else:
        stack = field(field(pcb, "setup"), "stackup")
        rows = b["board"]["stack"]
        assert [r["layer"] for r in rows] == [LAYERS[l[1]] for l in stack if l[1] in LAYERS]
        assert [r["copper_um"] for r in rows] == [
            round(field(l, "thickness")[0] * 1000) for l in stack if l[1] in LAYERS
        ]
        assert [r["dielectric_um"] for r in rows] == [
            round(field(l, "thickness")[0] * 1000) for l in stack if str(l[1]).startswith("dielectric")
        ] + [0]
    xml = ET.parse(root / "net.xml")
    refs = {c.get("ref"): c for c in xml.findall("./components/comp")}
    groups = Counter(
        tuple(sorted((p.get("ref"), p.get("pin")) for p in n.findall("node")))
        for n in xml.findall("./nets/net")
    )
    pads = defaultdict(set)
    footprints = {field(fp, "property")[1]: fp for fp in children(pcb, "footprint")}
    for name, fp in footprints.items():
        for p in children(fp, "pad"):
            if p[1] and children(p, "net"):
                pads[field(p, "net")[0]].add((name, str(p[1])))
    truth = {tuple(sorted(v)): k for k, v in pads.items()}
    assert Counter(list(truth)) == groups
    components = {c["id"]: c["designator"] for c in b["components"]}
    assert (
        set(components.values())
        == set(footprints) - {"REF**"}
        == {r for r, c in refs.items() if c.find("property[@name='exclude_from_board']") is None}
    )
    for c in b["components"]:
        f = footprints[c["designator"]]
        at = field(f, "at")
        assert (point(c["position"]), c["rotation"], c["bottom"]) == (
            position(*at),
            (at + [0])[2] % 360,
            field(f, "layer") == ["B.Cu"],
        ), c["designator"]
    members = {p["id"]: (components[p["component_id"]], p["number"]) for p in b["pads"]}
    nets = {n["id"]: truth[tuple(sorted(set(members[i] for i in n["member_pad_ids"])))] for n in b["nets"]}
    assert Counter(nets.values()) == Counter(k for k, v in pads.items() if len(v) > 1)
    print("groups", len(nets), "singletons", len(groups) - len(nets))
    expected = Counter(
        (
            field(t, "net")[0],
            LAYERS[field(t, "layer")[0]],
            round(field(t, "width")[0] * 1e6),
            position(*field(t, "start")),
            position(*field(t, "end")),
        )
        for t in children(pcb, "segment")
    )
    actual = Counter(
        (nets[t["net_id"]], t["layer"], t["width_nm"], *map(point, t["vertices"])) for t in b["tracks"]
    )
    print("segments", delta(expected, actual))
    assert not (actual - expected) and all(t[-1] == t[-2] for t in expected - actual)
    expected = Counter(
        (
            field(v, "net")[0],
            position(*field(v, "at")),
            round(field(v, "size")[0] * 1e6),
            round(field(v, "drill")[0] * 1e6),
        )
        for v in children(pcb, "via")
    )
    actual = Counter(
        (nets[v["net_id"]], point(v["position"]), v["diameter_nm"], v["drill_nm"]) for v in b["vias"]
    )
    print("vias", delta(expected, actual))
    assert expected == actual
    expected = {}
    for arc in children(pcb, "arc"):
        key = (
            field(arc, "net")[0],
            LAYERS[field(arc, "layer")[0]],
            round(field(arc, "width")[0] * 1e6),
            position(*field(arc, "start")),
            position(*field(arc, "end")),
        )
        assert key not in expected
        expected[key] = position(*field(arc, "mid"))
    for arc in b["board"]["primitives"]:
        if not arc.get("routed"):
            continue
        center, _, start, end = map(point, arc["points"])
        mid = expected.pop((nets[arc["net_id"]], arc["face"] + "_copper", arc["width_nm"], start, end))
        radii = [math.dist(p, center) for p in (start, mid, end)]
        assert max(radii) - min(radii) < 4, radii
        assert arc["clockwise"] == (
            (mid[0] - start[0]) * (end[1] - start[1]) < (mid[1] - start[1]) * (end[0] - start[0])
        )
    assert not expected


def repour(before, after, plan, board):
    """Compare the complete ordered native copper stream in millimeters."""
    from shapely.geometry import LineString, Polygon

    layer = plan["track"]["layer"]
    offset = plot_origin_nm(before)
    assert plot_origin_nm(after) == offset
    track = LineString(
        [
            tuple((v[axis] * 2.54 - shift) / 1e6 for axis, shift in zip("xy", offset))
            for v in plan["track"]["vertices"]
        ]
    )
    pours = [p for p in board["board"]["pours"]["polygons"] if p["layer"] == layer]
    gap = max(
        plan["limits"]["dimensions_um"]["clearance"] / 1000, max(p["clearance"] for p in pours) * 2.54e-6
    )
    old, new = [gap + plan["width_um"][k] / 2000 for k in "AB"]
    # Include the neck removal and reconstruction on either side of the
    # clearance boundary. Outside this band permit one native grid unit
    # plus Gerber nm quantization, with a separate changed-area ceiling.
    local = track.buffer(old + 2 * max(p["neck"] for p in pours) * 2.54e-6)

    def objects(folder):
        return GerberFile.open(folder / (layer + ".gbr")).objects

    changed = regions = resized = 0
    for x, y in zip(objects(before), objects(after), strict=True):
        assert type(x) is type(y) and type(x) in (Line, Flash, Region)
        assert x.polarity_dark == y.polarity_dark and x.unit == y.unit
        if type(x) is not Region:
            # Gerbonara aperture equality includes macro primitives, parameters,
            # holes and dimensions but ignores the assigned D-code number.
            if type(x) is Flash:
                assert (x.x, x.y) == (y.x, y.y) and x.aperture == y.aperture
                continue
            assert (x.x1, x.y1, x.x2, x.y2) == (y.x1, y.y1, y.x2, y.y2)
            if x.aperture != y.aperture:
                assert type(x.aperture) is CircleAperture and x.polarity_dark
                assert x.aperture.diameter == plan["width_um"]["A"] / 1000
                assert replace(x.aperture, diameter=plan["width_um"]["B"] / 1000) == y.aperture
                assert LineString([(x.x1, x.y1), (x.x2, x.y2)]).hausdorff_distance(track) < 0.000004
                resized += 1
            continue
        regions += 1
        assert not any(x.arc_centers + y.arc_centers)
        if x.outline == y.outline:
            continue
        p, q = Polygon(x.outline), Polygon(y.outline)
        assert p.is_valid and q.is_valid
        if not x.polarity_dark:
            p, q = q, p
            expected = (new, old)
        else:
            expected = (old, new)
        for contour, d in zip((p, q), expected):
            assert abs(contour.boundary.distance(track) - d) < 0.000004
        # Narrowing the route frees space for copper. No material loss,
        # no change to remote boundaries and no repour inside clearance.
        change = p.symmetric_difference(q)
        assert change.distance(track) >= new - 0.000004
        assert p.difference(q).area < 0.000004
        assert change.difference(local).area < 0.000004
        assert p.boundary.difference(local).hausdorff_distance(q.boundary.difference(local)) < 0.000004
        assert p.boundary.hausdorff_distance(q.boundary) <= 2 * (old - new)
        changed += 1
    assert changed and resized == 1
    print("Local repours", changed, "of", regions, "regions")


def cam(root, out, width):
    mixer = root.name == "multichannel"
    films = root / "films"
    origin = plot_origin_nm(out)

    def flash_size(o):
        (x, y), (x2, y2) = o.bounding_box()
        return round((x2 - x) * 1000), round((y2 - y) * 1000)

    def objects(f, offset, drill=False):
        def xy(x, y):
            return (round((x + offset[0]) * 1000), round((y + offset[1]) * 1000))

        for o in (ExcellonFile if drill else GerberFile).open(f).objects:
            if type(o).__name__ == "Flash":
                a = o.aperture
                yield ("flash", xy(o.x, o.y), round(a.diameter * 1000) if drill else flash_size(o))
            elif type(o).__name__ == "Line" and hasattr(o.aperture, "diameter"):
                yield (
                    "line",
                    tuple(sorted((xy(o.x1, o.y1), xy(o.x2, o.y2)))),
                    round(o.aperture.diameter * 1000),
                )
            elif drill:
                raise AssertionError(o)

    critical = None
    for ext, name in [
        ("-PTH.drl", "plated"),
        ("-NPTH.drl", "nonplated"),
        (".gtl", "top_copper"),
        (".gbl", "bottom_copper"),
        (".g1", "inner_1_copper"),
        (".g2", "inner_2_copper"),
        (".gts", "top_mask"),
        (".gbs", "bottom_mask"),
        (".gtp", "top_paste"),
        (".gbp", "bottom_paste"),
    ]:
        drill = ext.endswith("drl")
        if mixer and name.startswith("inner"):
            continue
        a = Counter(objects(next(films.glob("*" + ext)), (-89.46, 154.66) if mixer else (-79, 160), drill))
        if name == "nonplated" and mixer:
            assert not a and not (out / "nonplated.drl").exists()
            continue
        b = Counter(
            objects(out / (name + (".drl" if drill else ".gbr")), tuple(i / 1e6 for i in origin), drill)
        )
        if name == ("bottom_copper" if mixer else "top_copper"):
            target = ((93535, 44515), (98175, 44515)) if mixer else ((79980, 83300), (97400, 83300))
            assert [k[2] for k in a.elements() if k[1] == target] == [500 if mixer else 130]
            assert [k[2] for k in b.elements() if k[1] == target] == [width]
            # Ignore aperture renumbering. The selected stroke alone may
            # change among circular strokes in the affected copper film.
            critical = Counter({k: v for k, v in b.items() if k[0] == "line" and k[1] != target})

        def relevant(table):
            return Counter({k: v for k, v in table.items() if drill or k[0] == "flash"})

        a, b = relevant(a), relevant(b)
        remaining = b - a
        missed = []
        for kind, p, size in (a - b).elements():
            near = next(
                (
                    k
                    for k in remaining
                    if remaining[k]
                    and kind == k[0]
                    and k[2] == size
                    and kind == "flash"
                    and max(abs(x - y) for x, y in zip(k[1], p)) <= 1
                ),
                None,
            )
            if near:
                remaining[near] -= 1
            else:
                missed.append((kind, p, size))
        assert not missed and not remaining.total(), (name, missed[:1], list(remaining.elements())[:1])
        print(
            name, "exact", sum((a & b).values()), "of", a.total(), "(µm grid, remaining flashes within 1 µm)"
        )
    assert critical
    return critical


def read(path):
    return json.loads(path.read_bytes())


def assembly(out, xml, board, plan, k):
    manifest = read(out / "output_manifest.json")
    assert {p["generator"]: p["applied"] for p in manifest["populations"]} == dict.fromkeys(
        ["bom", "pick_place"], plan["jobs"]["variant"]
    )
    fitted = {
        c.get("ref") for c in xml.findall("./components/comp") if c.find("property[@name='dnp']") is None
    } - set(plan["omit"][k])
    with (out / "bill-of-materials.csv").open() as f:
        refs = []
        bom = {}
        for row in csv.DictReader(f):
            items = row["Designators"].split(", ")
            assert len(items) == int(row["Quantity"])
            refs.extend(items)
            for ref in items:
                bom[ref] = {k: v for k, v in row.items() if k not in ("Quantity", "Designators")}
        assert Counter(refs) == Counter(fitted)
    components = {c["designator"]: c for c in board["components"]}
    with (out / "pick-place.csv").open() as f:
        rows = list(csv.DictReader(f))
    assert Counter(r["Designator"] for r in rows) == Counter(fitted & components.keys())
    for r in rows:
        part = components[r["Designator"]]
        assert int(r["Rotation (deg)"]) == part["rotation"]
        assert r["Side"] == ("Bottom" if part["bottom"] else "Top")
        for axis in "XY":
            assert abs(float(r[f"Ref {axis} (mm)"]) * 1e6 - part["position"][axis.lower()] * 2.54) < 1
    print(k, "BOM", len(refs), "positions", len(rows))
    return bom, {r["Designator"]: r for r in rows}


def retained(before, after, omitted):
    for source, actual in zip(before, after, strict=True):
        assert actual == {
            ref: fields for ref, fields in source.items() if ref not in omitted
        }, "changed retained assembly fields"


def same_board(original, actual, plan, k):
    # Construct the *entire* expected board independently of any observed diff.
    expected = deepcopy(original)
    width = plan["width_um"][k] * 1000
    (t,) = [t for t in expected["tracks"] if t["id"] == plan["track"]["id"]]
    t.update(width=round(width / 2.54), width_nm=width)
    assert actual.keys() == expected.keys()
    for field in expected.keys() - {"revision"}:
        assert actual[field] == expected[field], (k, field)


def bindings(root, xml, project):
    # XML chooses one sheet for an entire package. Copperfold chooses the
    # lowest native component UUID, which can be another unit (CM5 Module1).
    # Resolve the actual source gates and repeated channels independently.
    sheets = {f.name: parse_sexp(f.read_text()) for f in (root / "oracle-retired").glob("*.kicad_sch")}
    name = project["name"]
    root_id = field(sheets[name + ".kicad_sch"], "uuid")[0]
    paths = {
        ("/" + root_id + sheet.get("tstamps").rstrip("/")): (
            sheet.get("name").rstrip("/") or name,
            sheet.findtext("title_block/source"),
        )
        for sheet in xml.findall("./design/sheet")
    }
    components = {c.get("ref"): c for c in xml.findall("./components/comp")}
    units = defaultdict(dict)
    for filename, sheet in sheets.items():
        for symbol in children(sheet, "symbol"):
            for instance in children(field(symbol, "instances"), "project"):
                if instance[1] != name:
                    continue
                for p in children(instance, "path"):
                    ref = field(p, "reference")[0]
                    if ref not in components:
                        continue
                    label, source = paths[p[1]]
                    assert source == filename
                    unit = field(p, "unit")[0]
                    assert unit not in units[ref]
                    units[ref][unit] = (label, filename.removesuffix(".kicad_sch") + ".cfsch")
    aliases = project["variant_occurrences"]
    documents = {d["id"]: d["path"] for d in project["documents"] if d["kind"] == "schematic"}
    assert Counter(p["designator"] for p in aliases) == Counter(list(components))
    chain_by_path, path_by_chain = {}, {}
    source_counts = Counter(source for _, source in paths.values())
    repeated = {label for label, source in paths.values() if source_counts[source] > 1}
    for p in aliases:
        ref = p["designator"]
        c = components[ref]
        assert len(units[ref]) == len(c.findall("units/unit")), ref
        assert (c.find("sheetpath").get("names").rstrip("/") or name) in {v[0] for v in units[ref].values()}
        assert (p["path"], documents[p["document"]]) in units[ref].values(), ref
        assert p["binding"]["label"] == p["path"] + " / " + ref
        chain = tuple(p["binding"]["path"])
        path = p["path"]
        assert len(chain) == path.count("/"), ref
        assert chain_by_path.setdefault(path, chain) == chain, ref
        assert path_by_chain.setdefault(chain, path) == path, ref
        assert p["tab"] == (chain[-1] if path in repeated else None), ref


def verify(root):
    base = read(root / "baseline.json")
    plan = read(root / "plan.json")
    initial = read(root / "imported.json")
    xml = ET.parse(root / "net.xml")
    report = read(root / "import.stdout")
    source(root, base["board"])
    lo, _, hi = plan["limits"]["dimensions_um"]["width"]
    assert lo <= plan["width_um"]["B"] < plan["width_um"]["A"] and (hi is None or hi >= plan["width_um"]["A"])
    assert not plan["part"]["board_dnp"]
    print(
        "notices",
        len(report["notices"]),
        "3D unavailable",
        sum("3D model unavailable" in m for m in report["notices"]),
        "STEP retained",
        sum("Retains STEP model" in m for m in report["notices"]),
    )
    for kind in ("erc", "drc"):
        raw = read(root / (kind + ".json"))
        print(
            "KiCad",
            kind,
            Counter((v["type"], v["severity"]) for s in raw.get("sheets", [raw]) for v in s["violations"]),
        )
        print("native", kind, Counter((v["rule_id"], v["severity"]) for v in base["checks"][kind + "_run"]))
        assert not raw.get("unconnected_items")
    groups = Counter(
        tuple(sorted((p.get("ref"), p.get("pin")) for p in n.findall("node")))
        for n in xml.findall("./nets/net")
    )
    assert Counter(tuple(sorted(map(tuple, n))) for n in report["nets"] if n) == groups
    assert report["occurrences"] == len(xml.findall("./design/sheet"))
    aliases = initial["project"]["variant_occurrences"]
    bindings(root, xml, initial["project"])
    assert {p["designator"] for p in aliases if p["board_dnp"]} == {
        c.get("ref") for c in xml.findall("./components/comp") if c.find("property[@name='dnp']") is not None
    }
    # Setup may acknowledge CM5's existing exterior note, never add metal.
    after = deepcopy(base["board"])
    if root.name == "CM5IO":
        (note,) = [o for o in after["board"]["primitives"] if o.get("caption", {}).get("review")]
        assert note["caption"].pop("review")["disposition"] == "exterior_note"
        after["revision"] = initial["board"]["revision"]
    assert after == initial["board"]
    assert not base["checks"]["eco_propose"]["rows"] and not base["checks"]["eco_propose"].get("unavailable")
    for k in "ABC":
        r = root / k
        state = read(r / "state.json")
        same_board(base["board"], state["board"], plan, k)
        assert not state["eco"]["rows"] and not state["eco"].get("unavailable") and not state["stale"]
        expected_dnp = ["not_fitted." + plan["part"]["id"] + " = 1"] if k == "B" else []
        manifest = next((r / "native").glob("*.cfproj")).read_text()
        assert [line for line in manifest.splitlines() if line.startswith("not_fitted.")] == expected_dnp
        assert "[extension.variant." + plan["jobs"]["variant"] + "]" in manifest
        assert state["project"]["variant_occurrences"] == base["project"]["variant_occurrences"] == aliases
        for doc in base["project"]["documents"]:
            if doc["kind"] != "pcb":
                assert (root / "native" / doc["path"]).read_bytes() == (
                    r / "native" / doc["path"]
                ).read_bytes()
        fields = assembly(r / "asm-out", xml, state["board"], plan, k)
        if k == "A":
            original_fields = fields
        else:
            retained(original_fields, fields, plan["omit"][k])
        if k == "B":
            repour(root / "A/fab-out", r / "fab-out", plan, base["board"])
        for check in ("drc", "erc"):
            findings = read(r / "fab-out" / (check + ".json"))["findings"]
            assert findings == base["checks"][check + "_run"], (k, check)
        strokes = cam(root, r / "fab-out", plan["width_um"][k])
        if k == "A":
            before_strokes = strokes
        else:
            assert strokes == before_strokes, delta(before_strokes, strokes)
        for j in ("asm", "fab"):
            folder = r / (j + "-out")
            before = root / "A" / folder.name
            assert {p.name for p in folder.iterdir()} == {p.name for p in before.iterdir()}
            for file in folder.iterdir():
                if file.suffix == ".json":
                    continue
                changes = j == "asm" or file.name == plan["track"]["layer"] + ".gbr"
                assert (file.read_bytes() != (before / file.name).read_bytes()) == (changes and k == "B"), (
                    k,
                    file,
                )

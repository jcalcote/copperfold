"""Independent M8D comparisons on the corpus output. Requires Gerbonara 1.6.3."""
from collections import Counter, defaultdict
import json
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

from gerbonara.cad.kicad.sexp import parse_sexp
from gerbonara.excellon import ExcellonFile
from gerbonara.rs274x import GerberFile


def children(node, tag):
    return [x for x in node if isinstance(x, list) and str(x[0]) == tag]


def field(node, tag):
    return children(node, tag)[0][1:]


def exclusion_rows(notes):
    old = "KiCad DRC exclusion retained for review only (no native suppression): "
    current = "Source DRC exclusion "
    for note in notes:
        if note.startswith(old):
            yield json.loads(note[len(old):])
        elif note.startswith(current):
            # The embedded JSON comment may itself contain the separator.
            index, status, payload = note[len(current):].split(" · ", 2)
            row, end = json.JSONDecoder().raw_decode(payload)
            if not (index.isdecimal() and status and payload[end:].startswith(" · No native waiver.")):
                raise ValueError(f"Unexpected exclusion review note: {note}")
            yield row


def cm5_inventory(folder, pcb, refs, saved, designators, pads):
    routes = {field(n, "uuid")[0] for tag in ("segment", "arc", "via") for n in children(pcb, tag)}
    for g in children(pcb, "generated"):
        members = field(g, "members")
        print("  generator", field(g, "type")[0], field(g, "layer")[0], len(members),
              "unresolved", len(set(members) - routes))
    print("  unlinked", sorted(set(refs) - set(designators.values())),
          "logo polygons", len(children(refs["REF**"], "fp_poly")),
          "saved artwork", [(g["material"], len(g["triangles"])) for g in saved["board"]["graphics"]])
    heat = Counter((ref, p[1]) for ref, fp in refs.items() for p in children(fp, "pad")
                   if any(str(v[1]) == "pad_prop_heatsink" for v in children(p, "property")))
    print("  heatsink", heat, "matching native pad numbers", Counter(pads.values()) & heat)
    pro = json.loads((folder / "retired/CM5IO.kicad_pro").read_text())
    exclusions = pro["board"]["design_settings"]["drc_exclusions"]
    notes = saved["board"]["routing"]["import_notes"]
    saved_rows = list(exclusion_rows(notes))
    print("  exclusions", Counter(row[0].split("|")[0] for row in exclusions),
          "same as review notes", sorted(exclusions) == sorted(saved_rows))


def compare_members(folder):
    source = folder / "retired" / (folder.name + ".kicad_pcb")
    pcb = parse_sexp(source.read_text())
    xml = ET.parse(folder / "net.xml")
    expected = {n.get("name"): frozenset((p.get("ref"), p.get("pin")) for p in n.findall("node"))
                for n in xml.findall("./nets/net")}
    groups = defaultdict(set)
    refs = {}
    for footprint in children(pcb, "footprint"):
        ref = next(x[2] for x in children(footprint, "property") if x[1] == "Reference")
        refs[ref] = footprint
        for pad in children(footprint, "pad"):
            if children(pad, "net") and pad[1]:
                groups[field(pad, "net")[-1]].add((ref, str(pad[1])))

    def partition(values):
        return Counter(frozenset(v) for v in values if len(v) > 1)

    truth = partition(expected.values())
    tracks = partition(groups.values())
    print(folder.name, len(refs), "footprint refs", sum(truth.values()), "XML groups",
          sum(tracks.values()), "PCB groups", sum((truth & tracks).values()), "same")
    excluded = {n.get("ref") for n in xml.findall("./components/comp")
                if n.find("property[@name='exclude_from_board']") is not None}
    projected = partition({p for p in group if p[0] not in excluded} for group in expected.values())
    if excluded:
        print("  excluded", sorted(excluded), "physical", projected.total(), (projected & tracks).total())
    for a in projected - tracks:
        b = max(tracks, key=lambda g: len(a & g))
        print("  closest group, XML only", sorted(a-b), "PCB only", sorted(b-a))
    if tracks != truth:
        for label, delta in [("XML", truth - tracks), ("PCB", tracks - truth)]:
            for group in delta:
                print(label, len(group), sorted(group)[:10])
    path = folder / "import-kicad-kicad_pro.reload/PCB1.cfpcb.json"
    if path.exists():
        saved = json.loads(path.read_text())
        designators = {c["id"]: c["designator"] for c in saved["components"]}
        pads = {p["id"]: (designators[p["component_id"]], p["number"]) for p in saved["pads"]}
        if folder.name == "CM5IO":
            cm5_inventory(folder, pcb, refs, saved, designators, pads)
        actual = partition({pads[k] for k in n["member_pad_ids"]} for n in saved["nets"])
        print("  native", len(designators), "components", len(pads), "pads", sum(actual.values()),
              "groups", sum((actual & truth).values()), "same as XML")
    if folder.name == "multichannel_mixer":
        ic = refs["IC1"]
        part = xml.find('./components/comp[@ref="IC1"]')
        print(" ", part.findtext("footprint"), ic[1], field(ic, "path"), part.findtext("tstamps"))
        print(" ", field(ic, "layer"), field(ic, "at"))
        lib = parse_sexp(next(source.parent.glob("*.pretty/SOIC127P600X175-8N.kicad_mod")).read_text())
        lands = {p[1]: p for p in children(lib, "pad")}
        film = next((folder / "films").glob("*.gbl")).read_text()
        for pad in children(ic, "pad"):
            other = lands[pad[1]]
            x, y, angle = field(pad, "at")
            px, py, pa = field(other, "at")
            net = field(pad, "net")[-1]
            cx, cy, rot = field(ic, "at")
            assert rot == 180 and field(ic, "layer") == ["B.Cu"]
            assert (px, -py, (rot - pa) % 180) == (x, y, angle % 180)
            assert pad[2:4] == other[2:4] and field(pad, "size") == field(other, "size")
            assert field(pad, "layers") == [s.replace("F.", "B.") for s in field(other, "layers")]
            assert f"X{round((cx-x)*1e6)}Y{round((y-cy)*1e6)}D03*" in film
            members, = [v for v in expected.values() if ("IC1", pad[1]) in v]
            print(" ", pad[1], net, len(members), members == groups[net])


def plot_origin_nm(out):
    # Older output jobs plotted board-local coordinates directly. For
    # registered jobs restore the declared origin before comparing flashes.
    manifest = out / "output_manifest.json"
    if not manifest.exists():
        return (0, 0)
    fabrication = json.loads(manifest.read_text()).get("fabrication", {})
    return fabrication.get("registration", {}).get("origin_nm", (0, 0))


def compare_plots(folder):
    films = folder / "films"
    out = folder / "import-kicad-kicad_pro.reload/outputs"

    native_origin = plot_origin_nm(out)

    def points(path, origin_nm, drill=False):
        ox, oy = origin_nm
        f = (ExcellonFile if drill else GerberFile).open(path)
        for obj in f.objects:
            if type(obj).__name__ != "Flash":
                continue
            ap = obj.tool if drill else obj.aperture
            key = (type(ap).__name__,) + tuple(round(getattr(ap, k) * 1000)
                                                 for k in ("diameter", "w", "h") if hasattr(ap, k))
            yield (round(obj.x * 1000 + ox / 1000), round(obj.y * 1000 + oy / 1000), key)

    for suffix, name in [("gtl", "top_copper"), ("gbl", "bottom_copper"), ("gts", "top_mask"),
                         ("gtp", "top_paste"), ("drl", "plated")]:
        drill = suffix == "drl"
        source = next(films.glob("*." + suffix))
        native = out / (name + (".drl" if drill else ".gbr"))
        a = Counter(points(source, (-121285000, 136525000), drill))
        b = Counter(points(native, native_origin, drill))
        print(name, a.total(), b.total(), (a & b).total(), list((a - b).items())[:1])


if __name__ == "__main__":
    root = Path(sys.argv[1])
    for xml in sorted(root.glob("*/net.xml")):
        if not (xml.parent / "retired" / (xml.parent.name + ".kicad_pcb")).exists():
            continue
        compare_members(xml.parent)
    compare_plots(root / "ecc83-pp")

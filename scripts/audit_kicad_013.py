"""M8D diagnostic captures on disposable copies. See docs/verification/013-m08d-audit.md."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib
import xml.etree.ElementTree as ET

CF = Path("target/debug/copperfold").resolve()
DEMOS = Path("/usr/share/kicad/demos")
DUAL = Path("fixtures/kicad_rules")


def hashes(src):
    return {str(f.relative_to(src)): hashlib.sha256(f.read_bytes()).hexdigest()
            for f in sorted(src.rglob("*")) if f.is_file()}


def copy(src, dest):
    if src.is_symlink() or any(f.is_symlink() for f in src.rglob("*")):
        raise ValueError(f"Use a self-contained directory without symlinks: {src}")
    shutil.copytree(src, dest)


def run(folder, name, *args):
    p = subprocess.run(args, capture_output=True, timeout=600)
    (folder / name).write_bytes(p.stdout)
    (folder / (name + ".err")).write_bytes(p.stderr)
    with (folder / "commands").open("a") as out:
        print(json.dumps([p.returncode, *map(str, args)]), file=out)
    if p.returncode:
        print(folder.name, name, p.returncode, p.stderr.decode().strip()[-160:], flush=True)
    return p.returncode == 0


def capture(project, log):
    # Independent read of reopened document records, including footprint pad geometry.
    with subprocess.Popen([CF, "mcp", project, "background"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as server:
        def send(method, params, idx=None):
            req = dict(jsonrpc="2.0", method=method, params=params)
            if idx:
                req["id"] = idx
            print(json.dumps(req), file=server.stdin, flush=True)
            if idx:
                return json.loads(server.stdout.readline())["result"]

        send("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                clientInfo=dict(name="audit", version="1")), 1)
        send("notifications/initialized", {})
        for i, (key, doc) in enumerate(tomllib.loads(project.read_text())["document"].items(), 2):
            args = dict(name="eda.document_get", arguments=dict(document_id=key))
            result = send("tools/call", args, i)
            output = log / (Path(doc["path"]).name + ".json")
            output.write_text(json.dumps(result["structuredContent"]["result"]))
        server.stdin.close()


def exercise(folder, stem, routes, oracles=True):
    src = folder / "source"
    base = src / stem
    before = hashes(src)
    (folder / "hashes.json").write_text(json.dumps(before, indent=2))
    if oracles:
        copy(src, folder / "oracle")
        sch = folder / "oracle" / (stem + ".kicad_sch")
        pcb = sch.with_suffix(".kicad_pcb")
        if sch.exists():
            xml = folder / "net.xml"
            if run(folder, "xml", "kicad-cli", "sch", "export", "netlist", "--format",
                   "kicadxml", "-o", xml, sch):
                print(folder.name, len(ET.parse(xml).findall("./components/comp")), "parts")
            run(folder, "svg", "kicad-cli", "sch", "export", "svg", "-o", folder / "sheets", sch)
        if pcb.exists():
            for action in (["drill"], ["gerbers", "-l", "F.Cu,B.Cu,F.Mask,F.Paste,Edge.Cuts,F.Silkscreen"]):
                run(folder, action[0], "kicad-cli", "pcb", "export", *action, "-o",
                    str(folder / "films") + "/", pcb)
    if folder.name == "width":
        copy(src, folder / "drc-check")
        run(folder, "kicad-drc", "kicad-cli", "pcb", "drc", "--format", "json",
            "-o", folder / "check.json", folder / "drc-check/Pair.kicad_pcb")
    success = []
    for ext in routes:
        f = base.with_suffix("." + ext)
        run(folder, "inspect-" + ext, CF, "project", "inspect-kicad", f)
        for cmd in (["import-kicad", "import-kicad-schematic"] if ext in ("pro", "sch", "kicad_pro")
                    else ["import-kicad"]):
            key = cmd + "-" + ext
            dest = folder / (key + ".out")
            if run(folder, key, CF, "project", cmd, f, dest):
                success.append(dest)
            elif dest.exists():
                raise RuntimeError(f"Published failed conversion to {dest}")
    if hashes(src) != before:
        raise RuntimeError("Modified input")
    src.rename(folder / "retired")
    if oracles:
        (folder / "oracle").rename(folder / "oracle-retired")
    for dest in success:
        project, = dest.glob("*.cfproj")
        log = folder / (dest.stem + ".reload")
        log.mkdir()
        for cmd in ("save", "project", "eco", "drc"):
            run(log, cmd, CF, "cli", project, cmd)
        if dest.stem == "import-kicad-kicad_pro":
            capture(project, log)
            if stem != "CM5IO":
                run(log, "plot", CF, "cli", project, "export", log / "outputs")


def corpus(root, cm5):
    sources = [(DEMOS / group, stem) for group, stem in (
        ("ecc83", "ecc83-pp"), ("ecc83", "ecc83-pp_v2"), ("multichannel", "multichannel_mixer"),
        ("complex_hierarchy", "complex_hierarchy"), ("pic_programmer", "pic_programmer"),
        ("cm5_minima", "CM5_MINIMA_3"))]
    if cm5:
        sources.append((cm5, "CM5IO"))
    for path, stem in sources:
        folder = root / stem
        copy(path, folder / "source")
        exercise(folder, stem, ["kicad_pro", "kicad_sch", "kicad_pcb"])


LIB = Path("target/r13/audit013lib").resolve()
LEGACY = """EESchema-LIBRARY Version 2.4
#encoding utf-8
#
# Audit_R
#
DEF Audit_R R 0 0 N Y 1 F N
F0 "R" 0 100 50 H V C CNN
F1 "Audit_R" 0 -100 50 H V C CNN
DRAW
S -50 30 50 -30 0 1 10 N
X ~ 1 -100 0 50 R 50 50 1 1 P
X ~ 2 100 0 50 L 50 50 1 1 P
ENDDRAW
ENDDEF
#
#End Library
"""
SYMBOL = """(symbol "Audit:R" (property "Reference" "R")(property "Value" "R")
(property "Footprint" "Audit:Pair")
(symbol "R_1_1" (rectangle (start -1.27 0.762)(end 1.27 -0.762)(stroke(width 0.254))(fill(type none)))
(pin passive line(at -2.54 0 0)(length 1.27)(name "~")(number "1"))
(pin passive line(at 2.54 0 180)(length 1.27)(name "~")(number "2"))))"""
ID = "bcf23f73-767f-4a02-97d2-c6a70ad58f0"
BOARD = """(kicad_pcb(version 20241229)(generator "copperfold")
(layers(0 "F.Cu" signal)(31 "B.Cu" signal))(setup(tenting front back))
(net 1 "LINK")
(gr_rect(start 40 40)(end 70 60)(stroke(width 0.05)(type default))(fill no)(layer "Edge.Cuts"))
(segment(start 51 50)(end 59 50)(layer "F.Cu")(width 0.2)(net 1))"""
PADS = """(pad "1" smd rect(at -1 0)(size 1 1)(layers "F.Cu" "F.Mask" "F.Paste") {left})
(pad "2" smd rect(at 1 0)(size 1 1)(layers "F.Cu" "F.Mask" "F.Paste") {right})"""


def pair(src, variant):
    src.mkdir(parents=True)
    legacy = """EESchema Schematic File Version 4
LIBS:Pair-cache
EELAYER 29 0
EELAYER END
$Descr A4 11693 8268
Sheet 1 1
$EndDescr
"""
    modern = f"""(kicad_sch(version 20250114)(generator "copperfold")(uuid "{ID}0")
(paper "A4")(lib_symbols {SYMBOL})"""
    pcb = BOARD
    for i, x in enumerate([2000, 3000], 1):
        legacy += f"""$Comp
L Audit:R R{i}
U 1 1 6000000{i}
P {x} 2000
F 0 "R{i}" H {x} 1900 50  0000 C CNN
F 1 "1k" H {x} 2100 50  0000 C CNN
F 2 "Audit:Pair" H {x} 2000 50  0001 C CNN
F 3 "" H {x} 2000 50  0001 C CNN
	1    {x} 2000
	1    0    0    -1
$EndComp
"""
        modern += f"""(symbol(lib_id "Audit:R")(at {x * 254 / 10000} 50.8 0)(unit 1)
(uuid "{ID}{i}")(on_board yes)(property "Reference" "R{i}")(property "Value" "1k")
(property "Footprint" "Audit:Pair")
(instances(project "Pair"(path "/{ID}0"(reference "R{i}")(unit 1)))))"""
        path = f"{ID}{i}" if variant == "modern" else f"6000000{i}"
        net = '(net 1 "LINK")'
        pads = PADS.format(left=net if i == 2 else "", right=net if i == 1 else "")
        pcb += f"""(footprint "Audit:Pair"(layer "F.Cu")(uuid "{ID}{i+2}")(at {40+10*i} 50)
(path "/{path}")(property "Reference" "R{i}"(layer "F.SilkS")){pads})"""
    (src / "Pair.kicad_pcb").write_text(pcb + ")")
    if variant == "modern":
        (src / "Pair.kicad_pro").write_text((DUAL / "Dual.kicad_pro").read_text())
        (src / "Pair.kicad_sch").write_text(modern + """
(no_connect(at 48.26 50.8))(no_connect(at 78.74 50.8))
(wire(pts(xy 53.34 50.8)(xy 73.66 50.8)))(label "LINK"(at 53.34 50.8 0)))""")
    else:
        (src / "Pair.pro").write_text("[eeschema]\nversion=1\n[eeschema/libraries]\nLibName1=Pair-cache\n")
        (src / "Pair.sch").write_text(legacy + """NoConn ~ 1900 2000
NoConn ~ 3100 2000
Wire Wire Line
	2100 2000 2900 2000
Text Label 2100 2000 0    50   ~ 0
LINK
$EndSCHEMATC
""")
        if variant != "missing":
            conflict = LEGACY[LEGACY.index("DEF Audit"):].replace("~ 2 ", "~ 3 ")
            cache = LEGACY if variant == "valid" else LEGACY.split("#End")[0] + conflict
            (src / "Pair-cache.lib").write_text(cache)


def controls(root):
    for case in ["modern", "valid", "missing", "conflict"]:
        folder = root / case
        src = folder / "source"
        pair(src, case)
        if case == "modern":
            exercise(folder, "Pair", ["kicad_pro", "kicad_sch", "kicad_pcb"])
        else:
            copy(src, folder / "test")
            sch = folder / "test/Pair.sch"
            run(folder, "netlist", "kicad-cli", "sch", "export", "netlist", "--format",
                "kicadxml", "-o", folder / "legacy.xml", sch)
            run(folder, "upgrade", "kicad-cli", "sch", "upgrade", sch)
            if case != "missing":
                cache = src / "Pair-cache.lib"
                run(folder, "cache", LIB, cache)
                run(folder, "inspect-lib", CF, "project", "inspect-kicad", cache)
                run(folder, "import-lib", CF, "project", "import-kicad", cache, folder / "cache.out")
                run(folder, "provider", CF, "cli", "-", "library-search", "kicad",
                    src / "Pair-cache.lib", "R")
            exercise(folder, "Pair", ["pro", "sch", "kicad_pcb"], False)
            if (folder / "cache.out").exists():
                raise RuntimeError("Published invalid library as a design")
    design = root / "modern/retired"
    pcb = (design / "Pair.kicad_pcb").read_text()
    sch = (design / "Pair.kicad_sch").read_text()
    # Change one variable per copy. These are probes, never patches to failed imports.
    rect = '(gr_rect(start 40 40)(end 70 60)(stroke(width 0.05)(type default))(fill no)(layer "Edge.Cuts"))'
    arc = '(gr_arc(start 40 40)(mid 55 35)(end 70 40)'
    for a, b in [("70 40", "70 60"), ("70 60", "40 60"), ("40 60", "40 40")]:
        arc += '(stroke(width 0.05)(type default))(layer "Edge.Cuts"))' + f'(gr_line(start {a})(end {b})'
    arc += '(stroke(width 0.05)(type default))(layer "Edge.Cuts"))'
    text = '(gr_text "TEST"(at 55 55)(layer "Dwgs.User")(effects(font(size 1 1)(thickness 0.15))))'
    dim = """(dimension(type aligned)(layer "Dwgs.User")(pts(xy 45 44)(xy 65 44))(height 1)
    (gr_text "20 mm"(at 55 45)(layer "Dwgs.User")(effects(font(size 1 1)(thickness 0.15))))
    (format(units 2)(units_format 1)(precision 2))(style(thickness 0.15)(arrow_length 1.27)
    (text_position_mode 0)(extension_height 0.5)(extension_offset 0)(keep_text_aligned yes)))"""
    legend = '(property "Note" "LOAD"(at 0 3)(layer "F.SilkS")(effects(font(size 1 1))))'
    cases = {
        "heat": pcb.replace("(at -1 0)", "(at -1 0)(property pad_prop_heatsink)", 1),
        "angle": pcb.replace("(at -1 0)", "(at -1 0 37)", 1),
        "offset": pcb.replace("smd rect(at -1 0)(size 1 1)(layers \"F.Cu\" \"F.Mask\" \"F.Paste\")",
                              'thru_hole oval(at -1 0)(size 2 1)(drill 0.4(offset 0.4 0))(layers "*.Cu" "*.Mask")', 1),
        "curve": pcb.replace(rect, arc),
        "broken": pcb.replace(rect, ""),
        "model": pcb.replace('(path ', '(model "absent.step")(path ', 1),
        "silk": pcb.replace('(path ', legend + '(path ', 1),
        "text": pcb[:-1] + text + ')',
        "literal": pcb[:-1] + text.replace("TEST", "${TITLE}").replace("Dwgs.User", "F.SilkS") + ')',
        "copper": pcb[:-1] + text.replace("Dwgs.User", "F.Cu") + ')',
        "dimension": pcb[:-1] + dim + ')',
        "user": pcb[:-1] + '(gr_circle(center 58 55)(end 59 55)(stroke(width 0.12)(type default))(fill no)(layer "Dwgs.User")))',
        "via": pcb[:-1] + '(via(at 55 50)(size 0.8)(drill 0.4)(layers "F.Cu" "B.Cu")(capping no)(net 1)))',
        "mismatch": pcb.replace("Audit:Pair", "Other:Pair"),
        "swap": pcb.replace('(pad "1"', '(pad "X"', 1).replace('(pad "2"', '(pad "1"', 1).replace('(pad "X"', '(pad "2"', 1),
    }
    for name in ["text", "user", "dimension"]:
        cases[name] = cases[name].replace('(31 "B.Cu" signal)', '(31 "B.Cu" signal)(36 "Dwgs.User" user)')
    cases["literal"] = cases["literal"].replace('(layers(0', '(title_block(title "Alpha"))(layers(0')
    cases["literal"] = cases["literal"].replace('(31 "B.Cu" signal)', '(31 "B.Cu" signal)(37 "F.SilkS" user)')
    cases["resolved"] = cases["literal"].replace("${TITLE}", "Alpha")
    cases["title-change"] = cases["literal"].replace("Alpha", "Z")
    for name, value in cases.items():
        folder = root / name
        copy(design, folder / "source")
        (folder / "source/Pair.kicad_pcb").write_text(value)
        exercise(folder, "Pair", ["kicad_pro", "kicad_pcb"])
    bus = '(bus(pts(xy 30 30)(xy 50 30)))(label "{A B}"(at 30 30 0))'
    block = SYMBOL[SYMBOL.index('(symbol "R_1_1"'):-1]
    alternate = block.replace("R_1_1", "R_1_2").replace("0.762", "1.524")
    mixed = sch.replace(block, block + alternate)
    for name, value in {
        "group": sch[:-1] + bus + ")",
        "alias": sch[:-1] + '(bus_alias "IO"(members "A" "B"))' + bus.replace("{A B}", "{IO}") + ")",
        "alternate": mixed.replace("(unit 1)", "(unit 1)(body_style 2)", 1),
        "unused-style": mixed,
        "escaped": sch.replace('"LINK"', '"VPP{slash}MCLR"'),
        "outline": sch.replace('(rectangle (start -1.27 0.762)(end 1.27 -0.762)',
                               '(polyline(pts(xy -1 0)(xy 1 0)(xy 1 0))').replace("(type none)", "(type outline)"),
        "flat-fill": sch.replace('(rectangle (start -1.27 0.762)(end 1.27 -0.762)',
                                 '(polyline(pts(xy -1 0)(xy 1 0))').replace("(type none)", "(type background)"),
        "stale": sch.replace('project "Pair"', 'project "Earlier"'),
        "ambiguous": sch.replace('(project "Pair"', f'(project "Old"(path "/{ID}0"(reference "R9")(unit 1)))(project "Other"', 1),
        "duplicate": sch.replace('(project "Pair"', f'(project "Pair"(path "/{ID}0"(reference "R9")(unit 1)))(project "Pair"', 1),
        "case": sch.replace('(no_connect(at 48.26 50.8))(no_connect(at 78.74 50.8))',
                            '(global_label "Data"(at 48.26 50.8 0))(global_label "DATA"(at 78.74 50.8 0))'),
        "scope": sch.replace('(no_connect(at 48.26 50.8))(no_connect(at 78.74 50.8))',
                             '(global_label "Data"(at 48.26 50.8 0))(label "Data"(at 78.74 50.8 0))'),
        "drawings": sch[:-1] + """(rectangle(start 15 15)(end 20 20)(stroke(width 0.2)(type solid))(fill(type none)))
        (circle(center 30 30)(radius 2)(stroke(width 0.2)(type solid))(fill(type none)))
        (polyline(pts(xy 20 20)(xy 25 25))(stroke(width 0.2)(type dash))(fill(type none))))""",
        "missing-symbol": sch.replace(SYMBOL, ""),
        "duplicate-symbol": sch.replace(SYMBOL, SYMBOL + SYMBOL.replace('number "1"', 'number "3"')),
        "malformed": sch[:-1],
    }.items():
        folder = root / name
        copy(design, folder / "source")
        (folder / "source/Pair.kicad_sch").write_text(value)
        exercise(folder, "Pair", ["kicad_pro", "kicad_sch"])
    for name, rule in [("precision", '(condition "A.NetName == \'LINK\'")(constraint clearance(min 0.2004mm))'),
                       ("width", '(condition "A.NetName == \'LINK\'")(constraint track_width(min 0.2004mm)(max 0.3997mm))'),
                       ("binary", '(condition "A.Type == \'Track\' && B.Type == \'Pad\'")(constraint clearance(min 0.2004mm))')]:
        folder = root / name
        copy(design, folder / "source")
        (folder / "source/Pair.kicad_dru").write_text(f'(version 1)(rule "Scope" {rule})')
        exercise(folder, "Pair", ["kicad_pro"], False)
    for name in ["dual", "no-sheet", "nested"]:
        folder = root / name
        src = folder / "source"
        copy(DUAL, src)
        if name == "no-sheet":
            (src / "Channel.kicad_sch").unlink()
        if name == "nested":
            prefix = "90129555-d370-4e4a-ade1-f6f82cd4287b"
            branch = (src / "Dual.kicad_sch").read_text()
            (src / "Branch.kicad_sch").write_text(branch.replace(prefix, ID + "5"))
            (src / "Dual.kicad_sch").write_text(branch.split(" (sheet ")[0] +
                f' (sheet(at 10 10)(size 10 10)(uuid {ID}6)(property "Sheetname" "Branch")(property "Sheetfile" "Branch.kicad_sch")))')
            child = src / "Channel.kicad_sch"
            child.write_text(child.read_text().replace(prefix, prefix + "/" + ID + "6"))
            layout = src / "Dual.kicad_pcb"
            layout.write_text(layout.read_text().replace('(path "/', f'(path "/{ID}6/'))
        exercise(folder, "Dual", ["kicad_pro", "kicad_sch"])
    libraries(root)


def libraries(root):
    folder = root / "libraries"
    src = folder / "source"
    copy(Path("fixtures/libraries/copperfold-kicad-sample"), src)
    sym = src / "CF-D2.kicad_sym"
    good = src / "Copperfold.pretty/CF-AXIAL.kicad_mod"
    good.parent.mkdir()
    (src / good.name).rename(good)
    other = src / "Other.pretty" / good.name
    other.parent.mkdir()
    shutil.copyfile(good, other)
    bad = src / "conflict/Copperfold.pretty" / good.name
    bad.parent.mkdir(parents=True)
    bad.write_text(good.read_text().replace('"K"', '"3"'))
    broken = src / "Broken.kicad_sym"
    broken.write_text(sym.read_text()[:-9])
    parent = src / "Child.kicad_sym"
    parent.write_text('(kicad_symbol_lib (version 20211014)(generator copperfold)(symbol "Child"(extends "Missing")))')
    before = hashes(src)
    for name, files in {"linked": [sym, good], "unbound": [sym], "standalone": [good],
                        "wrong": [sym, bad], "collision": [sym, good, other],
                        "repeat": [sym, sym], "missing": [parent], "bad": [broken]}.items():
        run(folder, name, LIB, *files)
    if hashes(src) != before:
        raise RuntimeError("Modified libraries")
    src.rename(folder / "retired")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cm5", type=Path, help="trusted local CM5 IO rev 2 reference directory")
    parser.add_argument("--only", choices=["corpus", "controls"])
    args = parser.parse_args()
    root = Path(tempfile.mkdtemp(prefix="audit-013-"))
    print(root, flush=True)
    if args.only != "controls":
        corpus(root, args.cm5)
    if args.only != "corpus":
        controls(root)


if __name__ == "__main__":
    main()

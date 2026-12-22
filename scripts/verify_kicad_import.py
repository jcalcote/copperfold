#!/usr/bin/env python3
"""Disposable two-layer project regression. Requires kicad-cli and gerbonara==1.6.3.

Use a project with straight board edges and metric Excellon output. This checks
geometry common to both plotters, not pour equivalence or manufacturing safety.
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

from gerbonara.cad.kicad.sexp import parse_sexp
from gerbonara.excellon import ExcellonFile
from gerbonara.rs274x import GerberFile

from verify_outputs import ROOT, cli


def check(condition, message):
    if not condition:
        raise ValueError(message)


def unmatched(title, expected, actual):
    """Allow one micrometre of quantization per coordinate. Preserve multiplicity."""
    left, right = Counter(expected), Counter(actual)
    extra = list((right - left).elements())
    for item in (left - right).elements():
        for i, candidate in enumerate(extra):
            # Nearly vertical lines can reverse sort order at plot precision.
            directions = [candidate]
            if len(candidate) in (4, 5):
                directions.append((*candidate[:-4], *candidate[-2:], *candidate[-4:-2]))
            if len(item) == len(candidate) and any(
                all(abs(a - b) <= 1 for a, b in zip(item, direction))
                for direction in directions
            ):
                extra.pop(i)
                break
        else:
            raise ValueError(f"{title}: missing {item} µm")
    return left.total(), extra


def compare(title, expected, actual, expected_extra=0):
    count, extra = unmatched(title, expected, actual)
    if extra:
        print(f"{title}: additional native geometry (µm) {extra}")
    check(len(extra) == expected_extra, f"{title}: {len(extra)} extra features")
    print(f"{title}: {count} matched")


def features(objects, origin, drill=False):
    def point(x, y):
        return round((x - origin[0]) * 1000), round((y - origin[1]) * 1000)

    for obj in objects:
        if hasattr(obj, "x1"):
            a, b = sorted([point(obj.x1, obj.y1), point(obj.x2, obj.y2)])
            coords = (*a, *b)
        else:
            coords = point(obj.x, obj.y)
        if drill:
            yield (round(obj.tool.diameter * 1000), *coords)
        else:
            yield coords


def strokes(objects, origin):
    for obj in objects:
        if type(obj).__name__ == "Line" and obj.polarity_dark:
            yield (round(obj.aperture.diameter * 1000), *next(features([obj], origin)))


def laser_hits(board, origin):
    """KiCad combines both processes in PTH. Classify from the original board."""
    for via in board[1:]:
        if not isinstance(via, list) or str(via[0]) != "via":
            continue
        if not any(str(token) == "micro" for token in via[1:] if not isinstance(token, list)):
            continue
        fields = {str(field[0]): field[1:] for field in via if isinstance(field, list)}
        check(sorted(map(str, fields["layers"])) == ["B.Cu", "F.Cu"],
              "Expected two-layer F.Cu–B.Cu microvia")
        x, y = fields["at"]
        diameter, = fields["drill"]
        yield (round(diameter * 1000), round((x - origin[0]) * 1000),
               round((-y - origin[1]) * 1000))


def verify_plated(expected, mechanical, laser, source_laser):
    _, source_mechanical = unmatched("KiCad laser hits in plated drill file", source_laser, expected)
    compare("Laser L1-L2 drill positions and sizes", source_laser, laser)
    compare("Mechanical plated drill positions, sizes and slots", source_mechanical, mechanical)


def verify_plots(source, native, microvias, extra_strokes, board=None):
    def source_layer(ext):
        return GerberFile.open(next(source.glob(f"*.g{ext}"))).objects

    def layer(name):
        return GerberFile.open(native / f"{name}.gbr").objects

    edge = source_layer("m1")
    origin = min(o.x1 for o in edge), min(o.y1 for o in edge)
    zero = (0, 0)
    compare("Outline", features(edge, origin), features(layer("board_outline"), zero))
    for kind, suffix in [("copper", "l"), ("mask", "s"), ("paste", "p"), ("silkscreen", "o")]:
        for side, code in [("top", "t"), ("bottom", "b")]:
            name = f"{side}_{kind}"
            a, b = source_layer(code + suffix), layer(name)
            if kind == "silkscreen":
                print(f"{name}: parsed {len(a)} source and {len(b)} native objects")
                continue
            if kind == "copper":
                compare(name + " strokes", strokes(a, origin), strokes(b, zero),
                        extra_strokes[side])

            def flashes(items):
                return [o for o in items if hasattr(o, "x") and o.polarity_dark]
            compare(name + " flash centers", features(flashes(a), origin),
                    features(flashes(b), zero))

    def drills(path, offset):
        return list(features(ExcellonFile.open(path).objects, offset, drill=True))

    source_laser = list(laser_hits(board, origin)) if board is not None else []
    check(len(source_laser) == microvias, "Source and imported microvia counts differ")
    laser_files = list(native.glob("micro-*.drl"))
    check([p.name for p in laser_files] == (["micro-L1-L2.drl"] if source_laser else []),
          "Unexpected laser drill span or missing drill file")
    laser = drills(laser_files[0], zero) if laser_files else []
    verify_plated(drills(next(source.glob("*-PTH.drl")), origin),
                  drills(native / "plated.drl", zero), laser, source_laser)
    compare("Nonplated drill positions, sizes and slots",
            drills(next(source.glob("*-NPTH.drl")), origin),
            drills(native / "nonplated.drl", zero))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--expect-erc", action="append", default=[], metavar="RULE")
    parser.add_argument("--extra-copper-stroke", action="append", default=[],
                        choices=["top", "bottom"], help="one reviewed native outline segment")
    args = parser.parse_args()
    src = args.project.resolve(strict=True)
    check(src.suffix == ".kicad_pro", "Select a KiCad project")
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        source, dest = root / "ki", root / "converted"
        check(not root.is_relative_to(src.parent), "Use a dedicated project directory")
        shutil.copytree(src.parent, source, symlinks=True)
        pcb = source / src.with_suffix(".kicad_pcb").name
        # Gerbonara needs a delimiter before opening parentheses in compact files.
        board = parse_sexp(pcb.read_text(encoding="utf-8").replace("(", " ("))
        plots = root / "plots"
        plots.mkdir()
        for action in [["drill", "--excellon-separate-th"],
                       ["gerbers", "--layers", "F.Cu,B.Cu,F.Mask,B.Mask,F.Silkscreen,B.Silkscreen,F.Paste,B.Paste,Edge.Cuts"]]:
            subprocess.run(["kicad-cli", "pcb", "export", *action, "-o", str(plots) + "/", pcb],
                           check=True, stdout=subprocess.DEVNULL)
        report = json.loads(subprocess.check_output([
            ROOT / "target/debug/copperfold", "project", "import-kicad", source / src.name, dest]))
        check(report["matching_groups"] == report["schematic_groups"] == report["pcb_groups"],
              "Incomplete connectivity transfer")
        print(report["board_summary"])
        for notice in report["notices"]:
            print(" ", notice)
        project = src.with_suffix(".edaproj").name
        check(cli("cli", dest / project, "save")["saved"], "Save failed")
        shutil.rmtree(source)
        moved = dest.rename(root / "reopened") / project
        check(not cli("cli", moved, "eco")["rows"], "Nonempty ECO")
        check(not cli("cli", moved, "drc"), "PCB findings")
        findings = cli("cli", moved, "erc")
        check(Counter(f["rule_id"] for f in findings) == Counter(args.expect_erc),
              f"Unexpected ERC result: {findings}")
        output = root / "cam"
        check(cli("cli", moved, "export", output)["validation_status"] == "passed",
              "Output validation failed")
        verify_plots(plots, output, report["microvias"], Counter(args.extra_copper_stroke), board)


if __name__ == "__main__":
    main()

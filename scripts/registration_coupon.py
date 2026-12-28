"""Independent physical expectations for the synthetic registration coupon, in mm."""

# Native zero (10,20). Compare emitted coordinates directly in this relative frame.
# Classic and X2, mm 4:3 and inch 2:5, all NC suppression modes, direct and job.
# Seven image files, two drill programs. Both plated features have 100 um mask
# expansion, the NPTH has no expansion. Surface mask +80/+60, paste -70/-40 um.
import hashlib
import json
import re
import shutil
import subprocess
from dataclasses import dataclass
from importlib.metadata import version
from itertools import product
from pathlib import Path

from gerbonara import GerberFile, ExcellonFile
from gerbonara.apertures import ApertureMacroInstance, CircleAperture, RectangleAperture
from gerbonara.graphic_objects import Flash, Line
from gerbonara.graphic_primitives import Circle, Rectangle
from gerbonara.utils import MM


PROFILE = [(0, 0), (30, 0), (30, 20), (1, 20), (0, 19), (0, 0)]  # 0.1 mm stroke
DRILLS = {"plated": [(2, 3, .8), (6, 11, 11, 11, 1)], "nonplated": [(18, 6, 1)]}
COMMON = [(2, 3, 1.6), (8.5, 11, 7, 2)]
OPEN = [(2, 3, 1.8), (8.5, 11, 7.2, 2.2, .1)]
# Circle x,y,d or rectangle x,y,w,h[,corner radius]
FLASHES = {
    "top_copper": COMMON + [(23, 14, 2.4, 1.6)],
    "bottom_copper": COMMON + [(14, 16, 1.4)],
    "top_mask": OPEN + [(23, 14, 2.56, 1.76, .08), (18, 6, 1)],
    "bottom_mask": OPEN + [(14, 16, 1.52), (18, 6, 1)],
    "top_paste": [(23, 14, 2.26, 1.46)],
    "bottom_paste": [(14, 16, 1.32)],
}
FUNCTION = {
    "board_outline": ("Profile", "NP"),
    "top_copper": ("Copper", "L1", "Top"),
    "bottom_copper": ("Copper", "L2", "Bot"),
    "top_mask": ("Soldermask", "Top"),
    "bottom_mask": ("Soldermask", "Bot"),
    "top_paste": ("Paste", "Top"),
    "bottom_paste": ("Paste", "Bot"),
}
MODES = {"Keep": ("keep", ""), "SuppressLeading": ("suppress_leading", ",TZ"),
         "SuppressTrailing": ("suppress_trailing", ",LZ")}
PLOTS = {key + ".gbr" for key in FUNCTION}
BORES = {key + ".drl" for key in DRILLS}
FILES = PLOTS | BORES | {"drill-report.csv"}
BIN = Path("target/debug/copperfold").resolve()
EPS = 1e-8  # mm, parsing arithmetic only


def rounded_pad(obj):
    # Verify the decoded macro really draws the claimed rounded rectangle.
    w, h, r = obj.aperture.parameters
    a, b, *corners = obj.to_primitives()
    for bar, width, height in [(a, w, h-2*r), (b, w-2*r, h)]:
        assert isinstance(bar, Rectangle) and bar.polarity_dark
        assert (bar.x, bar.y, bar.rotation) == (obj.x, obj.y, 0)
        assert abs(bar.w-width) < EPS and abs(bar.h-height) < EPS
    for circle, (dy, dx) in zip(corners, product([1, -1], repeat=2), strict=True):
        assert isinstance(circle, Circle) and circle.polarity_dark
        assert abs(circle.r-r) < EPS
        assert abs(circle.x-obj.x-dx*(w/2-r)) < EPS
        assert abs(circle.y-obj.y-dy*(h/2-r)) < EPS
    return w, h, r


@dataclass(frozen=True)
class Case:
    x2: bool
    inch: bool
    zeros: str

    @property
    def name(self):
        return "-".join(("x2" if self.x2 else "classic",
                         "Inch25" if self.inch else "Mm43", self.zeros))

    @property
    def step(self):
        return .000254 if self.inch else .001

    @property
    def scale(self):
        # Raw X2 coordinates have six decimals, even on these coarser grids.
        return (10 if self.inch else 1000) if self.x2 else 1

    def check(self, obj, values, expected):
        for value, target in zip(values, expected, strict=True):
            actual = MM(value, obj.unit)
            # All chosen points are clear of half-step ties after rounding
            # construction to the 2.54 nm CAD tick. Keep the stricter bound
            # against the nominal mm ledger even for the derived slot ends.
            assert abs(actual - target) <= self.step/2 + EPS, (self.name, actual, target)
            assert abs(actual - round(actual/self.step)*self.step) < EPS

    def plot(self, path, closed, shift):
        key = path.stem
        text = path.read_text()
        i, d = (2, 5) if self.inch else (4, 3)
        digits = str(i) + str(6 if self.x2 else d)
        assert f"%FSLAX{digits}Y{digits}*%" in text
        assert ("%MOIN*%" if self.inch else "%MOMM*%") in text
        assert text.startswith(f"G04 {key}*") and text.rstrip().endswith("M02*")
        g = GerberFile.open(path)
        if self.x2:
            assert g.file_attrs[".Part"] == ("Single",)
            assert g.file_attrs[".FileFunction"] == FUNCTION[key]
            polarity = "Negative" if key.endswith("_mask") else "Positive"
            assert g.file_attrs[".FilePolarity"] == (polarity,)
        else:
            assert not g.file_attrs
        if key == "board_outline":
            for obj, a, b in zip(g.objects, PROFILE[:-1], PROFILE[1:], strict=True):
                assert isinstance(obj, Line) and obj.polarity_dark
                assert isinstance(obj.aperture, CircleAperture) and not obj.aperture.hole_dia
                self.check(obj, (obj.x1, obj.y1, obj.x2, obj.y2), (*a, *b))
                self.check(obj.aperture, [obj.aperture.diameter], [.1])
            return
        targets = FLASHES[key]
        if closed and key == "top_mask":
            targets = targets[:-1]
        for obj, (x, y, *sizes) in zip(g.objects, targets, strict=True):
            assert isinstance(obj, Flash) and obj.polarity_dark
            self.check(obj, (obj.x, obj.y), (x + (shift if key == "top_copper" else 0), y))
            ap = obj.aperture
            if len(sizes) == 1:
                assert isinstance(ap, CircleAperture) and not ap.hole_dia
                dimensions = (ap.diameter,)
            elif len(sizes) == 2:
                assert isinstance(ap, RectangleAperture) and not ap.hole_dia
                dimensions = (ap.w, ap.h)
            else:
                assert isinstance(ap, ApertureMacroInstance)
                dimensions = rounded_pad(obj)
            self.check(ap, dimensions, sizes)

    def drill(self, path):
        i, d = (2, 5) if self.inch else (4, 3)
        lines = path.read_text().splitlines()
        assert ("INCH" if self.inch else "METRIC") + MODES[self.zeros][1] in lines
        assert f";FILE_FORMAT={i}:{d}" in lines and "G90" in lines and lines[-1] == "M30"
        assert sum(line.count("G85") for line in lines) == (path.stem == "plated")
        for line in lines:
            if line.startswith("X"):
                assert re.fullmatch(r"X\d+Y\d+(G85X\d+Y\d+)?", line)
                for digits in re.findall(r"[XY](\d+)", line):
                    assert len(digits) <= i + d
                    if self.zeros == "Keep":
                        assert len(digits) == i + d
                    else:
                        assert digits[0 if self.zeros == "SuppressLeading" else -1] != "0"
        for obj, (*points, diameter) in zip(ExcellonFile.open(path).objects,
                                             DRILLS[path.stem], strict=True):
            self.check(obj.aperture, [obj.aperture.diameter], [diameter])
            if len(points) == 4:
                assert isinstance(obj, Line)
                self.check(obj, (obj.x1, obj.y1, obj.x2, obj.y2), points)
            else:
                assert isinstance(obj, Flash)
                self.check(obj, (obj.x, obj.y), points)

    def geometry(self, root, closed=False, shift=0):
        for key in FUNCTION:
            self.plot(root / (key + ".gbr"), closed, shift)
        for key in DRILLS:
            self.drill(root / (key + ".drl"))

    def manifest(self, path, expected):
        data = json.loads(path.read_text())
        assert data["validation_status"] == "not_checked"
        fab = data["fabrication"]
        assert fab["registration"] == dict(format="inch25" if self.inch else "mm43",
            zeroes=MODES[self.zeros][0], x2=self.x2, absolute=False, origin_nm=[10000000, 20000000])
        assert fab["grid_nm"] == round(self.step*1e6)
        assert sorted(fab["layers"]) == (sorted(FUNCTION) if expected & PLOTS else [])
        assert set(fab["programs"]) == expected & BORES
        for name, program in fab["programs"].items():
            tools = [dict(number=n, diameter_nm=round(row[-1]/self.step)*fab["grid_nm"], hits=1)
                     for n, row in enumerate(DRILLS[Path(name).stem], 1)]
            assert program == dict(first=1, last=2, laser=False, plated=name == "plated.drl",
                                   tools=tools)
        if expected == FILES:
            assert fab.get("direct_destination") is None and data["job_path"] == "fabrication.edaoutjob"
        else:
            assert Path(fab["direct_destination"]).resolve() == path.parent.resolve()
        assert sorted(row["path"] for row in data["files"]) == sorted(expected)
        assert {p.name for p in path.parent.iterdir()} == expected | {path.name}
        for row in data["files"]:
            assert digest(path.parent / row["path"]) == row


def digest(path):
    raw = path.read_bytes()
    return dict(path=path.name, size=len(raw), sha256=hashlib.sha256(raw).hexdigest())


def cam(root, case, translated=False):
    report = json.loads(subprocess.check_output([BIN, "cam", root]))
    layers = report["layers"]
    assert sorted(layer["name"] for layer in layers) == sorted(PLOTS | BORES)
    for layer, assignment in zip(layers, report["assignments"], strict=True):
        key = Path(layer["name"]).stem
        role = {"board_outline": "Profile", "plated": "Through",
                "nonplated": "Nonplated"}.get(key, key.removesuffix("_copper").title().replace("_", ""))
        assert assignment["role"] == role
        if key in DRILLS:
            assert (assignment["first"], assignment["last"]) == (1, 2)
    if not translated:
        assert not report["issues"], (root, report["issues"])
        return
    hit = [round(round(v/case.step)*case.step*1e9) for v in (2, 3)]
    assert any(layers[row["layer"]]["name"] == "plated.drl"
               and layers[row["layer"]]["features"][row["feature"]]["kind"] == {"Hit": hit}
               and row["reason"].startswith("L1 no matching flash center")
               for row in report["issues"]), (root, report["issues"])


def updated_copy(source, name, replacements):
    root = shutil.copytree(source, source.with_name(name))
    for filename, text in replacements.items():
        path = root / filename
        assert text != path.read_text()
        path.write_text(text)
    changed = set()
    for path in root.glob("*manifest.json"):
        data = json.loads(path.read_text())
        if any(row["path"] in replacements for row in data["files"]):
            for row in data["files"]:
                if row["path"] in replacements:
                    changed.add(row["path"])
                    row.update(digest(root / row["path"]))
            path.write_text(json.dumps(data, indent=2))
    assert changed == set(replacements)
    return root


def shifted(text, delta):
    return re.sub(r"^X(\d+)Y", lambda m: f"X{int(m[1])+delta}Y", text, flags=re.M)


def reject(case, root):
    # Only a failed independent geometry check counts. Do not read any digest
    # or ask the live CAM reader to discover a missing or altered opening.
    try:
        case.geometry(root)
    except (AssertionError, ValueError):  # strict zip catches feature count changes
        return
    raise AssertionError(f"Undetected change in {root}")


def negatives(case, root):
    top = (root / "top_copper.gbr").read_text()
    flash = re.search(r"^X\d+Y\d+D03\*\n", top, re.M)[0]
    plated = (root / "plated.drl").read_text()
    paste = (root / "top_paste.gbr").read_text()
    land = re.search(r"^%ADD\d+R,([\d.X]+)\*%", top, re.M)[1]
    mask = (root / "bottom_mask.gbr").read_text()
    for name, updates in {
        "missing": {"top_copper.gbr": top.replace(flash, "")},
        "duplicate": {"top_copper.gbr": top.replace(flash, flash*2)},
        "slot": {"plated.drl": re.sub(r"G85X(\d+)", lambda m: f"G85X{int(m[1])+1}", plated)},
        "plating": {"nonplated.drl": plated, "plated.drl": (root / "nonplated.drl").read_text()},
        "polarity": {"bottom_mask.gbr": mask.replace("Negative", "Positive") if case.x2
                     else mask.replace("LPD", "LPC")},
        "paste": {"top_paste.gbr": re.sub(r"R,[\d.X]+\*", f"R,{land}*", paste)},
        "mask": {"bottom_mask.gbr": shifted(mask, case.scale)},
    }.items():
        reject(case, updated_copy(root, name, updates))


def direct_pair(case, root):
    # Keep both original manifests and stage the independent outputs together
    # without overwriting either manifest or synthesizing a saved-job package.
    pair = root / "direct"
    pair.mkdir()
    for name, expected in [("plot", PLOTS), ("nc", FILES-PLOTS)]:
        src = root / name
        case.manifest(src / "output_manifest.json", expected)
        shutil.copyfile(src / "output_manifest.json", pair / f"{name}_manifest.json")
        for filename in expected:
            shutil.copyfile(src / filename, pair / filename)
            assert (pair / filename).read_bytes() == (root / "job" / filename).read_bytes()
    return pair


def exercise(case, root):
    job = root / "job"
    case.manifest(job / "output_manifest.json", FILES)
    if case.zeros == "SuppressLeading" and case.x2 == case.inch:
        negatives(case, job)
        for name in ("closed", "undo"):
            folder = root / name
            case.manifest(folder / "output_manifest.json", FILES)
            case.geometry(folder, closed=name == "closed")
            changed = {f for f in FILES if (folder / f).read_bytes() != (job / f).read_bytes()}
            assert changed == ({"top_mask.gbr"} if name == "closed" else set())
    for clean in (job, direct_pair(case, root)):
        case.geometry(clean)
        cam(clean, case)
        top = (clean / "top_copper.gbr").read_text()
        delta = round(1/case.step)
        translated = updated_copy(clean, clean.name + "-translated",
                           {"top_copper.gbr": shifted(top, delta*case.scale)})
        bad = shutil.copytree(translated, clean.with_name(clean.name + "-restored"))
        case.geometry(bad, shift=delta*case.step)
        reject(case, bad)
        cam(bad, case, translated=True)
        # Restore the files in place at the very path CAM just inspected.
        shutil.copytree(clean, bad, dirs_exist_ok=True)
        case.geometry(bad)
        cam(bad, case)


def verify_coupon(destination):
    assert version("gerbonara") == "1.6.3"
    destination.mkdir()
    subprocess.run(["cargo", "run", "--locked", "-p", "eda-engine", "--example",
                    "registration_coupon", "--", destination], check=True)
    cases = [Case(*args) for args in product((False, True), (False, True), MODES)]
    assert {p.name for p in destination.iterdir()} == {c.name for c in cases}
    for case in cases:
        exercise(case, destination / case.name)
    print("24 direct and reopened job sets passed clean, translated and restored checks,"
          " 14 additional corruptions detected, two single-face edits and undos verified")

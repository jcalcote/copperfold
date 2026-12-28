"""Opt-in negative controls: python3 scripts/challenge_imports.py /path/to/M13-run"""

import csv
from pathlib import Path
import shutil
import sys
from tempfile import TemporaryDirectory
import xml.etree.ElementTree as ET

from import_truth import assembly, bindings, read, repour, retained


def reject(check, *args):
    try:
        check(*args)
    except AssertionError:
        return
    raise RuntimeError(f"{check.__name__} missed an altered payload")


def challenge(root, work):
    a, b = root / "A", root / "B"
    plan = read(root / "plan.json")
    board = read(root / "baseline.json")["board"]
    xml = ET.parse(root / "net.xml")
    project = read(root / "imported.json")["project"]
    bindings(root, xml, project)
    rows = project["variant_occurrences"]
    c10 = next(r for r in rows if r["designator"] == "C10")
    ch2 = next(r for r in rows if r["path"] == "/CH2")
    c10["tab"] = ch2["tab"]
    reject(bindings, root, xml, project)
    c10["binding"]["path"] = ch2["binding"]["path"]
    reject(bindings, root, xml, project)
    print("Rejected wrong tab and channel chain under CH1 label")
    before = assembly(a / "asm-out", xml, board, plan, "A")
    out = shutil.copytree(b / "asm-out", work / "asm")
    retained(before, assembly(out, xml, board, plan, "B"), plan["omit"]["B"])
    for name, key in [("bill-of-materials.csv", "Designators"), ("pick-place.csv", "Designator")]:
        file = out / name
        with file.open() as f:
            rows = list(csv.DictReader(f))
        (row,) = [r for r in rows if "C1" in r[key].split(", ")]
        row["Footprint"] = "WRONGPACKAGE"
        with file.open("w") as f:
            writer = csv.DictWriter(f, fieldnames=rows[0].keys())
            writer.writeheader()
            writer.writerows(rows)
    reject(retained, before, assembly(out, xml, board, plan, "B"), plan["omit"]["B"])
    fab = shutil.copytree(b / "fab-out", work / "fab")
    repour(a / "fab-out", fab, plan, board)
    film = fab / "bottom_copper.gbr"
    clean = film.read_text()
    flash = "X187730000Y-101730000D03*"
    assert flash in clean
    film.write_text(clean.replace(flash, "%LPC*%\n" + flash + "\n%LPD*%", 1))
    reject(repour, a / "fab-out", fab, plan, board)
    square = "R,1.500X1.500*"
    assert square in clean
    film.write_text(clean.replace(square, "C,1.500*", 1))
    reject(repour, a / "fab-out", fab, plan, board)
    start, rest = clean.split("G36*", 1)
    assert "X89960000" in rest.split("G37*", 1)[0]
    film.write_text(start + "G36*" + rest.replace("X89960000", "X99960000", 1))
    reject(repour, a / "fab-out", fab, plan, board)
    print("Rejected changed package, flash polarity, aperture shape and region edits")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O")
    with TemporaryDirectory() as tmp:
        challenge(Path(sys.argv[1]) / "multichannel", Path(tmp))

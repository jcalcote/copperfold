"""Regenerate Phase 6 paired and bus coupons and check the plotted geometry with Gerbonara."""
import json
from pathlib import Path
import subprocess
import tempfile

from gerbonara.excellon import ExcellonFile
from gerbonara.rs274x import GerberFile


def verify(root):
    def gerber(case, layer):
        return GerberFile.open(root / case / "cam" / f"{layer}.gbr").objects

    def drills(case):
        return ExcellonFile.open(root / case / "cam/plated.drl").objects

    def lines(case, layer):
        return sorted(tuple(round(x, 3) for x in (obj.x1, obj.y1, obj.x2, obj.y2))
                      for obj in gerber(case, layer) if hasattr(obj, "x2"))

    for case, count in (("usb", 2), ("quad", 4), ("bus", 8)):
        assert not json.loads((root / case / "cam/drc.json").read_text())["findings"]
        holes = drills(case)
        top = lines(case, "top_copper")
        inner = lines(case, "inner_1_copper")
        assert len(holes) == (3 if case == "quad" else 2) * count
        assert not lines(case, "bottom_copper") and not lines(case, "inner_2_copper")
        endpoints = [(x, y) for a, b, c, d in top + inner for x, y in [(a, b), (c, d)]]
        for hole in holes:
            loc = (round(hole.x, 3), round(hole.y, 3))
            assert endpoints.count(loc) == (2 if loc[0] == 25 else 1)
        if case == "quad":
            assert len(inner) == len(top) > 0
            bank = {(25, y) for y in (12.6, 13.4, 16.6, 17.4)}
            assert {(x, y) for _, _, x, y in top} & bank == bank
            assert {(x, y) for x, y, _, _ in inner} & bank == bank
        else:
            assert not inner
            runs = sorted(y for x, y, a, b in top if y == b and abs(x-a) > 10)
            assert len(runs) == count
            assert round(runs[1]-runs[0], 3) == (.6 if case == "usb" else .8)
    print("Verified lane pitches, layer transitions, plated holes and pin entry")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "signals"
        subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                        "--example", "signals_reference", "--", folder], check=True)
        verify(folder)

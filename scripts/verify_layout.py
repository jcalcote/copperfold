"""Regenerate Phase 5 PCB coupons and check the plotted geometry with Gerbonara."""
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

    assert not json.loads((root / "bga/cam/drc.json").read_text())["findings"]
    fan = lines("bga", "top_copper")
    exits = lines("bga", "inner_1_copper")
    assert len(fan) == len(exits) == 6
    holes = drills("bga")
    assert len(holes) == 12
    for i, (leg, run) in enumerate(zip(fan, exits)):
        x = round(22.460 + i * 1.27, 3)
        assert leg == (round(x - .635, 3), 25.635, x, 26.270)
        assert run == (x, 26.270, x, 31.270)
        for y, diameter in [(26.270, .3), (31.270, .4)]:
            assert any((round(h.x, 3), round(h.y, 3), round(h.tool.diameter, 3))
                       == (x, y, diameter) for h in holes)
    assert len(drills("pga")) == 36
    assert sum(round(o.aperture.diameter, 3) == 1.9
               for o in gerber("pga", "inner_1_copper")) == 1
    assert len(gerber("pga", "inner_2_copper")) == 35
    assert len(gerber("pga", "top_copper")) == 36
    assert len(drills("qfn")) == 4
    stencil = gerber("qfn", "top_paste")
    assert len(stencil) == 36
    assert sum(round(o.aperture.w, 3) == round(o.aperture.h, 3) == 1.2 for o in stencil) == 4
    assert lines("dual", "top_copper") == [(10, 9, 13, 9), (20, 9, 23, 9)]
    print("Verified channel translation, BGA to receiver, inner lands and QFN paste and drills")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp) / "layout"
        subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                        "--example", "layout_reference", "--", folder], check=True)
        verify(folder)

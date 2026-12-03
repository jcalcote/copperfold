"""Check the archived desktop branch/via edits against their starting board."""
from collections import Counter
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from gerbonara import ExcellonFile
from power_io_cam import item
from verify_outputs import ROOT, build_verifiers, cli, native_reference, verify_routed


def open_board(archive, folder):
    with ZipFile(ROOT / "docs/verification" / archive) as bundle:
        bundle.extractall(folder)
    return native_reference(folder / "power_io.edaproj")


def changed_ids(old, new, field):
    before = {obj["id"]: obj for obj in old[field]}
    after = {obj["id"]: obj for obj in new[field]}
    assert before.keys() == after.keys(), field
    return {key for key in before if before[key] != after[key]}


def on_segment(point, a, b):
    x, y = point["x"], point["y"]
    return (min(a["x"], b["x"]) <= x <= max(a["x"], b["x"])
            and min(a["y"], b["y"]) <= y <= max(a["y"], b["y"])
            and (x - a["x"]) * (b["y"] - a["y"]) == (y - a["y"]) * (b["x"] - a["x"]))


def drill_hits(directory):
    return Counter(item("hole", h.x, h.y, h.tool.diameter)
                   for h in ExcellonFile.open(directory / "outputs/plated.drl").objects)


def main():
    build_verifiers()
    with TemporaryDirectory() as work:
        start, end = Path(work) / "start", Path(work) / "end"
        old = open_board("power-io-revision/power_io_tp6.zip", start)["pcb"]
        reference = open_board("routed-copper-edits/power_io_edited.zip", end)
        new = reference["pcb"]
        assert old["board"] == new["board"]
        assert old["pads"] == new["pads"] and old["nets"] == new["nets"]
        assert old["applied_constraints"] == new["applied_constraints"]
        part = next(c for c in new["components"] if c["designator"] == "TP6")
        assert changed_ids(old, new, "components") == {part["id"]}
        io = next(n for n in new["nets"] if n["name"] == "IO_IN")
        assert len(io["member_pad_ids"]) == 4
        tracks = [t for t in new["tracks"] if t["net_id"] == io["id"]]
        branch = next(t for t in tracks if t["vertices"][0] == part["position"])
        site = branch["vertices"][-1]
        trunk = next(t for t in tracks if t != branch and any(
            on_segment(site, a, b) for a, b in zip(t["vertices"], t["vertices"][1:])))
        moved_vias = changed_ids(old, new, "vias")
        assert len(moved_vias) == 1
        via = next(v for v in new["vias"] if v["id"] in moved_vias)
        arms = [t for t in new["tracks"] if t["net_id"] == via["net_id"]
                and via["position"] in (t["vertices"][0], t["vertices"][-1])]
        assert len(arms) == 2 and {t["layer"] for t in arms} == {"top_copper", "bottom_copper"}
        assert changed_ids(old, new, "tracks") == {trunk["id"], branch["id"], *(t["id"] for t in arms)}
        project = end / "power_io.edaproj"
        assert cli("cli", project, "drc") == []
        assert cli("cli", project, "eco")["rows"] == []
        verify_routed(end / "outputs", state=reference, archived_y_down=True)
        before, after = drill_hits(start), drill_hits(end)
        assert before - after == Counter({("hole", 33500, 10000, 300): 1})
        assert after - before == Counter({("hole", 34000, 9500, 300): 1})
        print("TP6 meets the IO_IN trunk; the two layer ends meet the relocated via. "
              "Four track records changed. One 0.300 mm drill moved.")


if __name__ == "__main__":
    main()

"""Compare Copperfold CAM with Gerbonara 1.6.3 after a debug build, from repo root."""
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

from gerbonara import ExcellonFile, GerberFile
from gerbonara.graphic_objects import Flash, Line, Region
from gerbonara.utils import MM

from verify_registration import REGISTRATION_SETS

BIN = Path("target/debug/copperfold").resolve()


def read(folder):
    return json.loads(subprocess.check_output([BIN, "cam", folder]))


def pm(obj, *values):
    return [round(MM(v, obj.unit) * 1_000_000_000) for v in values]


def compare(layer, path):
    source = (GerberFile if path.suffix == ".gbr" else ExcellonFile).open(path)
    for record, obj in zip(layer["features"], source.objects, strict=True):
        (kind, points), = record["kind"].items()
        assert record["clear"] != obj.polarity_dark
        if isinstance(obj, Region):
            assert kind == "Region"
            continue
        tool = layer["tools"][str(record["tool"])]
        if isinstance(obj, Line):
            assert kind == ("Slot" if layer["drill"] else "Stroke")
            assert points == [pm(obj, obj.x1, obj.y1), pm(obj, obj.x2, obj.y2)]
        else:
            assert isinstance(obj, Flash)
            assert kind == ("Hit" if layer["drill"] else "Flash")
            assert points == pm(obj, obj.x, obj.y)
        ap = obj.aperture
        if hasattr(ap, "diameter"):
            assert [tool["width"]] == pm(ap, ap.diameter)
        elif hasattr(ap, "w") and hasattr(ap, "h"):
            assert [tool["width"], tool["height"]] == pm(ap, ap.w, ap.h)


def check(folder, unresolved=False):
    report = read(folder)
    assert bool(report["issues"]) == unresolved, (folder, report["issues"])
    files = {p.name for p in folder.iterdir() if p.suffix in (".gbr", ".drl")}
    for layer, config in zip(report["layers"], report["assignments"], strict=True):
        name = layer["name"]
        files.remove(name)
        if name.startswith("inner_") and not unresolved:
            assert config["order"] == 4 - int(name[6])
        compare(layer, folder / name)
    assert not files
    return len(report["layers"])


def export(project, folder):
    reply = json.loads(subprocess.check_output([BIN, "cli", project, "export", folder]))
    assert reply["error_code"] is None, reply


def main(tmp):
    reg = tmp / "registration"
    reg.mkdir()
    subprocess.run(["cargo", "run", "--locked", "-p", "eda-engine", "--example",
                    "registration_reference", "--", reg], check=True)
    assert {folder.name for folder in reg.iterdir()} == REGISTRATION_SETS
    count = sum(check(folder) for folder in reg.iterdir())
    classic = tmp / "classic"
    classic.mkdir()
    for path in (reg / "4-Inch23-SuppressLeading").iterdir():
        if path.suffix in (".drl", ".gbr"):
            (classic / path.name).write_bytes(b"".join(
                line for line in path.read_bytes().splitlines(True) if not line.startswith((b"%TF", b"%TA", b"%TO", b"%TD"))))
    count += check(classic, unresolved=True)
    source = shutil.copytree("fixtures/kicad_rules", tmp / "ki")
    native = tmp / "native"
    subprocess.run([BIN, "project", "import-kicad", source / "Dual.kicad_pro", native],
                   check=True, capture_output=True)
    export(native / "Dual.cfproj", tmp / "dual")
    count += check(tmp / "dual", unresolved=True)
    power = shutil.copytree("fixtures/power_io_routed", tmp / "power")
    films = tmp / "films"
    export(power / "power_io.edaproj", films)
    count += check(films)
    drill = films / "plated.drl"
    clean = drill.read_bytes()
    for replacement in (b"X0024501", b"X0027100"):
        drill.write_bytes(clean.replace(b"X0024500Y0020000", replacement + b"Y0020000", 1))
        issues = read(films)["issues"]
        assert len(issues) == 2 and all(row["feature"] == 0 for row in issues)
    drill.write_bytes(clean)
    foil = films / "top_copper.gbr"
    foil.write_bytes(foil.read_bytes().rsplit(b"M02*", 1)[0])
    assert subprocess.run([BIN, "cam", films], capture_output=True).returncode
    print(f"Gerbonara comparison passed for {count} files in {len(REGISTRATION_SETS) + 3} sets and 3 negative controls")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        main(Path(directory))

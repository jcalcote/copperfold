"""Independent M10 checks. Run via scripts/qualify.sh from repository root."""

import hashlib, json, re, subprocess, tempfile, zipfile
from io import BytesIO
from PIL import Image, ImageOps
import tomllib
import xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path, PureWindowsPath
from shutil import copytree, rmtree

import qualification_copper
import verify_drill_release
from power_io_cam import verify_geometry
from verify_outputs import cli, native_reference, verify_kicad_rules
from verify_variant_release import table, check_drawings, check_placements

PROJECT = "power_io.cfproj"
BOARD = json.loads(Path("fixtures/power_io_routed/board_layout.json").read_text())
PARTS = {c["designator"]: c for c in BOARD["components"]}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def tree(root):
    paths = list(root.rglob("*"))
    assert not any(p.is_symlink() for p in paths)
    return {
        p.relative_to(root).as_posix(): p.read_bytes() for p in paths if p.is_file()
    }


def freeze(src):
    data = tree(src)
    digest = sha(
        json.dumps(
            {k: sha(v) for k, v in data.items() if not k.startswith(".eda/")},
            sort_keys=True,
        ).encode()
    )
    print("input", src.name, digest)
    return digest


def corrupt(folder, file, old, new, verify, manifest="output_manifest.json"):
    path = folder / file
    inventory = folder / manifest
    clean = path.read_bytes()
    original = inventory.read_bytes()
    data = json.loads(original)
    assert old in clean and old != new
    changed = clean.replace(old, new, 1)
    path.write_bytes(changed)
    (entry,) = [r for r in data["files"] if r["path"] == file]
    entry.update(size=len(changed), sha256=sha(changed))
    inventory.write_text(json.dumps(data))
    try:
        verify()
    except AssertionError:
        print("rejected after rehash", file)
    else:
        raise AssertionError(f"Missed {file} corruption")
    finally:
        inventory.write_bytes(original)
        path.write_bytes(clean)


def assembly(folder, state, alt, draw=False, full=False):
    name = "alt" if alt else "full" if full else "Base design"
    for row in table(folder, "pick-place.csv"):
        if draw and not alt:  # legacy base has no configured variation column
            assert "Variation Component" not in row
        else:
            mpn = ("P2" if alt else "P1") if row["Designator"] == "R1" else ""
            assert row["Variation Component"] == f"{name} · {row['Comment']} · {mpn}"
    verify_geometry(folder, state)
    absent = {"D2"} if alt else set()
    check_placements(folder, state, absent)
    if draw:
        check_drawings(folder, state, absent)
        for face in ("Top", "Bottom"):
            svg = ET.parse(folder / f"assembly-{face.lower()}.svg")
            assert svg.findtext("{*}title") == f"{face} assembly · {name}"
        bottom = ET.parse(folder / "assembly-bottom.svg")
        pads = bottom.findall(".//{*}rect[@data-pad]")
        assert len(pads) == 2
        for pad, y in zip(pads, [12, 10.4], strict=True):
            assert abs(float(pad.get("x")) + float(pad.get("width")) / 2 - 21) < 1e-5
            assert abs(float(pad.get("y")) + float(pad.get("height")) / 2 + y) < 1e-5
    rows = table(folder, "bill-of-materials.csv")
    assert len(rows) == 17 and {r["Designators"] for r in rows} == set(PARTS)
    for r in rows:
        fitted = r["Designators"] not in absent
        assert int(r["Quantity"]) == int(fitted)
        assert r["Fitted"] == ("Fitted" if fitted else "Not Fitted")
        if r["Designators"] == "R1":
            assert r["Manufacturer Part Number"] == ("P2" if alt else "P1")


def attribution(entries, requested, fixed=False, draw=False, name="alt"):
    assert Counter(p["generator"] for p in entries) == Counter(
        ["bom", "pick_place", "gerber"] + (["drawings"] if draw else [])
    )
    for p in entries:
        fallback = fixed and p["generator"] == "gerber"
        assert p["requested"] == requested
        assert p["applied"] == (None if fallback else requested)
        assert p["name"] == (name if p["applied"] else "Base design")
        if fallback:
            assert "Paste variation disabled" in str(p["warnings"])


def pdf(folder):
    def page(path, n):
        args = ["-f", str(n), "-l", str(n), path]
        info = subprocess.check_output(["pdfinfo", *args])
        assert b"841.89 x 595.276 pts (A4)" in info
        # Poppler rasterizes all nested transforms at 5 px/mm. The standard
        # drawing has a 6 mm frame, the independent BOM a 12 mm inset rule.
        image = subprocess.check_output(
            ["pdftoppm", "-r", "127", "-singlefile", "-png", *args]
        )
        bounds = ImageOps.invert(Image.open(BytesIO(image)).convert("L")).getbbox()
        expected = (30, 30, 1455, 1020) if path == book else (60, 44, 1425, 536)
        assert bounds and all(
            abs(a - b) <= 3 for a, b in zip(bounds, expected, strict=True)
        ), bounds
        raw = subprocess.check_output(["pdftotext", "-layout", *args, "-"]).decode()
        if path == bom or n == 3:
            # Standalone columns begin Quantity, Designators. Drawing rows
            # begin Item, Qty and finish with References.
            fields = [line.split() for line in raw.splitlines() if line.strip()]
            if path == bom:
                entries = [(row[1], row[0]) for row in fields if row[0].isdigit()]
            else:
                entries = [
                    (row[-1], row[1])
                    for row in fields
                    if len(row) > 3 and row[0].isdigit() and row[1] != "/"
                ]
            assert Counter(entries) == Counter((d, "1") for d in PARTS), entries
        return " ".join(raw.split())

    book = folder / "Assembly/Books/Draftsman.pdf"
    bom = folder / "Assembly/Books/Bill of Materials.pdf"
    for path, n in [(book, 3), (bom, 1)]:
        assert (
            int(
                re.search(
                    rb"Pages:\s*(\d+)", subprocess.check_output(["pdfinfo", path])
                )[1]
            )
            == n
        )
    for i, title in enumerate(["Fabrication", "Assembly", "Bill of materials"], 1):
        text = page(book, i)
        assert text.startswith(title + " Power IO / Base design")
        if i == 1:
            assert "Drill" in text and "0.300" in text and "1.000" in text
        if i == 2:
            assert "Bottom Assembly" in text and "Top Assembly" in text
    text = page(bom, 1)
    assert text.startswith("Bill of Materials · Base design")
    for part in PARTS:
        assert part in text.split()
    # Compare 19 plotted hole outlines to NC geometry at 0.01 mm.
    with tempfile.TemporaryDirectory() as tmp:
        svg = Path(tmp) / "page.svg"
        subprocess.check_call(["pdftocairo", "-f", "1", "-l", "1", "-svg", book, svg])
        holes = []
        for obj in ET.parse(svg).findall(".//{*}path"):
            if "stroke-width" not in obj.attrib or " C " not in obj.get("d"):
                continue
            coords = list(
                map(float, re.findall(r"-?\d+[.]?\d*(?:e-?\d+)?", obj.get("d")))
            )
            x, y = coords[::2], coords[1::2]
            # Cairo returns local millimetres with a page transform in points.
            # The 117 x 85 mm drill view has a 2 mm board margin on each side.
            matrix = obj.get("transform", "")
            assert matrix.startswith("matrix(")
            a, b, c, d, tx, ty = map(float, matrix[7:-1].split(","))
            scale = min(117 / 54, 85 / 34)
            assert abs(b) + abs(c) < 1e-6
            assert max(abs(k * 25.4 / 72 - scale) for k in [a, d]) < 0.004
            assert abs(max(x) - min(x) - max(y) + min(y)) < 0.004
            # Allow 0.4 mm for Cairo's integral-point viewport rounding.
            assert abs((tx + 25 * a) * 25.4 / 72 - 223.5) < 0.4
            assert abs((ty + 15 * d) * 25.4 / 72 - 66.5) < 0.4
            holes.append(
                (
                    round((max(x) + min(x)) / 2, 2),
                    round(30 - (max(y) + min(y)) / 2, 2),
                    round(max(x) - min(x), 2),
                )
            )
        hits = qualification_copper.ExcellonFile.open(
            folder / "Fabrication/plated.drl"
        ).objects
        assert len(holes) == 19 and Counter(holes) == Counter(
            (h.x, h.y, h.aperture.diameter) for h in hits
        )


def inventory(items):
    report = json.loads(items["release.json"])
    assert len(items) == len(report["files"]) + 1
    assert len({k.casefold() for k in items}) == len(items)
    for k in items:
        assert not PureWindowsPath(k).anchor and "\\" not in k
        assert not set(k.split("/")) & {".git", ".eda", ".", "..", "", "stray.txt"}
    assert sorted(
        (k, len(v), sha(v)) for k, v in items.items() if k != "release.json"
    ) == sorted((r["path"], r["size"], r["sha256"]) for r in report["files"])
    assert sorted(
        k for k in items if not k.startswith("Sources/") and k != "release.json"
    ) == sorted(k for row in report["outputs"] for k in row["members"])
    return report


def review(root, source, cfg, manifest_name):
    project = copytree(source, root / "review")
    dest = root / "reviewed"
    with subprocess.Popen(
        ["target/debug/copperfold", "mcp", project / manifest_name],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as owner:

        def rpc(method, params, notification=False):
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if not notification:
                msg["id"] = 1
            print(json.dumps(msg), file=owner.stdin, flush=True)
            if not notification:
                return json.loads(owner.stdout.readline())["result"]

        def call(name, fail=False, **args):
            response = rpc("tools/call", dict(name="eda." + name, arguments=args))
            payload = response.get("structuredContent", response)
            assert (
                bool(payload.get("error_code") or response.get("isError")) == fail
            ), str(payload)[:300]
            return payload.get("result", payload) if name != "project_get" else payload

        rpc(
            "initialize",
            dict(
                protocolVersion="2025-06-18",
                capabilities={},
                clientInfo=dict(name="qualification", version="1"),
            ),
        )
        rpc("notifications/initialized", {}, True)
        snapshot = call("project_get")
        rev = snapshot["project_revision"]
        library = next(
            project / doc["path"]
            for doc in snapshot["result"]["documents"]
            if doc["kind"] == "footprint_library"
        )
        stale = dict(rev, sequence=rev["sequence"] + 100)
        config = dict(cfg, destination=str(dest), zip=False)

        def prepare():
            prepared = call("release_prepare", expected_revision=rev, config=config)
            token = prepared["token"]
            report = call("release_inspect", token=token, expected_revision=rev)
            assert report == prepared["report"] and not report["bypass"]
            return token

        call("release_prepare", True, expected_revision=stale, config=config)
        token = prepare()
        for op in ("release_inspect", "release_publish"):
            call(op, True, expected_revision=stale, token=token)
        call("release_cancel", expected_revision=rev, token=token)
        call("release_publish", True, expected_revision=rev, token=token)
        for path in [
            library,
            *project.glob("notes/fab.txt"),
            *project.glob("notes/delivery.txt"),
        ]:
            token = prepare()
            clean = path.read_bytes()
            path.write_bytes(clean + b"X")
            call("release_publish", True, expected_revision=rev, token=token)
            assert not dest.exists()
            path.write_bytes(clean)
        token = prepare()
        result = call("release_publish", expected_revision=rev, token=token)
        assert not result["bypass"] and result["inventory"] == inventory(tree(dest))
        call("release_publish", True, expected_revision=rev, token=token)
        owner.stdin.close()
    assert tree(dest) == tree(root / "out0")
    rmtree(project)
    print(
        "MCP reviewed delivery equals CLI bypass after stale, cancel, edit and repair controls"
    )


def release(root, src, cfg, manifest_name=PROJECT):
    frozen = freeze(src)
    targets = []
    for i in range(4):
        folder = copytree(src, root / f"copy{i}")
        (folder / "stray.txt").write_text("exclude")
        archive = bool(i % 2)
        dest = root / (f"out{i}.zip" if archive else f"out{i}")
        args = json.dumps(dict(cfg, destination=str(dest), zip=archive))
        result = cli("cli", folder / manifest_name, "local-release", args)
        assert result["bypass"] and result["zip"] == archive
        if archive:
            with zipfile.ZipFile(dest) as z:
                assert all(
                    not r.is_dir() and (r.external_attr >> 16) & 0o170000 != 0o120000
                    for r in z.infolist()
                )
                items = {r.filename: z.read(r) for r in z.infolist()}
                assert len(items) == len(z.infolist())
        else:
            items = tree(dest)
        report = inventory(items)
        assert result["inventory"] == report
        assert {k[8:]: v for k, v in items.items() if k.startswith("Sources/")} == tree(
            src
        )
        if targets:
            assert items == targets[0]
        targets.append(items)
        before = dest.read_bytes() if archive else tree(dest)
        attempt = subprocess.run(
            ["target/debug/copperfold", "cli", folder / manifest_name, "local-release", args],
            capture_output=True,
        )
        assert (
            attempt.returncode
            and json.loads(attempt.stdout)["error_code"] == "ReleaseFailed"
        )
        assert (dest.read_bytes() if archive else tree(dest)) == before
        rmtree(folder)
    assert freeze(src) == frozen
    assert (root / "out1.zip").read_bytes() == (root / "out3.zip").read_bytes()
    print(
        "identical ZIPs", len(items), "members", sha((root / "out1.zip").read_bytes())
    )
    out = root / "out0"
    review(root, src, cfg, manifest_name)
    portable = copytree(out / "Sources", root / "portable")
    rmtree(src)
    cli(
        "cli",
        portable / manifest_name,
        "local-release",
        json.dumps(dict(cfg, destination=str(root / "again"), zip=False)),
    )
    assert tree(root / "again") == targets[0]
    return out, report


def main(root):
    if not __debug__:
        raise RuntimeError("requires Python assertions")
    cases = root / "inputs"
    ids = json.loads(
        subprocess.check_output(
            ["target/debug/examples/qualification_reference", cases]
        )
    )
    states = {}
    for name in ["aliases", "probe", "base", "fixed", "alt"]:
        src = cases / name
        folder = root / name
        project = src / PROJECT
        frozen = freeze(src)
        state = states[name] = native_reference(project)
        manifest = cli("cli", project, "export", folder)
        assert freeze(src) == frozen
        if name == "aliases":
            assert {n["name"] for n in state["pcb"]["nets"]} >= {
                "N/C",
                "NNAME1",
                "Long name with spaces",
            }
            ipc = (folder / "electrical-test.ipc").read_text()
            assert "P  UNITS CUST 0" in ipc and ipc.count("P  NNAME") == 3
            verify_drill_release.verify(project, folder)
            continue
        if name == "probe":
            verify_geometry(folder, state)
            verify_drill_release.verify(project, folder)
            qualification_copper.clearance(root)
            qualification_copper.verify(folder)
            for file, old, new in [
                ("fabrication-testpoints.csv", b"11.000001", b"12.000001"),
                ("electrical-test.ipc", b"X+001181", b"X+001281"),
                ("electrical-test.ipc", b"D0394P", b"D0394U"),
                ("electrical-test.ipc", b"D0118P", b"D0118U"),
                ("electrical-test.ipc", b"R270", b"R090"),
                ("electrical-test.ipc", b" S0", b" S1"),
            ]:
                corrupt(
                    folder,
                    file,
                    old,
                    new,
                    lambda: verify_drill_release.verify(project, folder),
                )
            continue
        alt = name != "base"
        attribution(
            manifest["populations"],
            ids["variant"] if alt else None,
            name == "fixed",
            True,
        )
        assembly(folder, state, alt, True)
        for film in folder.iterdir():
            if film.suffix in (".gbr", ".drl"):
                assert (
                    film.read_bytes() != (root / "base" / film.name).read_bytes()
                ) == (name == "alt" and film.name == "top_paste.gbr")
    # Shift the first pad by a millimetre in its local frame. Its unrotated
    # left edge depends on how the drawing represents the pad orientation.
    pad = ET.parse(folder / "assembly-bottom.svg").find(".//{*}rect[@data-pad]")
    left = pad.attrib["x"]
    for file, old, new in [
        ("bill-of-materials.csv", b"0,D2,", b"1,D2,"),
        ("pick-place.csv", b"90,Bottom", b"180,Bottom"),
        ("pick-place.csv", b"alt ", b"full "),
        ("assembly-top.svg", "assembly · alt".encode(), "assembly · full".encode()),
        ("assembly-bottom.svg", "assembly · alt".encode(), "assembly · full".encode()),
        ("bottom_paste.gbr", b"X0029000", b"X0029100"),
        ("assembly-bottom.svg", f' x="{left}"'.encode(), f' x="{float(left) + 1:.6f}"'.encode()),
    ]:
        corrupt(folder, file, old, new, lambda: assembly(folder, state, True, True))
    sets = [
        dict(kind="fabrication", child="Fab", jobs=[ids["job"]]),
        dict(kind="assembly", child="Full", jobs=[ids["job"]], variant=ids["full"]),
        dict(
            kind="assembly", child="Assembly", jobs=[ids["job"]], variant=ids["variant"]
        ),
    ]
    out, report = release(
        root / "multi", cases / "job", dict(sources="Sources", sets=sets)
    )
    assert report["validation"] == "unchecked" and len(tree(out)) == 47
    assert {r["set"] for r in report["outputs"]} == {"Fab", "Full", "Assembly"}
    assert not list(out.rglob("Manual"))
    for row in report["outputs"]:
        alt = row["set"] == "Assembly"
        assert (
            row["variant"]
            == {"Fab": None, "Assembly": ids["variant"], "Full": ids["full"]}[
                row["set"]
            ]
        )
        attribution(row["populations"], row["variant"], name="alt" if alt else "full")
        assembly(
            out / row["set"],
            states["alt" if alt else "base"],
            alt,
            full=row["set"] == "Full",
        )
        assert (out / row["set"] / "notes/fab.txt").read_text() == "Test only"
    corrupt(
        out,
        "Full/pick-place.csv",
        b"full ",
        b"alt ",
        lambda: assembly(out / "Full", states["base"], False, full=True),
        "release.json",
    )
    cli("cli", root / "multi/portable" / PROJECT, "export", root / "direct")
    assert (root / "direct/notes/fab.txt").read_text() == "Test only"
    tutorial = root / "tutorial"
    cfg = json.loads(
        subprocess.check_output(
            [
                "target/debug/examples/release_reference",
                Path("fixtures/power_io_routed/power_io.edaproj"),
                tutorial,
            ]
        )
    )
    source = native_reference(Path("fixtures/power_io_routed/power_io.edaproj"))
    out, report = release(root / "two", tutorial, cfg, "power_io.edaproj")
    assert len(tree(out)) == 20
    assert [
        (c["set"], c["check"]) for c in report["checks"] if c["status"] == "passed"
    ] == [("Fabrication", "drc")]
    verify_geometry(out / "Fabrication", source)
    rows = table(out / "Assembly", "pick-place.csv")
    assert len(rows) == len(PARTS) and set(PARTS) == {r["Designator"] for r in rows}
    for r in rows:
        c = PARTS[r["Designator"]]
        assert r["Variation Component"] == f"Base design · {r['Comment']} · "
        assert int(r["Rotation (deg)"]) == c["rotation_degrees"] and r["Side"] == "Top"
        for k in "XY":
            assert abs(float(r[f"Ref {k} (mm)"]) - c[k.lower() + "_mm"]) < 1e-5
    pdf(out)
    corrupt(
        out,
        "Assembly/Books/Draftsman.pdf",
        (out / "Assembly/Books/Draftsman.pdf").read_bytes(),
        (out / "Assembly/Books/Bill of Materials.pdf").read_bytes(),
        lambda: pdf(out),
        "release.json",
    )
    for book in ["Draftsman.pdf", "Bill of Materials.pdf"]:
        corrupt(
            out,
            "Assembly/Books/" + book,
            b"Matrix [0.0033670033",
            b"Matrix [0.0016835016",
            lambda: pdf(out),
            "release.json",
        )
    verify_kicad_rules(root)
    rmtree(root / "ki-source")
    native = root / "ki-native"
    project = native / "Dual.cfproj"
    cfg = tomllib.loads((native / "fabrication.cfoutjob").read_text())
    dest = root / "dual"
    args = dict(
        destination=str(dest),
        sources="Sources",
        zip=False,
        sets=[dict(kind="fabrication", child="Fab", jobs=[cfg["job"]["id"]])],
    )
    result = cli("cli", project, "local-release", json.dumps(args))
    assert result["inventory"] == inventory(tree(dest))
    assert all(
        (dest / "Fab" / p.name).read_bytes() == p.read_bytes()
        for p in (native / "cam").iterdir()
        if p.suffix in [".gbr", ".drl"]
    )
    rmtree(native)
    project = dest / "Sources/Dual.cfproj"
    cli("cli", project, "export", root / "dual-again")
    assert all(
        (root / "dual-again" / p.name).read_bytes() == p.read_bytes()
        for p in (dest / "Fab").iterdir()
        if p.suffix in [".gbr", ".drl"]
    )
    pilot = root / "dual.cvg"
    attempt = subprocess.run(
        ["target/debug/copperfold", "cli", project, "ipc2581", pilot, "mm", "6"],
        capture_output=True,
    )
    assert (
        attempt.returncode
        and not pilot.exists()
        and "two-layer" in json.loads(attempt.stdout)["error_message"]
    )
    print(
        "Dual native-only reopen, release, regeneration and unsupported IPC-2581 refusal passed"
    )
    print("M10 project qualification controls passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        main(Path(folder))

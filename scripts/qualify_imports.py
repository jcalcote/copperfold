"""Opt-in M13 qualification. Supply only the pinned public trees described in 016-m13.
python3 scripts/qualify_imports.py /path/to/pins /new/temporary/directory
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tomllib
from import_truth import verify

from qualify_legacy import owner

PINS = {
    "CM5IO": "1fa283c21a4ed0a777ec0e93922ee3e56fe6acece0d319f0c66034ccc2627079",
    "glasgow": "6e80569f770be24519fe303cbb627516e52a253c884e43af0956d4eb54f9991c",
    "hackrf-one": "94fc3dc7d1d37528f5c014e7d1003407bf1c3f8c6ca976676cbec20e74d4b063",
    "openair-max": "3b871209bc47388a8f241a3c045c5931f650b7c773841a23aa0dcf35edf6a0ff",
    "multichannel": "62dc711f72a2dcdd19740cd0a3797410d1cc78f13c793ae7c4b17af8a8d3690f",
}
DEMOS = {"openair-max": "One-Air-Max", "multichannel": "multichannel_mixer"}
VERSION = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]


def write(path, data):
    with path.open("x") as f:
        json.dump(data, f, sort_keys=True)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def hashes(root):
    return {str(p.relative_to(root)): sha(p.read_bytes()) for p in root.rglob("*") if p.is_file()}


def pin(src, name):
    assert src.is_dir() and not src.is_symlink()
    assert not any(p.is_symlink() for p in src.rglob("*"))
    files = hashes(src)
    assert sha(json.dumps(files, sort_keys=True).encode()) == PINS[name], src
    return files


def run(root, key, args):
    proc = subprocess.run(args, capture_output=True, timeout=300)
    write(
        root / (key + ".log"),
        dict(argv=list(map(str, args)), status=proc.returncode, stderr=proc.stderr.decode()),
    )
    (root / (key + ".stdout")).write_bytes(proc.stdout)
    return proc


def convert(binary, root, src):
    name = root.name
    files = pin(src, name)
    root.mkdir()
    write(root / "input.json", files)
    keep = root / "occupied"
    keep.mkdir()
    (keep / "marker").write_text("preserve")
    before = hashes(keep)
    dest = root / "native"
    for key, target in (("inspect", None), ("import", dest), ("collision", keep)):
        tree = shutil.copytree(src, root / "source")
        args = [
            binary,
            "project",
            "import-kicad" if target else "inspect-kicad",
            tree / (DEMOS.get(name, name) + ".kicad_pro"),
        ]
        assert pin(tree, name) == files
        result = run(root, key, args + ([target] if target else []))
        assert pin(tree, name) == files and hashes(keep) == before
        tree.rename(root / (key + "-retired"))
        data = json.loads(result.stdout)
        status = data.get("conversion")
        print(name, key, result.returncode, status, str(data.get("blocker", data.get("reason")))[:250])
        if key == "inspect":
            assert not dest.exists() and status in ("refused", "analyzed · no files written")
            assert result.returncode == 0 or (status == "refused" and data.get("input") != "Project")
            refused = status == "refused"
        elif refused:
            assert result.returncode > 0 and status == "refused" and not dest.exists()
        elif target == dest:
            assert result.returncode == 0 and status == "published" and data["nets"] and data["components"]
            assert (dest / data["manifest"]).is_file()
        else:
            assert result.returncode > 0 and data["publication"] == "failed"
    assert pin(src, name) == files
    blockers = {
        "glasgow": ("NT1", "net_tie_pad_groups"),
        "openair-max": ("JP2", "net_tie_pad_groups"),
        "hackrf-one": ("missing property Sheetname",),
    }
    assert refused == (name in blockers), "Investigate changed conversion before revising the scope"
    if refused:
        for key in ("inspect", "import", "collision"):
            data = json.loads((root / (key + ".stdout")).read_bytes())
            reason = data.get("blocker", data)["reason"]
            assert all(token in reason for token in blockers[name]), reason
    return not refused


def oracle(root, src):
    tree = shutil.copytree(src, root / "oracle")
    assert pin(tree, root.name) == hashes(src)
    sch = tree / (DEMOS.get(root.name, root.name) + ".kicad_sch")
    pcb = sch.with_suffix(".kicad_pcb")
    films = str(root / "films") + "/"
    for key, args in [
        ("xml", ["sch", "export", "netlist", "--format", "kicadxml", "-o", root / "net.xml", sch]),
        ("erc", ["sch", "erc", "--format", "json", "-o", root / "erc.json", sch]),
        ("drc", ["pcb", "drc", "--format", "json", "-o", root / "drc.json", pcb]),
        ("drill", ["pcb", "export", "drill", "--excellon-separate-th", "-o", films, pcb]),
        (
            "gerber",
            [
                "pcb",
                "export",
                "gerbers",
                "-l",
                ("F.Cu,In1.Cu,In2.Cu," if root.name == "CM5IO" else "F.Cu,")
                + "B.Cu,F.Mask,B.Mask,F.Paste,B.Paste,Edge.Cuts",
                "-o",
                films,
                pcb,
            ],
        ),
    ]:
        assert run(root, key, ["kicad-cli", *args]).returncode == 0, key
    tree.rename(root / "oracle-retired")


def change(c, name, /, **kw):
    return c(name, expected_revision=c("document_status")["project_revision"], **kw)["result"]


def board(c):
    return c(
        "document_get",
        document_id=next(d["id"] for d in c("project_get")["result"]["documents"] if d["kind"] == "pcb"),
    )["result"]


def git(root, *args):
    return subprocess.check_output(
        [
            "git",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "user.name=Qualification",
            "-c",
            "user.email=test@example.invalid",
            *args,
        ],
        cwd=root / "native",
        text=True,
    ).strip()


def setup(c):
    # Only the pinned CM5 exterior fabrication instructions, far outside
    # Edge.Cuts. Do not accept any new substitution automatically.
    pending = [x for x in c("pcb_copper_text")["items"] if x["pending"]]
    if pending:
        (row,) = pending
        item = row["item"]
        assert item["text"].startswith("Board thickness  : 1.6mm") and item["points"] == [
            dict(x=-12519685, y=49685039)
        ]
        assert row["disposition"] == "exterior_note"
        change(c, "pcb_review_copper_text", object_id=item["id"], disposition="exterior_note")
    fab = c("outputs_get")["job"]["id"]
    change(c, "document_add", kind="output_job", name="Assembly.cfoutjob")
    asm = next(d["id"] for d in c("project_get")["result"]["documents"] if d["path"] == "Assembly.cfoutjob")
    c("document_save", document_id=asm)
    variant = change(c, "variant_create", name="Revision", description="Omit one part only in B")[
        "changed_object_ids"
    ][0]

    def edit(job, action, **params):
        change(c, "outputs_edit", job_id=job, edit=dict(action=action, **params))

    job = c("outputs_get", job_id=fab)["job"]
    if job.get("extensions", {}).get("extension.kicad_plot", {}).get("pending") == "1":
        assert job["registration"]["origin_nm"] == [0, 0]
        edit(fab, "configure_reviewed_plots", registration=job["registration"], layers=job["gerber_layers"])
    edit(fab, "add", generator="erc")
    edit(fab, "set_links", links=["gerber", "drill", "drc", "erc"])
    edit(asm, "set_separate", separate=True)
    for g in ("bom", "pick_place"):
        edit(asm, "add", generator=g)
        edit(asm, "set_population", generator=g, variant_id=variant)
    edit(asm, "select_folder", id=c("outputs_get", job_id=asm)["active"]["folders"][1]["id"])
    edit(asm, "set_links", links=["bom", "pick_place"])
    c("project_save_all")
    return dict(fab=fab, asm=asm, variant=variant)


def freeze(c, root, jobs):
    b = board(c)
    p = c("project_get")["result"]
    mixer = root.name == "multichannel"
    name, ends, side, w0, w1, ref = (
        ("NetC1_1", [(38651575, 17525591), (36824804, 17525591)], "bottom_copper", 500, 450, "C10")
        if mixer
        else ("PWR_BUT", [(38346457, 32795276), (31488189, 32795276)], "top_copper", 130, 120, "C1")
    )
    (net,) = [n for n in b["nets"] if n["name"] == name]
    (track,) = [
        t
        for t in b["tracks"]
        if t["net_id"] == net["id"] and t["vertices"] == [dict(x=x, y=y) for x, y in ends]
    ]
    assert track["layer"] == side and track["width_nm"] == w0 * 1000
    limits = c("pcb_resolve_rules", net_id=net["id"], layer=track["layer"])["result"]
    lo, _, hi = limits["dimensions_um"]["width"]
    assert lo <= w1 < w0 and (hi is None or w0 <= hi)
    print("limits", limits["dimensions_um"])
    (part,) = [x for x in p["variant_occurrences"] if x["designator"] == ref]
    assert not part["board_dnp"]
    print("part", part["id"], part["binding"])
    plan = dict(
        jobs=jobs,
        net=net,
        track=track,
        part=part,
        limits=limits,
        width_um=dict(A=w0, B=w1, C=w0),
        omit=dict(A=[], B=[ref], C=[]),
    )
    write(root / "baseline.json", dict(project=p, board=b, checks=checks(c)))
    write(root / "plan.json", plan)
    return plan


def checks(c):
    return {k: c(k)["result"] for k in ["drc_run", "erc_run", "eco_propose"]}


def revise(c, plan, k):
    def width(w):
        change(
            c, "pcb_set_track_widths", track_ids=[plan["track"]["id"]], width=str(w / 1000), unit="millimeter"
        )

    if k == "B":
        before = board(c)
        try:
            width(0)
        except ValueError as e:
            assert e.args[0][1]["structuredContent"]["error_code"] == "InvalidGeometry"
            print("rejected zero width")
            assert board(c) == before
        else:
            raise AssertionError("zero accepted")
    width(plan["width_um"][k])
    change(
        c,
        "variant_set_components",
        variant_id=plan["jobs"]["variant"],
        component_ids=[plan["part"]["id"]],
        change={"not_fitted": bool(plan["omit"][k])},
    )
    c("project_save_all")


def commit(root, k):
    if k == "A":
        git(root, "init", "-q", "-b", "main")
        (root / "native" / ".gitignore").write_text(".eda/\nHistory/\n")
    git(
        root,
        "add",
        "-f",
        *[p.name for p in (root / "native").iterdir() if p.name not in (".git", ".eda", "History")],
    )
    git(root, "commit", "-qm", k)
    assert not git(root, "status", "--porcelain")
    print(k, git(root, "rev-parse", "HEAD"))


def revision(binary, root, k, plan):
    # Reopen exact committed native bytes outside the source and working trees.
    r = root / k
    r.mkdir()
    subprocess.run(["git", "clone", "--no-local", "-q", root / "native", r / "native"], check=True)
    git(r, "checkout", "-q", git(root, "rev-parse", {"A": "HEAD~2", "B": "HEAD~1", "C": "HEAD"}[k]))
    (path,) = (r / "native").glob("*.cfproj")
    jobs = plan["jobs"]
    with owner(binary, path, VERSION, timeout=600) as c:
        b = board(c)
        p = c("project_get")["result"]
        eco = c("eco_propose")["result"]
        doc = c("documentation_get")
        write(r / "state.json", dict(board=b, project=p, eco=eco, stale=doc["stale"]))
        profiles = {}
        for j in ("asm", "fab"):
            job = c("outputs_get", job_id=jobs[j])
            profiles[j] = job["active"]["id"]
            write(r / (j + ".json"), job)
            change(c, "outputs_generate", destination=str(r / (j + "-out")), job_id=jobs[j])
        cfg = dict(
            destination=str(r / "delivery"),
            zip=False,
            sources="Sources",
            sets=[
                dict(kind="fabrication", child="Fab", jobs=[profiles["fab"]]),
                dict(kind="assembly", child="Asm", jobs=[profiles["asm"]], variant=jobs["variant"]),
            ],
        )
        write(r / "config.json", cfg)
        try:
            change(c, "release_prepare", config=cfg)
        except ValueError as e:
            refusal = e.args[0][1]["structuredContent"]
            write(r / "blocked.json", refusal)
            assert refusal["error_code"] == "ReleaseFailed" and "DRC failed" in refusal["error_message"]
        else:
            raise AssertionError("expected validation refusal")
        assert not (r / "delivery").exists()
    assert not git(r, "status", "--porcelain")


def exercise(binary, root):
    (path,) = (root / "native").glob("*.cfproj")
    with owner(binary, path, VERSION, timeout=600) as c:
        write(root / "imported.json", dict(board=board(c), project=c("project_get")["result"]))
        jobs = setup(c)
    with owner(binary, path, VERSION, timeout=600) as c:
        plan = freeze(c, root, jobs)
    commit(root, "A")
    for k in "BC":
        with owner(binary, path, VERSION, timeout=600) as c:
            revise(c, plan, k)
        commit(root, k)
    with ThreadPoolExecutor(max_workers=3) as pool:
        list(pool.map(lambda k: revision(binary, root, k, plan), "ABC"))
    assert not git(root, "status", "--porcelain")


def main():
    if not __debug__:
        raise RuntimeError("Run without -O")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pins", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--demos", type=Path, default=Path("/usr/share/kicad/demos"))
    parser.add_argument("--binary", type=Path, default=Path("target/release/copperfold"))
    args = parser.parse_args()
    root = args.out.resolve()
    binary = args.binary.resolve()
    inputs = {n: ((args.demos if n in DEMOS else args.pins) / n).resolve() for n in PINS}
    for n, d in inputs.items():
        assert not root.is_relative_to(d)
        pin(d, n)
    root.mkdir()
    version = subprocess.check_output(["kicad-cli", "version"], text=True).strip()
    assert version == "10.0.6"
    write(
        root / "versions.json",
        dict(kicad=version, copperfold=VERSION, binary=sha(binary.read_bytes()), inputs=PINS),
    )
    successful = []
    for name, src in inputs.items():
        if convert(binary, root / name, src):
            oracle(root / name, src)
            successful.append(root / name)
    for board_root in reversed(successful):
        exercise(binary, board_root)
        verify(board_root)
    for name, src in inputs.items():
        pin(src, name)
    assert sha(binary.read_bytes()) == json.loads((root / "versions.json").read_text())["binary"]
    print("Verified diagnostic outputs only. Both releases blocked.")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Exercise Linux x86_64 release projects against a locally built candidate.

python3 scripts/qualify_legacy.py --older target/r15/older --current target/debug/copperfold

Supply trusted, extracted archives as <older>/0.10.0 through <older>/0.14.0,
each containing BUILD.txt, copperfold and Power IO. See docs/verification/015-m07.md.
The companion cargo test -p copperfold --test legacy_project needs no archives.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import tempfile
import tomllib
import uuid
from contextlib import contextmanager

# Pin both the executable and project before launching a historical owner.
RELEASES = {
    "0.10.0": ("59bb19c1cdabfe2eabfebaf72a120205ed11848e",
               "64c304f4f39c910c52206570e418d57a777ffd97b37a435fee4ff7ca7b81a673"),
    "0.11.0": ("bb4116e9bec3d37c693b6280123ebe2d4c7f8a5b",
               "8ceb36190cc8fb5b14d8d00d4532f15a650bc16d753138cd1946a98bba8d178e"),
    "0.12.0": ("feebec3964a489d0c818c365cf67934c60a12717",
               "afbec9d076e5007e8d9845ab49f6ffa5f25795284c345d1a363bc988eaded220"),
    "0.13.0": ("2732b7a2d4f2fe8d1863096999226ddd574766ef",
               "3441c1675260336c29ebe20b400ea1277b8ed3d2b1d4a3fff8d7413fdece62af"),
    "0.14.0": ("52c0587ac663b91ec8c9468869d97fe1979f5b31",
               "4bd8a6bec7bacb05a725b6954f5b8883139f65bd95cf0f3d033e1d2445da0465"),
}
EDA = "9359d99119eda2e2c2bdbad1ab318cd8a81fad64a844d5904f1c755db6497dff"
CF = "196e32936b61e551283b11e4e5b1633e7ae4bbb1653078a007c19f797541dcba"
WORKSPACE = Path(__file__).resolve().parents[1] / "Cargo.toml"
CURRENT = tomllib.loads(WORKSPACE.read_text())["workspace"]["package"]["version"]
SHEET = "53839d09-ab0c-4322-9083-c67b61c626eb"
PCB = "6392bb18-f18e-4aa8-81f2-d5a1737bd26d"
JOB = "58cde76c-1e47-4693-ae36-6c2b7fae88a2"
LAYERS = "top_copper bottom_copper top_mask bottom_mask top_silkscreen board_outline".split()


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


def digest(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify(directory):
    version = directory.name
    commit, sha = RELEASES[version]
    binary = directory / "copperfold"
    source = directory / "Power IO"
    build = (directory / "BUILD.txt").read_text().splitlines()
    check(build[:4] == [f"Copperfold {version}", "Target x86_64-unknown-linux-gnu",
                        f"Commit {commit}", f"Executable SHA256 {sha}"], f"{directory}: BUILD.txt")
    check(not binary.is_symlink() and binary.is_file() and os.access(binary, os.X_OK)
          and digest(binary) == sha, f"{version}: bad executable")
    fingerprint = hashlib.sha256()
    for file in sorted(source.iterdir()):
        check(file.is_file() and not file.is_symlink(), f"unexpected {file}")
        fingerprint.update(file.name.encode() + b"\0" + bytes.fromhex(digest(file)))
    check(fingerprint.hexdigest() == (EDA if version == "0.10.0" else CF),
          f"{version}: unexpected Power IO files")


def snapshot(directory):
    return {p.name: p.read_bytes() for p in directory.iterdir() if p.name not in {".eda", "History"}}


def changed(directory, before, *expected):
    after = snapshot(directory)
    differences = {k for k in before.keys() | after.keys() if before.get(k) != after.get(k)}
    check(after.keys() == before.keys() and differences == set(expected),
          f"{directory}: changed {differences}, expected {expected}")
    return after


def profile(home):
    return dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + "/config",
                XDG_DATA_HOME=home + "/data", XDG_CACHE_HOME=home + "/cache",
                XDG_STATE_HOME=home + "/state", LC_ALL="C")


@contextmanager
def owner(binary, manifest, version, *, timeout=20):
    with tempfile.TemporaryDirectory() as home, subprocess.Popen(
        [binary, "mcp", manifest], env=profile(home), cwd=home,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8"
    ) as process:
        sequence = 0

        def request(method, params, notify=False):
            nonlocal sequence
            sequence += 1
            message = dict(jsonrpc="2.0", method=method, params=params)
            if not notify:
                message["id"] = sequence
            print(json.dumps(message), file=process.stdin, flush=True)
            if notify:
                return
            check(select.select([process.stdout], [], [], timeout)[0], f"timeout: {method} {params}")
            answer = json.loads(process.stdout.readline())
            check(answer.get("id") == sequence and "result" in answer, answer)
            return answer["result"]

        def call(name, /, **args):
            reply = request("tools/call", dict(name="eda." + name, arguments=args))
            check(not reply["isError"], (name, reply))
            data = reply["structuredContent"]
            check(not data.get("error_code"), (name, data))
            return data

        try:
            info = request("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                              clientInfo=dict(name="legacy", version="1")))
            server = info["serverInfo"]
            check(server["name"] == "copperfold" and server["version"] == version, server)
            request("notifications/initialized", {}, True)
            yield call
            process.stdin.close()
            check(process.wait(timeout=timeout) == 0, f"{binary}: MCP exit")
        finally:
            if process.poll() is None:
                process.kill()


def cli(binary, manifest, *args, refusal=None):
    with tempfile.TemporaryDirectory() as home:
        result = subprocess.run([binary, "cli", manifest, *args], env=profile(home), cwd=home,
                                capture_output=True, encoding="utf-8", timeout=30)
    if refusal:
        check(result.returncode != 0 and refusal in result.stderr, (args, result))
    else:
        check(result.returncode == 0, result)
        return json.loads(result.stdout)


def component(sheet, designator):
    part, = [c for c in sheet["components"] if c["designator"] == designator]
    return part


def edit(call, designator, value):
    sheet = call("document_get", document_id=SHEET)
    return call("schematic_set_component", expected_revision=sheet["project_revision"],
                component_id=component(sheet["result"], designator)["id"], value=value)


def read(call, value, minor):
    project = call("project_get")["result"]
    sheet = call("document_get", document_id=SHEET)["result"]
    board = call("document_get", document_id=PCB)["result"]
    parts = call("simulation_parts")["parts"]
    outputs = call("outputs_get")
    del outputs["project_revision"]
    check(component(sheet, "C1")["value"] == parts["C1"]["value"] == value, "C1")
    check(outputs["job"]["id"] == outputs["active"]["id"] == JOB
          and outputs["job"]["extensions"]["extension.fabrication"]["drill_coordinates"] == "1"
          and "fabrication" in outputs["active"]["folders"][0]["links"], outputs)
    check(len(sheet["bindings"]) == len(board["pads"]) == 35 and len(board["nets"]) == 7,
          "incomplete pad/net inventory")
    names = {c["id"]: c["designator"] for c in board["components"]}
    nets = {n["id"]: n for n in board["nets"]}
    for pad in board["pads"]:
        pins = parts[names[pad["component_id"]]]["pins"]
        net = nets.get(pad["net_id"])
        check((net and pad["id"] in net["member_pad_ids"] and net["name"] == pins[pad["number"]])
              or (pad["net_id"] is None and pad["number"] not in pins), pad)
    for tool in ("erc_run", "drc_run"):
        check(call(tool)["result"] == [], tool)
    check(call("eco_propose")["result"]["rows"] == [], "unexpected ECO")

    # Earlier APIs omit these defaults. Require the exact equivalent in current.
    if minor == 10:
        check("parameters" not in project and "workflow" not in project, "unexpected project fields")
        project.update(parameters=[], workflow="Legacy (mixed)")
    if minor in (10, 11, 12):
        def process(v):
            return dict(capping=v, covering=[v, v], filling=v, plugging=[v, v])
        check("via_process" not in board["board"] and all("protection" not in v for v in board["vias"]),
              "unexpected via fields")
        board["board"]["via_process"] = process(False)
        for via in board["vias"]:
            via["protection"] = dict(inherit_tenting=[False, False], process=process(None))
    return dict(project=project, sheet=sheet, board=board, parts=parts, outputs=outputs)


def compare(actual, expected):
    for key in expected:
        check(actual[key] == expected[key], f"{key}: historical comparison failed")


def export(binary, manifest, destination, state, minor=None):
    check(cli(binary, manifest, "sim-parts") == state["parts"], "CLI part values or net bindings")
    result = cli(binary, manifest, "export", destination)
    check(not result["error_code"], result)
    files = {p.name: p.read_bytes() for p in destination.iterdir()}
    report = json.loads(files.pop("output_manifest.json"))
    expected = {name + ".gbr" for name in LAYERS}
    expected.update(["drill-coordinates.csv", "drill-report.csv", "plated.drl", "drc.json"])
    check(files.keys() == expected and all(files.values()), files.keys())
    check(report.pop("files") == [
        dict(path=name, size=len(data), sha256=hashlib.sha256(data).hexdigest())
        for name, data in sorted(files.items())
    ], "output inventory or digest mismatch")
    drc = json.loads(files.pop("drc.json"))
    session = report.pop("project_revision")
    check(uuid.UUID(session["session_id"]) and session["sequence"] == 0
          and drc.pop("project_revision") == session, "inconsistent owner")
    revisions = report.pop("document_revisions")
    check(drc.pop("document_revisions") == revisions and revisions[SHEET] == state["sheet"]["revision"]
          and revisions[PCB] == state["board"]["revision"]
          and revisions[JOB] == state["outputs"]["job"]["revision"]
          and set(revisions) == {d["id"] for d in state["project"]["documents"]}, revisions)
    # Account for the single intentional revision change after the forward edit.
    del revisions[SHEET]
    if minor == 10:
        check("checks" not in report, "unexpected legacy validation fields")
        report["checks"] = dict(drc="passed")
    check(report["validation_status"] == drc["status"] == report["checks"]["drc"] == "passed"
          and drc["findings"] == [] and report["job_id"] == JOB
          and report["project_id"] == state["project"]["id"], "output status")
    return dict(**files, report=report, drc=drc, revisions=revisions)


def relocate(manifest, destination):
    # Copy only native files. Retire the old owner path, history and lock.
    shutil.copytree(manifest.parent, destination, ignore=shutil.ignore_patterns(".eda", "History"))
    shutil.rmtree(manifest.parent)
    return destination / manifest.name


def refusals(binary, manifest, job, clean):
    prefix, project = clean[manifest.name].split(b"[project]")
    future = prefix + b"[project]" + project.replace(b"format_version = 1", b"format_version = 99")
    check(future != clean[manifest.name], "future manifest not created")
    destination = manifest.parent.parent / "refused"
    for member, data, reason in [
        (manifest, future, "unsupported file version"),
        (job, b"invalid\n", "invalid native data"),
        (job, None, f"Cannot access {job}"),
    ]:
        if data is None:
            member.unlink()
        else:
            member.write_bytes(data)
        damaged = snapshot(manifest.parent)
        for args in [("save",), ("export", destination)]:
            cli(binary, manifest, *args, refusal=reason)
            check(not destination.exists(), "unexpected output")
            changed(manifest.parent, damaged)
        member.write_bytes(clean[member.name])
    changed(manifest.parent, clean)


def qualify(directory, current, root):
    version = directory.name
    minor = int(version.split(".")[1])
    old = directory / "copperfold"
    value = f"0.{minor + 20}uF 35V"
    work = shutil.copytree(directory / "Power IO", root / "earlier")
    manifest, = work.glob("*proj")
    sheet, = work.glob("*sch")
    job, = work.glob("*outjob")
    original = snapshot(work)
    with owner(old, manifest, version) as call:
        revision = edit(call, "C1", value)["project_revision"]
        call("outputs_set_fabrication", expected_revision=revision, output="drill_coordinates",
             enabled=True)
        call("project_save_all")
    edited = changed(work, original, sheet.name, job.name)
    with owner(old, manifest, version) as call:
        expected = read(call, value, minor)
    artifacts = export(old, manifest, root / "reference", expected, minor)
    changed(work, edited)

    manifest = relocate(manifest, root / "candidate")
    work = manifest.parent
    changed(work, edited)
    with owner(current, manifest, CURRENT) as call:
        compare(read(call, value, None), expected)
        changed(work, edited)
        # Abandon a dirty owner without saving. GUI cancellation is separate.
        edit(call, "R1", "9k")
    changed(work, edited)
    compare(export(current, manifest, root / "candidate-output", expected), artifacts)
    changed(work, edited)
    with owner(current, manifest, CURRENT) as call:
        compare(read(call, value, None), expected)
        edit(call, "R1", "2k")
        call("document_save", document_id=SHEET)
    saved = changed(work, edited, sheet.name)
    prior, = (work / ".eda/history").rglob("*.bak")
    check(prior.parent.name == SHEET and prior.read_bytes() == edited[sheet.name], prior)
    component(expected["sheet"], "R1")["value"] = "2k"
    expected["parts"]["R1"]["value"] = "2k"
    expected["sheet"]["revision"] += 1

    manifest = relocate(manifest, root / "reopened")
    changed(manifest.parent, saved)
    refusals(current, manifest, manifest.parent / job.name, saved)
    with owner(current, manifest, CURRENT) as call:
        compare(read(call, value, None), expected)
    compare(export(current, manifest, root / "recovered-output", expected), artifacts)
    changed(manifest.parent, saved)
    print(f"{version} {manifest.name}: C1 {value}, R1 2k, predecessor, recovery, "
          "35 pads / 7 nets, ERC/DRC/ECO clean, six Gerbers, drill and two CSV files matched")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--older", required=True, type=Path)
    parser.add_argument("--current", required=True, type=Path)
    args = parser.parse_args()
    current = args.current.resolve(strict=True)
    check(current.is_file() and os.access(current, os.X_OK), current)
    sha = digest(current)
    check(sha not in {entry[1] for entry in RELEASES.values()}, "expected a current build")
    directories = [args.older.resolve() / v for v in RELEASES]
    for directory in directories:
        verify(directory)
    print(f"Candidate {CURRENT} sha256 {sha}")
    for directory in directories:
        print(f"Checking {directory.name}", flush=True)
        with tempfile.TemporaryDirectory(prefix="legacy-") as root:
            qualify(directory, current, Path(root).resolve())
        verify(directory)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.TimeoutExpired) as error:
        raise SystemExit(f"Legacy qualification failed: {error}") from error

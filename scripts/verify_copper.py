"""Verify four-layer copper over MCP, Gerber regions and plated Excellon holes."""
from pathlib import Path
import json
import math
import os
import subprocess
import tempfile

from gerbonara import GerberFile, ExcellonFile


def copper(plot, x, y):
    dark = False
    for obj in plot.objects:
        if hasattr(obj, 'outline'):
            points = obj.outline
            inside = False
            for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
                if (ay > y) != (by > y) and ax + (y-ay)*(bx-ax)/(by-ay) > x:
                    inside = not inside
        else:
            inside = math.hypot(obj.x-x, obj.y-y) <= obj.aperture.diameter / 2
        if inside:
            dark = obj.polarity_dark
    return dark


def inspect(cam):
    gnd, split, bottom = [GerberFile.open(cam / (name+"_copper.gbr"))
                          for name in ("inner_1", "inner_2", "bottom")]
    for x in (10, 25, 40):
        assert copper(gnd, x, 14.1)
        assert [copper(split, x, y) for y in (13.9, 14.1, 14.3)] == [True, False, True]
    for i in range(8):
        a = math.radians(i*45)
        assert copper(bottom, 5+.68*math.cos(a), 11+.68*math.sin(a)) == (i in (1, 5)), i
    holes = ExcellonFile.open(cam / "plated.drl").objects
    vias = {(o.x, o.y) for o in holes if o.aperture.diameter == .3}
    assert len(vias) == 69 and len(holes) == 79
    for y in (16.5, 19.5):
        assert sum(py == y for _, py in vias) >= 10
    assert not any(17 <= y <= 19 for x, y in vias if 10 < x < 40)
    for x, y in vias:
        for plot in (gnd, bottom):
            assert copper(plot, x+.36, y), (x, y)
        assert not copper(split, x+.36, y), (x, y)
def verify(root):
    subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                    "--example", "copper_reference", "--", root], check=True)
    project = root / "sample.edaproj"
    binary = Path("target/debug") / ("copperfold.exe" if os.name == "nt" else "copperfold")
    with subprocess.Popen([binary, "mcp", project], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as server:
        seq = 0

        def request(method, params, notify=False):
            nonlocal seq
            seq += 1
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if not notify:
                msg["id"] = seq
            print(json.dumps(msg), file=server.stdin, flush=True)
            if not notify:
                return json.loads(server.stdout.readline())["result"]

        def call(name, **args):
            answer = request("tools/call", dict(name="eda."+name, arguments=args))
            data = answer["structuredContent"]
            assert not data.get("error_code"), data
            return data

        try:
            request("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                       clientInfo=dict(name="copper", version="1")))
            request("notifications/initialized", {}, True)
            doc = next(d for d in call("project_get")["result"]["documents"] if d["kind"] == "pcb")
            snap = call("document_get", document_id=doc["id"])
            board = snap["result"]
            nets = {n["name"]: n["id"] for n in board["nets"]}
            base = board["board"]["pours"]["polygons"][0]["id"]
            rev = snap["project_revision"]
            for spec, count in [
                (dict(action="stitch", polygon=base, pitch_um=6000, stagger=True), 39),
                (dict(action="shield", signal=nets["DATA_P"], net=nets["GND"],
                      offset_um=1200, pitch_um=3500, paired=True), 30),
            ]:
                preview = call("copper_preview", spec=spec)
                assert len(preview["vias"]) == count
                change = call("copper_tools", spec=spec, expected_revision=rev)
                rev = change["project_revision"]
                saved = call("document_get", document_id=doc["id"])["result"]
                assert [v["position"] for v in saved["vias"][-count:]] == [
                    v["position"] for v in preview["vias"]]
            orphan, = [r for r in call("copper_report")["islands"] if not r["pad_connected"]]
            assert orphan["plane"] and 0.08 < orphan["area_mm2"] < 0.1
            edit = call("copper_tools", expected_revision=rev,
                        spec=dict(action="remove_island", polygon=orphan["polygon"], index=orphan["index"]))
            assert all(r["pad_connected"] for r in call("copper_report")["islands"])
            assert not call("drc_run")["result"]
            dest = root / "verified"
            call("outputs_generate", expected_revision=edit["project_revision"], destination=str(dest))
            inspect(dest)
            inspect(root / "cam")
            print("Verified split, return copper, diagonal two-spoke relief, 69 vias and 10 pad drills.")
        finally:
            server.stdin.close()
            server.wait(timeout=10)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        verify(Path(tmp) / "copper")

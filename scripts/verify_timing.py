"""Exercise real MCP timing edits and independently measure the exported accordion."""
from pathlib import Path
import json
import math
import os
import subprocess
import tempfile

from gerbonara.rs274x import GerberFile


def total(path):
    return sum(math.hypot(o.x2 - o.x1, o.y2 - o.y1)
               for o in GerberFile.open(path).objects if hasattr(o, "x2"))


def verify(root):
    subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                    "--example", "signals_reference", "--", root], check=True)
    project = root / "usb/completed/sample.edaproj"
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
                                       clientInfo=dict(name="timing", version="1")))
            request("notifications/initialized", {}, True)
            doc = next(d for d in call("project_get")["result"]["documents"] if d["kind"] == "pcb")
            snap = call("document_get", document_id=doc["id"])
            board = snap["result"]
            paths = []
            for n in board["nets"]:
                a, b = [p["id"] for p in board["pads"] if p["net_id"] == n["id"]]
                paths.append(dict(name=n["name"], group="USB", skew_um=10, profile="Outer",
                                  legs=[dict(start=a, end=b)]))
            plan = dict(paths=paths, profiles=[dict(name="Outer", layer="top_copper",
                                                    width_um=250, gap_um=350, fs_mm=6000)])
            config = call("signal_tools", expected_revision=snap["project_revision"],
                          spec=dict(action="timing", plan=plan))
            before = call("signal_report")["paths"]
            trace = board["tracks"][0]
            v = trace["vertices"]
            segment = max(range(len(v)-1), key=lambda i: abs(v[i+1]["x"]-v[i]["x"]))
            tune = dict(track=trace["id"], segment=segment, added_um=2000, flat_um=1500,
                        lobes=2, paired=True)
            edit = call("signal_tools", expected_revision=config["project_revision"],
                        spec=dict(action="tune", tune=tune))
            after = call("signal_report")["paths"]
            assert len(after) == len(before) == 2
            for original, tuned in zip(before, after):
                assert not tuned["issues"], tuned
                assert abs(tuned["signal_mm"] - original["signal_mm"] - 2.) < .00001
                assert abs(tuned["delay_ps"] - original["delay_ps"] - 12.) < .0001
            assert not call("drc_run")["result"]
            dest = root / "tuned"
            call("outputs_generate", expected_revision=edit["project_revision"], destination=str(dest))
            delta = total(dest / "top_copper.gbr") - total(root / "usb/cam/top_copper.gbr")
            assert abs(delta-4.) < .01, delta
            print(f"Verified +2 mm and +12 ps per lane. Gerber added {delta:.4f} mm total.")
        finally:
            server.stdin.close()
            server.wait(timeout=10)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        verify(Path(tmp) / "signals")

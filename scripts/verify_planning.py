"""Check routing plans, alternative screens, revision guards and CAM via real stdio."""
from pathlib import Path
import json
import os
import subprocess
import tempfile
import time

from gerbonara import GerberFile


def verify(root):
    subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                    "--example", "planning_reference", "--", root], check=True)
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
                                       clientInfo=dict(name="planning", version="1")))
            request("notifications/initialized", {}, True)
            doc = next(d for d in call("project_get")["result"]["documents"] if d["kind"] == "pcb")
            snap = call("document_get", document_id=doc["id"])
            board = snap["result"]
            def run(**spec):
                job = call("routing_start", spec=spec)
                for _ in range(500):
                    status = call("routing_status", job_id=job["job_id"])
                    if status["finished"]:
                        assert status["revision"] == job["project_revision"]
                        assert not status["error"], status["error"]
                        return status
                    time.sleep(.02)
                raise TimeoutError("routing analysis")

            tools = {t["name"]: t["inputSchema"] for t in request("tools/list", {})["tools"]}
            props = tools["eda.routing_apply"]["properties"]["spec"]["properties"]
            assert props["legs"]["minItems"] == 1
            assert props["legs"]["items"]["properties"]["vertices"]["items"]["type"] == "object"
            net = board["nets"][0]["id"]
            plan = dict(nets={net: dict(priority=98, allowed=["top_copper"])})
            rev = call("routing_set_plan", expected_revision=snap["project_revision"],
                       spec=plan)["project_revision"]
            report = run()["report"]
            assert len(report["rows"]) == 4 and len(report["findings"]) == 4
            row = report["rows"][0]
            assert row["net"] == net and row["priority"] == 98
            edge, = row["graph"]["connections"]
            vertices = [dict(x=str(t["position"]["x"]), y=str(t["position"]["y"]), unit="native")
                        for t in (edge["start"], edge["end"])]
            spec = dict(net_id=net, width="0.25", width_unit="millimeter", guided=True,
                        legs=[dict(layer="top_copper", vertices=vertices)])
            bad = dict(spec, legs=[dict(layer="bottom_copper", vertices=vertices)])
            analysis = run(scope=dict(nets=[net]), proposal=spec, alternatives=[bad, spec])
            assert analysis["revision"] == rev
            assert "forbidden" in analysis["screens"][0]["Err"]
            assert analysis["screens"][1]["Ok"]["score"] == analysis["trial"]["score"]
            assert len(analysis["report"]["rows"]) == 1
            unchanged = call("document_get", document_id=doc["id"])
            assert unchanged["project_revision"] == rev and unchanged["result"]["tracks"] == []
            edit = call("routing_apply", expected_revision=rev, spec=spec)
            stale = request("tools/call", dict(name="eda.routing_apply",
                            arguments=dict(expected_revision=rev, spec=spec)))
            assert stale["structuredContent"]["error_code"]
            report = run()["report"]
            assert len(report["findings"]) == 3 and len(report["rows"][0]["replaceable"]) == 1
            dest = root / "plots"
            call("outputs_generate", expected_revision=edit["project_revision"], destination=str(dest))
            tracks = [o for o in GerberFile.open(dest / "top_copper.gbr").objects if hasattr(o, "x2")]
            assert len(tracks) == 1 and abs(abs(tracks[0].x1-tracks[0].x2)-40) < .002
            print("Preflight, protected layers, two alternatives, reviewed application, stale rejection and 40 mm Gerber passed.")

            connections = [[row["net"], edge["start"]["position"], edge["end"]["position"]]
                           for row in report["rows"] for edge in row["graph"]["connections"]]
            guided = dict(connections=connections, layers=["top_copper", "bottom_copper"])
            check = run(guided=guided)
            route = check["guided"]
            assert route["completed"] == 3 and len(route["tracks"]) == 3
            assert {t["layer"] for t in route["tracks"]} == set(guided["layers"])
            assert call("document_get", document_id=doc["id"])["project_revision"] == check["revision"]
            change = call("routing_apply_guided", expected_revision=check["revision"], spec=guided)
            assert not run()["report"]["findings"]
            tracks = call("document_get", document_id=doc["id"])["result"]["tracks"]
            def path(t):
                return t["net_id"], t["layer"], t["width"], t["vertices"]
            assert list(map(path, tracks[1:])) == list(map(path, route["tracks"]))
            dest = root / "guided"
            call("outputs_generate", expected_revision=change["project_revision"], destination=str(dest))
            for layer in guided["layers"]:
                lines = [o for o in GerberFile.open(dest / (layer + ".gbr")).objects if hasattr(o, "x2")]
                assert len(lines) == sum(t["layer"] == layer for t in tracks)
                assert all(abs(abs(o.x1-o.x2)-40) < .002 for o in lines)
            print("Guided review, atomic completion, DRC and independent two-layer Gerber checks passed.")
        finally:
            server.stdin.close()
            server.wait(timeout=10)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        verify(Path(tmp) / "routing")

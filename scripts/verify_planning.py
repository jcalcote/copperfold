"""Check routing plans, alternative screens, revision guards and CAM via real stdio."""
from pathlib import Path
import json
import os
import subprocess
import tempfile
import time

from gerbonara import GerberFile


def verify(root, batch=False, strategy="default", swaps=False):
    example = "signals_reference" if swaps else ("batch_reference" if batch else "planning_reference")
    subprocess.run(["cargo", "run", "--locked", "-q", "-p", "eda-engine",
                    "--example", example,
                    "--", root, *(["--via"] if batch else [])], check=True)
    project = root / ("crossed.edaproj" if swaps else "sample.edaproj")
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

            if swaps:
                docs = {d["kind"]: d["id"] for d in call("project_get")["result"]["documents"]}
                def read(kind):
                    return call("document_get", document_id=docs[kind])["result"]
                part = board["components"][0]
                logical = next(c for c in read("schematic")["components"] if c["id"] == part["source_component_id"])
                symbol = next(v for v in read("symbol_library")["symbols"] if v["id"] == logical["symbol_id"])
                pins = {p["id"]: {"pin": "Bus"} for p in symbol["pins"]}
                def edit(rev, **spec):
                    return call("signal_tools", expected_revision=rev, spec=spec)["project_revision"]
                rev = edit(snap["project_revision"], action="swap_groups", symbol=symbol["id"], groups={"pins": pins})
                rev = edit(rev, action="enable_swapping", component=part["id"], enabled=True)
                for expected in [1, 0]:
                    report = call("swap_suggestions", component_id=part["id"])
                    assert report["project_revision"] == rev
                    best = report["suggestions"][0]
                    assert best["after_crossings"] == expected
                    spec = best["action"]
                    assert spec["reviewed"] is False
                    spec["reviewed"] = True
                    prior = rev
                    rev = edit(rev, **spec)
                    stale = request("tools/call", dict(name="eda.signal_tools", arguments=dict(expected_revision=prior, spec=spec)))
                    assert stale["structuredContent"]["error_code"]
                result = run(batch=dict(strategy="globally_optimized_main", layers=["top_copper"], max_vias=0))["batch"]
                assert result["completed"] == 4 and result["bends"] == 0 and not result["vias"]
                print("Two reviewed swaps, stale rejection and four straight tracks verified.")
                return

            if batch:
                from gerbonara.excellon import ExcellonFile
                options = dict(layers=["top_copper", "bottom_copper"], passes=1, max_nodes=50000)
                denied = run(batch=dict(options, max_vias=0))["batch"]
                assert denied["completed"] == 0 and len(denied["remaining"]) == 2
                short = run(batch=dict(options, max_vias=1))["batch"]
                assert not short["completed"] and not short["tracks"] and not short["vias"]
                options.update(strategy=strategy, passes=2 if strategy != "default" else 1)
                if strategy == "globally_optimized_main":
                    options.update(reverse_order=True, retries=[
                        dict(grid_um=500, max_nodes=50000, reverse=True, displace=True, via_miser=False)
                    ])
                    options.update(propagate=True, placement=dict(groups=[[board["components"][0]["id"]]]))
                    analysis = run(batch=dict(options, analysis_only=True))["batch"]
                    assert len(analysis["placement"]["moves"]) == 1
                    assert not analysis["proposals"] and analysis["passes"] == 0
                    assert analysis["optimization"]["sampled_cells"] > 0
                job = call("routing_start", spec=dict(batch=options))
                key = job["job_id"]
                for _ in range(1500):
                    out = call("routing_status", job_id=key)
                    if out["finished"]:
                        break
                    time.sleep(.02)
                assert out["finished"] and not out["error"], out["error"]
                result = out["batch"]
                assert result["completed"] == 2 and len(result["vias"]) == 4, result["remaining"]
                if strategy == "globally_optimized_main":
                    assert result["optimization"]["sampled_cells"] > 0
                before = call("document_get", document_id=doc["id"])
                assert before["result"] == board
                apply = dict(expected_revision=job["project_revision"], job_id=key)
                edit = call("routing_apply_batch", **apply)
                stale = request("tools/call", dict(name="eda.routing_apply_batch", arguments=apply))
                assert stale["structuredContent"]["error_code"]
                after = call("document_get", document_id=doc["id"])["result"]
                # Replay may assign new UUIDs. Compare the full geometry and net assignments.
                def geometry(items):
                    return sorted(json.dumps({k: v for k, v in item.items() if k != "id"}, sort_keys=True)
                                  for item in items)
                for kind in ("tracks", "vias"):
                    assert geometry(after[kind]) == geometry(board[kind] + result[kind]), kind
                if strategy == "globally_optimized_main":
                    assert len(result["placement"]["moves"]) == 1
                    assert after["components"][0]["position"] != board["components"][0]["position"]
                assert not run()["report"]["findings"]
                dest = root / "batch"
                call("outputs_generate", expected_revision=edit["project_revision"], destination=str(dest))
                holes = ExcellonFile.open(dest / "plated.drl").objects
                assert len(holes) == 4
                for layer in options["layers"]:
                    lines = [o for o in GerberFile.open(dest / (layer + ".gbr")).objects if hasattr(o, "x2")]
                    for hole in holes:
                        assert any(abs(x-hole.x) < .002 and abs(y-hole.y) < .002
                                   for o in lines for x,y in [(o.x1,o.y1),(o.x2,o.y2)])
                print(f"Batch {strategy} preview, via limits, stale replay, four drill hits and both copper layers passed.")
                return

            tools = {t["name"]: t["inputSchema"] for t in request("tools/list", {})["tools"]}
            job_fields = tools["eda.routing_start"]["properties"]["spec"]["properties"]
            batch_fields = job_fields["batch"]["properties"]
            assert batch_fields["scope"]["properties"]["classes"]["items"]["type"] == "string"
            assert batch_fields["layers"].get("minItems", 0) == 0
            for flag in ("strict_orthogonal", "via_miser"):
                assert batch_fields[flag]["type"] == "boolean"
            assert batch_fields["description"]["type"] == "string"
            # A malformed subset must never be interpreted as a whole-board request.
            invalid = [[], {"scope": []}, {"scope": {"nets": []}}]
            invalid.extend({"scope": {key: None}} for key in ("class", "layer", "connection", "room"))
            for bad_batch in invalid:
                response = request("tools/call", dict(name="eda.routing_start",
                                   arguments={"spec": {"batch": bad_batch}}))
                assert response.get("isError") or response["structuredContent"].get("error_code"), response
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
            def reject_changed(name, revision, changed):
                response = request("tools/call", dict(name="eda." + name,
                                   arguments=dict(expected_revision=revision, spec=changed)))
                assert response.get("isError") or response["structuredContent"].get("error_code"), response
                assert call("project_get")["project_revision"] == revision

            # Both widths are legal. Only the most recently reviewed one may commit.
            wider = dict(spec, width="0.26")
            reject_changed("routing_apply", rev, wider)
            assert run(proposal=wider)["trial"]
            reject_changed("routing_apply", rev, spec)
            assert run(proposal=spec)["trial"]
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
            reject_changed("routing_apply_guided", check["revision"],
                           dict(guided, connections=connections[:-1]))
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
        verify(Path(tmp) / "swapping", swaps=True)
        verify(Path(tmp) / "routing")
        verify(Path(tmp) / "batch-demo", batch=True)
        verify(Path(tmp) / "global-demo", batch=True, strategy="globally_optimized_main")

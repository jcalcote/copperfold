#!/usr/bin/env python3
"""Exercise the real stdio MCP adapter against an isolated native project."""

import argparse
import json
import pathlib
import os
import queue
import threading
import shutil
import subprocess
import tempfile


ROOT = pathlib.Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--executable", type=pathlib.Path,
                        default=ROOT / "target" / "debug" / ("copperfold.exe" if os.name == "nt" else "copperfold"))
    binary = parser.parse_args().executable.resolve()
    with tempfile.TemporaryDirectory(prefix="eda-mcp-") as temporary:
        project = pathlib.Path(temporary) / "project"
        shutil.copytree(
            ROOT / "fixtures" / "power_io",
            project,
            ignore=shutil.ignore_patterns(".eda", "outputs"),
        )
        process = subprocess.Popen(
            [str(binary), "mcp", str(project / "power_io.edaproj")],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            encoding="utf-8",
            bufsize=1,
        )
        replies = queue.Queue()
        def read_replies():
            for line in process.stdout:
                replies.put(line)
            replies.put(None)
        threading.Thread(target=read_replies, daemon=True).start()
        sequence = 0

        def request(method, params=None, notification=False):
            nonlocal sequence
            sequence += 1
            message = {"jsonrpc": "2.0", "method": method}
            if params is not None:
                message["params"] = params
            if not notification:
                message["id"] = sequence
            process.stdin.write(json.dumps(message) + "\n")
            process.stdin.flush()
            if notification:
                return None
            line = replies.get(timeout=10)
            assert line is not None, f"MCP closed during {method}"
            answer = json.loads(line)
            assert "error" not in answer, answer
            return answer["result"]

        info = request(
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "eda-smoke", "version": "1"},
            },
        )
        assert info["serverInfo"]["name"] == "copperfold", info["serverInfo"]
        request("notifications/initialized", notification=True)
        tools = request("tools/list")["tools"]
        schema = next(t["inputSchema"] for t in tools if t["name"] == "eda.schematic_set_bus")
        assert schema["properties"]["vertices"]["items"]["required"] == ["x", "y", "unit"]
        props = {t["name"]: t["inputSchema"]["properties"] for t in tools}
        assert props["eda.schematic_annotate"]["numbering"]["type"] == "object"
        assert props["eda.schematic_copy_selection"]["portable"]["type"] == "boolean"
        assert props["eda.schematic_set_drawing"]["graphics"]["type"] == "array"
        assert props["eda.schematic_place_signal_harness"]["harness"]["required"] == ["link", "kind", "members"]
        assert "eda.schematic_synchronize_channel_entries" in props
        names = {tool["name"] for tool in tools}
        assert {
            "eda.project_get", "eda.constraints_set", "eda.document_save",
            "eda.eco_validate", "eda.outputs_generate", "eda.history_get",
            "eda.schematic_set_grid", "eda.filter_objects", "eda.testpoint_report",
            "eda.set_probe_style", "eda.set_probe_usage", "eda.outputs_set_fabrication",
            "eda.arrange_components", "eda.pcb_manage_testpoints", "eda.pcb_set_testpoint", "eda.pcb_set_pad_probe_access",
            "eda.schematic_move_wire_segment", "eda.schematic_transform_component",
            "eda.schematic_copy_selection", "eda.schematic_paste_selection", "eda.schematic_reposition_selection",
        } <= names
        for tool in tools:
            schema = tool["inputSchema"]
            for field in schema.get("required", []):
                assert field in schema["properties"], (tool["name"], field)

        move_span = "eda.schematic_move_wire_segment"
        schemas = {tool["name"]: tool["inputSchema"] for tool in tools}
        parameters = schemas["eda.project_set_parameters"]
        assert set(parameters["required"]) == {"expected_revision", "parameters"}
        assert not parameters["additionalProperties"]
        assert not parameters["properties"]["expected_revision"]["additionalProperties"]
        item = parameters["properties"]["parameters"]["items"]
        assert not item["additionalProperties"]
        assert set(item["required"]) == {"name", "value"}
        assert all(item["properties"][k]["maxLength"] == 255 for k in item["required"])
        stack = schemas["eda.pcb_set_stack"]["properties"]["stack"]
        assert stack["minItems"] == 2 and stack["maxItems"] == 64
        row = stack["items"]["properties"]
        assert "via_types" in row and "plane" in row
        assert row["layer"] == schemas["eda.pcb_commit_route"]["properties"]["layer"]
        assert row["layer"] == schemas["eda.pcb_set_fixed_copper"]["properties"]["layer"]
        assert row["layer"] == schemas["eda.pcb_commit_route_with_vias"]["properties"]["legs"]["items"]["properties"]["layer"]
        for op in ("commit_route", "commit_route_with_vias", "drag_via", "drag_route_junction", "slide_track_segment"):
            route = schemas[f"eda.pcb_{op}"]
            for flag in ("push_obstacles", "push_vias"):
                assert route["properties"][flag]["type"] == "boolean"
                assert route["properties"][flag]["default"] is False and flag not in route["required"]
        for op in ("commit_route", "commit_route_with_vias"):
            antennas = schemas[f"eda.pcb_{op}"]["properties"]["remove_antennas"]
            assert antennas["type"] == "boolean" and antennas["default"] is False
            removal = schemas[f"eda.pcb_{op}"]["properties"]["loop_removal"]
            assert removal["default"] == "off" and set(removal["enum"]) == {"off", "tracks", "with_vias"}
        assert schemas["eda.pcb_set_preserve_loops"]["properties"]["enabled"]["type"] == "boolean"
        for op in ("net", "all", "connection", "component"):
            unroute = schemas[f"eda.pcb_unroute_{op}"]
            assert unroute["properties"]["include_locked"]["type"] == "boolean"
            assert "include_locked" not in unroute["required"]
        assert schemas["eda.pcb_clean_nets"]["properties"]["net_id"]["type"] == "string"
        locks = schemas["eda.pcb_set_copper_locked"]
        assert set(locks["required"]) == {"expected_revision", "object_ids", "enabled"}
        assert locks["properties"]["enabled"]["type"] == "boolean"
        assert locks["properties"]["object_ids"]["type"] == "array"
        for name in ("eda.pcb_commit_route", "eda.pcb_commit_route_with_vias"):
            assert schemas[name]["properties"]["auto_neck"]["default"] is False
            assert schemas[name]["properties"]["radius_um"]["minimum"] == 1
        edits = schemas["eda.pcb_edit_routes"]
        assert "round" in edits["properties"]["action"]["enum"]
        assert edits["properties"]["segment_index"]["minimum"] == 0
        leg = schemas["eda.pcb_commit_route_with_vias"]["properties"]["legs"]["items"]
        assert set(leg["required"]) == {"layer", "vertices"}
        assert leg["properties"]["width"]["type"] == "string"
        assert set(leg["properties"]["via"]["required"]) == {"diameter", "drill", "unit"}
        assert set(leg["properties"]["vertices"]["items"]["required"]) == {"x", "y", "unit"}
        assert "target" in schemas[move_span]["required"]
        target = schemas[move_span]["properties"]["target"]
        assert target["type"] == "object", target
        assert set(target["required"]) == {"x", "y", "unit"}
        fields = target["properties"]
        assert all(fields[k]["type"] == "string" for k in ("x", "y", "unit"))
        assert set(fields["unit"]["enum"]) == {"millimeter", "mil", "native"}
        # Other commands use the same field name for unrelated inputs.
        assert schemas["eda.schematic_refactor_to_sheet"]["properties"]["target"]["type"] == "string"
        assert schemas["eda.schematic_put_generic"]["properties"]["target"]["type"] == "object"

        project_result = request("tools/call", {"name": "eda.project_get", "arguments": {}})["structuredContent"]
        revision = project_result["project_revision"]
        gloss = request("tools/call", {"name": "eda.pcb_gloss_tracks", "arguments": {"expected_revision": revision}})["structuredContent"]
        assert gloss["error_code"] is None and gloss["project_revision"] == revision, gloss
        project_id = project_result["result"]["id"]
        schematic_id = next(doc["id"] for doc in project_result["result"]["documents"] if doc["kind"] == "schematic")
        matched = request("tools/call", {"name": "eda.filter_objects", "arguments": {
            "document_id": schematic_id, "expression": "IsPart And Designator Like 'J?'"}})["structuredContent"]
        assert matched["project_revision"] == revision and len(matched["result"]["object_ids"]) == 3, matched
        def call(name, arguments):
            return request("tools/call", {"name": name, "arguments": arguments})["structuredContent"]

        # Filter results, paged discovery and direct inspection use the same native IDs.
        query = {"document_id": schematic_id, "kind": "component"}
        components = call("eda.object_find", {**query, "limit": 500})["result"]["items"]
        pages = []
        while True:
            page = call("eda.object_find", {**query, "limit": 3})
            assert page["project_revision"] == revision, page
            rows = page["result"]["items"]
            assert 0 < len(rows) <= 3 and all(r["kind"] == "component" for r in rows)
            pages.extend(rows)
            query["cursor"] = page["result"]["next_cursor"]
            if not query["cursor"]:
                break
            assert len(pages) < len(components)
        assert pages == components and len({r["id"] for r in pages}) == len(pages)
        for oid in matched["result"]["object_ids"]:
            found = call("eda.object_get", {"object_id": oid})
            assert found["project_revision"] == revision and found["result"] in pages, found
            assert found["result"]["id"] == oid
        assert call("eda.object_get", {"object_id": project_id})["error_code"]

        docs = call("eda.documentation_get", {})
        assert docs["project_revision"] == revision and docs["book"]["documents"] == []
        assert len(docs["standard"]["sheets"]) >= 3
        assert schemas["eda.documentation_set"]["properties"]["book"]["type"] == "object"
        path = pathlib.Path(temporary) / "schematics.pdf"
        publish = {"expected_revision": revision, "source": "schematics", "destination": str(path)}
        assert call("eda.documentation_pdf", publish)["pages"] == 1
        assert path.read_bytes().startswith(b"%PDF")
        assert call("eda.documentation_pdf", publish)["error_code"]
        review = call("eda.drc_review", {})
        assert review["matrix"]["pair_Output_PowerOutput"] == "error" and not review["waivers"]
        assert {"DRC_ACUTE_ANGLE", "DRC_HIGH_SPEED", "DRC_DAISY_STUB", "DRC_PROCESS_OPENING", "DRC_PASTE_BRIDGE", "DRC_THERMAL_SPOKES"} <= review["unavailable"].keys()
        assert schemas["eda.drc_set_waiver"]["properties"]["enabled"]["type"] == "boolean"
        setter = "eda.pcb_set_routing_policy"
        policy = schemas[setter]["properties"]["policy"]["properties"]
        assert policy["rules"]["items"]["properties"]["width"]["minItems"] == 3
        assert policy["rules"]["items"]["properties"]["exclude_nets"]["uniqueItems"]
        assert len(policy["rules"]["items"]["properties"]["pair_um"]["propertyNames"]["enum"]) == 15
        assert {"min_angle_deg","max_plane_um","check_unassigned","check_thermals","check_apertures"} <= policy["planning"]["properties"].keys()
        assert "layer" in schemas["eda.pcb_resolve_rules"]["required"]
        pcb_id = next(doc["id"] for doc in project_result["result"]["documents"] if doc["kind"] == "pcb")
        board = call("eda.document_get", {"document_id": pcb_id})["result"]
        uuid = {"type": "string", "format": "uuid"}
        for tool in ("eda.copper_preview", "eda.copper_tools"):
            variants = schemas[tool]["properties"]["spec"]["oneOf"]
            copper = {v["properties"]["action"]["const"]: v for v in variants}
            assert len(copper) == len(variants), tool
            assert copper.keys() == {
                "combine", "subtract", "order", "shelve", "remove_island",
                "stitch", "shield", "stitch_grid", "shield_edges",
            }, tool
            common = {"action", "pitch_um", "clearance_um", "locked"}
            grid, edges = copper["stitch_grid"], copper["shield_edges"]
            assert set(grid["required"]) == common | {"polygon", "x_um", "y_um"}, tool
            assert set(edges["required"]) == common | {"signal", "net", "offset_um", "paired"}, tool
            for variant in (grid, edges):
                fields = variant["properties"]
                assert fields["locked"]["type"] == "boolean", tool
                assert fields["pitch_um"] == {"type": "integer", "minimum": 1}, tool
                assert fields["clearance_um"] == {"type": "integer", "minimum": 0}, tool
            grid, edges = grid["properties"], edges["properties"]
            assert grid["polygon"] == edges["signal"] == edges["net"] == uuid, tool
            assert grid["x_um"] == grid["y_um"] == grid["clearance_um"], tool
            assert grid["stagger"]["type"] == edges["paired"]["type"] == "boolean", tool
            assert set(grid["island"]["type"]) == {"integer", "null"}, tool
            assert grid["area"]["type"] == "array" and grid["area"]["maxItems"] == 512, tool
            assert set(grid["area"]["items"]["required"]) == {"x", "y"}, tool
            assert edges["offset_um"] == edges["pitch_um"], tool
            assert edges["selected"] == {"type": "array", "items": uuid}, tool
        assert "islands" in call("eda.copper_report", {})
        actions = schemas["eda.signal_tools"]["properties"]["spec"]["oneOf"]
        by_action = {}
        for variant in actions:
            action = variant["properties"]["action"]
            if "enum" in action:
                assert action == {"enum": ["remove_pattern", "explode_pattern"]}
                action_names = action["enum"]
            else:
                assert action.keys() == {"const"}
                action_names = [action["const"]]
            for name in action_names:
                assert name not in by_action, name
                by_action[name] = variant
        assert len(by_action) == len(actions) + 1
        assert by_action.keys() == {
            "timing", "tune", "directives", "configure", "route", "swap",
            "swap_groups", "enable_swapping", "swap_parts",
            "approve_swap", "reverse_gate_swap",
            "place_pattern", "revise_pattern", "pattern_style",
            "remove_pattern", "explode_pattern",
        }
        for name, required in {
            "place_pattern": {"action", "tune", "profile"},
            "revise_pattern": {"action", "id", "profile"},
            "pattern_style": {"action", "ids", "style"},
            "remove_pattern": {"action", "id"},
            "explode_pattern": {"action", "id"},
        }.items():
            variant = by_action[name]
            assert set(variant["required"]) == required, name
            optional = {"layer"} if name in {"revise_pattern", "pattern_style"} else set()
            assert variant["properties"].keys() == required | optional, name
        for name in ("revise_pattern", "remove_pattern", "explode_pattern"):
            assert by_action[name]["properties"]["id"] == uuid, name
        placement = by_action["place_pattern"]["properties"]
        revision_fields = by_action["revise_pattern"]["properties"]
        style = by_action["pattern_style"]["properties"]
        assert placement["tune"] == by_action["tune"]["properties"]["tune"]
        assert placement["tune"]["properties"]["track"] == uuid
        assert placement["profile"] == {"type": "object"}
        assert revision_fields["profile"]["type"] == "object"
        assert "board.patterns" in revision_fields["profile"]["description"]
        assert style["ids"] == {
            "type": "array", "items": uuid, "minItems": 2, "uniqueItems": True,
        }
        assert style["style"] == {"enum": ["mitered_lines", "mitered_arcs", "rounded"]}
        assert style["layer"] == revision_fields["layer"] == {
            "anyOf": [schemas["eda.pcb_resolve_rules"]["properties"]["layer"], {"type": "null"}],
        }
        approval = by_action["approve_swap"]
        assert set(approval["required"]) == {
            "action", "component", "first", "second", "parts", "proposal", "reviewed",
        }
        assert approval["properties"]["reviewed"] == {"const": True}
        assert set(by_action["reverse_gate_swap"]["required"]) == {"action", "component"}
        assert "component_id" in schemas["eda.swap_suggestions"]["required"]
        initial = call("eda.signal_report", {})["plan"]
        for plan in [dict(initial, rules=[dict(name="Pairs", gap_um=350)]), initial]:
            change = call("eda.signal_tools", dict(expected_revision=revision, spec=dict(action="configure", plan=plan)))
            assert change["error_code"] is None, change
            revision = change["project_revision"]
            assert len(call("eda.signal_report", {})["plan"]["rules"]) == len(plan["rules"])
        presets = call("eda.package_preview", {})["presets"]
        assert len(presets) == 8
        bga = next(item for item in presets if item["family"] == "bga")
        sample = call("eda.package_preview", {"spec": bga})["part"]
        assert len(sample["footprint"]["pads"]) == 36
        created = call("eda.package_create", dict(expected_revision=revision, spec=bga))
        assert created["error_code"] is None, created
        revision = created["project_revision"]
        edit = "eda.pcb_board_tools"
        assert schemas[edit]["properties"]["spec"]["type"] == "object"
        variants = schemas[edit]["properties"]["spec"]["oneOf"]
        assert {v["properties"]["action"]["const"] for v in variants} == {
            "configure", "place", "transform", "replicate", "fanout", "thermal", "shield"}
        place = next(v for v in variants if v["properties"]["action"]["const"] == "place")
        assert set(place["required"]) == {"action", "id", "position", "rotation", "bottom", "push"}
        assert place["additionalProperties"] is False
        angles = {v["type"]: v for v in place["properties"]["rotation"]["oneOf"]}
        assert angles["number"]["multipleOf"] == 0.000001
        assert angles["string"]["format"] == "decimal-degrees"
        for gap in [100, 0]:
            result = call(edit, dict(expected_revision=revision,
                                     spec=dict(action="configure", plan=dict(clearance_um=gap))))
            assert result["error_code"] is None, result
            revision = result["project_revision"]
        test_policy = dict(rules=[dict(name="Local", width=[None, 230, None]),
                                  dict(name="Bounds", width=[180, None, 500])])
        changed = call(setter, dict(expected_revision=revision, policy=test_policy))
        assert changed["error_code"] is None, changed
        assert call(setter, dict(expected_revision=revision, policy={}))["error_code"]
        if board["nets"]:
            effective = call("eda.pcb_resolve_rules", dict(net_id=board["nets"][0]["id"], layer="top_copper"))
            assert effective["result"]["overrides"]["width"] == "Local", effective
            assert effective["result"]["size_sources"]["width"] == ["Bounds", "Local", "Bounds"]
        cleared = call(setter, dict(expected_revision=changed["project_revision"], policy={}))
        assert cleared["error_code"] is None, cleared
        revision = cleared["project_revision"]
        fixed = "eda.pcb_set_fixed_copper"
        props = schemas[fixed]["properties"]
        assert props["vertices"]["items"]["properties"]["x"]["type"] == "integer"
        assert set(props["kind"]["enum"]) == {"fill", "region"}
        spec = dict(kind="fill", layer="top_copper", vertices=[dict(x=700000,y=700000), dict(x=900000,y=900000)])
        added = call(fixed, dict(spec, expected_revision=revision))
        assert added["error_code"] is None, added
        obj = added["result"]["changed_object_ids"][0]
        revision = added["project_revision"]
        spec.update(object_id=obj, layer="bottom_copper", kind="region")
        spec["vertices"].append(dict(x=700000, y=900000))
        edited = call(fixed, dict(spec, expected_revision=revision))
        assert edited["error_code"] is None, edited
        removed = call("eda.pcb_remove_fixed_copper", dict(object_id=obj, expected_revision=edited["project_revision"]))
        assert removed["error_code"] is None, removed
        revision = removed["project_revision"]

        # Slide to the current start point so the remaining checks see the original fixture.
        wires = call("eda.document_get", {"document_id": schematic_id})["result"]["wires"]
        wire = next(w for w in wires if len(w["vertices"]) == 2)
        span = dict(expected_revision=revision, wire_id=wire["id"], segment_index=0)
        assert call(move_span, dict(span, target="1"))["error_code"] == "InvalidArguments"
        point = wire["vertices"][0]
        coordinate = dict(x=str(point["x"]), y=str(point["y"]), unit="native")
        result = call(move_span, dict(span, target=coordinate))
        assert result["error_code"] is None and result["project_revision"] == revision, result

        part_id = matched["result"]["object_ids"][0]
        colors = {"fill": [255, 255, 175], "lines": [128, 0, 0], "pins": [0, 0, 0]}
        changed = call("eda.schematic_set_appearance", {"expected_revision": revision,
                       "edits": [{"kind": "component", "id": part_id, "colors": colors}]})
        assert changed["error_code"] is None, changed
        revision = changed["project_revision"]
        block = call("eda.schematic_copy_selection", {"object_ids": [part_id]})["block"]
        assert block["components"][0]["part_options"]["local_colors"] == colors
        restored = call("eda.history_undo", {"expected_revision": revision,
                        "transaction_id": changed["result"]["transaction_id"]})
        assert restored["error_code"] is None, restored
        revision = restored["project_revision"]
        block = call("eda.schematic_copy_selection", {"object_ids": [part_id], "portable": True})["block"]
        assert block["dependencies"]
        part = block["components"][0]
        for action, values in (
            ("eda.schematic_set_drawing", {"notes": [], "graphics": [
                {"kind": "rectangle", "start": {"x": 1, "y": 1}, "end": {"x": 500000, "y": 500000},
                 "width_um": 250, "color": [34, 58, 107]}]}),
            ("eda.schematic_place_signal_harness", {"width_um": 500,
                "vertices": [{"x": x, "y": "120", "unit": "millimeter"} for x in ["50", "90"]],
                "harness": {"kind": "SPI", "link": "SPI1", "members": ["CLK", "MISO", "MOSI"]}}),
        ):
            edit = call(action, {"expected_revision": revision, "sheet_id": part["sheet_id"], **values})
            assert edit["error_code"] is None, edit
            undo = call("eda.history_undo", {"expected_revision": edit["project_revision"],
                         "transaction_id": edit["result"]["transaction_id"]})
            assert undo["error_code"] is None, undo
            revision = undo["project_revision"]
        transform = {"anchor": part["position"], "destination": {"x": 2000000, "y": 2000000}, "rotation": 90}
        pasted = call("eda.schematic_paste_selection", {"expected_revision": revision, "sheet_id": part["sheet_id"],
                      "block": block, "transform": transform, "reset_designators": True})
        assert pasted["error_code"] is None, pasted
        tx = pasted["result"]["transaction_id"]
        undo = call("eda.history_undo", {"expected_revision": pasted["project_revision"], "transaction_id": tx})
        assert undo["error_code"] is None, undo
        revision = undo["project_revision"]
        probes = request("tools/call", {"name": "eda.testpoint_report", "arguments": {
            "stage": "fabrication"}})["structuredContent"]
        assert probes["project_revision"] == revision and probes["result"]["sites"] == [], probes
        page = request("tools/call", {"name": "eda.object_find", "arguments": {"document_id": schematic_id, "limit": 1}})["structuredContent"]
        cursor = page["result"]["next_cursor"]
        assert cursor
        args = {
            "expected_revision": revision,
            "scope_kind": "project",
            "scope_id": project_id,
            "rule_id": "DRC_CLEARANCE",
            "value": "0.20",
            "unit": "millimeter",
        }
        first = request("tools/call", {"name": "eda.constraints_set", "arguments": args})["structuredContent"]
        assert first["error_code"] is None, first
        stale_page = request("tools/call", {"name": "eda.object_find", "arguments": {"document_id": schematic_id, "cursor": cursor, "limit": 1}})["structuredContent"]
        assert stale_page["error_code"] == "StaleCursor", stale_page
        stale = request("tools/call", {"name": "eda.constraints_set", "arguments": args})["structuredContent"]
        assert stale["error_code"] == "StaleRevision", stale
        source = {"provider": "librepcb", "source": str(ROOT / "fixtures/libraries/LibrePCB_Base.lplib")}
        def library_call(tool, **extra):
            return request("tools/call", {"name": "eda.library_" + tool, "arguments": {**source, **extra}})["structuredContent"]
        key = library_call("search", query="BC817")["devices"][0]["key"]
        preview = library_call("preview", key=key)
        assert {p["number"] for p in preview["symbol"]["pins"]} == {"1", "2", "3"}
        imported = library_call("import", key=key, expected_revision=first["project_revision"])
        assert imported["error_code"] is None and len(imported["result"]["changed_document_ids"]) == 2
        def history(action, **arguments):
            return request("tools/call", {"name": "eda.history_" + action,
                           "arguments": arguments})["structuredContent"]

        source = {"provider": "kicad", "source": str(ROOT / "fixtures/libraries/copperfold-kicad-sample")}
        key = library_call("search", query="CF-D2")["devices"][0]["key"]
        assert {p["number"] for p in library_call("preview", key=key)["footprint"]["pads"]} == {"A", "K"}
        imported = library_call("import", key=key, expected_revision=imported["project_revision"])
        assert imported["error_code"] is None
        tip = imported["result"]["transaction_id"]
        undone = history("undo", expected_revision=imported["project_revision"], transaction_id=tip)
        assert undone["error_code"] is None and history("redo_tip")["result"] == tip
        redone = history("redo", expected_revision=undone["project_revision"], transaction_id=tip)
        assert redone["error_code"] is None and history("get")["result"] == tip
        def variant_call(tool, revision, **arguments):
            return request("tools/call", {"name": tool, "arguments": {
                "expected_revision": revision, **arguments}})["structuredContent"]

        created = variant_call("eda.variant_create", redone["project_revision"],
                               name="Smoke build", description="Assembly option")
        assert created["error_code"] is None, created
        variant = created["result"]["changed_object_ids"][0]
        schematic = request("tools/call", {"name": "eda.document_get", "arguments": {
            "document_id": schematic_id}})["structuredContent"]
        source = schematic["result"]["components"][0]["id"]
        varied = variant_call("eda.variant_set_components", created["project_revision"],
                              variant_id=variant, component_ids=[source], change={"not_fitted": True})
        assert varied["error_code"] is None, varied
        stencil = variant_call("eda.variant_set_paste", varied["project_revision"], variant_id=variant, enabled=True)
        assert stencil["error_code"] is None, stencil
        pinned = variant_call("eda.outputs_set_variant", stencil["project_revision"], variant_id=variant)
        assert pinned["error_code"] is None, pinned
        protected = variant_call("eda.variant_delete", pinned["project_revision"], variant_id=variant)
        assert protected["error_code"] == "InvalidVariant", protected
        anchor = {"x": "40", "y": "40", "unit": "millimeter"}
        placed = variant_call("eda.schematic_place_power_port", pinned["project_revision"],
                              sheet_id=part["sheet_id"], position=anchor, style="positive", name="+5V")
        assert placed["error_code"] is None, placed
        port_id = placed["result"]["changed_object_ids"][0]
        edited = variant_call("eda.schematic_set_power_port", placed["project_revision"],
                              label_id=port_id, name="SENSOR_5V", rotation=90)
        assert edited["error_code"] is None, edited
        flag = variant_call("eda.schematic_place_power_port", edited["project_revision"],
                            sheet_id=part["sheet_id"], position=anchor, style="flag")
        assert flag["error_code"] is None, flag
        flag_id = flag["result"]["changed_object_ids"][0]
        moved = variant_call("eda.schematic_set_power_port", flag["project_revision"],
                             label_id=flag_id, rotation=180)
        assert moved["error_code"] is None, moved
        items = call("eda.document_get", {"document_id": schematic_id})["result"]
        labels = {l["id"]: l for l in items["labels"]}
        assert labels[port_id]["name"] == "SENSOR_5V" and labels[port_id]["global"]
        assert labels[port_id]["power"] == {"style": "positive", "rotation": 90}
        assert labels[flag_id]["power"] == {"style": "flag", "rotation": 180}
        assert not labels[flag_id].get("global") and items["components"] == schematic["result"]["components"]
        caption = variant_call("eda.schematic_set_text_position", moved["project_revision"],
                               object_id=port_id, field="power", position=dict(anchor, x="52"))
        assert caption["error_code"] is None, caption
        edited_items = call("eda.document_get", {"document_id": schematic_id})["result"]
        rail = next(l for l in edited_items["labels"] if l["id"] == port_id)
        assert rail["position"] == labels[port_id]["position"]
        offset = rail["power"]["caption_offset"]
        assert offset["x"] == 0 and offset["y"] > 0
        reset = variant_call("eda.schematic_set_text_position", caption["project_revision"],
                             object_id=port_id, field="power", position=None)
        assert reset["error_code"] is None, reset
        assert call("eda.document_get", {"document_id": schematic_id})["result"]["labels"] == items["labels"]
        rows = call("eda.generic_search", {"query": "20k 0603"})["parts"]
        spec = next(row["spec"] for row in rows if row["spec"]["family"] == "r")
        assert spec["value"] == "20k" and spec["package"] == "0603"
        resistor = variant_call("eda.schematic_put_generic", reset["project_revision"], spec=spec,
                                target=dict(action="place", sheet_id=part["sheet_id"],
                                            position=dict(anchor, x="68"), designator="R72"))
        assert resistor["error_code"] is None, resistor
        component = resistor["result"]["changed_object_ids"][0]
        spec["package"] = "0805"
        spec["mode"] = "iec"
        spec["ratings"].update(reviewed=True, power_mw=125)
        reviewed = variant_call("eda.schematic_put_generic", resistor["project_revision"],
                                spec=spec, target=dict(action="edit", component_id=component))
        assert reviewed["error_code"] is None, reviewed
        drawing = call("eda.document_get", {"document_id": schematic_id})["result"]
        placed_r = next(c for c in drawing["components"] if c["id"] == component)
        assert placed_r["part_options"]["generic"] == spec["ratings"]
        assert placed_r["part_options"]["symbol_mode"] == "iec"
        mode_edit = variant_call("eda.schematic_set_symbol_mode", reviewed["project_revision"],
                                 component_id=component, mode="ansi")
        assert mode_edit["error_code"] is None, mode_edit
        drawing = call("eda.document_get", {"document_id": schematic_id})["result"]
        options = next(c for c in drawing["components"] if c["id"] == component)["part_options"]
        assert options["symbol_mode"] == "ansi" and options["generic"] == spec["ratings"]
        row = next(r for r in call("eda.generic_search", {"query": "header"})["parts"]
                   if r["spec"]["family"] == "header")
        connector = row["spec"]
        guide = next(a for a in row["guided_presets"] if a["guide"] == "terminal")
        guided = call("eda.generic_preview", {"spec": dict(connector, arrays=[guide])})
        assert guided["footprint"]["details"]["pad_arrays"][0]["pitch_x_um"] == 5080
        housing = dict(connector, arrays=[dict(columns=2, body={"x_um": 1000})])
        details = call("eda.generic_preview", {"spec": housing})["footprint"]["details"]
        assert len(details["assembly"]) == len(details["courtyard"]) == 5
        ring = dict(connector, arrays=[dict(columns=8, ring_um=5000, omit="3")])
        assert len(call("eda.generic_preview", {"spec": ring})["footprint"]["pads"]) == 7
        connector["arrays"] = [dict(row["array_preset"][0], rows=2, columns=5, numbering="columns")]
        preview = call("eda.generic_preview", {"spec": connector})
        assert len(preview["footprint"]["pads"]) == len(preview["symbol"]["pins"]) == 10
        placed = variant_call("eda.schematic_put_generic", mode_edit["project_revision"], spec=connector,
                              target=dict(action="place", sheet_id=part["sheet_id"],
                                          position=dict(anchor, x="90"), designator="J72"))
        assert placed["error_code"] is None, placed
        connector["arrays"][0]["pitch_x_um"] = 2000
        updated = variant_call("eda.schematic_put_generic", placed["project_revision"], spec=connector,
                               target=dict(action="edit", component_id=placed["result"]["changed_object_ids"][0]))
        assert updated["error_code"] is None, updated
        row = next(r for r in call("eda.generic_search", {"query": "electro"})["parts"]
                   if r["spec"]["family"] == "electro")
        for key, count in (("r", 2), ("d", 2), ("film", 2), ("c", 2), ("terminal", 2), ("555", 8), ("qfn", 17)):
            family = next(f for f in call("eda.generic_search", {"query": key})["parts"] if f["spec"]["family"] == key)
            spec = dict(family["spec"], physical=family["physical_presets"][0])
            preview = call("eda.generic_preview", {"spec": spec})
            assert len(preview["footprint"]["pads"]) == count and preview["review"]["unknown"]
        for key, widths in (("r",[1024,924,824]),("555",[633,593,553])):
            family = next(f for f in call("eda.generic_search", {"query": key})["parts"] if f["spec"]["family"] == key)
            recipe = family["calculation_example"]
            for density, width in zip(("most","nominal","least"),widths):
                recipe["calculation"]["density"] = density
                preview = call("eda.generic_preview", {"spec":dict(family["spec"],physical=recipe)})
                sizing = preview["review"]["sizing"]
                assert sizing["applied"]["width_um"] == width and sizing["density"] == density
                assert preview["footprint"]["details"]["physical"]["recipe"] == recipe
        recipe["body"] = {"below_face_um":0}
        generated = call("eda.generic_preview", {"spec":dict(family["spec"],physical=recipe),"include_step":True})["generated_model"]
        assert generated["solids"] == 9 and generated["step"].startswith("ISO-10303-21;")
        assert abs(generated["bounds_mm"][1][2]-1.75)<.00001
        templates = call("eda.footprint_batch_preview", {})["templates"]
        tables = [templates["soic_calc"], templates["radial"]]
        plan = call("eda.footprint_batch_preview", {"tables": tables})
        assert (plan["created"], plan["errors"]) == (4, 0), plan
        updated = variant_call("eda.footprint_batch_generate", updated["project_revision"], tables=tables)
        assert updated["error_code"] is None, updated
        assert call("eda.footprint_batch_preview", {"tables": tables})["created"] == 0
        short, tall, wide = row["physical_presets"]
        short["body"] = tall["body"] = {"below_face_um":3000}
        can = dict(row["spec"], physical=short, value="470uF")
        can["ratings"]["voltage_mv"] = 25000
        assert "diameter" in call("eda.datasheet_dimensions", {"spec":can})["fields"]
        mapped = call("eda.datasheet_dimensions", {"spec":can,"evidence":dict(
            document="Test drawing", page=3, drawing="A", unit="mm",table="height = 12 ± 0.5")})
        dim = mapped["proposal"]["spec"]["physical"]["housing"]["height"]
        assert dim["max_um"] == 12500 and dim["source"]["method"] == "agent" and not dim["source"]["confirmed"]
        assert "diameter" in mapped["proposal"]["unchanged"]
        can = mapped["proposal"]["spec"]
        placed_can = variant_call("eda.schematic_put_generic", updated["project_revision"], spec=can,
                                  target=dict(action="place", sheet_id=part["sheet_id"],
                                              position=dict(anchor, x="125"), designator="C72"))
        assert placed_can["error_code"] is None, placed_can
        can_id = placed_can["result"]["changed_object_ids"][0]
        can["physical"] = tall
        trial = call("eda.generic_preview", {"spec": can, "component_id": can_id})
        assert trial["review"]["changes"] and not trial["review"]["electrical"]
        assert trial["footprint"]["details"]["physical"]["recipe"] == tall
        updated = variant_call("eda.schematic_put_generic", placed_can["project_revision"],
                               target=dict(action="edit", component_id=can_id), spec=can)
        assert updated["error_code"] is None, updated
        line = next(r for r in call("eda.active_bom", {})["lines"] if "C72" in r["designators"])
        choice = dict(part=dict(manufacturer="Fixture", mpn="CAP-1", document="Test drawing",
                                value=line["value"], package=line["package"], ratings={"voltage_mv":35000},
                                fit_checked=True, pin_map_checked=True))
        for change in [dict(action="save", index=None, choice=choice),dict(action="approve", index=0)]:
            updated = variant_call("eda.edit_solutions", updated["project_revision"],
                                   design_id=line["design_id"], edit=change)
            assert updated["error_code"] is None, updated
        assert "CAP-1" in call("eda.active_bom", {"boards":5})["csv"]
        entry = call("eda.library_capture_revision", {"component_id":can_id})["entry"]
        assert entry["candidates"][0]["mpn"] == "CAP-1"
        target = dict(action="edit",component_id=can_id)
        comparison = call("eda.library_compare_revision", {"entry":entry,"target":target})
        assert comparison["changes"] and comparison["project_revision"] == updated["project_revision"]
        updated = variant_call("eda.library_use_revision", comparison["project_revision"],entry=entry,
                               target=target, review=comparison["review"])
        assert updated["error_code"] is None, updated
        successor = call("eda.library_capture_revision", {"component_id":can_id,
                         "spec":dict(entry["spec"],value="680uF")})["entry"]
        rows = call("eda.library_scan", {"entries":[entry, successor]})["rows"]
        assert next(r for r in rows if r["component_id"] == can_id)["successor"] == 1
        plan = dict(entries=[successor], edits=[dict(component_id=can_id,action=dict(kind="update",entry=0))])
        review = call("eda.library_preview_updates", {"plan":plan})
        assert review["changes"][0]["after"]["value"] == "680uF", review
        assert review["project_revision"] == updated["project_revision"]
        confirmed = dict(plan=plan, expected_revision=review["project_revision"], review=review["review"])
        altered = dict(plan, entries=[successor,entry])
        assert call("eda.library_apply_updates", dict(confirmed, plan=altered))["error_code"]
        assert call("eda.library_apply_updates", confirmed)["error_code"]
        confirmed["review"] = call("eda.library_preview_updates", {"plan":plan})["review"]
        assert call("eda.library_preview_updates", {"plan":dict(plan,edits=[])})["error_code"]
        assert call("eda.library_apply_updates", confirmed)["error_code"]
        confirmed["review"] = call("eda.library_preview_updates", {"plan":plan})["review"]
        updated = call("eda.library_apply_updates", confirmed)
        assert call("eda.library_apply_updates", confirmed)["error_code"]
        assert updated["error_code"] is None, updated
        assert "CAP-1" not in call("eda.active_bom", {})["csv"]
        replacement = call("eda.generic_preview", {"spec": mapped["proposal"]["spec"]})
        c1 = next(r for r in rows if "C1" in r["references"])
        action = dict(kind="replace", symbol_id=replacement["symbol"]["id"],
                      footprint_id=replacement["footprint"]["id"], value="10uF", pin_map={"1":"1","2":"2"})
        plan = dict(edits=[dict(component_id=c1["component_id"],action=action)])
        review = call("eda.library_preview_updates", {"plan":plan})
        assert review["changes"][0]["after"]["value"] == "10uF", review
        token = review["changes"][0]["function_approval"]
        assert token
        refused = variant_call("eda.library_apply_updates", review["project_revision"], plan=plan, review=review["review"])
        assert refused["error_code"], refused
        review = call("eda.library_preview_updates", {"plan":plan})
        assert review["changes"][0]["function_approval"] == token
        updated = variant_call("eda.library_apply_updates",review["project_revision"],plan=plan,review=review["review"],
                               function_approvals={c1["component_id"]:token})
        assert updated["error_code"] is None, updated
        trunk = dict(sheet_id=part["sheet_id"], vertices=[anchor, dict(anchor, y="80")],
                     entry=False, width_um=450)
        bus = variant_call("eda.schematic_set_bus", updated["project_revision"], **trunk)
        assert bus["error_code"] is None, bus
        bus_id = bus["result"]["changed_object_ids"][0]
        edited = variant_call("eda.schematic_set_bus", bus["project_revision"],
                              bus_id=bus_id, color=[20, 80, 120], **trunk)
        assert edited["error_code"] is None, edited
        label = variant_call("eda.schematic_place_net_label", edited["project_revision"],
                             position=anchor, sheet_id=part["sheet_id"], name="BUS[3..0]")
        assert label["error_code"] is None, label
        assert project_result["result"]["parameters"] == []
        params = "eda.project_set_parameters"
        rev = label["project_revision"]
        rows = [dict(name="Designer", value='  Å="Alex"  '), dict(name="Expr", value="")]
        args = dict(expected_revision=rev, parameters=rows)
        for invalid in (dict(args, extra=1), dict(args, expected_revision=dict(rev, extra=1)),
                        dict(args, parameters=[dict(rows[0], extra=1)]),
                        dict(args, parameters=[rows[0], dict(name="designer", value="")]),
                        dict(args, parameters=[dict(name="Long", value="β"*256)])):
            assert call(params, invalid)["error_code"]
        assert call("eda.project_get", {})["project_revision"] == rev
        update = call(params, args)
        assert not update["error_code"], update
        assert update["result"]["changed_document_ids"] == [project_id]
        assert call(params, args)["error_code"]
        assert call("eda.project_get", {})["result"]["parameters"] == rows
        saved = request("tools/call", {"name": "eda.project_save_all", "arguments": {}})["structuredContent"]
        assert saved["error_code"] is None, saved
        process.stdin.close()
        process.wait(timeout=10)
        assert process.returncode == 0, process.stderr.read()
        reopened = json.loads(subprocess.check_output(
            [process.args[0], "cli", str(project / "power_io.edaproj"), "project"], timeout=15))
        assert reopened["error_code"] is None
        assert reopened["project_revision"]["session_id"] != revision["session_id"]
        assert any(c["rule_id"] == "DRC_CLEARANCE" and c["value"] == "0.20"
                   for c in reopened["result"]["constraints"]), reopened
        population = reopened["result"]["variants"][variant]
        assert population["vary_paste"] and population["parts"][source]["not_fitted"]
        print(f"MCP stdio: {len(tools)} tools, mutation, stale rejection, save and reopen passed")

        # Run the same adapter against populated, routed copper. Start a new
        # reply queue after closing the previous stdio session.
        routed = pathlib.Path(temporary) / "routed"
        shutil.copytree(ROOT / "fixtures" / "catalog_power_io", routed,
                        ignore=shutil.ignore_patterns(".eda", "outputs"))
        process = subprocess.Popen(
            [process.args[0], "mcp", str(routed / "design.edaproj")],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            encoding="utf-8", bufsize=1)
        replies = queue.Queue()
        threading.Thread(target=read_replies, daemon=True).start()
        request("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                   clientInfo=dict(name="routing-smoke", version="1")))
        request("notifications/initialized", notification=True)
        project_state = call("eda.project_get", {})
        pcb_id = next(d["id"] for d in project_state["result"]["documents"] if d["kind"] == "pcb")

        def pcb():
            return call("eda.document_get", dict(document_id=pcb_id))["result"]

        rail = pcb()["tracks"][0]
        rev = project_state["project_revision"]

        def route_change(name, **fields):
            nonlocal rev
            response = call("eda.pcb_" + name, dict(expected_revision=rev, **fields))
            assert not response["error_code"], response
            rev = response["project_revision"]

        route_change("unwind_routes", picks=[dict(object_id=rail["id"], segment_index=0)],
                     both_directions=True)
        a, b = rail["vertices"]
        points = [a, dict(x=6000000, y=a["y"]), dict(x=6000000, y=9200000),
                  dict(x=11000000, y=9200000), dict(x=11000000, y=b["y"]), b]
        route_change("commit_route", net_id=rail["net_id"], layer=rail["layer"],
                     width=str(rail["width"]), width_unit="native", auto_neck=True,
                     vertices=[dict(x=str(p["x"]), y=str(p["y"]), unit="native") for p in points])
        track = pcb()["tracks"][-1]["id"]
        route_change("edit_routes", action="round", track_ids=[track], radius_um=500)
        assert sum(o.get("routed", False) for o in pcb()["board"]["primitives"]) == 4
        route_change("edit_routes", action="teardrops", track_ids=[track])
        assert pcb()["board"]["fixed_copper"][0]["kind"] == "teardrop"
        assert not call("eda.drc_run", {})["result"]
        # Direct placement requires an unrouted part.
        route_change("unroute_all")
        before = pcb()
        part = next(c for c in before["components"] if c["designator"] == "R1")
        placement = dict(action="place", id=part["id"], position=dict(x=10000000, y=3000000),
                         bottom=part["bottom"], push=False)
        rejected = call("eda.pcb_board_tools", dict(expected_revision=rev,
                        spec=dict(placement, rotation="37.0000000000000001")))
        assert rejected["error_code"], rejected
        assert call("eda.project_get", {})["project_revision"] == rev and pcb() == before
        route_change("board_tools", spec=dict(placement, rotation="-22.375001"))
        placed = next(c for c in pcb()["components"] if c["id"] == part["id"])
        assert placed == dict(part, position=placement["position"], rotation=337.624999), placed
        process.stdin.close()
        process.wait(timeout=10)
        assert process.returncode == 0, process.stderr.read()
        print("MCP routing and placement checks passed")

        # Empty local project. Checks using snapshots require the same
        # dependencies as calls that run directly inside the owner.
        empty = pathlib.Path(temporary) / "Filter"
        empty.mkdir()
        manifest = empty / "Filter.cfproj"
        manifest.write_text(
            '[project]\nformat_version = 1\nname = "Filter"\n'
            'id = "23d96890-2341-47c5-86d9-3b9a7263488b"\ndocument_revision = 0\n'
            '[extension.copperfold_membership]\nversion = 1\n'
            'absent = "Schematic,Pcb,SymbolLibrary,FootprintLibrary,OutputJob"\n',
            encoding="utf-8")
        bare_manifest = manifest.read_bytes()
        binary = process.args[0]
        process = subprocess.Popen(
            [binary, "mcp", str(manifest)], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8", bufsize=1)
        replies = queue.Queue()
        threading.Thread(target=read_replies, daemon=True).start()
        request("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                   clientInfo=dict(name="membership-smoke", version="1")))
        request("notifications/initialized", notification=True)
        assert "eda.document_add" in names
        project = call("eda.project_get", {})
        assert not project["result"]["documents"]
        rev = project["project_revision"]
        for tool in ["erc_run", "drc_review", "eco_propose", "simulation_parts",
                     "outputs_get", "mechanical_report", "documentation_get",
                     "signal_report", "active_bom", "copper_report"]:
            reply = call("eda." + tool, {})
            assert reply.get("error_code"), (tool, reply)
        pdf = empty / "empty.pdf"
        reply = call("eda.documentation_pdf", dict(expected_revision=rev,
                     source="pcb", destination=str(pdf)))
        assert reply.get("error_code") and not pdf.exists()
        cli = [binary, "cli", str(manifest)]

        def failed_cli(*arguments):
            result = subprocess.run(cli + list(arguments), capture_output=True, timeout=15)
            reply = json.loads(result.stdout)
            assert result.returncode != 0 and reply["error_code"], (arguments, reply)
            return reply

        for action in ("erc", "drc", "eco"):
            assert failed_cli(action)["error_code"] == "MissingDocument"
        output = empty / "outputs"
        failure = failed_cli("export", str(output))
        assert failure["error_code"] == "MissingDocument"
        assert "Add an Output Job File" in failure["error_message"] and not output.exists()
        args = dict(expected_revision=rev, kind="schematic", name="Filter.RevA.EdASch")
        addition = call("eda.document_add", args)
        assert not addition["error_code"], addition
        assert call("eda.document_add", args)["error_code"] == "StaleRevision"
        assert not call("eda.erc_run", {})["error_code"]
        assert call("eda.drc_run", {})["error_code"]
        assert not call("eda.document_save", dict(document_id=addition["result"]["id"]))["error_code"]
        process.stdin.close()
        process.wait(timeout=10)
        assert process.returncode == 0, process.stderr.read()
        assert failed_cli("drc")["error_code"] == "MissingDocument"
        assert not json.loads(subprocess.check_output(cli + ["erc"]))["error_code"]
        original = manifest.read_bytes()
        for alias in ("Filter.RevA", "Filter.RevA.CfSch"):
            assert failed_cli("add-document", "schematic", alias)["error_code"] == "AddFailed"
            assert manifest.read_bytes() == original
        assert not (empty / "Filter.RevA.cfsch").exists()
        assert not json.loads(subprocess.check_output(cli + ["add-document", "pcb", "Filter"]))["error_code"]
        docs = json.loads(subprocess.check_output(cli + ["project"]))["result"]["documents"]
        assert {d["path"] for d in docs} == {"Filter.RevA.EdASch", "Filter.cfpcb", "symbols.cfschlib", "footprints.cfpcblib"}
        assert {d["kind"] for d in docs} == {"schematic", "pcb", "symbol_library", "footprint_library"}
        assert not json.loads(subprocess.check_output(cli + ["eco"]))["error_code"]
        assert not json.loads(subprocess.check_output(cli + ["add-document", "output_job", "Fabrication"]))["error_code"]
        output.mkdir()
        (output / "protected.txt").write_text("occupied")
        assert failed_cli("export", str(output))["error_code"] == "OutputFailed"
        assert (output / "protected.txt").read_text() == "occupied"
        # An unrouted Power IO board after ECO has real DRC findings.
        findings = pathlib.Path(temporary) / "findings"
        shutil.copytree(ROOT / "fixtures" / "power_io", findings,
                        ignore=shutil.ignore_patterns(".eda", "outputs"))
        power_cli = [binary, "cli", str(findings / "power_io.edaproj")]
        subprocess.check_output(power_cli + ["apply-eco"], timeout=15)
        drc = json.loads(subprocess.check_output(power_cli + ["drc"], timeout=15))
        assert not drc["error_code"] and drc["result"]
        # An explicit ActiveBOM on a bare project exposes its settings, but
        # cannot provide a procurement CSV without a schematic.
        bare = pathlib.Path(temporary) / "bare-bom"
        bare.mkdir()
        manifest = bare / "Filter.edaproj"
        manifest.write_bytes(bare_manifest)
        process = subprocess.Popen(
            [binary, "mcp", str(manifest)], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8", bufsize=1)
        replies = queue.Queue()
        threading.Thread(target=read_replies, daemon=True).start()
        request("initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                   clientInfo=dict(name="bare-bom-smoke", version="1")))
        request("notifications/initialized", notification=True)
        rev = call("eda.project_get", {})["project_revision"]
        addition = call("eda.document_add", dict(expected_revision=rev, kind="active_bom", name="Order"))
        assert not addition["error_code"], addition
        review = call("eda.active_bom", {})
        assert review["document"]["id"] == addition["result"]["id"]
        assert review["document"]["settings"]["quantity"] == review["boards"] == 1
        assert review["lines"] == [] and review["csv"] is None and "schematic" in review["error"]
        process.stdin.close()
        process.wait(timeout=10)
        assert process.returncode == 0, process.stderr.read()
        print("MCP and CLI document dependencies, addition, stale rejection and reopen passed")


if __name__ == "__main__":
    main()

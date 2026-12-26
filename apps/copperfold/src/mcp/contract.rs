//! Closed inputs for the first-release tools. Later tools with open, independently
//! versioned payloads retain their own adapters.
use super::{Id, Map, Value, coordinate_schema, definitions, json, revision_schema};

const CLOSED: &[&str] = &[
    "eda.generic_search",
    "eda.generic_preview",
    "eda.datasheet_dimensions",
    "eda.schematic_put_generic",
    "eda.schematic_set_symbol_mode",
    // R02
    "eda.project_open",
    "eda.project_get",
    "eda.document_status",
    "eda.document_get",
    "eda.local_versions",
    "eda.restore_local_version",
    "eda.project_save_all",
    "eda.document_save",
    // R03
    "eda.object_get",
    "eda.filter_objects",
    "eda.object_find",
    // R04
    "eda.library_search",
    "eda.library_preview",
    "eda.library_import",
    "eda.library_update_units",
    // R05
    "eda.arrange_components",
    "eda.schematic_annotate",
    "eda.schematic_set_component_values",
    "eda.schematic_set_part_options",
    "eda.schematic_pack_components",
    "eda.schematic_swap_package_units",
    "eda.schematic_set_component_unit",
    "eda.schematic_add_component",
    "eda.schematic_set_component",
    "eda.schematic_transform_component",
    "eda.schematic_reposition_selection",
    "eda.schematic_copy_selection",
    "eda.schematic_paste_selection",
    "eda.schematic_move_component",
    "eda.schematic_delete_component",
    // R06
    "eda.schematic_move_junction",
    "eda.schematic_delete_junction",
    "eda.schematic_break_wire",
    "eda.schematic_set_page",
    "eda.schematic_set_grid",
    "eda.schematic_place_wire",
    "eda.schematic_set_wire_vertices",
    "eda.schematic_move_wire_segment",
    "eda.schematic_delete_wire_segments",
    "eda.schematic_delete_wire",
    "eda.schematic_place_junction",
    "eda.schematic_set_net_label",
    "eda.schematic_delete_net_label",
    "eda.schematic_place_net_label",
    // R07
    "eda.schematic_add_child_sheet",
    "eda.schematic_set_sheet_geometry",
    "eda.schematic_refactor_to_sheet",
    "eda.schematic_transfer_to_sheet",
    "eda.schematic_place_sheet_terminal",
    "eda.schematic_edit_sheet_terminal",
    "eda.schematic_synchronize_sheet_terminals",
    // R08
    "eda.project_set_erc_mode",
    "eda.constraints_remove",
    "eda.constraints_set",
    "eda.erc_run",
    // R09
    "eda.pcb_stage_gate_swap",
    "eda.pcb_resolve_gate_swap",
    "eda.eco_propose",
    "eda.eco_validate",
    "eda.eco_execute",
    // R10
    "eda.pcb_set_pad_expansions",
    "eda.pcb_set_designator_stroke",
    "eda.pcb_set_designator_style",
    "eda.pcb_set_mounting_hole",
    "eda.pcb_remove_mounting_hole",
    "eda.pcb_move_board_edge",
    "eda.pcb_set_board_outline",
    "eda.pcb_move_board",
    "eda.pcb_drag_component",
    "eda.pcb_move_component",
    // R11
    "eda.pcb_set_via_tenting",
    "eda.pcb_set_via_dimensions",
    "eda.pcb_set_via_drills",
    "eda.pcb_unroute_connection",
    "eda.pcb_unroute_net",
    "eda.pcb_delete_routed_copper",
    "eda.pcb_set_track_widths",
    "eda.pcb_deform_route_corner",
    "eda.pcb_drag_route_junction",
    "eda.pcb_drag_via",
    "eda.pcb_slide_track_segment",
    "eda.pcb_gloss_tracks",
    "eda.pcb_commit_route",
    "eda.pcb_commit_route_with_vias",
    // R12
    "eda.pcb_set_pad_probe_access",
    "eda.set_probe_style",
    "eda.set_probe_usage",
    "eda.pcb_set_testpoint",
    "eda.pcb_manage_testpoints",
    "eda.testpoint_report",
    "eda.operation_status",
    "eda.drc_run",
    // R13
    "eda.variant_create",
    "eda.variant_edit",
    "eda.variant_set_paste",
    "eda.variant_delete",
    "eda.variant_set_components",
    "eda.outputs_set_variant",
    "eda.outputs_set_fabrication",
    "eda.outputs_set_assembly",
    "eda.outputs_set",
    "eda.outputs_generate",
    // R14
    "eda.history_actions",
    "eda.history_undo",
    "eda.history_redo",
    "eda.history_redo_tip",
    "eda.history_get",
];

pub(super) fn complete(tool: &str, p: &mut Map<String, Value>) -> bool {
    if !CLOSED.contains(&tool)
        && !matches!(
            tool,
            "eda.pcb_review_copper_text"
                | "eda.pcb_copper_text"
                | "eda.pcb_edit_primitive"
                | "eda.drc_set_waiver"
                | "eda.pcb_unroute_room"
        )
    {
        return false;
    }
    if tool == "eda.drc_set_waiver" {
        p.insert("author".into(),json!({"type":"string","description":"Optional local author, one line up to 512 bytes. Never inferred. Omit when revoking."}));
    }
    let id = json!({"type":"string","format":"uuid"});
    let ids = json!({"type":"array","items":id});
    let uint = json!({"type":"integer","minimum":0});
    let text = json!({"type":"string"});
    let flag = json!({"type":"boolean"});
    let obj = json!({"type":"object"});
    let objects = json!({"type":"array","items":obj});
    let opt = json!({"type":["object","null"]});
    let rgb = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"integer","minimum":0,"maximum":255}});
    let point = json!({"type":["object","null"],"required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}});
    for (k, v) in p.iter_mut() {
        match k.as_str() {
            "expected_revision" => *v = revision_schema(),
            "position" | "origin" | "offset" | "hug_at" | "size"
                if tool != "eda.library_search" =>
            {
                *v = coordinate_schema("Decimal position or displacement")
            }
            "rotation" if tool != "eda.pcb_move_component" => v["enum"] = json!([0, 90, 180, 270]),
            "vertices" if tool == "eda.pcb_set_board_outline" => {
                *v = json!({"type":"array","minItems":3,"items":coordinate_schema("Board vertex")})
            }
            "unit" if tool == "eda.constraints_set" => v["enum"] = json!(["mil", "millimeter"]),
            "scope_id" if tool == "eda.constraints_set" => {
                v["format"] = json!("uuid");
                v["description"] = json!(
                    "Use constraints_get.project_id for project, or a key from constraints_get.pcb_nets for net."
                );
            }
            "unit" | "width_unit" => v["enum"] = json!(["mil", "millimeter", "native"]),
            "mode" if tool == "eda.schematic_set_symbol_mode" => {
                v["enum"] = json!(["inherit", "ansi", "iec"])
            }
            "spec"
                if matches!(
                    tool,
                    "eda.schematic_put_generic"
                        | "eda.generic_preview"
                        | "eda.datasheet_dimensions"
                ) =>
            {
                v["properties"] = json!({
                    "mode":{"enum":["inherit","ansi","iec"]},"family":text,"package":text,"value":text,
                    "physical":opt,"arrays":objects,"ratings":obj
                });
                if tool == "eda.datasheet_dimensions" {
                    v["required"] = json!(["family", "package", "value", "physical"]);
                    v["properties"]["physical"] = obj.clone();
                }
            }
            "mode" => v["enum"] = json!(["inherit", "no_report", "warning", "error", "fatal"]),
            "scope_kind" => v["enum"] = json!(["project", "net"]),
            "objects" => *v = ids.clone(),
            "gerber_layers" => v["items"] = text.clone(),
            "edge_index" | "segment_index" | "vertex_index" => v["minimum"] = json!(0),
            "target" if tool == "eda.schematic_put_generic" => {
                *v = json!({"type":"object","oneOf":[
                {"required":["action","sheet_id","position","designator"],"properties":{
                  "action":{"const":"place"},"sheet_id":id,"position":coordinate_schema("Placement"),
                  "designator":text,"rotation":{"enum":[0,90,180,270]},"mirrored":flag,
                  "cut_wire":{"type":["string","null"],"format":"uuid"}}},
                {"required":["action","component_id"],"properties":{
                  "action":{"const":"edit"},"component_id":id,"reselected_order":flag}}]});
            }
            "target" if tool == "eda.schematic_move_wire_segment" => {}
            "first" | "second" | "parent" | "child" | "target" | "terminal" | "object"
            | "owner" | "copy_from" | "cut_wire" => v["format"] = json!("uuid"),
            "source" if tool.starts_with("eda.schematic_") => v["format"] = json!("uuid"),
            "rule_id" => {}
            key if key.ends_with("_id") => v["format"] = json!("uuid"),
            key if key.ends_with("_ids") => v["items"] = id.clone(),
            _ => {}
        }
    }
    match tool {
        "eda.schematic_add_component" => {
            p.insert("catalog_part".into(), id);
        }
        "eda.schematic_move_component" => {
            p.insert(
                "snap_grid_native".into(),
                json!({"type":"integer","minimum":1}),
            );
        }
        "eda.schematic_set_page" => {
            let mut color = rgb;
            color["type"] = json!(["array", "null"]);
            p["page"]["properties"]["appearance"] = json!({"type":"object","properties":{"hide_border":flag,"paper":color,"ink":color,"font_percent":{"type":["integer","null"],"minimum":50,"maximum":150}}});
        }
        "eda.arrange_components" => {
            let fields = &mut p["arrangement"]["properties"];
            fields["document_id"] = id;
            fields["component_ids"] = ids;
            fields["reference"]["format"] = json!("uuid");
        }
        "eda.schematic_set_part_options" => {
            let checked = json!({"type":"object","required":["base","functions"],"properties":{"base":flag,"functions":{"type":"array","items":text}}});
            let display = json!({"oneOf":[{"type":"null"},{"type":"object","required":["literal"],"properties":{"literal":text}},{"type":"object","required":["checked"],"properties":{"checked":checked}}]});
            let assignment = json!({"type":"object","properties":{"active":{"type":["string","null"]},"display":display,
                "show_number":{"type":["boolean","null"]},"show_name":{"type":["boolean","null"]},"unresolved":{"type":["string","null"]}}});
            p["options"] = json!({"type":"object","properties":{
                "class_name":text,"pin_assignments":{"type":"object","additionalProperties":assignment},
                "locked":flag,"lock_part":flag,"lock_designator":flag,"lock_value":flag,"matching_id":text,
                "hide_designator":flag,"hide_value":flag,"hide_comment":flag,"exclude_from_bom":flag,"exclude_from_pos_files":flag,"reconcile_assembly":flag,"dnp":flag,"exclude_from_sim":flag,"schematic_only":flag,
                "comment":{"type":["string","null"]},"library_revision":{"type":["object","null"],"required":["family_id","number","digest"],"properties":{"family_id":id,"number":uint,"digest":text}},
                "swap_groups":{"type":["object","null"],"properties":{"part":text,"pins":obj}},
                "symbol_mode":{"enum":["inherit","ansi","iec"]},
                "generic":{"type":["object","null"],"properties":{"reviewed":flag,"tolerance_ppm":uint,"power_mw":uint,"voltage_mv":uint,"current_ma":uint,"tempco_ppm":uint,"construction":text,"manufacturer":text,"mpn":text,"supplier":text,"order_code":text}},
                "local_colors":{"type":["object","null"],"required":["fill","lines","pins"],"properties":{"fill":rgb,"lines":rgb,"pins":rgb}},
                "designator_offset":point,"value_offset":point,"mechanical":opt,
                "no_connect":{"type":"array","items":text},"catalog_part":{"type":["string","null"],"format":"uuid"}
            }});
        }
        "eda.schematic_paste_selection" => {
            let mut corner = point;
            corner["type"] = json!("object");
            let masks = json!({"type":"array","items":{"type":"object",
                "required":["id","sheet_id","start","end","width_um","border","fill","collapsed","locked"],
                "properties":{"id":id,"sheet_id":id,"start":corner,"end":corner,
                    "width_um":{"type":"integer","minimum":10,"maximum":5000},
                    "border":rgb,"fill":rgb,"collapsed":flag,"locked":flag}
            }});
            p["block"] = json!({"type":"object","description":"Block returned by schematic_copy_selection","required":["components","wires","junctions","labels","bindings"],"properties":{"project_id":id,"dependencies":obj,"components":objects,"wires":objects,"directives":objects,"masks":masks,"buses":objects,"junctions":objects,"labels":objects,"bindings":objects}})
        }
        "eda.library_update_units" => {
            let mut position = point.clone();
            position["type"] = json!("object");
            let pin = json!({"type":"object","required":["id","number","name","electrical_type","position","required"],"properties":{
                "id":id,"number":text,"name":text,"electrical_type":{"enum":["bidirectional","input","output","passive","power_input","power_output","no_connect","open_collector","open_emitter","tri_state","free","unspecified"]},
                "position":position,"lead":point,"required":flag,"additional_pad_numbers":{"type":"array","items":text},"shared":flag,"hidden_net":{"type":["string","null"]},"hidden":flag,
                "inversion":{"type":["object","null"],"required":["center","radius"],"properties":{"center":position,"radius":uint}}
            }});
            p["units"]["items"] = json!({"type":"object","description":"Symbol from the symbol library","required":["id","name","pins"],"properties":{
                "id":id,"name":text,"display":obj,"pins":{"type":"array","items":pin},"import":opt,"artwork":objects,"annotations":objects,"pin_name_offset":{"type":["integer","null"]},"view":opt,
                "unit":{"type":["object","null"],"required":["style","family","number"],"properties":{"style":uint,"family":id,"number":uint,"locked_by_default":flag}}
            }})
        }
        "eda.variant_set_components" => {
            p["change"]["oneOf"][1]["properties"]["alternate"]["properties"] =
                json!({"design":id,"manufacturer":text,"mpn":text,"source":text})
        }
        "eda.eco_execute" | "eda.eco_validate" => {
            let row = json!({"type":"object","required":["id","enabled","valid","dependencies","operation"],"properties":{"id":id,"enabled":flag,"valid":flag,"reason":{"type":["string","null"]},"dependencies":ids,"operation":{"type":"object","required":["kind"],"properties":{"kind":text,"data":obj}}}});
            p["proposal"] = json!({"type":"object","description":"Current response from eda.eco_propose","required":["id","project_revision","schematic_revision","symbol_revision","footprint_revision","constraint_revision","pcb_revision","rows"],"properties":{
                "id":id,"project_revision":revision_schema(),"schematic_revision":uint,"symbol_revision":uint,"footprint_revision":uint,"constraint_revision":uint,"pcb_revision":uint,
                "unavailable":{"type":["string","null"]},"net_matches":{"type":"array","items":{"type":"array","minItems":2,"maxItems":2,"items":id}},
                "rows":{"type":"array","items":row}
            }});
        }
        _ => {}
    }
    for v in p.values_mut() {
        close(v)
    }
    true
}

fn close(schema: &mut Value) {
    if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        for child in props.values_mut() {
            close(child)
        }
        schema["additionalProperties"] = json!(false);
    }
    if let Some(item) = schema
        .get_mut("additionalProperties")
        .filter(|item| item.is_object())
    {
        close(item);
    }
    if let Some(items) = schema.get_mut("items") {
        close(items)
    }
    if let Some(options) = schema.get_mut("oneOf").and_then(Value::as_array_mut) {
        for option in options {
            close(option)
        }
    }
}

pub(super) fn validate(name: &str, args: &Map<String, Value>) -> Result<(), String> {
    if !CLOSED.contains(&name)
        && !matches!(
            name,
            "eda.pcb_review_copper_text"
                | "eda.pcb_copper_text"
                | "eda.pcb_edit_primitive"
                | "eda.drc_set_waiver"
                | "eda.pcb_unroute_room"
        )
    {
        return Ok(());
    }
    static TOOLS: std::sync::OnceLock<Vec<rmcp::model::Tool>> = std::sync::OnceLock::new();
    let tool = TOOLS
        .get_or_init(definitions)
        .iter()
        .find(|t| t.name == name)
        .ok_or("Missing definition")?;
    object(&tool.input_schema, args)
}

pub(super) fn object(spec: &Map<String, Value>, args: &Map<String, Value>) -> Result<(), String> {
    if let Some(required) = spec.get("required").and_then(Value::as_array) {
        for field in required {
            if !args.contains_key(field.as_str().unwrap()) {
                return Err(format!("Missing {field}"));
            }
        }
    }
    if let Some(rule) = spec.get("additionalProperties").filter(|v| v.is_object()) {
        for (key, value) in args {
            check(rule, value).map_err(|e| format!("{key}: {e}"))?;
        }
    }
    if let Some(props) = spec.get("properties") {
        for (name, value) in args {
            let rule = props
                .get(name)
                .ok_or_else(|| format!("Unknown argument {name}"))?;
            check(rule, value).map_err(|e| format!("{name}: {e}"))?;
        }
    }
    Ok(())
}

// Check the structural vocabulary used above before serde can interpret a
// positional array as a struct, ignore an unknown field or default an option.
// Command deserialization and the engine enforce domain-specific constraints.
fn check(rule: &Value, value: &Value) -> Result<(), String> {
    let ty = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::String(_) => "string",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::Object(_) => "object",
        Value::Array(_) => "array",
    };
    if let Some(types) = rule.get("type")
        && types != ty
        && !(ty == "integer" && types == "number")
        && !types.as_array().is_some_and(|a| a.iter().any(|t| t == ty))
    {
        return Err(format!("Expected {types}"));
    }
    if rule.get("const").is_some_and(|v| v != value)
        || rule["enum"]
            .as_array()
            .is_some_and(|values| !values.contains(value))
        || rule["oneOf"]
            .as_array()
            .is_some_and(|choices| choices.iter().filter(|c| check(c, value).is_ok()).count() != 1)
    {
        return Err("Invalid choice".into());
    }
    if let Some(o) = value.as_object() {
        object(rule.as_object().unwrap(), o)?
    }
    if let Some(s) = value.as_str()
        && rule["format"] == "uuid"
        && (s.len() != 36 || s.parse::<Id>().is_err())
    {
        return Err("Expected UUID".into());
    }
    if let Some(s) = value.as_str()
        && rule["format"] == "decimal-degrees"
    {
        eda_model::Angle::parse_micro(s)?;
    }
    if let Some(a) = value.as_array() {
        if (a.len() as u64) < rule["minItems"].as_u64().unwrap_or(0)
            || (a.len() as u64) > rule["maxItems"].as_u64().unwrap_or(u64::MAX)
        {
            return Err("Invalid item count".into());
        }
        if let Some(item) = rule.get("items") {
            for (i, v) in a.iter().enumerate() {
                let item = item
                    .as_array()
                    .and_then(|tuple| tuple.get(i))
                    .unwrap_or(item);
                check(item, v).map_err(|e| format!("item {i}: {e}"))?;
            }
        }
    }
    if rule["type"] == "number" && rule["multipleOf"] == 0.000001 {
        eda_model::Angle::exact(value.as_f64().ok_or("Expected numeric rotation")?)
            .map_err(str::to_string)?;
    } else if value.is_number()
        && (rule["minimum"]
            .as_u64()
            .is_some_and(|min| value.as_u64().is_none_or(|n| n < min))
            || rule["maximum"]
                .as_u64()
                .is_some_and(|max| value.as_u64().is_none_or(|n| n > max)))
    {
        return Err("Out of range".into());
    }
    Ok(())
}

#[test]
fn first_release_inputs_are_closed_and_guarded() {
    let tools = definitions();
    assert_eq!(
        CLOSED
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        112
    );
    assert!(validate("eda.operation_status", &Map::new()).is_ok());
    assert!(
        validate(
            "eda.operation_status",
            json!({"path":"other"}).as_object().unwrap()
        )
        .is_err()
    );
    for name in CLOSED {
        let tool = tools.iter().find(|t| t.name == *name).unwrap();
        let input = &tool.input_schema;
        assert_eq!(input["additionalProperties"], false, "{name}");
        for field in input["required"].as_array().unwrap() {
            assert!(
                input["properties"].get(field.as_str().unwrap()).is_some(),
                "{name}: {field}"
            );
        }
        if let Some(guard) = input["properties"].get("expected_revision") {
            assert_eq!(guard, &revision_schema(), "{name}");
        }
    }
    let id = Id::new_v4();
    let rev = json!({"session_id":id,"sequence":1});
    for invalid in [
        json!({"show_nam":true}),
        json!({"display":{"checked":{"base":true,"functions":"A"}}}),
        json!([]),
    ] {
        let args = json!({"expected_revision":rev,"component_id":id,"options":{"pin_assignments":{"1":invalid}}});
        assert!(validate("eda.schematic_set_part_options", args.as_object().unwrap()).is_err());
    }
    for (value, valid) in [
        (json!(true), true),
        (json!(0), false),
        (json!("false"), false),
    ] {
        let args = json!({"expected_revision":rev,"component_id":id,"options":{"exclude_from_pos_files":value,"reconcile_assembly":false}});
        assert_eq!(
            validate("eda.schematic_set_part_options", args.as_object().unwrap()).is_ok(),
            valid
        );
    }
    let name = "eda.schematic_set_symbol_mode";
    for mode in ["inherit", "ansi", "iec"] {
        let mut args = json!({"component_id":id,"expected_revision":rev,"mode":mode});
        assert!(validate(name, args.as_object().unwrap()).is_ok());
        args["extra"] = json!(false);
        assert!(validate(name, args.as_object().unwrap()).is_err());
    }
    assert!(
        validate(
            name,
            json!({"component_id":id,"expected_revision":rev,"mode":"warning"})
                .as_object()
                .unwrap()
        )
        .is_err()
    );
    let span = json!({"wire":id,"edge":0,"a":{"x":0,"y":0},"b":{"x":1,"y":2}});
    let batch = |other: Value| {
        validate(
            "eda.schematic_delete_wire_segments",
            json!({"expected_revision":rev,"segments":[span,other]})
                .as_object()
                .unwrap(),
        )
    };
    assert!(batch(span.clone()).is_ok());
    let mut bad = span.clone();
    bad["a"]["unit"] = json!("mil");
    assert!(batch(bad).is_err());
    let mut bad = span.clone();
    bad["b"] = json!([1, 2]);
    assert!(batch(bad).is_err());
    for (name, arg) in [
        ("eda.project_open", json!({"path":"other.edaproj"})),
        ("eda.project_save_all", json!({"revision":rev})),
        (
            "eda.document_save",
            json!({"document_id":id,"project_id":id}),
        ),
        ("eda.object_find", json!({"document_id":id,"cursor":0})),
        ("eda.object_find", json!({"document_id":id,"limit":501})),
        (
            "eda.schematic_move_component",
            json!({"component_id":id,"rotation":0,"expected_revision":rev,"position":{"x":"0","y":"1","unit":"native","z":"1"}}),
        ),
        (
            "eda.schematic_set_component",
            json!({"component_id":id,"value":"x","expected_revision":{"session_id":id,"sequence":1,"extra":true}}),
        ),
        (
            "eda.schematic_set_part_options",
            json!({"component_id":id,"expected_revision":rev,"options":{"look_part":true}}),
        ),
        (
            "eda.pcb_set_track_widths",
            json!({"expected_revision":rev,"track_ids":[id,null],"width":"8","unit":"mil"}),
        ),
    ] {
        assert!(validate(name, arg.as_object().unwrap()).is_err(), "{name}")
    }
}

#[test]
fn dimension_schema_checks_reference_objects_and_precision() {
    let id = Id::new_v4();
    let mut args = json!({"expected_revision":{"session_id":id,"sequence":1},"item":{"kind":"dimension","face":"mechanical","width":5,"height":40,"points":[{"x":1,"y":0},{"x":9,"y":0},{"x":5,"y":5}],"axis":"aligned","units":"mil","precision":3,"references":[{"owner":id,"feature":0},null]}});
    let check = |v: &Value| validate("eda.pcb_edit_primitive", v.as_object().unwrap());
    assert!(check(&args).is_ok());
    args["item"]["precision"] = json!(7);
    assert!(check(&args).is_err());
    args["item"]["precision"] = json!(0);
    args["item"]["references"][0] = json!([id, 0]);
    assert!(check(&args).is_err());
}

#[test]
fn requirements_set_advertises_and_accepts_only_decimal_units() {
    let id = Id::new_v4();
    for (unit, valid) in [("mil", true), ("millimeter", true), ("native", false)] {
        let args = json!({"expected_revision":{"session_id":id,"sequence":1},
            "scope_kind":"net","scope_id":id,"rule_id":"TRACK_WIDTH_PREFERRED",
            "value":"0.4","unit":unit});
        assert_eq!(
            validate("eda.constraints_set", args.as_object().unwrap()).is_ok(),
            valid
        );
    }
}

#[test]
fn room_unroute_requires_revision_and_explicit_boundary_choice() {
    let mut args = json!({"room_name":"Input","include_crossing":false,"expected_revision":{"session_id":Id::new_v4(),"sequence":3}});
    let valid =
        |value: &Value| validate("eda.pcb_unroute_room", value.as_object().unwrap()).is_ok();
    assert!(valid(&args));
    args["include_locked"] = json!(true);
    assert!(valid(&args));
    for field in ["expected_revision", "include_crossing", "room_name"] {
        let mut missing = args.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(!valid(&missing));
    }
    args["include_crossing"] = json!("no");
    assert!(!valid(&args));
}

#[test]
fn precise_placement_schema_keeps_integer_calls_and_rejects_extra_fields() {
    let id = Id::new_v4();
    let mut a = json!({"expected_revision":{"session_id":id,"sequence":0},"position":{"x":"12","y":"20","unit":"native"},"component_id":id,"bottom":true,"rotation":37});
    let valid = |a: &Value| validate("eda.pcb_move_component", a.as_object().unwrap()).is_ok();
    for val in [
        json!(37),
        json!(-0.000001),
        json!(22.375001),
        json!(360),
        json!("-22.375001"),
    ] {
        a["rotation"] = val;
        assert!(valid(&a), "{a}")
    }
    for val in [
        json!(360.001),
        json!(-361),
        json!("1e-500"),
        json!("37.0000000000000001"),
        json!("-360.000000000000001"),
        json!("NaN"),
        json!(20.0000001),
    ] {
        a["rotation"] = val;
        assert!(!valid(&a))
    }
    let mut spec = json!({"spec":{"action":"transform", "rotation":"-22.375001"}});
    super::placement_rotation("eda.pcb_board_tools", spec.as_object_mut().unwrap()).unwrap();
    assert_eq!(spec["spec"]["rotation"], json!(337.624999));
    a["rotation"] = json!(0);
    a["angle"] = json!(1);
    assert!(!valid(&a));
}

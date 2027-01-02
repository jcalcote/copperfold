mod assist;
mod contract;
mod documentation;
mod strict;
use anyhow::Result;
use eda_engine::{Command, eco::EcoProposal};
use eda_model::{Id, ProjectRevision, Unit};
use eda_session::host::Host;
use eda_session::ipc::{Client, Operation, Response};
use eda_session::owner::{OwnerError, SessionMode};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, InitializeResult,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, Tool,
};
use rmcp::service::{RequestContext, RoleServer, ServiceExt};
use rmcp::{ErrorData as McpError, ServerHandler};
use serde_json::{Map, Value, json};
use std::path::Path;

struct RoutingSession {
    id: Id,
    job: eda_engine::planning::Job,
    requires_review: bool,
}
struct UpdateReview {
    token: Id,
    revision: ProjectRevision,
    plan: Value,
}
#[derive(Clone)]
struct EdaMcp {
    client: Client,
    assist: std::sync::Arc<std::sync::Mutex<assist::Session>>,
    update_review: std::sync::Arc<std::sync::Mutex<Option<UpdateReview>>>,
    routing: std::sync::Arc<std::sync::Mutex<Option<RoutingSession>>>,
}

fn coordinate_schema(description: &str) -> Value {
    json!({
        "type": "object",
        "description": description,
        "required": ["x", "y", "unit"],
        "properties": {
            "x": {"type": "string"},
            "y": {"type": "string"},
            "unit": {"type": "string", "enum": [Unit::Millimeter, Unit::Mil, Unit::Native]}
        }
    })
}

fn placement_rotation_schema(description: &str) -> Value {
    json!({"description":description,"oneOf":[
        {"type":"number","minimum":-360,"maximum":360,"multipleOf":0.000001},
        {"type":"string","format":"decimal-degrees","description":"Exact decimal degrees from -360 to 360 in whole microdegrees"}
    ]})
}

// rmcp has already decoded JSON numbers. Preserve an exact text alternative
// for clients that need validation before any decimal-to-binary conversion.
fn placement_rotation(name: &str, args: &mut Map<String, Value>) -> Result<(), String> {
    let value = match name {
        "eda.pcb_move_component" => args.get_mut("rotation"),
        "eda.pcb_board_tools" => args
            .get_mut("spec")
            .and_then(|spec| spec.get_mut("rotation")),
        _ => None,
    };
    if let Some(value) = value
        && let Some(text) = value.as_str()
    {
        *value = json!(eda_model::Angle::from_micro(eda_model::Angle::parse_micro(
            text
        )?));
    }
    Ok(())
}

fn revision_schema() -> Value {
    json!({"type":"object","required":["session_id","sequence"],"additionalProperties":false,"properties":{"session_id":{"type":"string","format":"uuid"},"sequence":{"type":"integer","minimum":0}}})
}

fn schema(tool: &str, required: &[&str]) -> Map<String, Value> {
    if matches!(tool, "eda.document_save" | "eda.project_save_all") {
        let mut schema = json!({"type":"object","required":required,"additionalProperties":false,"properties":{"expected_revision":revision_schema()}});
        if tool == "eda.document_save" {
            schema["properties"]["document_id"] = json!({"type":"string","format":"uuid"});
        }
        return schema.as_object().unwrap().clone();
    }
    if tool == "eda.project_set_parameters" {
        let field = json!({"type":"string","maxLength":255,"pattern":r"^[^\x00-\x1F\x7F-\x9F]*$"});
        let mut name = field.clone();
        name["minLength"] = json!(1);
        return json!({"type":"object","required":required,"additionalProperties":false,"properties":{
            "expected_revision":revision_schema(),
            "parameters":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["name","value"],"properties":{"name":name,"value":field}}}
        }}).as_object().unwrap().clone();
    }
    let mut properties = Map::new();
    for name in required {
        let kind = match *name {
            "directive" | "spec" | "options" | "transform" | "block" | "page" | "origin"
            | "offset" | "setup" | "fit" | "expected_revision" | "position" | "proposal" => {
                "object"
            }
            "edits" | "polygons" | "units" | "object_ids" | "via_ids" | "track_ids"
            | "component_ids" | "vertices" | "enabled_row_ids" | "gerber_layers" | "legs" => {
                "array"
            }
            "snap_grid_native" | "edge_index" | "half_gap_native" | "width_native"
            | "height_native" | "vertex_index" | "segment_index" | "rotation" | "limit" => {
                "integer"
            }
            "strict_matching" | "visible_grid" | "mirrored" | "reset_designators"
            | "keep_connections" | "reset_duplicates" | "enabled" | "bottom" | "drill_enabled"
            | "drc_enabled" | "include_crossing" => "boolean",
            _ => "string",
        };
        properties.insert((*name).into(), json!({"type": kind}));
    }
    if tool == "eda.document_add" {
        properties.insert(
            "kind".into(),
            json!({"enum":["schematic","pcb","output_job","active_bom"]}),
        );
    }
    let layer = json!({"type":"string","pattern":"^(top_copper|bottom_copper|inner_([1-9]|[1-5][0-9]|6[0-2]))$"});
    if tool == "eda.pcb_unwind_routes" {
        properties.insert("both_directions".into(), json!({"type":"boolean"}));
        properties.insert("picks".into(),json!({"type":"array","minItems":1,"uniqueItems":true,"items":{"type":"object","required":["object_id","segment_index"],"properties":{"object_id":{"type":"string","format":"uuid"},"segment_index":{"type":"integer","minimum":0}}}}));
    }
    if tool == "eda.pcb_edit_routes" {
        properties.insert("action".into(),json!({"type":"string","enum":["gloss","retrace","round","unroute_segment","teardrops","remove_teardrops"]}));
        properties.insert("track_ids".into(),json!({"type":"array","minItems":1,"uniqueItems":true,"items":{"type":"string","format":"uuid"}}));
        properties.insert("segment_index".into(),json!({"type":"integer","minimum":0,"description":"Zero-based edge index on a single track. For round this selects the corner following that edge."}));
        properties.insert("radius_um".into(),json!({"type":"integer","minimum":1,"description":"Required tangent radius in micrometers for round."}));
    }
    if matches!(
        tool,
        "eda.pcb_drag_route_junction" | "eda.pcb_drag_via" | "eda.pcb_unroute_connection"
    ) {
        properties.insert(
            "position".into(),
            coordinate_schema("PCB position with decimal x and y"),
        );
        if tool == "eda.pcb_drag_route_junction" {
            properties.insert(
                "origin".into(),
                coordinate_schema("Initial junction position"),
            );
        }
        if tool == "eda.pcb_unroute_connection" {
            properties.insert("layer".into(), layer.clone());
        }
    }
    if tool == "eda.pcb_commit_route" {
        properties.insert(
            "vertices".into(),
            json!({"type":"array","minItems":2,"items":coordinate_schema("Route point")}),
        );
        properties.insert("layer".into(), layer.clone());
    }
    if tool == "eda.pcb_resolve_rules" {
        properties.insert("layer".into(), layer.clone());
    }
    if tool == "eda.edit_custom_land" {
        let schema = schemars::generate::SchemaSettings::draft2020_12()
            .with(|s| s.inline_subschemas = true)
            .into_generator()
            .into_root_schema_for::<eda_engine::custom_land::Edit>();
        properties.insert("spec".into(), json!(schema));
    }
    if matches!(tool, "eda.package_preview" | "eda.package_create") {
        let dim = json!({"type":"integer","minimum":0});
        properties.insert("spec".into(),json!({"type":"object","description":"Complete preset from package_preview, with edits. Dimensions in µm.","additionalProperties":false,
 "required":["name","family","rows","columns","width_um","length_um","pitch_um","span_um","drill_um","slot_um","exposed_um","windows","web_um"],
 "properties":{"name":{"type":"string"},"family":{"enum":["sot","dpak","qfp","qfn","dfn","bga","pga","lga"]},"rows":dim,"columns":dim,"width_um":dim,"length_um":dim,"pitch_um":dim,"span_um":dim,"drill_um":dim,"slot_um":dim,"exposed_um":dim,"windows":dim,"web_um":dim,"omit":{"type":"array","items":{"type":"string"}}}}));
    }
    if matches!(
        tool,
        "eda.routing_start"
            | "eda.routing_apply_guided"
            | "eda.routing_set_plan"
            | "eda.routing_apply"
    ) {
        let id = json!({"type":"string","format":"uuid"});
        let ids = json!({"type":"array","items":id});
        let flag = json!({"type":"boolean"});
        let uint = json!({"type":"integer","minimum":0});
        let layers = json!({"type":"array","items":layer});
        let pair = json!({"type":"array","items":id,"minItems":2,"maxItems":2});
        let scope = json!({"type":"object","additionalProperties":false,"properties":{"layer":layer,"nets":ids,"components":ids,"between":flag,"connection":pair,"class":{"type":"string"},"classes":{"type":"array","items":{"type":"string"}},"room":{"type":"string"},"guided":flag,"area":{"type":"array","items":{"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}}}}});
        let intent = json!({"type":"object","additionalProperties":false,"properties":{"max_stub_um":{"type":["integer","null"],"minimum":0,"maximum":u32::MAX},"roles":{"type":"object","additionalProperties":{"enum":["source","load","terminator"]}},"order":ids,"branches":uint,"from_to":{"type":"array","items":pair},"priority":{"type":"integer","minimum":0,"maximum":100},"protect":flag,"allowed":layers,"topology":{"enum":["shortest","horizontal","vertical","star","daisy","mid_driven","balanced"]}}});
        let kind = json!({"enum":["any","track","via","pad"]});
        let plan = json!({"type":"object","additionalProperties":false,"properties":{"check_thermals":flag,"check_apertures":flag,"check_unassigned":flag,"check_incomplete":flag,"min_angle_deg":{"type":["integer","null"],"minimum":1,"maximum":180},"max_plane_um":{"type":["integer","null"],"minimum":1},"nets":{"type":"object","additionalProperties":intent},"matrix":{"type":"array","items":{"type":"object","required":["gap_um"],"properties":{"first":kind,"second":kind,"room":{"type":["string","null"]},"layer":{"type":["string","null"]},"net":{"type":["string","null"]},"same_net":flag,"gap_um":uint}}},"directions":{"type":"array","items":{"type":"array","minItems":2,"maxItems":2,"description":"[layer, undirected angle in degrees]","items":{"type":["integer","string"]}}},"costs":{"type":"object","properties":{"length":uint,"bend":uint,"via":uint,"wrong_way":uint,"congestion":uint,"timing":uint}},"escape":{"type":"object","properties":{"axial":flag,"first_bend_um":uint,"via_distance_um":uint,"no_via_under_smd":flag,"neck_below_um":uint,"max_neck_um":uint}}}});
        let mut legs =
            schema("eda.pcb_commit_route_with_vias", &["legs"])["properties"]["legs"].clone();
        legs["minItems"] = json!(1);
        let proposal = json!({"type":"object","additionalProperties":false,"required":["net_id","width","width_unit","legs"],"properties":{"net_id":id,"width":{"type":"string"},"width_unit":{"enum":["millimeter","mil","native"]},"legs":legs,"replace":ids,"guided":flag}});
        let point = json!({"type":"object","required":["x","y"],"additionalProperties":false,"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}});
        let guided = json!({"type":"object","additionalProperties":false,"required":["layers","connections"],"properties":{
        "seed_tracks":ids,"connections":{"type":"array","minItems":1,"maxItems":64,"items":{"type":"array","minItems":3,"maxItems":3,"description":"[net UUID, native start point, native end point]","prefixItems":[id,point,point]}},
        "layers":{"type":"array","minItems":1,"maxItems":64,"uniqueItems":true,"items":layer},
        "guide":{"type":"array","maxItems":64,"items":point},"width_um":{"type":"integer","minimum":0,"maximum":100000}}});
        let retry = json!({"type":"object","additionalProperties":false,"required":["grid_um","max_nodes","reverse","displace","via_miser"],"properties":{"grid_um":{"type":"integer","minimum":50,"maximum":2000},"max_nodes":{"type":"integer","minimum":1,"maximum":250000},"reverse":flag,"displace":flag,"via_miser":flag,"fallback_um":{"type":["integer","null"],"minimum":1,"maximum":100000}}});
        let power = json!({"type":"object","additionalProperties":false,"required":["net","load_ma","width_um","rated_ma","via_ma","min_drill_um"],"properties":{"net":{"type":"string","format":"uuid"},"load_ma":{"type":"integer","minimum":1},"width_um":{"type":"integer","minimum":1,"maximum":100000},"rated_ma":{"type":"integer","minimum":1},"via_ma":{"type":"integer","minimum":0},"min_drill_um":{"type":"integer","minimum":0,"maximum":100000}}});
        let mut scope = scope;
        for key in ["nets", "classes", "components", "area"] {
            scope["properties"][key]["minItems"] = json!(if key == "area" { 3 } else { 1 });
        }
        let batch = json!({"type":"object","additionalProperties":false,"properties":{"scope":scope,"layers":{"type":"array","items":layer,"description":"Omit or pass [] for all signal layers"},"strict_orthogonal":flag,"via_miser":flag,"description":{"type":"string","maxLength":256},"strategy":{"enum":["default","via_miser","orthogonal","globally_optimized_main"]},"grid_um":{"type":"integer","minimum":50,"maximum":2000},"max_nodes":{"type":"integer","minimum":1,"maximum":250000},"max_vias":{"type":"integer","minimum":0,"maximum":8},"passes":{"type":"integer","minimum":1,"maximum":8},"cleanup":flag,"retries":{"type":"array","maxItems":7,"items":retry},"reverse_order":flag,"analysis_only":flag,"power":{"type":"array","items":power}}});
        let value = match tool {
            "eda.routing_apply_guided" => guided,
            "eda.routing_set_plan" => plan,
            "eda.routing_apply" => proposal,
            _ => {
                json!({"type":"object","additionalProperties":false,"properties":{"batch":batch,"guided":guided,"scope":scope,"proposal":proposal,"alternatives":{"type":"array","items":proposal,"maxItems":64}}})
            }
        };
        properties.insert("spec".into(), value);
    }
    if matches!(tool, "eda.copper_tools" | "eda.copper_preview") {
        let id = json!({"type":"string","format":"uuid"});
        let flag = json!({"type":"boolean"});
        let dim = json!({"type":"integer","minimum":1});
        let mut variants = Vec::new();
        for (name, mut props, optional) in [
            ("combine", json!({"base":id,"other":id}), ""),
            ("subtract", json!({"base":id,"other":id}), ""),
            ("order", json!({"polygon":id,"raise":flag}), ""),
            (
                "shelve",
                json!({"polygons":{"type":"array","items":id,"minItems":1},"shelved":flag}),
                "",
            ),
            (
                "remove_island",
                json!({"polygon":id,"index":{"type":"integer","minimum":0}}),
                "",
            ),
            (
                "stitch",
                json!({"polygon":id,"pitch_um":dim,"island":{"type":["integer","null"],"minimum":0},"area":{"type":"array","maxItems":512,"items":{"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}}},"stagger":flag}),
                "island stagger area",
            ),
            (
                "stitch_grid",
                json!({"polygon":id,"pitch_um":dim,"island":{"type":["integer","null"],"minimum":0},"area":{"type":"array","maxItems":512,"items":{"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}}},"stagger":flag,"x_um":{"type":"integer","minimum":0},"y_um":{"type":"integer","minimum":0},"clearance_um":{"type":"integer","minimum":0},"locked":flag}),
                "island stagger area",
            ),
            (
                "shield_edges",
                json!({"signal":id,"net":id,"offset_um":dim,"pitch_um":dim,"paired":flag,"selected":{"type":"array","items":id},"clearance_um":{"type":"integer","minimum":0},"locked":flag}),
                "selected",
            ),
            (
                "shield",
                json!({"signal":id,"net":id,"offset_um":dim,"pitch_um":dim,"paired":flag}),
                "paired",
            ),
        ] {
            props["action"] = json!({"const":name});
            let fields: Vec<_> = props
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| !optional.split_whitespace().any(|o| o == *k))
                .collect();
            variants.push(json!({"type":"object","additionalProperties":false,"properties":props,"required":fields}));
        }
        properties.insert("spec".into(), json!({"type":"object","oneOf":variants}));
    }
    if tool == "eda.connections" {
        properties.insert("edit".into(),json!({"type":"object","required":["kind"],"properties":{"kind":{"enum":["symbol","pins","footprint","pads","net","place","remove","back_annotate","display"]},"symbol":{"type":"string"},"component":{"type":["string","null"]},"settings":{"type":"object","properties":{"duplicates":{"type":["boolean","null"]},"groups":{"type":["array","null"],"items":{"type":"array","items":{"type":"string"}}}}},"footprint":{"type":["string","null"]},"jumpers":{"type":"object","additionalProperties":{"type":"integer","minimum":0,"maximum":1000}},"discrete":{"type":"boolean"},"comment":{"type":["string","null"]},"pad":{"type":"string"},"net":{"type":["string","null"]},"visible":{"type":"boolean"},"position":{"type":"object"},"designator":{"type":"string"},"copy":{"type":["string","null"]}}}));
    }
    if tool == "eda.signal_tools" {
        let id = json!({"type":"string","format":"uuid"});
        let group = json!({"type":"array","items":id,"minItems":1,"maxItems":2});
        let pairs = json!({"type":"array","items":{"type":"object","required":["name","positive","negative"],"properties":{"positive":id,"negative":id,"name":{"type":"string"},"class":{"type":"string"},"schematic":{"type":"boolean"}}}});
        let dim = json!({"type":["integer","null"],"minimum":0});
        let optional = json!({"anyOf":[layer,{"type":"null"}]});
        let rule = json!({"type":"object","required":["name"],"properties":{"name":{"type":"string"},"pair":{"type":"string"},"class":{"type":"string"},"net_class":{"type":"string"},"layer":optional,"min_width_um":dim,"max_width_um":dim,"width_um":dim,"gap_um":dim,"kicad_window":{"type":"boolean"},"min_gap_um":dim,"max_gap_um":dim,"uncoupled_um":dim,"skew_um":dim}});
        let bundle = json!({"type":"object","required":["lanes"],"properties":{"lanes":{"type":"array","minItems":2,"maxItems":32,"items":{"type":"object","required":["start","end"],"properties":{"start":id,"end":id}}},"pair":{"type":["null","string"]},"layer":layer,"exit":optional,"width_um":dim,"gap_um":dim,"mode":{"enum":["stop","walk","push"]},"offset_um":{"type":"integer"},"via_offset_um":{"type":"integer"},"via_size":{"enum":["minimum","preferred","maximum"]},"replace":{"type":"boolean"}}});
        let leg =
            json!({"type":"object","required":["start","end"],"properties":{"start":id,"end":id}});
        let text = json!({"type":"string"});
        let path = json!({"type":"object","required":["name","legs"],"properties":{"name":text,"group":text,"profile":text,"legs":{"type":"array","items":leg,"minItems":1},"min_um":dim,"max_um":dim,"skew_um":dim,"min_ps":dim,"max_ps":dim,"skew_ps":dim,"return_um":dim,"max_vias":dim,"parallel_um":dim,"proximity_um":dim,"point_to_point":{"type":"boolean"}}});
        let profile = json!({"type":"object","required":["name","layer"],"properties":{"name":text,"layer":layer,"reference":optional,"reference_net":{"anyOf":[id,{"type":"null"}]},"fs_mm":dim,"width_um":dim,"gap_um":dim,"ohms":dim}});
        let timing = json!({"type":"object","properties":{"paths":{"type":"array","items":path},"profiles":{"type":"array","items":profile},"pins":{"type":"object","additionalProperties":{"type":"integer","minimum":0}},"package_fs_mm":dim,"barrel_fs_mm":dim}});
        let tune = json!({"type":"object","required":["track","segment","added_um","lobes","flat_um"],"properties":{"track":id,"segment":{"type":"integer","minimum":0},"added_um":{"type":"integer","minimum":1},"flat_um":{"type":"integer","minimum":1},"lobes":{"type":"integer","minimum":1,"maximum":64},"paired":{"type":"boolean"},"reverse":{"type":"boolean"},"offset_um":{"type":"integer"}}});
        properties.insert("spec".into(),json!({"type":"object","oneOf":[
 {"required":["action","symbol","groups"],"properties":{"action":{"const":"swap_groups"},"symbol":id,"instance":{"anyOf":[id,{"type":"null"}]},"groups":{"type":["object","null"],"properties":{"part":text,"pins":{"type":"object","additionalProperties":{"type":"object","properties":{"pin":text,"pair":text,"sequence":text}}}}}}},
 {"required":["action","component","enabled"],"properties":{"action":{"const":"enable_swapping"},"component":id,"enabled":{"type":"boolean"}}},
 {"required":["action","component"],"properties":{"action":{"const":"reverse_gate_swap"},"component":id}},
 {"required":["action","component","first","second","reviewed","parts","proposal"],"properties":{"action":{"const":"approve_swap"},"component":id,"first":group,"second":group,"reviewed":{"const":true},"parts":{"type":"boolean"},"proposal":text}},
 {"required":["action","first","second","reviewed"],"properties":{"action":{"const":"swap_parts"},"first":id,"second":id,"reviewed":{"const":true}}},
 {"required":["action","plan"],"properties":{"action":{"const":"timing"},"plan":timing}},
 {"required":["action","id"],"properties":{"action":{"enum":["remove_pattern","explode_pattern"]},"id":id}},
 {"required":["action","ids","style"],"properties":{"action":{"const":"pattern_style"},"ids":{"type":"array","items":id,"minItems":2,"uniqueItems":true},"style":{"enum":["mitered_lines","mitered_arcs","rounded"]},"layer":optional}},
 {"required":["action","id","profile"],"properties":{"action":{"const":"revise_pattern"},"id":id,"profile":{"type":"object","description":"Edit the board.patterns profile from document_get. Lengths in µm."},"layer":optional}},
 {"required":["action","tune","profile"],"properties":{"action":{"const":"place_pattern"},"tune":tune,"profile":{"type":"object"}}},
 {"required":["action","tune"],"properties":{"action":{"const":"tune"},"tune":tune}},
 {"required":["action","sheet","pairs"],"properties":{"action":{"const":"directives"},"sheet":id,"pairs":pairs}},
 {"required":["action","plan"],"properties":{"action":{"const":"configure"},"plan":{"type":"object","properties":{"pairs":pairs,"rules":{"type":"array","items":rule}}}}},
 {"required":["action","bundle"],"properties":{"action":{"const":"route"},"bundle":bundle}},
 {"required":["action","first","second","reviewed"],"properties":{"action":{"const":"swap"},"first":group,"second":group,"reviewed":{"const":true}}}
 ]}));
    }
    if tool == "eda.pcb_board_tools" {
        let id = json!({"type":"string","format":"uuid"});
        let ids = json!({"type":"array","uniqueItems":true,"items":id});
        let dim = json!({"type":"integer","minimum":0});
        let pt = json!({"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}});
        let make = |action: &str, mut props: Value| {
            props["action"] = json!({"const":action});
            let required: Vec<_> = props
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| !matches!(k.as_str(), "room" | "exact_span"))
                .collect();
            json!({"type":"object","additionalProperties":false,"required":required,"properties":props})
        };
        let plan = json!({"type":"object","description":"Replace board.placement. Begin with document_get. Omitted fields reset.","properties":{
        "required_bottom":{"type":"object","additionalProperties":{"type":"boolean"}},"locked":ids,"heights_um":{"type":"object","additionalProperties":dim},"clearance_um":dim,"inner":{"type":"object","description":"Map of pad UUID to [inner layer, diameter µm] pairs."},
        "rooms":{"type":"array","items":{"type":"object","required":["name","outline","members"],"properties":{"name":{"type":"string"},"members":ids,"locked":{"type":"boolean"},"members_locked":{"type":"boolean"},"placement_only":{"type":"boolean"},"max_height_um":dim,"exclude_others":{"type":"boolean"},"outline":{"type":"array","items":pt}}}}}});
        let variants = [
            make("configure", json!({"plan":plan})),
            make(
                "place",
                json!({"id":id,"position":pt,"rotation":placement_rotation_schema("CCW degrees about the footprint origin"),"bottom":{"type":"boolean"},"push":{"type":"boolean"}}),
            ),
            make(
                "transform",
                json!({"members":ids,"origin":pt,"delta":pt,"rotation":placement_rotation_schema("CCW degrees. Named rooms require quarter turns."),"flip":{"type":"boolean"},"room":{"type":["string","null"]}}),
            ),
            make(
                "replicate",
                json!({"source":{"type":"string"},"target":{"type":"string"},"routing":{"type":"boolean"}}),
            ),
            make(
                "fanout",
                json!({"pads":ids,"layer":layer,"dx_um":{"type":"integer"},"dy_um":{"type":"integer"},"run_um":dim,"exact_span":{"type":"boolean"},"horizontal":{"type":"boolean"}}),
            ),
            make(
                "thermal",
                json!({"pad":id,"rows":dim,"columns":dim,"pitch_um":dim}),
            ),
            make(
                "shield",
                json!({"track_id":id,"segment":dim,"net":id,"offset_um":dim,"pitch_um":dim,"both":{"type":"boolean"}}),
            ),
        ];
        properties.insert("spec".into(), json!({"type":"object","oneOf":variants}));
    }
    if tool == "eda.pcb_move_component" {
        properties.insert(
            "rotation".into(),
            placement_rotation_schema("CCW degrees about the footprint origin"),
        );
    }
    if tool == "eda.constraints_replace" {
        properties.insert(
            "rows".into(),
            json!({"type":"array","items":{"type":"object"}}),
        );
    }
    if tool == "eda.pcb_set_routing_policy" {
        let text = json!({"type":"string","minLength":1,"maxLength":128});
        let id = json!({"type":"string","format":"uuid"});
        let dim = json!({"type":"number","minimum":0.001,"maximum":100000,"multipleOf":0.001,"description":"Micrometres"});
        let clearance = json!({"type":"number","minimum":0,"maximum":100000,"multipleOf":0.001,"description":"Micrometres"});
        let triple = json!({"type":["array","null"],"minItems":3,"maxItems":3,"items":{"anyOf":[dim,{"type":"null"}]}});
        let class = json!({"type":"object","additionalProperties":false,"required":["name","nets"],"properties":{"name":text,"nets":{"type":"array","uniqueItems":true,"items":id}}});
        let set = json!({"type":"object","additionalProperties":false,"required":["id","name","disabled","force"],"properties":{
            "id":id,"name":text,"disabled":{"type":"boolean"},"force":{"type":"boolean"}
        }});
        let controls = eda_model::routing::CHECKER_CONTROLS;
        let online = controls
            .iter()
            .copied()
            .filter(|r| eda_model::routing::online_supported(r))
            .collect::<Vec<_>>();
        let checker = json!({"type":"object","additionalProperties":false,"properties":{
            "disabled":{"type":"array","uniqueItems":true,"items":{"enum":controls}},
            "online":{"type":"array","uniqueItems":true,"items":{"enum":online}},
            "master":{"type":"boolean"},"file":{"type":"boolean"},"health":{"type":"boolean"},
            "no_markers":{"type":"boolean"},"cap":{"type":"integer","minimum":0,"maximum":1000000}
        }});
        let rule = json!({"type":"object","additionalProperties":false,"required":["name"],"properties":{
            "id":{"type":["string","null"],"format":"uuid"},"set":{"type":["string","null"],"format":"uuid"},"imported":{"type":"boolean","readOnly":true},
            "class_default":{"type":"boolean"},"manufacturing":{"type":"boolean"},"ordered_clearance":{"type":"boolean"},"pair_um":{"type":"object","propertyNames":{"enum":eda_model::routing::PAIRS},"additionalProperties":clearance},"opposing_net":{"type":["string","null"],"format":"uuid"},
            "name":text,"exclude_nets":{"type":"array","uniqueItems":true,"items":id},"laser":{"type":["boolean","null"]},"disabled":{"type":"boolean"},"class":{"type":["string","null"]},"net":{"type":["string","null"],"format":"uuid"},"component":{"type":["string","null"],"format":"uuid"},
            "layer":{"anyOf":[layer,{"type":"null"}]},"width":triple,"diameter":triple,"drill":triple,"clearance":{"anyOf":[clearance,{"type":"null"}]}
        }});
        let profile = json!({"type":"object","additionalProperties":false,"required":["name","width","clearance","drill","ring","build"],"properties":{
            "mechanical_drill_only":{"type":"boolean"},"name":text,"width":dim,"clearance":dim,"drill":dim,"ring":dim,"build":{"enum":["review","standard","reversed","through_only"]}
        }});
        let planning = schema("eda.routing_set_plan", &["spec"])["properties"]["spec"].clone();
        properties.insert("policy".into(),json!({"type":"object","additionalProperties":false,"properties":{
            "checker":checker,"sets":{"type":"array","items":set},
            "kicad_default":{"type":["object","null"],"readOnly":true},"user_classes":{"type":"object","readOnly":true},
            "component_classes":{"type":"object","readOnly":true},"generated_classes":{"type":"object","readOnly":true},
            "via_ring_um":{"anyOf":[dim,{"type":"null"}]},"import_notes":{"type":"array","items":{"type":"string"},"readOnly":true},"planning":planning,"generated":{"type":"object","readOnly":true},"classes":{"type":"array","items":class},"rules":{"type":"array","items":rule},"profiles":{"type":"array","items":profile},"active":{"type":["string","null"]}
        }}));
    }
    if tool == "eda.pcb_set_stack" {
        let via = json!({"type":"object","required":["end"],"properties":{
          "end":layer,"micro":{"type":"boolean"},
          "lands_um":{"type":"array","description":"Per-layer [layer, diameter in micrometres] pairs","items":{"type":"array","minItems":2,"maxItems":2,"items":[layer,{"type":"integer","minimum":1}]}}
        }});
        properties.insert("stack".into(),json!({"type":"array","minItems":2,"maxItems":64,"items":{
           "type":"object","required":["layer","name","copper_um","dielectric_um","material","dk_milli"],
           "properties":{"layer":layer,"name":{"type":"string"},"material":{"type":"string"},"copper_um":{"type":"number","minimum":0.001,"multipleOf":0.001},"dielectric_um":{"type":"number","minimum":0,"multipleOf":0.001},
            "dk_milli":{"type":"integer","minimum":1000},"plane":{"type":["string","null"]},"via_types":{"type":"array","items":via}}
        }}));
    }
    if tool == "eda.pcb_review_copper_text" {
        properties.insert(
            "disposition".into(),
            json!({"type":"string","enum":["metal","exterior_note","exclude"]}),
        );
    }
    if tool == "eda.pcb_edit_primitive" {
        properties.insert("object_id".into(), json!({"type":"string","format":"uuid"}));
        let coord = json!({"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}});
        let mut fields = json!({
         "kind":{"enum":["via","pad","line","arc","keepout_track","keepout_arc","keepout_fill","keepout_region","slot","cutout","dimension","text","mask","paste"]},
         "face":{"oneOf":[{"enum":["top","bottom","multi","mechanical","top_overlay","bottom_overlay"]},{"type":"object","required":["inner"],"properties":{"inner":{"type":"integer","minimum":1,"maximum":62}}}]},
         "lands_um":{"type":"array","description":"Round through pad overrides as layer and diameter pairs in µm","items":{"type":"array","minItems":2,"maxItems":2,"items":[layer,{"type":"integer","minimum":1}]}},
         "span":{"type":"array","minItems":2,"maxItems":2,"items":layer},
         "points":{"type":"array","minItems":1,"items":coord},
         "text":{"type":"string"},"rotation":{"type":"integer","minimum":0,"maximum":359},
         "width_nm":{"type":"integer"},
         "text_width":{"type":"integer","minimum":0},
         "caption":{"type":"object","required":["field","kicad","hidden","upright","horizontal","vertical","advance","display"],"properties":{
             "owner":{"type":["string","null"],"format":"uuid"},"field":{"type":"string"},"original":{"type":["string","null"]},
             "kicad":{"type":"boolean"},"hidden":{"type":"boolean"},"upright":{"type":"boolean"},
             "horizontal":{"enum":["Start","Center","End"]},"vertical":{"enum":["Start","Center","End"]},
             "advance":{"type":"integer","minimum":0},"unsupported":{"type":["string","null"]},
             "display":{"oneOf":[{"type":"object","required":["Ok"],"properties":{"Ok":{"type":"string"}}},{"type":"object","required":["Err"],"properties":{"Err":{"type":"string"}}}]}
         }},
         "routed":{"type":"boolean"},"joined_from":{"type":["string","null"]},
         "corner_radii":{"type":"array","items":{"type":"integer","minimum":0}},
         "references":{"type":"array","minItems":2,"maxItems":2,"items":{"oneOf":[{"type":"null"},{"type":"object","required":["owner","feature"],"additionalProperties":false,"properties":{"owner":{"type":"string","format":"uuid"},"feature":{"type":"integer","minimum":0}}}]}},
         "text_position":{"oneOf":[{"type":"null"},coord]},
         "axis":{"enum":["aligned","horizontal","vertical"]},
         "units":{"enum":["auto","mm","mil","inch","cm"]},
         "precision":{"type":["integer","null"],"minimum":0,"maximum":6},
         "restrictions":{"type":"array","items":{"type":"boolean"},"minItems":5,"maxItems":5},
         "tented":{"type":"array","items":{"type":"boolean"},"minItems":2,"maxItems":2},
         "net_id":{"type":["string","null"]},"id":{"type":"string"}
        });
        let display = fields["caption"]["properties"]["display"].clone();
        let face = fields["face"].clone();
        fields["caption"]["properties"]["copper_source"] = json!({"type":"object","readOnly":true,"required":["face","record","resolved"],"properties":{"face":face,"record":{"type":"string"},"resolved":display}});
        fields["caption"]["properties"]["review"] = json!({"type":"object","readOnly":true,"required":["disposition","digest"],"properties":{"disposition":{"enum":["metal","exterior_note","exclude"]},"digest":{"type":"string"}}});
        for name in ["width", "height", "drill"] {
            fields[name] = json!({"type":"integer"});
        }
        for name in ["mask_expansion", "paste_expansion"] {
            fields[name] = json!({"type":["integer","null"]});
        }
        for name in ["rectangular", "locked", "clockwise", "mirror_x", "mirror_y"] {
            fields[name] = json!({"type":"boolean"});
        }
        properties.insert("item".into(),json!({"oneOf":[{"type":"null"},{"type":"object","properties":fields,"required":["kind","face","points","width"],"additionalProperties":false}]}));
    }
    if tool == "eda.pcb_set_fixed_copper" {
        properties.insert(
            "kind".into(),
            json!({"type":"string","enum":["fill","region"]}),
        );
        properties.insert("layer".into(), layer.clone());
        properties.insert("vertices".into(),json!({"type":"array","minItems":2,"maxItems":4096,"items":{"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}}}));
        properties.insert("object_id".into(),json!({"type":"string","description":"Existing fixed copper ID to replace. Omit to create."}));
        properties.insert("net_id".into(),json!({"type":"string","description":"Board net UUID. Omit for No Net or automatic adoption."}));
        properties.insert("auto_net".into(),json!({"type":"boolean","description":"Adopt a single touching net. Multiple nets reject the operation."}));
        properties.insert("locked".into(), json!({"type":"boolean"}));
    }
    if tool == "eda.schematic_move_wire_segment" {
        properties.insert(
            "target".into(),
            coordinate_schema("Target point on the sheet, with x and y as decimal strings"),
        );
    }
    if tool == "eda.schematic_delete_wire_segments" {
        let point = json!({"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}});
        properties.insert("segments".into(),json!({"type":"array","minItems":1,"items":{
            "type":"object","required":["wire","edge","a","b"],
            "properties":{"wire":{"type":"string","format":"uuid"},"edge":{"type":"integer","minimum":0},"a":point,"b":point}
        }}));
    }
    if matches!(
        tool,
        "eda.schematic_place_sheet_terminal" | "eda.schematic_edit_sheet_terminal"
    ) {
        properties.insert("facing".into(),json!({"description":"Child port tip direction. Omit for sheet entries.","enum":["Auto","Right","Down","Left","Up"]}));
    }
    if tool == "eda.schematic_set_sheet_geometry" {
        properties.insert(
            "size".into(),
            coordinate_schema("Sheet symbol width and height"),
        );
    }
    if tool == "eda.library_search" {
        properties.insert("offset".into(), json!({"type":"integer","minimum":0}));
    }
    if required.contains(&"io") {
        properties.insert(
            "io".into(),
            json!({"enum":["Unspecified","Input","Output","Bidirectional"]}),
        );
    }
    if required.contains(&"objects") {
        properties.insert("objects".into(),json!({"type":"array","items":{"type":"string","format":"uuid"},"minItems":1,"uniqueItems":true}));
    }
    if tool == "eda.arrange_components" {
        properties.insert("arrangement".into(),json!({"type":"object","required":["document_id","component_ids","reference","horizontal","vertical","grid","drag_copper"],"properties":{"document_id":{"type":"string"},"component_ids":{"type":"array","items":{"type":"string"}},"reference":{"type":["string","null"]},"horizontal":{"enum":["unchanged","minimum","center","maximum","space","grid"]},"vertical":{"enum":["unchanged","minimum","center","maximum","space","grid"]},"grid":{"type":"integer","minimum":1},"drag_copper":{"type":"boolean"}}}));
    }
    if tool == "eda.ipc2581" {
        properties.insert(
            "units".into(),
            json!({"type":"string","enum":["mm","inch"]}),
        );
        properties.insert(
            "precision".into(),
            json!({"type":"integer","minimum":3,"maximum":6}),
        );
    }
    if tool == "eda.release_prepare" {
        properties.insert("config".into(),json!({"type":"object","required":["destination","zip","sources","sets"],"properties":{"destination":{"type":"string"},"zip":{"type":"boolean"},"sources":{"type":"string"},"sets":{"type":"array","items":{"type":"object","required":["kind","child","jobs"],"properties":{"kind":{"enum":["fabrication","assembly","custom"]},"child":{"type":"string"},"variant":{"type":["string","null"]},"jobs":{"type":"array","items":{"type":"string","format":"uuid"}}}}}}}));
    }
    if tool == "eda.release_inspect" {
        properties.insert("path".into(), json!({"type":"string"}));
    }
    if tool.starts_with("eda.outputs_") {
        properties.insert("job_id".into(),json!({"type":"string","format":"uuid","description":"Output document UUID from outputs_get files. Omit for primary."}));
    }
    if tool == "eda.outputs_edit" {
        let template = json!({"type":"object","required":["source","content"],"properties":{"source":{"type":"string"},"content":{"type":"object","required":["format","title","revision","columns"],"properties":{"format":{"const":"copperfold-bom-1"},"title":{"type":"string"},"revision":{"type":"string"},"columns":{"type":"array","minItems":2,"maxItems":16,"items":{"type":"object","required":["field","heading"]}}}}}});
        let generator = json!({"enum":eda_model::outputs::Generator::ALL});
        let removable: Vec<_> = eda_model::outputs::Generator::ALL
            .into_iter()
            .filter(|g| g.removable())
            .collect();
        properties.insert("edit".into(),json!({"type":"object","oneOf":[
 {"required":["action","release_managed"],"properties":{"action":{"const":"manage_folder"},"release_managed":{"type":"boolean"}}},
 {"required":["action","files"],"properties":{"action":{"const":"configure_copies"},"files":{"type":"array","items":{"type":"string"}}}},
 {"required":["action","generator"],"properties":{"action":{"const":"remove"},"generator":{"enum":removable}}},
 {"required":["action","name"],"properties":{"action":{"enum":["add_job","duplicate_job","rename_job"]},"name":{"type":"string"}}},
 {"required":["action","id"],"properties":{"action":{"enum":["select_job","delete_job","select_folder","delete_folder"]},"id":{"type":"string","format":"uuid"}}},
 {"required":["action","name","child","settings"],"properties":{"action":{"enum":["add_pdf","duplicate_pdf","change_pdf"]},"name":{"type":"string"},"child":{"type":"string","description":"One portable directory or empty. {ProjectName}, {ContainerName}, and for separate uniform output {VariantName}."},"settings":{"type":"object","required":["filename","separate","release_managed"],"properties":{"filename":{"type":"string","description":"Collated file, e.g. {ContainerName}.pdf"},"separate":{"type":"boolean"},"release_managed":{"type":"boolean"}}}}},
 {"required":["action","position"],"properties":{"action":{"const":"move_container"},"position":{"type":"integer","minimum":1}}},
 {"required":["action","generator","settings"],"properties":{"action":{"const":"configure_print"},"generator":{"enum":["schematic_prints","pcb_prints","draftsman"]},"settings":{"type":"object","description":"One key matching the generator. Print fields paper [width,height] mm or null for source, margin mm, scale or null for fit, color color/mono/gray. Sheet lists contain ordered UUIDs or [] for all. See documentation_get for drawing sheet IDs.","properties":{"schematic":{"type":"object","description":"Print with sheets"},"board":{"type":"array","items":{"type":"object","required":["name","setup"],"properties":{"name":{"type":"string"},"setup":{"type":"object","description":"Print with required paper, ordered layers (plot names), holes and mirror booleans."}}}},"drawing":{"type":"object","required":["sheets","margin"],"description":"document UUID or null for all, sheets, paper, margin and scale"}}}}},
 {"required":["action","name","child"],"properties":{"action":{"enum":["add_folder","duplicate_folder","change_folder"]},"name":{"type":"string"},"child":{"type":"string","description":"Portable single subfolder or empty for root"}}},
 {"required":["action","generator"],"properties":{"action":{"const":"add"},"generator":generator}},
 {"required":["action","separate"],"properties":{"action":{"const":"set_separate"},"separate":{"type":"boolean"}}},
 {"required":["action","generator","variant_id"],"properties":{"action":{"const":"set_population"},"generator":generator,"variant_id":{"type":["string","null"]}}},
 {"required":["action","generator","report","flags"],"properties":{"action":{"const":"configure_report"},"generator":{"enum":["bom","pick_place"]},"report":{"type":"object","properties":{"pdf":{"type":"boolean"},"template":template,"columns":{"type":"array","items":{"type":"string"}},"designators":{"type":"array","items":{"type":"string"}},"bottom":{"type":["boolean","null"]},"exclude_filter":{"type":"boolean"},"flat":{"type":"boolean"},"no_bom":{"type":"boolean"},"show_units":{"type":"boolean"},"space":{"type":"boolean"},"text":{"type":"boolean"},"omit_csv":{"type":"boolean"},"placement_origin_nm":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer","minimum":-1000000000000i64,"maximum":1000000000000i64}}},"description":"columns (ordered strings), designators (exact strings), bottom (bool or null), exclude_filter, flat, no_bom, show_units, space, text, omit_csv (booleans)"},"flags":{"type":"array","items":{"enum":["bom_not_fitted","placement_centers","placement_pad_one","placement_mils","flip_bottom_y"]}}}},
 {"required":["action","registration","layers"],"properties":{"action":{"enum":["configure_plots","configure_reviewed_plots"]},"all_copper":{"type":"boolean"},"layers":{"type":"array","uniqueItems":true,"items":{"type":"string"}},"registration":{"type":"object","additionalProperties":false,"required":["format","zeroes","x2","absolute","origin_nm"],"properties":{"format":{"enum":eda_model::outputs::Grid::ALL},"zeroes":{"enum":["keep","suppress_leading","suppress_trailing"]},"x2":{"type":"boolean"},"absolute":{"type":"boolean"},"origin_nm":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer"},"description":"Relative X,Y in nm. Use [0,0] for absolute."}}}}},
 {"required":["action","links"],"properties":{"action":{"const":"set_links"},"links":{"type":"array","uniqueItems":true,"items":generator}}}
 ]}));
    }
    if tool == "eda.outputs_set_fabrication" {
        properties.insert("output".into(),json!({"enum":["drill_drawing_top","drill_drawing_bottom","drill_guide","drill_coordinates","drill_imperial","drill_true_size","hide_plated","hide_nonplated","test_coverage","ipc_netlist","omit_unconnected"]}));
    }
    if matches!(tool, "eda.set_probe_style" | "eda.set_probe_usage") {
        properties.insert("stage".into(), json!({"enum":["fabrication","assembly"]}));
        if tool == "eda.set_probe_style" {
            let mut fields = Map::new();
            for key in ["min_land", "max_drill", "edge", "grid", "spacing"] {
                fields.insert(key.into(), json!({"type":"integer","minimum":0}));
            }
            for key in [
                "exclude_top",
                "exclude_bottom",
                "exclude_smd",
                "exclude_through",
                "exclude_vias",
            ] {
                fields.insert(key.into(), json!({"type":"boolean"}));
            }
            fields.insert(
                "search_order".into(),
                json!({"enum":["largest","pads_first","vias_first"]}),
            );
            properties.insert(
                "style".into(),
                json!({"type":"object","properties":fields,"additionalProperties":false}),
            );
        } else {
            properties.insert("net_id".into(), json!({"type":["string","null"]}));
            properties.insert(
                "count".into(),
                json!({"type":["integer","null"],"minimum":0,"maximum":65535}),
            );
        }
    }
    if tool == "eda.testpoint_report" {
        properties.insert("stage".into(), json!({"enum":["fabrication","assembly"]}));
    }
    if tool == "eda.outputs_set_assembly" {
        properties.insert("output".into(),json!({"enum":["pick_place","bill_of_materials","bom_not_fitted","consolidated_bom","variant_report","placement_centers","placement_pad_one","placement_mils","flip_bottom_y","assembly_drawings","assembly_testpoints","fabrication_testpoints"]}));
    }
    if tool == "eda.variant_create" {
        properties.insert("copy_from".into(), json!({"type":["string","null"]}));
    }
    if tool == "eda.outputs_set_variant" {
        properties.insert("variant_id".into(), json!({"type":["string","null"]}));
    }
    if tool == "eda.variant_set_components" {
        properties.insert("change".into(),json!({"oneOf":[{"enum":["reset","toggle","inherit_fit"]},{"type":"object","required":["alternate"],"properties":{"alternate":{"type":["object","null"],"required":["design","manufacturer","mpn","source"],"description":"Approved design UUID, manufacturer, MPN and source designator. Null clears."}}},{"type":"object","required":["parameter"],"properties":{"parameter":{"type":"object","required":["name","value"],"properties":{"name":{"type":"string"},"value":{"type":["string","null"]}},"additionalProperties":false}},"additionalProperties":false},{"type":"object","required":["not_fitted"],"properties":{"not_fitted":{"type":"boolean"}},"additionalProperties":false},{"type":"object","required":["comment"],"properties":{"comment":{"type":["string","null"]}},"additionalProperties":false}]}));
    }
    if matches!(tool, "eda.pcb_set_testpoint" | "eda.pcb_manage_testpoints") {
        properties.insert("stage".into(), json!({"enum":["fabrication","assembly"]}));
        for k in [
            "bottom",
            if tool == "eda.pcb_set_testpoint" {
                "assigned"
            } else {
                "assign"
            },
        ] {
            properties.insert(k.into(), json!({"type":"boolean"}));
        }
        if tool == "eda.pcb_manage_testpoints" {
            properties.insert("net_ids".into(),json!({"type":"array","items":{"type":"string","format":"uuid"},"minItems":1,"uniqueItems":true}));
        }
    }
    if tool == "eda.pcb_set_pad_expansions" {
        for key in ["mask_expansion", "paste_expansion"] {
            properties.insert(key.into(), json!({"type":["integer","null"]}));
        }
    }
    if tool == "eda.pcb_set_via_tenting" {
        for key in ["top", "bottom"] {
            properties.insert(key.into(), json!({"type":["boolean","null"]}));
        }
    }
    if tool == "eda.pcb_set_designator_style" {
        properties.insert("style".into(),json!({"type":["object","null"],"description":"Manual style in native lengths (10000 per mil). Offsets and quarter-turn rotation are footprint-local.","required":["offset","height","stroke","rotation","visible"],"properties":{"offset":{"type":"object","properties":{"x":{"type":"integer"},"y":{"type":"integer"}},"required":["x","y"]},"height":{"type":"integer","minimum":1},"stroke":{"type":"integer","minimum":1},"rotation":{"enum":[0,90,180,270]},"visible":{"type":"boolean"}}}));
    }
    if matches!(
        tool,
        "eda.pcb_slide_track_segment"
            | "eda.pcb_commit_route"
            | "eda.pcb_commit_route_with_vias"
            | "eda.pcb_drag_via"
            | "eda.pcb_drag_route_junction"
    ) {
        properties.insert("push_vias".into(),json!({"type":"boolean","default":false,"description":"Allow Push and HugNPush to move ordinary through vias with attached tracks on both layers."}));
        properties.insert("push_obstacles".into(),json!({"type":"boolean","default":false,"description":"Displace eligible neighboring tracks with clearance checks in the same transaction"}));
    }
    if matches!(
        tool,
        "eda.pcb_commit_route" | "eda.pcb_commit_route_with_vias"
    ) {
        properties.insert("radius_um".into(),json!({"type":"integer","minimum":1,"description":"Optional tangent corner radius per continuous track run, in micrometers."}));
        properties.insert("auto_neck".into(),json!({"type":"boolean","default":false,"description":"Reduce obstructed runs to the scoped minimum width where it clears copper."}));
        properties.insert("remove_antennas".into(),json!({"type":"boolean","default":false,"description":"When loop removal is enabled, trim unconnected tails at route contacts including interior intersections. Preserve via-ended stubs."}));
        properties.insert("loop_removal".into(),json!({"type":"string","enum":["off","tracks","with_vias"],"default":"off","description":"Replace one redundant unbranched span on rejoin. Preserve existing loops, testpoints and branches."}));
        properties.insert("walkaround".into(),json!({"type":"boolean","default":false,"description":"Plan 45-degree detours around obstacles. Combine with push_obstacles for HugNPush."}));
    }
    if tool == "eda.pcb_clean_nets" {
        properties.insert("net_id".into(),json!({"type":"string","format":"uuid","description":"Limit to this net. Omit to clean all nets."}));
    }
    if matches!(
        tool,
        "eda.pcb_unroute_net"
            | "eda.pcb_unroute_all"
            | "eda.pcb_unroute_connection"
            | "eda.pcb_unroute_component"
            | "eda.pcb_unroute_room"
    ) {
        properties.insert("include_locked".into(),json!({"type":"boolean","description":"Explicit true removes locked routing too. False keeps it. Omission skips locks for All, Room and Component and rejects locked Net and Connection edits."}));
    }
    if tool == "eda.pcb_commit_route_with_vias" {
        properties.insert("legs".into(),json!({"type":"array","minItems":2,"items":{
            "type":"object","required":["layer","vertices"],"properties":{
                "layer":layer,
                "vertices":{"type":"array","minItems":2,"items":coordinate_schema("Route point")},
                "width":{"type":"string","description":"Override in width_unit from the first vertex. Specify a width on at least one side of a same-layer width change."},
                "via":{"type":"object","description":"Via leaving this layer. Uses matching stack span, otherwise through. Omit on the final leg and at same-layer width changes. Existing vias are reused.","required":["diameter","drill","unit"],"properties":{
                    "diameter":{"type":"string"},"drill":{"type":"string"},"unit":{"enum":["millimeter","mil","native"]}
                }}
            }
        }}));
    }
    if matches!(
        tool,
        "eda.pcb_slide_track_segment" | "eda.pcb_deform_route_corner"
    ) {
        properties.insert(
            "offset".into(),
            coordinate_schema("Signed relative displacement with decimal x and y"),
        );
    }
    if tool == "eda.pcb_slide_track_segment" {
        properties.insert("push_first".into(),json!({"type":"boolean","default":false,"description":"With push_obstacles and hug_at, try a direct shove before bending around fixed objects."}));
        properties.insert(
            "hug_at".into(),
            coordinate_schema("HugNPush pickup on the selected segment"),
        );
        properties.insert("zero_miter".into(), json!({"type":"boolean","default":false,"description":"Allow a shrinking segment to disappear where its adjoining legs meet"}));
    }
    if tool == "eda.object_find" {
        properties.insert("kind".into(), json!({"type":"string"}));
        properties.insert(
            "cursor".into(),
            json!({"type":"string","description":"Revision-bound token from next_cursor"}),
        );
        properties.insert(
            "limit".into(),
            json!({"type":"integer","minimum":1,"maximum":500}),
        );
    }
    if tool == "eda.pcb_set_mounting_hole" {
        properties.insert("mask_open".into(),json!({"type":"array","items":{"type":"boolean"},"minItems":2,"maxItems":2,"description":"Open solder mask on top and bottom respectively. Omission preserves existing faces."}));
        properties.insert("hole_id".into(),json!({"type":"string","description":"Existing hole UUID to edit; omit to create a new hole"}));
    }
    if tool == "eda.schematic_transform_component" {
        properties.insert(
            "wiring".into(),
            json!({"enum":["move","drag","alternate_bend","free_drag"]}),
        );
    }
    if required.contains(&"transform") {
        let point = json!({"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"}}});
        properties.insert("transform".into(),json!({"type":"object","required":["anchor","destination","rotation"],"properties":{"anchor":point,"destination":point,"rotation":{"enum":[0,90,180,270]}}}));
    }
    if matches!(
        tool,
        "eda.schematic_pack_components" | "eda.schematic_annotate"
    ) {
        properties.insert("sheet_id".into(),json!({"type":["string","null"],"description":"Optional schematic sheet UUID to scope the previewed change"}));
    }
    if tool == "eda.schematic_annotate" {
        properties.insert("numbering".into(),json!({"type":"object","additionalProperties":false,"properties":{"start":{"type":"integer","minimum":1,"maximum":u32::MAX},"columns_first":{"type":"boolean"},"renumber":{"type":"boolean","description":"Reassign all unlocked packages in scope"}}}));
    }
    if matches!(tool, "eda.eco_validate" | "eda.eco_execute") {
        properties.insert("enabled_row_ids".into(),json!({"type":"array","uniqueItems":true,"items":{"type":"string","format":"uuid"},"description":"Select row UUIDs from this proposal. Empty applies nothing. Disabled rows and dependents stay pending."}));
        properties.insert("proposal".into(),json!({"type":"object","required":["id","project_revision","rows"],"description":"Return the complete eco_propose result. Only row enabled and the retain pair for a split or merge may change."}));
    }
    if tool == "eda.pcb_resolve_gate_swap" {
        properties.insert("back_annotate".into(), json!({"type":"boolean"}));
    }
    if matches!(
        tool,
        "eda.footprint_batch_preview" | "eda.footprint_batch_generate"
    ) {
        properties.insert(
            "tables".into(),
            json!({"type":"array","items":{"type":"string"},"minItems":1,"maxItems":256}),
        );
    }
    if matches!(
        tool,
        "eda.library_capture_revision"
            | "eda.library_compare_revision"
            | "eda.library_use_revision"
    ) {
        let names = match tool {
            "eda.library_capture_revision" => vec!["spec"],
            _ => vec!["entry", "target"],
        };
        for key in names {
            properties.insert(key.into(), json!({"type":"object"}));
        }
        if tool != "eda.library_use_revision" {
            properties.insert(
                "component_id".into(),
                json!({"type":"string","format":"uuid"}),
            );
        } else {
            properties.insert("review".into(),json!({"type":"string","description":"Review returned by eda.library_compare_revision for this exact entry and target."}));
        }
        if tool != "eda.library_capture_revision" {
            let id = json!({"type":"string","format":"uuid"});
            properties.insert("target".into(),json!({"type":"object","oneOf":[
                {"required":["action","sheet_id","position","designator"],"additionalProperties":false,"properties":{
                  "action":{"const":"place"},"sheet_id":id,"position":coordinate_schema("Placement"),
                  "designator":{"type":"string"},"rotation":{"enum":[0,90,180,270]},"mirrored":{"type":"boolean"},
                  "cut_wire":{"type":["string","null"],"format":"uuid"}}},
                {"required":["action","component_id"],"additionalProperties":false,"properties":{
                  "action":{"const":"edit"},"component_id":id,"reselected_order":{"type":"boolean"}}}]}));
        }
    }
    if matches!(
        tool,
        "eda.library_scan" | "eda.library_preview_updates" | "eda.library_apply_updates"
    ) {
        if tool == "eda.library_apply_updates" {
            properties.insert("function_approvals".into(),json!({"type":"object","description":"Only after explicit approval of each changed pin function or polarity, map its component_id to the function_approval string from preview.","additionalProperties":{"type":"string"}}));
            properties.insert("review".into(), json!({"type":"string","format":"uuid"}));
        }
        let entries = json!({"type":"array","items":{"type":"object"},"description":"Validated .cfrev JSON entries. Successor indices are zero-based."});
        if tool == "eda.library_scan" {
            properties.insert("entries".into(), entries);
        } else {
            let id = json!({"type":"string","format":"uuid"});
            let flag = json!({"type":"boolean"});
            let action = json!({"oneOf":[
                {"type":"object","additionalProperties":false,"required":["kind","entry"],"properties":{"kind":{"enum":["update","restore"]},"entry":{"type":"integer","minimum":0},"keep_value":flag,"keep_ratings":flag,"keep_mode":flag}},
                {"type":"object","additionalProperties":false,"required":["kind","symbol_id","footprint_id","value","pin_map"],"properties":{"kind":{"const":"replace"},"symbol_id":id,"footprint_id":id,"value":{"type":"string"},"pin_map":{"type":"object","additionalProperties":{"type":"string"}}}}
            ]});
            properties.insert("plan".into(),json!({"type":"object","additionalProperties":false,"required":["edits"],"properties":{"entries":entries,"edits":{"type":"array","minItems":1,"items":{"type":"object","additionalProperties":false,"required":["component_id","action"],"properties":{"component_id":id,"action":action}}}}}));
        }
    }
    if tool == "eda.datasheet_dimensions" {
        properties.insert("spec".into(), json!({"type":"object"}));
        properties.insert("component_id".into(), json!({"type":"string"}));
        properties.insert("evidence".into(),json!({
            "type":"object","required":["document","drawing","page","unit","table"],
            "properties":{
                "document":{"type":"string","minLength":1,"maxLength":256},
                "revision":{"type":"string","maxLength":256},
                "drawing":{"type":"string","minLength":1,"maxLength":256},
                "page":{"type":"integer","minimum":1,"maximum":eda_engine::generic::evidence::MAX_PAGE},
                "unit":{"enum":["mm","mil","in","um","µm"]},
                "table":{"type":"string","minLength":1,"maxLength":eda_engine::generic::evidence::TABLE_BYTES,
                    "description":"Up to 16384 UTF-8 bytes. Use decimal points, at most six fractional digits and 500 mm. Separate triples with spaces, pipes or tabs. Supply - for every missing cell. Document, revision and drawing with mapped row and unit must each fit 256 bytes without controls."}
            }
        }));
    }
    if tool == "eda.active_bom" {
        properties.insert(
            "boards".into(),
            json!({"type":"integer","minimum":1,"maximum":1000000}),
        );
    }
    if tool == "eda.set_active_bom" {
        properties.insert("settings".into(), json!({"type":"object"}));
    }
    if tool == "eda.edit_solutions" {
        properties.insert("edit".into(),json!({"type":"object","required":["action"],"properties":{"action":{"enum":["save","approve","withdraw","prefer","remove"]},"index":{"type":["integer","null"],"minimum":0},"choice":{"type":"object"}}}));
    }
    if tool == "eda.generic_preview" {
        properties.insert("include_step".into(),json!({"type":"boolean","description":"Include standalone STEP text for a generated physical package."}));
        properties.insert("spec".into(), json!({"type":"object"}));
        properties.insert("component_id".into(),json!({"type":"string","description":"Existing component UUID for a physical package comparison"}));
    }
    if tool == "eda.schematic_put_generic" {
        for k in ["spec", "target"] {
            properties.insert(k.into(), json!({"type":"object"}));
        }
    }
    if tool == "eda.schematic_add_component" {
        properties.insert("package_id".into(),json!({"type":"string","description":"Existing physical package UUID for another unit; omit to start a package"}));
        properties.insert("mirrored".into(), json!({"type":"boolean"}));
        properties.insert("cut_wire".into(),json!({"type":"string","description":"Optional wire UUID to cut at the two aligned component pins in the placement transaction"}));
        properties.insert("footprint_id".into(),json!({"type":"string","description":"Optional imported footprint variant UUID; defaults to the source model"}));
    }
    if matches!(
        tool,
        "eda.schematic_place_power_port" | "eda.schematic_set_power_port"
    ) {
        properties.insert("mirrored".into(), json!({"type":"boolean"}));
        properties.insert("hide_name".into(), json!({"type":"boolean"}));
        properties.insert("style".into(),json!({"enum":["ground","analog_ground","chassis","earth","positive","negative","bar","flag"]}));
        properties.insert("rotation".into(), json!({"enum":[0,90,180,270]}));
        properties.insert("name".into(),json!({"type":"string","description":"Exact global name. Omit for stock default or flag."}));
        properties.insert(
            "position".into(),
            json!({"type":"object","description":"Anchor with x, y decimal strings and unit"}),
        );
    }
    if tool == "eda.schematic_set_power_port" {
        properties.insert("locked".into(), json!({"type":"boolean"}));
        properties.insert("style".into(),json!({"enum":["ground","analog_ground","chassis","earth","positive","negative","bar","flag","custom"]}));
        properties.insert("color".into(),json!({"type":"array","items":{"type":"integer","minimum":0,"maximum":255},"minItems":3,"maxItems":3}));
        properties.insert("fields".into(),json!({"type":"array","items":{"type":"object"},"description":"Edited field records from power.custom.symbol.display.fields. Preserve identity, key, name and source value."}));
    }
    if tool == "eda.schematic_set_text_position" {
        properties.insert(
            "field".into(),
            json!({"enum":["designator","value","power"]}),
        );
        properties.insert("position".into(),json!({"type":["object","null"],"description":"Sheet center of text with x, y decimal strings and unit. Null restores automatic placement."}));
    }
    if tool == "eda.schematic_set_net_label" {
        properties.insert("name".into(), json!({"type":"string"}));
        properties.insert("position".into(), json!({"type":"object"}));
    }
    if matches!(
        tool,
        "eda.schematic_place_wire"
            | "eda.schematic_set_wire_vertices"
            | "eda.schematic_move_wire_segment"
            | "eda.schematic_delete_wire"
            | "eda.schematic_place_net_label"
            | "eda.schematic_set_net_label"
            | "eda.schematic_delete_net_label"
            | "eda.schematic_place_junction"
            | "eda.schematic_move_junction"
            | "eda.schematic_delete_junction"
            | "eda.schematic_break_wire"
            | "eda.schematic_set_grid"
            | "eda.schematic_set_page"
    ) {
        properties.insert("expected_revision".into(), revision_schema());
        for (name, spec) in &mut properties {
            match name.as_str() {
                "position" => *spec = coordinate_schema("Sheet position with decimal x and y"),
                "vertices" => {
                    *spec = json!({"type":"array","minItems":2,"items":coordinate_schema("Wire vertex")})
                }
                "sheet_id" | "wire_id" | "label_id" | "junction_id" => {
                    spec["format"] = json!("uuid")
                }
                "segment_index" => spec["minimum"] = json!(0),
                "half_gap_native" | "width_native" | "height_native" => spec["minimum"] = json!(1),
                "snap_grid_native" => {
                    *spec = json!({"type":"integer","minimum":19685,"maximum":3937008})
                }
                "name" => spec["minLength"] = json!(1),
                "page" => {
                    *spec = json!({"type":"object","required":["columns","rows","origin","margins","show_zones","title_block","title","document_number","revision","drawn_by"],"properties":{
                        "columns":{"type":"integer","minimum":1,"maximum":99},"rows":{"type":"integer","minimum":1,"maximum":26},
                        "origin":{"enum":["top_left","top_right","bottom_left","bottom_right"]},
                        "margins":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer","minimum":0}},
                        "show_zones":{"type":"boolean"},"title_block":{"type":"boolean"},"title":{"type":"string"},"document_number":{"type":"string"},"document_blank":{"type":"boolean"},"revision":{"type":"string"},"drawn_by":{"type":"string"},"appearance":{"type":"object"}
                    }})
                }
                _ => {}
            }
        }
    }
    if tool == "eda.schematic_place_signal_harness" {
        properties.insert(
            "vertices".into(),
            json!({"type":"array","minItems":2,"items":coordinate_schema("Harness vertex")}),
        );
        properties.insert(
            "width_um".into(),
            json!({"type":"integer","minimum":10,"maximum":5000}),
        );
        properties.insert("harness".into(),json!({"type":"object","required":["link","kind","members"],"properties":{"link":{"type":"string"},"kind":{"type":"string"},"members":{"type":"array","minItems":1,"maxItems":1024,"uniqueItems":true,"items":{"type":"string"}}}}));
    }
    if tool == "eda.documentation_set" {
        properties.insert("book".into(),json!({"type":"object","description":"Complete version 1 book from documentation_get","required":["version","documents"],"properties":{"version":{"const":1},"documents":{"type":"array","items":{"type":"object"}},"schematic_pdf":{"type":"boolean"},"board_pdf":{"type":"boolean"},"drawing_pdf":{"type":"boolean"},"drawing_output":{"type":"object"},"schematic":{"type":"object"},"board":{"type":"object"}}}));
        properties.insert("refresh".into(),json!({"type":"boolean","description":"Explicitly accept the current source revision for all documents"}));
        properties.insert("refresh_document".into(),json!({"type":"string","format":"uuid","description":"Refresh one drawing by ID. Supply the unchanged book from documentation_get and omit refresh."}));
    }
    if tool == "eda.documentation_pdf" {
        properties.insert(
            "source".into(),
            json!({"type":"string","enum":["schematics","pcb","drawings"]}),
        );
        properties.insert("profile".into(),json!({"type":"object","description":"Override job settings for this print. Paper, margins and drawing positions are mm."}));
    }
    if tool == "eda.schematic_copy_selection" {
        properties.insert("portable".into(),json!({"type":"boolean","description":"Include referenced symbols, footprint definitions and embedded models for cross-project paste."}));
    }
    if tool == "eda.schematic_set_drawing" {
        let mut settings = schemars::generate::SchemaSettings::default();
        settings.inline_subschemas = true;
        let graphic = settings
            .into_generator()
            .into_root_schema_for::<eda_model::schematic::SheetGraphic>();
        properties.insert("graphics".into(), json!({"type":"array","items":graphic}));
        properties.insert(
            "notes".into(),
            json!({"type":"array","description":"Ordered notes from document_get. Keep sheet extensions. Edit raw value on strings and frames, or sheet.table.cells[j].text.value on the row-major spanning owner. Preserve covered slots, styles and dimensions.","items":{"type":"object"}}),
        );
    }
    if tool == "eda.schematic_set_bus" {
        properties.insert(
            "vertices".into(),
            json!({"type":"array","minItems":2,"items":coordinate_schema("Bus vertex")}),
        );
        properties.insert("entry".into(), json!({"type":"boolean"}));
        properties.insert("bus_id".into(), json!({"type":"string"}));
        properties.insert("split".into(),json!({"type":"boolean","default":false,"description":"Insert inline vertices at new junctions when placing a trunk."}));
        properties.insert(
            "width_um".into(),
            json!({"type":"integer","minimum":10,"maximum":5000}),
        );
        properties.insert("color".into(),json!({"type":"array","items":{"type":"integer","minimum":0,"maximum":255},"minItems":3,"maxItems":3}));
    }
    if tool == "eda.schematic_set_component" {
        for name in ["designator", "value", "footprint_id"] {
            properties.insert(name.into(), json!({"type":["string","null"]}));
        }
    }
    let closed = contract::complete(tool, &mut properties);
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":!closed})
        .as_object()
        .expect("schema object")
        .clone()
}

fn definitions() -> Vec<Tool> {
    [
        ("eda.library_search", "Search an external library by device name. Use official:all for LibrePCB or online for EasyEDA manufacturer part number and LCSC search. Page by offset in groups of 100.", vec!["provider","source","query"]),
        ("eda.library_preview", "Preview the native definitions, mapping and limitations of a library device.", vec!["provider","source","key"]),
        ("eda.library_import", "Import a device and footprint into the project for offline placement.", vec!["expected_revision","provider","source","key"]),
        ("eda.document_add","Add an ActiveBOM (immediately published), schematic, PCB or Output Job File with a new project-relative name. Save the document to publish membership, resources and project settings together.",vec!["expected_revision","kind","name"]),
        ("eda.project_open", "Return this server's attached visible or background project session.", vec![]),
        ("eda.variant_create","Create a named assembly variant or copy an existing population.",vec!["expected_revision","name","description"]),
        ("eda.variant_edit","Edit variant name and description without changing its identity.",vec!["expected_revision","variant_id","name","description"]),
        ("eda.variant_set_paste","Control whether Not Fitted components receive stencil openings in this variant.",vec!["expected_revision","variant_id","enabled"]),
        ("eda.variant_delete","Remove a variant that is not selected by the Output Job.",vec!["expected_revision","variant_id"]),
        ("eda.variant_set_components","Edit fitted state, alternate, comment or descriptive parameter by physical ID from project_get.variant_occurrences. Source IDs address only the original. Null parameter value restores inheritance.",vec!["expected_revision","variant_id","component_ids","change"]),
        ("eda.outputs_set_variant","Select a saved variant for assembly outputs. Null selects the base design.",vec!["expected_revision","variant_id"]),
        ("eda.history_actions","Describe the undo and redo tips, including action, origin and transaction ID.",vec![]),
        ("eda.mechanical_report","Report fitted components and free bodies, missing models, scoped Component Clearance and global bounding-box warnings in mm for the output variant. Board penetration is not checked.",vec![]),
        ("eda.simulation_parts","List compiled part values, pins, simulation nets and available SPICE definition names.",vec![]),
        ("eda.simulation_models","Get proposed unreviewed SPICE assignments with source, digest and terminal order for one physical part.",vec!["reference"]),
        ("eda.simulation_fit_diode","Legacy two-point approximation, no series resistance or independent checks. Prefer simulation_fit_curve. Generate an unreviewed SPICE diode asset and estimate IS and N at 27 C from a cited pair of forward voltages and currents. Supply fit {source, volts:[v1,v2], amps:[i1,i2], reviewed:false}. Requires human review.",vec!["fit"]),
        ("eda.simulation_run","Run a typed simulation setup against the current schematic without saving it. No raw SPICE accepted.",vec!["setup"]),
        ("eda.project_git_status","Read saved Git status, branches and local history for the attached project.",vec![]),
        ("eda.project_git_compare","Compare the editor design to a full Git commit ID.",vec!["commit"]),
        ("eda.project_get", "Read the project tree, revision token and variant_occurrences with physical IDs, paths and designators.", vec![]),
        ("eda.pcb_set_via_tenting","Cover or expose selected vias on each face; null leaves that face unchanged.",vec!["expected_revision","via_ids","top","bottom"]),
        ("eda.pcb_set_pad_probe_access","Declare a placed pad accessible on the component side after assembly.",vec!["expected_revision","pad_id","enabled"]),
        ("eda.arrange_components","Align or equally space schematic or PCB components in one transaction.",vec!["expected_revision","arrangement"]),
        ("eda.outputs_set_fabrication","Configure drill drawings, coordinate lists and fabrication netlists.",vec!["expected_revision","output","enabled"]),
        ("eda.set_probe_style","Set a project probe style for reviewed ECO transfer. Lengths are in native units.",vec!["expected_revision","stage","style"]),
        ("eda.set_probe_usage","Set a project or net minimum physical site count. Zero prohibits sites. Null inherits.",vec!["expected_revision","stage","net_id","count"]),
        ("eda.pcb_set_testpoint","Assign or remove a pad or via testpoint on one face.",vec!["expected_revision","object_id","stage","bottom","assigned"]),
        ("eda.pcb_manage_testpoints","Assign missing or clear testpoints on the given nets, stage and face.",vec!["expected_revision","net_ids","stage","bottom","assign"]),
        ("eda.pcb_set_pad_expansions","Set local solder and paste mask radial expansions in native units. Null restores the applied rule.",vec!["expected_revision","pad_id","mask_expansion","paste_expansion"]),
        ("eda.pcb_set_designator_stroke","Change selected designator stroke widths in a single transaction.",vec!["expected_revision","component_ids","width","unit"]),
        ("eda.pcb_set_designator_style","Edit component-local PCB designator dimensions, position and visibility. Use null style to restore default artwork.",vec!["expected_revision","component_id","style"]),
        ("eda.pcb_set_via_dimensions","Set the copper diameter and drilled hole of a placed via.",vec!["expected_revision","via_id","diameter","drill","unit"]),
        ("eda.pcb_set_mounting_hole","Add a nonplated hole or edit an existing hole using optional hole_id.",vec!["expected_revision","position","diameter","unit"]),
        ("eda.pcb_remove_mounting_hole","Delete a nonplated board hole.",vec!["expected_revision","hole_id"]),
        ("eda.outputs_set_assembly","Enable or disable a supported assembly file in the Output Job.",vec!["expected_revision","output","enabled"]),
        ("eda.schematic_move_junction","Move an explicit schematic junction.",vec!["expected_revision","junction_id","position"]),
        ("eda.schematic_delete_junction","Remove an explicit schematic junction.",vec!["expected_revision","junction_id"]),
        ("eda.project_set_parameters","Replace local project parameters in order. Unique names, case insensitive, no surrounding whitespace. Read current parameters via eda.project_get.",vec!["expected_revision","parameters"]),
        ("eda.project_set_erc_mode","Set ERC rule or pair_Input_Output (alphabetical electrical type names) or pair_Passive_Unconnected to no_report, warning, error, fatal or inherit.",vec!["expected_revision","rule_id","mode"]),
        ("eda.schematic_annotate","Assign available references to unannotated components and optionally duplicate designators in one transaction.",vec!["expected_revision","reset_duplicates"]),
        ("eda.schematic_break_wire","Open an interior gap in a wire segment using the specified center and positive half-gap in native units.",vec!["expected_revision","wire_id","segment_index","position","half_gap_native"]),
        ("eda.pcb_move_board_edge","Slide one edge of a rectangular board.",vec!["expected_revision","edge_index","position"]),
        ("eda.pcb_copper_text","Read PCB copper strings, original KiCad data, proposed disposition and current review status. Native Stroke geometry may add or lose metal. Inspect the actual board before reviewing.",vec![]),
        ("eda.pcb_review_copper_text","Accept one current copper text substitution. Choose metal for on-board strokes, exterior_note for an external fabrication note without metal or exclude for a hidden or reassigned source. Never waives DRC.",vec!["expected_revision","object_id","disposition"]),
        ("eda.pcb_edit_primitive","Place or replace a PCB object in native integer units. Supply object_id for edit/delete. item contains kind (pad, via, line, arc, keepout_track, keepout_arc, keepout_fill, keepout_region, cutout, slot, text, dimension, mask, paste), face (top, bottom, multi, top_overlay, bottom_overlay, mechanical), points [{x,y}], width, height, drill, optional net_id, rectangular, locked, tented [top,bottom], mask_expansion, paste_expansion. Via requires multi. New vias inherit board tenting unless supplied explicitly. On edit omitted or unchanged tenting retains its source. Use eda.pcb_set_via_tenting to make a matching value explicit. Omit net_id for an unassigned through via. Pad, mask and paste rotation uses 0, 90, 180 or 270 degrees. Keepout fill takes opposite corners or four rectangle vertices. Line takes 2 points. Arc takes center, radius handle, start and end rays, optional clockwise. Text takes text, rotation, mirror_x, mirror_y and optional text_width (zero for automatic). Signal text uses unassigned copper on top, bottom or {inner:n}. For live text round-trip caption including owner, field, original, copper_source and review. The engine recalculates display. Mechanical dimension takes two endpoints and an offset point, optional axis (aligned/horizontal/vertical), units (auto/mm/mil/inch/cm), precision (0–6), text_position and references [C,D]. Each reference is null for free or {owner:UUID,feature:zero-based index} matching the endpoint. Use PCB document ID for board, 0 for centers or origins, 0/1/2 for arc center/start/end. Omitted references detach on complete replacement. Mechanical cutout takes polygon vertices and optional corner_radii (one per vertex, zero for sharp), slot takes endpoints and width. Keepout restrictions [tracks,vias,smd,through,copper] flags. Use null item to delete.",vec!["expected_revision","item"]),
        ("eda.pcb_set_fixed_copper","Place or replace a fixed copper fill (two opposite corners or four ordered rectangle corners including rotated fills) or solid region (simple open vertex list). Use native integer coordinates. Omitted net and lock default to No Net and unlocked.",vec!["expected_revision","kind","layer","vertices"]),
        ("eda.pcb_remove_fixed_copper","Remove one unlocked fill or solid region.",vec!["expected_revision","object_id"]),
        ("eda.edit_custom_land","Edit a custom pad contour or independent mask rectangle by zero-based index in a local definition. Supply symbol_id or use a PCB component UUID in copy_from for Save as Copy. Use native coordinates.",vec!["expected_revision","spec"]),
 ("eda.package_create","Generate a new editable custom part from a complete package_preview preset with user dimensions.",vec!["expected_revision","spec"]),
        ("eda.routing_start","Start a read-only background preflight with optional proposed geometry. Pass {} as spec for all nets or guided alone for ActiveRoute review or batch alone for Auto Route.",vec!["spec"]),
 ("eda.routing_status","Read revision-bound preflight results, protected IDs and optional trial score.",vec!["job_id"]),
 ("eda.routing_pause","Pause a batch job after the current work unit.",vec!["job_id"]),
 ("eda.routing_resume","Continue the paused batch.",vec!["job_id"]),
 ("eda.routing_stop","Cancel preflight or guided work. Stop batch search and retain a partial result for review.",vec!["job_id"]),
 ("eda.routing_apply_batch","Recheck and commit reviewed placement and route changes at the job revision.",vec!["job_id","expected_revision"]),
 ("eda.routing_cancel","Cancel this client's active routing analysis.",vec!["job_id"]),
 ("eda.routing_set_plan","Replace board planning rules and intent. Dimensions in µm. See docs/specs/routing-planning.md.",vec!["expected_revision","spec"]),
 ("eda.routing_apply_guided","Recheck selected connections and apply the via-free guided selection atomically.",vec!["expected_revision","spec"]),
 ("eda.routing_apply","Revalidate and apply proposed geometry at the reviewed revision as one undoable transaction.",vec!["expected_revision","spec"]),
 ("eda.copper_report","Retained islands, contact counts and paths to pads. Indices valid only at this revision.",vec![]),
("eda.copper_preview","Preview polygon, island or via field change. New IDs are provisional. Pitch and offset in µm.",vec!["spec"]),
("eda.copper_tools","Apply polygon, island or via field operation. See docs/specs/polygon-pours.md.",vec!["expected_revision","spec"]),
("eda.swap_suggestions","Compare enabled PCB component mappings by Manhattan airwire length and crossings. Review changes, firmware and electrical functions with the user before submitting the unchanged action with reviewed=true via signal_tools.",vec!["component_id"]),
("eda.signal_report","Read pair rules, candidates, schematic anchors and routed geometry in mm.",vec![]),
 ("eda.connections","Edit component Pin Connections or Pad Connections, place, remove or back-annotate discrete jumpers, set net or display. Jumper keys are footprint land UUIDs. See docs/specs/013-m08n2.md.",vec!["expected_revision","edit"]),
 ("eda.signal_tools","Configure swap groups, enable PCB swapping, stage approved gates, replace pair plan or sheet directives, route pad lanes, swap reviewed pins, replace timing plan or tune routed tracks. Dimensions in µm. See docs/specs/pcb-signals.md.",vec!["expected_revision","spec"]),
 ("eda.package_preview","List footprint wizard presets or generate a custom library part by supplying a preset as spec.",vec![]),("eda.pcb_board_tools","Placement and package routing. spec uses action tag, UUID members, native x/y coordinates and µm dimensions. See docs/specs/pcb-placement.md.",vec!["expected_revision","spec"]),
        ("eda.pcb_set_routing_policy","Replace board.routing from document_get. Micrometres at 1 nm precision, ranges [min,preferred,max]. First matching row per cell, null inherits. Omitted collections cleared.",vec!["expected_revision","policy"]),
        ("eda.pcb_resolve_rules","Read effective constraints in native units with exact values in dimensions_um, matching rule names and profile for one PCB net and layer.",vec!["net_id","layer"]),
        ("eda.pcb_set_stack","Set ordered stack from top to bottom. Rows: layer (top_copper, inner_1 through inner_62, bottom_copper), name, copper_um, dielectric_um (below, zero on bottom), material, dk_milli, optional plane net UUID.",vec!["expected_revision","stack"]),
        ("eda.pcb_set_polygons","Replace all polygon definitions in board.pours.polygons using native units. Optional same_net uses none/all/polygons_only. Omission retains prior intent or defaults to polygons_only on creation. Optional pattern uses mode solid/hatched/outline, hatch grid45/grid90/horizontal/vertical, track_width, grid_size and min_length. Imported polygons retain kicad source metadata on update. Use locked to protect a polygon and unlock before editing. Angled source hatch uses microdegrees. Derived copper rebuilds automatically.",vec!["expected_revision","polygons"]),
        ("eda.pcb_set_board_outline","Replace the perimeter with one simple straight-edged polygon.",vec!["expected_revision","vertices"]),
        ("eda.pcb_move_board","Translate the board and on-board design objects together.",vec!["expected_revision","offset"]),
        ("eda.pcb_set_via_drills","Change the drill size of a group of vias while retaining every copper diameter.",vec!["expected_revision","via_ids","drill","unit"]),
        ("eda.pcb_unroute_room","Remove pad-to-pad paths in a named room. Include crossing paths to the next pad when requested. Preserve outside-to-outside paths and entire locked connections by default.",vec!["expected_revision","room_name","include_crossing"]),
        ("eda.pcb_unroute_component","Remove component connections up to the next pads, preserving locked objects by default.",vec!["expected_revision","component_id"]),
        ("eda.pcb_unroute_connection","Remove one connection at the picked track, via or pad; stop at pads and branches.",vec!["expected_revision","object_id","position","layer"]),
        ("eda.pcb_set_copper_locked","Lock or unlock the geometry of the specified PCB tracks and vias.",vec!["expected_revision","object_ids","enabled"]),
        ("eda.pcb_set_preserve_loops","Protect parallel copper on a PCB net from automatic loop removal.",vec!["expected_revision","net_id","enabled"]),
        ("eda.pcb_clean_nets","Remove exactly stacked, matching track segments on a specified net or all nets.",vec!["expected_revision"]),
        ("eda.pcb_unroute_all","Remove routing on all nets, preserving locked tracks and vias by default.",vec!["expected_revision"]),
        ("eda.pcb_unroute_net","Remove tracks and vias of one net together, retaining logical connections.",vec!["expected_revision","net_id"]),
        ("eda.pcb_delete_routed_copper","Remove selected tracks and vias as one reversible edit.",vec!["expected_revision","object_ids"]),
        ("eda.document_status","List document IDs with unsaved changes in the shared session.",vec![]),
        ("eda.pcb_set_track_widths","Set the width of selected tracks in one transaction.",vec!["expected_revision","track_ids","width","unit"]),
        ("eda.schematic_set_component_values","Set the value of selected components in one transaction.",vec!["expected_revision","component_ids","value"]),
        ("eda.document_get", "Read a document by persistent document_id.", vec!["document_id"]),
        ("eda.object_get", "Read a design object by persistent object_id.", vec!["object_id"]),
        ("eda.testpoint_report","Return assigned board sites at the selected stage plus the net coverage CSV for both stages.",vec!["stage"]),
        ("eda.filter_objects","Evaluate a schematic or PCB selection expression at the current revision.",vec!["document_id","expression"]),
        ("eda.object_find", "Find objects in a document with kind, revision-bound cursor, and limit.", vec!["document_id"]),
        ("eda.schematic_place_sheet_instance","Create a sheet symbol from an existing child with its own channel designator.",vec!["expected_revision","parent","child","name","position"]),
        ("eda.schematic_add_child_sheet","Create a child document and its parent sheet symbol.",vec!["expected_revision","parent","name","position"]),
        ("eda.schematic_set_sheet_geometry","Move a sheet symbol, entry or port; supply size to resize a symbol.",vec!["expected_revision","object","position"]),
        ("eda.schematic_refactor_to_sheet","Move a selection to a placement point on another schematic.",vec!["expected_revision","source","target","objects","position"]),
        ("eda.schematic_transfer_to_sheet","Move selected parent objects into a child with their identities and connectivity.",vec!["expected_revision","child","objects"]),
        ("eda.schematic_place_sheet_terminal","Place a port on a child sheet or append an entry to a sheet symbol.",vec!["expected_revision","owner","position","name","io"]),
        ("eda.schematic_edit_sheet_terminal","Edit one port or sheet entry.",vec!["expected_revision","terminal","name","io"]),
        ("eda.schematic_synchronize_channel_entries","Apply the source port name and direction to all sibling entries matching the target entry’s current name. Requires a match in every instance.",vec!["expected_revision","source","target"]),
        ("eda.schematic_synchronize_sheet_terminals","Use one terminal name and I/O type for its counterpart.",vec!["expected_revision","source","target"]),
        ("eda.library_update_units","Update a complete native unit family, preserving used pin identities and footprint mapping.",vec!["expected_revision","family_id","units"]),
        ("eda.schematic_set_directive","Edit a directive from schematic_inspect. Supply the full directive with native coordinates, matching id and sheet_id. A nil id inserts a native Parameter Set or Blanket.",vec!["expected_revision","directive"]),
        ("eda.schematic_set_part_options","Update class_name, package schematic_only, exclude_from_bom, exclude_from_pos_files, dnp, toggle reconcile_assembly for full PCB synchronization via ECO, unit exclude_from_sim, locks, caption options, PartId or pin_assignments. Supply the full pin number map with active, display, show_name and show_number from schematic_inspect. Omitted options are preserved.",vec!["expected_revision","component_id","options"]),
        ("eda.schematic_pack_components","Pack compatible unannotated units into existing allocated packages.",vec!["expected_revision","strict_matching"]),
        ("eda.pcb_stage_gate_swap","Exchange pad nets and their attached copper on two interchangeable gates. Save or review the pending back-annotation.",vec!["expected_revision","first","second"]),
        ("eda.pcb_resolve_gate_swap","Apply a pending board gate swap to the schematic, or discard its back-annotation request.",vec!["expected_revision","board_component_id","back_annotate"]),
        ("eda.schematic_swap_package_units","Exchange the physical slots of two interchangeable placed gates.",vec!["expected_revision","first","second"]),
        ("eda.schematic_set_component_unit","Change a placed unit to another available unit within its package.",vec!["expected_revision","component_id","symbol_id"]),
        ("eda.schematic_set_symbol_mode","Change only the display mode of a supported generic instance. Use inherit, ansi or iec.",vec!["expected_revision","component_id","mode"]),
        ("eda.footprint_batch_preview","Omit tables for CSV templates. Otherwise supply one CSV string per table in integer micrometres. Set calculation.density to all, most, nominal or least. Blank below_face_um disables generated solids. Reports create, reuse, linked STEP and error per output.",vec![]),
        ("eda.footprint_batch_generate","Generate previewed CSV tables in the project footprint library as one transaction. Existing variants are preserved. Errors block all changes.",vec!["expected_revision","tables"]),
        ("eda.library_scan","Scan logical instances and physical channel references against .cfrev entries. Missing originals, edits and conflicts require review.",vec!["entries"]),
        ("eda.library_preview_updates","Preview explicit individual updates, restore local edits from the exact linked entry, or review replacements. Returns a single-use review for this plan. A new preview invalidates the last review. Map every old pin number to a new one. Reports before/after, ERC and project-wide PCB ECO impact without applying.",vec!["plan"]),
        ("eda.library_apply_updates","All clients including replacements must return review and project_revision as expected_revision from library_preview_updates in this process with the unchanged plan. Preview again after any failed attempt. PCB ECO separate.",vec!["expected_revision","plan","review"]),
        ("eda.library_capture_revision","Return a portable generic revision from a spec or placed component_id. Supply both to derive an updated draft.",vec![]),
        ("eda.library_compare_revision","Compare a revision. Supply a place or edit target for a review token. Without target, inspect only, optionally against component_id.",vec!["entry"]),
        ("eda.library_use_revision","Apply after eda.library_compare_revision. Return its review and project_revision as expected_revision with the unchanged entry and target. Older clients must compare again with target.",vec!["expected_revision","entry","target","review"]),
        ("eda.datasheet_dimensions","Read-only. Pass a generic spec with physical package for field names. Map relevant datasheet rows into evidence.table, one field = nominal, field = nominal ± tolerance or field = min nominal max per line, - for missing. Identify document, drawing, page, unit and optional revision. Include component_id for placed fit. Returns unconfirmed draft, retained fields, fit review and project_revision for a separate guarded edit. Inspect against source before placing.",vec!["spec"]),
        ("eda.active_bom","Read current output variant, sourcing choices, compatibility blockers, recommended orders and CSV. Omit boards to use document quantity (one without a document). Explicit boards overrides this read only. Choices use zero-based indices. Prices in millionths.",vec![]),
        ("eda.set_active_bom","Replace the ActiveBOM document settings returned by eda.active_bom.",vec!["expected_revision","settings"]),("eda.edit_solutions","Edit an ActiveBOM design_id. Save with edit={action:save,index:null,choice:{part:{manufacturer,mpn,document,value,package,ratings,pin_map_checked,fit_checked},project_only:false,offers:[{supplier,order_code}]}}. Set index to replace. Approve separately after human review. Prefer moves an approved choice first.",vec!["expected_revision","design_id","edit"]),
        ("eda.generic_preview","Preview a generic spec without placing. Use spec.physical from physical_presets or calculation_example (chip/SOIC). Set spec.physical.body to {below_face_um:3000} for through-hole or {below_face_um:0} for SMD. include_step=true requests STEP text. review.sizing reports calculated and applied dimensions in µm. Use optional component_id for substitution checks. Optional spec.arrays overrides the package geometry. Supply rows, columns, pitch_x_um, pitch_y_um and other fields from array_preset in generic_search. For guided layouts use a single guided_presets entry as the first and only array. Returns symbol and footprint in native units.",vec!["spec"]),
        ("eda.generic_search","Search offline families by query (empty for all). Returns editable spec, ordered pin names and package choices. Supported families include physical_presets and a calculation_example in micrometres. Set calculation.density to most, nominal or least.",vec!["query"]),
 ("eda.schematic_put_generic","Place or edit a generic spec from eda.generic_search. target action place requires sheet_id, position, designator, optional rotation, mirrored and cut_wire. Action edit requires component_id. spec.mode is inherit, ansi or iec. After requirements change clear ordering fields or explicitly set target.reselected_order. Confirm ratings.reviewed in a subsequent edit. Before reversing an already reviewed radial, first clear ratings.reviewed on the original orientation, then confirm the reversed mapping.",vec!["expected_revision","spec","target"]),
 ("eda.schematic_add_component", "Add a component; provide expected_revision, sheet_id, symbol_id, position, rotation, designator, and value.", vec!["expected_revision", "sheet_id", "symbol_id", "position", "rotation", "designator", "value"]),
        ("eda.schematic_set_component", "Change a component designator, value, or footprint binding with expected_revision.", vec!["expected_revision", "component_id"]),
        ("eda.schematic_transform_component","Orient and reposition a placed component. Wiring selects plain move, orthogonal drag, alternate bend or free drag.",vec!["expected_revision","component_id","position","rotation","mirrored","wiring","snap_grid_native"]),
        ("eda.schematic_set_appearance","Set colors atomically. Each edit has kind component (id, colors {fill,lines,pins}), primitive (wire or label id, color), graphic (symbol stroke id, filled, ink {background,line,fill}), frame (symbol_id, filled, ink for a closed multi-stroke body), net (physical wire_id, color) or clear_nets. Colors are [r,g,b] bytes or null for inheritance.",vec!["expected_revision","edits"]),
        ("eda.schematic_reposition_selection","Move or rotate sheet objects together about an anchor in native coordinates.",vec!["expected_revision","object_ids","transform","keep_connections"]),
        ("eda.schematic_copy_selection","Capture components, wires, labels, junctions and component pin bindings for paste.",vec!["object_ids"]),
        ("eda.schematic_paste_selection","Place a captured block in its project with fresh identities. Use a portable snippet to cross projects.",vec!["expected_revision","sheet_id","block","transform","reset_designators"]),
        ("eda.schematic_move_component", "Move or rotate a placed schematic component and stretch attached wire vertices.", vec!["expected_revision", "component_id", "position", "rotation"]),
        ("eda.schematic_set_drawing","Replace the complete notes and graphics lists on one sheet. Read both by document_get first. Preserve list order. Use native points, width_um and RGB. Controls are the interior vertices, arc through-point or two Bezier controls. Images use upper left and lower right. Preserve image metadata including id and sha256 to reuse embedded bytes. Supply image.data as base64 and update sha256 and pixels for a new file. Image stacking is back to front below vectors. Polygon closure is implicit. Circle takes center and radius point. Unlock separately before editing. No electrical connections.",vec!["expected_revision","sheet_id","notes","graphics"]),
        ("eda.schematic_set_page", "Set a sheet’s physical size in native units and its page style. Read the sheet with document_get and edit its page object.", vec!["expected_revision","sheet_id","width_native","height_native","page"]),
        ("eda.schematic_set_grid", "Set a schematic sheet's snap interval and visible grid; persists with the document.", vec!["expected_revision", "sheet_id", "snap_grid_native", "visible_grid"]),
        ("eda.schematic_delete_component", "Delete a placed schematic component and its pin bindings.", vec!["expected_revision", "component_id"]),
        ("eda.schematic_place_signal_harness","Place a typed signal harness and declaration. Connect individually named wires directly or with entries.",vec!["expected_revision","sheet_id","vertices","harness","width_um"]),
        ("eda.schematic_set_bus","Create or replace a bus or diagonal entry (trunk end first). Place a separate range label such as D[0..7].",vec!["expected_revision","sheet_id","vertices","entry","width_um"]),
        ("eda.schematic_place_wire", "Place a wire with explicit-unit vertices and expected_revision.", vec!["expected_revision", "sheet_id", "vertices"]),
        ("eda.schematic_set_wire_vertices", "Reshape a schematic wire with ordered explicit-unit vertices.", vec!["expected_revision", "wire_id", "vertices"]),
        ("eda.schematic_move_wire_segment", "Slide a schematic wire span while retaining its endpoints. Axis-aligned runs follow the perpendicular coordinate. Angled runs use vertical offset.", vec!["expected_revision", "wire_id", "segment_index", "target"]),
        ("eda.schematic_delete_wire_segments","Delete exact electrical spans in one edit. Each entry has wire UUID, zero-based edge and native integer points a and b in wire order. Subdivide at junctions.",vec!["expected_revision","segments"]),
        ("eda.schematic_delete_wire", "Delete a schematic wire as one undoable edit.", vec!["expected_revision", "wire_id"]),
        ("eda.schematic_place_junction", "Place an explicit schematic junction at a crossing with expected_revision.", vec!["expected_revision", "sheet_id", "position"]),
        ("eda.schematic_place_power_port","Place a global schematic power port or local ERC flag. No physical component.",vec!["expected_revision","sheet_id","position","style"]),
        ("eda.schematic_set_text_position","Position a component designator, value or power caption independently of its anchor.",vec!["expected_revision","object_id","field","position"]),
        ("eda.schematic_set_power_port","Move or rotate a power port or flag, edit rail name or style, or supply style to convert a global label. Delete via schematic_delete_net_label.",vec!["expected_revision","label_id"]),
        ("eda.schematic_set_net_label","Edit the name or anchor of an existing schematic net label.",vec!["expected_revision","label_id"]),
        ("eda.schematic_delete_net_label","Remove a schematic net label.",vec!["expected_revision","label_id"]),
        ("eda.schematic_place_net_label", "Place a net label with explicit-unit position and expected_revision.", vec!["expected_revision", "sheet_id", "position", "name"]),
        ("eda.constraints_remove","Remove a source constraint by ID for subsequent ECO transfer.",vec!["expected_revision","constraint_id"]),
        ("eda.constraints_get","Read source rows, applied_rows, compiled nets and pcb_nets keyed by UUID.",vec![]),("eda.constraints_replace","Replace source rows. SOURCE_WIDTHS class, source_net, project (All Nets) or width_set has native JSON value with name, nets (compiled UUIDs, empty for project/sets), width triple, optional layers [[layer,triple]], stack from constraints_get (required for sets or layers), set UUID, comment. Widths in native units, null to inherit.",vec!["expected_revision","rows"]),
        ("eda.constraints_set", "Set a project constraint using project_id or a net width using a PCB UUID from constraints_get.pcb_nets.", vec!["expected_revision", "scope_kind", "scope_id", "rule_id", "value", "unit"]),
        ("eda.pcb_drag_component","Translate a PCB component and its attached track ends as one edit.",vec!["expected_revision","component_id","position"]),
        ("eda.pcb_move_component", "Move or rotate a PCB component with expected_revision.", vec!["expected_revision", "component_id", "position", "rotation", "bottom"]),
        ("eda.pcb_deform_route_corner","Drag a square vertex inward to create a chamfer.",vec!["expected_revision","track_id","vertex_index","offset"]),
        ("eda.pcb_drag_route_junction","Drag the shared junction at origin on the identified track to a new position.",vec!["expected_revision","track_id","origin","position"]),
        ("eda.pcb_drag_via","Reposition a via and reshape connected copper on its layers.",vec!["expected_revision","via_id","position"]),
        ("eda.pcb_slide_track_segment", "Slide an existing track segment by a relative offset, keeping electrical contacts and clearance.", vec!["expected_revision","track_id","segment_index","offset"]),
        ("eda.pcb_unwind_routes","Remove one open end or a set of route edges. Use index zero for a via or arc.",vec!["expected_revision","picks","both_directions"]),
        ("eda.pcb_edit_routes","Gloss, retrace, round or add/remove terminal teardrops on explicit tracks. Supply segment_index for unroute_segment or optional local retrace/round.",vec!["expected_revision","track_ids","action"]),
        ("eda.pcb_gloss_tracks", "Simplify PCB traces with 45-degree bends in one undoable transaction.", vec!["expected_revision"]),
        ("eda.pcb_commit_route", "Commit a manual PCB route with expected_revision.", vec!["expected_revision", "net_id", "layer", "width", "width_unit", "vertices"]),
        ("eda.pcb_commit_route_with_vias", "Commit contiguous legs, optional width changes and stack-defined or through vias as one undoable route.", vec!["expected_revision", "net_id", "width", "width_unit", "legs"]),
        ("eda.eco_propose", "Compare schematic and PCB without modifying the project.", vec![]),
        ("eda.eco_validate", "Inspect ECO row validity and dependencies.", vec!["proposal", "enabled_row_ids"]),
        ("eda.eco_execute", "Apply valid selected ECO rows as one transaction.", vec!["expected_revision", "proposal", "enabled_row_ids"]),
        ("eda.erc_run", "Run schematic electrical checks on one revision.", vec![]),
        ("eda.drc_review","Review raw findings with keys, applied status, saved waivers, optional metadata, unconfigured checks and ERC settings. Use drc_run for unfiltered electrical evidence.",vec![]),
        ("eda.drc_set_waiver","Waive one unique DRC key with a required single-line reason up to 512 bytes and optional local author. Revoke with enabled false, empty reason and no author. Raw findings remain visible.",vec!["expected_revision","key","reason","enabled"]),
        ("eda.operation_status","Last 32 completed or failed DRC and production requests in this session. Inspect output before retrying.",vec![]),
        ("eda.drc_run", "Run PCB design-rule checks on one revision.", vec![]),
        ("eda.history_undo", "Undo the latest transaction by ID with expected_revision.", vec!["expected_revision", "transaction_id"]),
        ("eda.history_redo", "Redo the most recently undone transaction by ID with expected_revision.", vec!["expected_revision", "transaction_id"]),
        ("eda.history_redo_tip", "Read the current redo-tip transaction ID.", vec![]),
        ("eda.local_versions","List retained saves for a schematic or PCB.",vec!["document_id"]),
        ("eda.restore_local_version","Restore a retained schematic or PCB version into the editor for review and save.",vec!["document_id","key","expected_revision"]),
        ("eda.history_get", "Read the current undo-tip transaction ID.", vec![]),
        ("eda.project_save_all", "Save dirty project documents sequentially.", vec![]),
        ("eda.document_save", "Save one document by persistent document_id.", vec!["document_id"]),
        ("eda.documentation_get","Read print profiles, drawing documents, a suggested linked layout, feature IDs for dimensions, allowed kinds, and stale state.",vec![]),
        ("eda.documentation_set","Replace the complete documentation book in the Output Job. Preserve other drawings. Use refresh true after reviewing board edits.",vec!["expected_revision","book"]),
        ("eda.documentation_pdf","Publish schematics, pcb or drawings from the expected snapshot to a new .pdf file. Refuses stale drawing sources and broken references.",vec!["expected_revision","source","destination"]),
        ("eda.outputs_get","List registered output files, then read the requested document’s active profile, job settings, ordered links and inactive profiles. Omit job_id to read the primary.",vec![]),
        ("eda.outputs_edit","Edit the selected job or container. select_folder and delete_folder also handle PDF containers. Add rows before setting ordered links. Delete requires the selected ID.",vec!["expected_revision","edit"]),
        ("eda.outputs_set", "Configure first-slice Gerber layers, drill, and DRC report with expected_revision.", vec!["expected_revision", "gerber_layers", "drill_enabled", "drc_enabled"]),
        ("eda.ipc2581", "Write a new IPC-2581 A base-board electrical review file to an absolute path at expected_revision. Two layers only. Omits mask, paste, legend, mechanical, BOM and AVL. No release validation.", vec!["expected_revision", "destination","units","precision"]),
        ("eda.release_prepare","Validate and stage a local release for review. Returns token and report.",vec!["expected_revision","config"]),
        ("eda.release_inspect","Recheck staged release and inspect report or preview a relative path.",vec!["expected_revision","token"]),
        ("eda.release_publish","Publish reviewed files to the new local destination.",vec!["expected_revision","token"]),
        ("eda.release_cancel","Discard staged release.",vec!["expected_revision","token"]),
        ("eda.outputs_generate", "Generate selected container files and revision manifest into destination at expected_revision.", vec!["expected_revision", "destination"]),
    ].into_iter().map(|(name, description, required)| Tool::new(name, description, schema(name, &required))).chain(assist::tools()).collect()
}

fn arg_id(args: &Map<String, Value>, name: &str) -> Result<Id, String> {
    args.get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing {name}"))?
        .parse()
        .map_err(|_| format!("invalid {name}"))
}

const REVIEW_RETRY: &str = "Missing or mismatched revision review. Run eda.library_compare_revision with entry and target, then pass review and project_revision as expected_revision with that same entry and target.";

fn revision_review(
    project: Id,
    revision: ProjectRevision,
    entry: &eda_engine::component_library::Entry,
    target: &eda_engine::generic::Target,
) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    // Bind this acknowledgement to the MCP process as well as the host session.
    static INSTANCE: std::sync::OnceLock<Id> = std::sync::OnceLock::new();
    let bytes = serde_json::to_vec(&(
        INSTANCE.get_or_init(Id::new_v4),
        project,
        revision,
        entry,
        target,
    ))
    .map_err(|e| e.to_string())?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

fn arg_revision(args: &mut Map<String, Value>) -> Result<ProjectRevision, String> {
    serde_json::from_value(
        args.remove("expected_revision")
            .ok_or("missing expected_revision")?,
    )
    .map_err(|error| error.to_string())
}

fn transport_error(error: eda_session::ipc::ClientError) -> CallToolResult {
    let code = if matches!(error, eda_session::ipc::ClientError::WrongResponse) {
        "WrongOwner"
    } else {
        "OwnerUnavailable"
    };
    CallToolResult::structured_error(json!({"error_code":code,"error_message":error.to_string()}))
}

fn response_result(response: Response) -> CallToolResult {
    let value = serde_json::to_value(response).expect("response serializable");
    if value
        .get("error_code")
        .is_some_and(|value| !value.is_null())
    {
        CallToolResult::structured_error(value)
    } else {
        CallToolResult::structured(value)
    }
}

// Serde can decode positional arrays as structs and null as an omitted
// Option. Neither is a valid way to request a routing scope over MCP.
fn routing_input(raw: &Value) -> Result<(), String> {
    for path in [
        "",
        "/batch",
        "/scope",
        "/batch/scope",
        "/guided",
        "/proposal",
    ] {
        if raw.pointer(path).is_some_and(|v| !v.is_object()) {
            return Err(format!("Expected an object at spec{path}"));
        }
    }
    for path in ["/scope", "/batch/scope"] {
        if let Some(fields) = raw.pointer(path).and_then(Value::as_object) {
            for (key, value) in fields {
                if value.is_null() || value.as_array().is_some_and(Vec::is_empty) {
                    return Err(format!("Select a nonempty {key} scope or omit the filter"));
                }
            }
            if let Some(points) = fields.get("area").and_then(Value::as_array)
                && (points.len() < 3
                    || points.iter().any(|p| {
                        !p.is_object()
                            || p.get("x").is_none()
                            || p.get("y").is_none()
                            || p.as_object().is_some_and(|o| o.len() != 2)
                    }))
            {
                return Err("Select an area with at least three x/y points".into());
            }
        }
    }
    Ok(())
}

#[test]
fn batch_routing_input_rejects_malformed_filters() {
    for raw in [
        json!([]),
        json!({"batch":[]}),
        json!({"batch":null}),
        json!({"scope":[]}),
        json!({"batch":{"scope":[]}}),
    ] {
        assert!(routing_input(&raw).is_err());
    }
    for key in [
        "class",
        "room",
        "connection",
        "layer",
        "nets",
        "classes",
        "components",
        "area",
    ] {
        for value in [Value::Null, json!([])] {
            let scope = json!({(key):value});
            assert!(routing_input(&json!({"batch":{"scope":scope}})).is_err());
            assert!(routing_input(&json!({"scope":scope})).is_err());
        }
    }
    assert!(routing_input(&json!({"batch":{"scope":{},"layers":[]}})).is_ok());
}
impl EdaMcp {
    fn routing_job(
        &self,
        name: &str,
        mut args: Map<String, Value>,
    ) -> Result<CallToolResult, String> {
        match name {
            "eda.routing_start" => {
                #[derive(serde::Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Start {
                    #[serde(default)]
                    scope: eda_engine::planning::Scope,
                    batch: Option<eda_engine::planning::batch::Request>,
                    guided: Option<eda_engine::planning::guided::Request>,
                    proposal: Option<eda_engine::planning::Proposal>,
                    #[serde(default)]
                    alternatives: Vec<eda_engine::planning::Proposal>,
                }
                let raw = args.remove("spec").ok_or("Missing spec")?;
                routing_input(&raw)?;
                let spec: Start = serde_json::from_value(raw).map_err(|e| e.to_string())?;
                let mut slot = self
                    .routing
                    .lock()
                    .map_err(|_| "Routing worker unavailable")?;
                if slot
                    .as_ref()
                    .is_some_and(|j| j.job.status.lock().is_ok_and(|s| !s.finished))
                {
                    return Err("Cancel or wait for the current routing job".into());
                }
                let resp = self
                    .client
                    .request(Operation::Snapshot)
                    .map_err(|e| e.to_string())?;
                let rev = resp.project_revision;
                let s: eda_model::ProjectState =
                    serde_json::from_value(resp.result.ok_or("No project")?)
                        .map_err(|e| e.to_string())?;
                s.manifest.require(&[eda_model::DocumentKind::Pcb])?;
                let id = Id::new_v4();
                if spec.alternatives.len() > 64 {
                    return Err("Up to 64 routing alternatives per analysis".into());
                }
                let requires_review = spec.proposal.is_some()
                    || spec.guided.is_some()
                    || slot.as_ref().is_some_and(|j| j.requires_review);
                let worker = if let Some(b) = spec.batch {
                    if spec.guided.is_some()
                        || spec.scope != Default::default()
                        || spec.proposal.is_some()
                        || !spec.alternatives.is_empty()
                    {
                        return Err("Use batch separately from preflight".into());
                    }
                    b.scope.validate_references(&s)?;
                    if b.layers.iter().any(|&l| !s.pcb.board.signal(l)) {
                        return Err("Select signal layers".into());
                    }
                    eda_engine::planning::Job::batch(s, rev, b)
                } else if let Some(g) = spec.guided {
                    if spec.scope != Default::default()
                        || spec.proposal.is_some()
                        || !spec.alternatives.is_empty()
                    {
                        return Err("Use guided separately from preflight".into());
                    }
                    eda_engine::planning::Job::guided(s, rev, g)
                } else {
                    spec.scope.validate_references(&s)?;
                    eda_engine::planning::Job::compare(
                        s,
                        rev,
                        spec.scope,
                        spec.proposal,
                        spec.alternatives,
                    )
                };
                *slot = Some(RoutingSession {
                    id,
                    job: worker,
                    requires_review,
                });
                Ok(CallToolResult::structured(
                    json!({"job_id":id,"project_revision":rev}),
                ))
            }
            "eda.routing_status"
            | "eda.routing_cancel"
            | "eda.routing_pause"
            | "eda.routing_resume"
            | "eda.routing_stop"
            | "eda.routing_apply_batch" => {
                let id = arg_id(&args, "job_id")?;
                let slot = self
                    .routing
                    .lock()
                    .map_err(|_| "Routing worker unavailable")?;
                let job = &slot
                    .as_ref()
                    .filter(|j| j.id == id)
                    .ok_or("Unknown or superseded job")?
                    .job;
                let revision = job.status.lock().unwrap().revision;
                if name != "eda.routing_apply_batch"
                    && self
                        .client
                        .request(Operation::ProjectGet)
                        .map_err(|e| e.to_string())?
                        .project_revision
                        != revision
                {
                    job.cancel();
                    return Err("Board changed · discard routing result and restart".into());
                }
                if !matches!(
                    name,
                    "eda.routing_status" | "eda.routing_cancel" | "eda.routing_stop"
                ) && job.status.lock().unwrap().routing.is_none()
                {
                    return Err("Expected a batch job".into());
                }
                if name == "eda.routing_apply_batch" {
                    let rev = arg_revision(&mut args)?;
                    let state = job.status.lock().map_err(|_| "Routing worker stopped")?;
                    if rev != state.revision {
                        return Err("Expected revision does not match routing job".into());
                    }
                    let command = state.batch.as_ref().ok_or("No finished batch")?.command();
                    drop(state);
                    // Keep ownership of the routing slot through the revision-checked commit.
                    return self
                        .client
                        .execute(rev, command)
                        .map(response_result)
                        .map_err(|e| e.to_string());
                }
                if name == "eda.routing_stop" {
                    if job.status.lock().unwrap().routing.is_some() {
                        job.stop()
                    } else {
                        job.cancel()
                    }
                }
                if matches!(name, "eda.routing_pause" | "eda.routing_resume") {
                    job.pause(name == "eda.routing_pause")
                }
                if name == "eda.routing_cancel" {
                    job.cancel()
                }
                let status = job.status.lock().map_err(|_| "Routing worker stopped")?;
                Ok(CallToolResult::structured(json!(&*status)))
            }
            _ => Err("Unknown routing operation".into()),
        }
    }
    fn call(&self, name: &str, args: Map<String, Value>) -> Result<CallToolResult, String> {
        if let Some(tool) = assist::find(name) {
            contract::object(&tool.input_schema, &args)?;
            return self
                .assist
                .lock()
                .map_err(|_| "Reconnect MCP")?
                .call(&self.client, name, Value::Object(args))
                .map(CallToolResult::structured)
                .map_err(|e| format!("{e:#}"));
        }
        // Serialize preview and consumption. Even malformed calls retire the old review.
        let mut slot = if matches!(
            name,
            "eda.library_preview_updates" | "eda.library_apply_updates"
        ) {
            Some(
                self.update_review
                    .lock()
                    .map_err(|_| "Review unavailable")?,
            )
        } else {
            None
        };
        let prior = slot.as_mut().and_then(|review| review.take());
        contract::validate(name, &args)?;
        self.dispatch(name, args, slot.as_deref_mut(), prior)
    }

    // The first validated call builds the complete tool schemas. Keep that one-time
    // work off the dispatch stack, which includes every command variant in debug.
    fn dispatch(
        &self,
        name: &str,
        mut args: Map<String, Value>,
        slot: Option<&mut Option<UpdateReview>>,
        prior: Option<UpdateReview>,
    ) -> Result<CallToolResult, String> {
        placement_rotation(name, &mut args)?;
        if name == "eda.pcb_edit_primitive" && !args.contains_key("item") {
            return Err("Missing item (explicit null required for deletion)".into());
        }
        let explicit_via = name == "eda.pcb_edit_primitive"
            && !args.contains_key("object_id")
            && args.get("item").is_some_and(|item| {
                item.get("kind").and_then(Value::as_str) == Some("via")
                    && item.get("tented").is_some()
            });
        if name == "eda.pcb_edit_primitive"
            && let Some(item) = args.get("item").and_then(Value::as_object)
            && item.get("kind").and_then(Value::as_str) == Some("via")
            && !item.contains_key("tented")
        {
            let pcb = self.client.snapshot().map_err(|e| e.to_string())?.pcb;
            let id = args
                .get("object_id")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<Id>().ok());
            let tented = pcb
                .vias
                .iter()
                .find(|v| Some(v.id) == id)
                .map(|v| v.tented)
                .or_else(|| {
                    pcb.board
                        .primitives
                        .iter()
                        .find(|v| Some(v.id) == id)
                        .map(|v| v.tented)
                })
                .unwrap_or(pcb.board.via_tenting);
            args.get_mut("item").unwrap()["tented"] = json!(tented);
        }
        let response = match name {
 "eda.pcb_copper_text"=>{
 let resp=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
 let s:eda_model::ProjectState=serde_json::from_value(resp.result.ok_or("Missing project")?).map_err(|e|e.to_string())?;
 let items=s.pcb.board.primitives.iter().filter(|p|p.copper_text()||p.migrated_metal()).map(|p|{
 let proposal=eda_engine::captions::proposal(&s.pcb,p);
 json!({"item":p,"pending":eda_engine::captions::pending(&s.pcb,p),"proposal":proposal.message(),"disposition":proposal.decision()})
 }).collect::<Vec<_>>();
 return Ok(CallToolResult::structured(json!({"project_revision":resp.project_revision,"items":items})))
 },
 "eda.edit_custom_land"=>{
 let revision=arg_revision(&mut args)?;
 let edit:eda_engine::custom_land::Edit=serde_json::from_value(args.remove("spec").ok_or("Missing spec")?).map_err(|e|e.to_string())?;
 if !args.is_empty(){return Err("Unexpected edit arguments".into());}
 let snapshot=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
 let s=serde_json::from_value(snapshot.result.ok_or("Missing project")?).map_err(|e|e.to_string())?;
 self.client.execute(revision,edit.command(&s).map_err(|e|format!("{e:#}"))?)
 },
 "eda.package_create"=>{
 let spec=serde_json::from_value(args.remove("spec").ok_or("missing spec")?).map_err(|e|e.to_string())?;
 let part=eda_engine::library::packages::generate(&spec).map_err(|e|e.to_string())?;
 self.client.execute(arg_revision(&mut args)?,Command::SaveCustomPart{part:Box::new(part),previous:None})
 },
 "eda.package_preview"=>{
 use eda_engine::library::packages;
 let out=if let Some(raw)=args.remove("spec"){let spec=serde_json::from_value(raw).map_err(|e|e.to_string())?;json!({"part":packages::generate(&spec).map_err(|e|e.to_string())?})}else{json!({"presets":packages::FAMILIES.map(|f|f.preset())})};
 return Ok(CallToolResult::structured(out))
 },
 "eda.footprint_batch_preview"=>{
 use eda_engine::generic::batch;
 let Some(raw)=args.remove("tables") else{return Ok(CallToolResult::structured(json!({"templates":batch::templates()})))};
 let tables:Vec<String>=serde_json::from_value(raw).map_err(|e|e.to_string())?;
 let plan=batch::preview(&self.client.snapshot().map_err(|e|e.to_string())?,&tables).map_err(|e|e.to_string())?;
 return Ok(CallToolResult::structured(json!(plan)))
 },
 "eda.library_apply_updates"=>{
    let retry="Run eda.library_preview_updates again and return its review with the identical plan and expected_revision.";
    let reviewed=prior.ok_or(retry)?;
    let revision=arg_revision(&mut args)?;
    let function_approvals=strict::decode(&args.remove("function_approvals").unwrap_or(json!({})))?;
    if args.remove("review")!=Some(json!(reviewed.token)) || revision!=reviewed.revision || args.remove("plan").as_ref()!=Some(&reviewed.plan) || !args.is_empty(){return Err(retry.into());}
    self.client.execute(revision,Command::UpdateFromLibraries{function_approvals,plan:Box::new(strict::decode(&reviewed.plan)?)})
 },
 "eda.library_scan"|"eda.library_preview_updates"=>{
 use eda_engine::component_library::updates;
 let resp=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
 let s=serde_json::from_value(resp.result.ok_or("Missing project")?).map_err(|e|e.to_string())?;
 let out=if name=="eda.library_scan"{
 let entries:Vec<eda_engine::component_library::Entry>=serde_json::from_value(args.remove("entries").ok_or("Missing entries")?).map_err(|e|e.to_string())?;
 let rows=updates::scan(&s,&entries).map_err(|e|format!("{e:#}"))?;
 json!({"project_revision":resp.project_revision,"rows":rows})
 }else{
 let raw=args.remove("plan").ok_or("Missing plan")?;
 if !args.is_empty(){return Err("Only plan is accepted".into());}
 let plan=strict::decode(&raw)?;
 let mut result=json!(updates::preview(&s,resp.project_revision,&plan).map_err(|e|format!("{e:#}"))?.0);
 let token=Id::new_v4();
 result["review"]=json!(token);
 result["approval_guidance"]=json!("For each non-null function_approval inspect pin, net, pad and polarity changes. Only if explicitly approved, include component_id: function_approval in function_approvals on apply.");
 *slot.unwrap()=Some(UpdateReview{token,revision:resp.project_revision,plan:raw});
 result
 };
 return Ok(CallToolResult::structured(out))
 },
 "eda.library_capture_revision"|"eda.library_compare_revision"=>{
 use eda_engine::component_library as lib;
 let snapshot=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
 let s:eda_model::ProjectState=serde_json::from_value(snapshot.result.ok_or("Missing project")?).map_err(|e|e.to_string())?;
 let id=args.contains_key("component_id").then(||arg_id(&args,"component_id")).transpose()?;
 let out=if name=="eda.library_capture_revision"{
 let spec=if let Some(raw)=args.remove("spec"){serde_json::from_value(raw).map_err(|e|e.to_string())?}else{
 s.schematic.components.iter().find(|c|Some(c.id)==id).and_then(|c|eda_engine::generic::Spec::from_component(&s,c)).ok_or("Supply a generic component or spec")?
 };
 json!({"project_revision":snapshot.project_revision,"entry":lib::capture(&s,spec,id,None).map_err(|e|e.to_string())?})
 }else{
 let entry:lib::Entry=serde_json::from_value(args.remove("entry").ok_or("Missing entry")?).map_err(|e|e.to_string())?;
 let target:Option<eda_engine::generic::Target>=args.get("target").map(strict::decode).transpose()?;
 let component=match &target {
    Some(eda_engine::generic::Target::Edit{component_id,..})=>Some(*component_id),
    Some(eda_engine::generic::Target::Place{sheet_id,..})=>{
        if !s.schematic.sheets.iter().any(|sheet|sheet.id==*sheet_id){return Err("Unknown target sheet".into());}
        None
    }
    None=>id,
 };
 if id.is_some() && component!=id{return Err("component_id does not match the comparison target".into());}
 let changes=entry.compare(&s,component).map_err(|e|e.to_string())?;
 let mut result=json!({"project_revision":snapshot.project_revision,"identity":entry.identity,"component_id":component,"changes":changes});
 if let Some(target)=target{
    result["review"]=json!(revision_review(self.client.record.project_id,snapshot.project_revision,&entry,&target)?);
    result["target"]=json!(target);
 }
 result
 };
 return Ok(CallToolResult::structured(out))
 },
 "eda.datasheet_dimensions"=>{
 use eda_engine::generic::{evidence,physical};
 let spec:eda_engine::generic::Spec=strict::decode(&args["spec"])?;
 let id=args.contains_key("component_id").then(||arg_id(&args,"component_id")).transpose()?;
 let snapshot=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
 let state:eda_model::ProjectState=serde_json::from_value(snapshot.result.ok_or("Missing project")?).map_err(|e|e.to_string())?;
 let Some(raw)=args.remove("evidence") else{
    spec.validate().map_err(|e|e.to_string())?;
    if let Some(id)=id {
        let part=state.schematic.components.iter().find(|p|p.id==id).ok_or("Unknown component")?;
        let old=eda_engine::generic::Spec::from_component(&state,part).ok_or("Choose a generic component")?;
        if old.family!=spec.family{return Err("Different component family".into())}
    }
    return Ok(CallToolResult::structured(json!({"fields":evidence::keys(&spec).map_err(|e|e.to_string())?})))
 };
 let evidence=strict::decode(&raw)?;
 let proposal=evidence::propose(&spec,&evidence).map_err(|e|format!("{e:#}"))?;
 proposal.spec.check_geometry_for(&state,id).map_err(|e|e.to_string())?;
 let review=physical::review(&state,id,&proposal.spec).map_err(|e|e.to_string())?;
 return Ok(CallToolResult::structured(json!({"project_revision":snapshot.project_revision,"component_id":id,"proposal":proposal,"review":review})))
 },
 "eda.active_bom"=>{
 let response=self.client.request(Operation::BomSnapshot).map_err(|e|e.to_string())?;
let state:eda_model::ProjectState=serde_json::from_value(response.result.ok_or_else(||response.error_message.unwrap_or_default())?).map_err(|e|e.to_string())?;
let boards=match args.get("boards"){None=>state.active_bom.as_ref().map_or(1,|d|d.settings.quantity),Some(v)=>v.as_u64().filter(|n|(1..=1_000_000).contains(n)).ok_or("Invalid board count")? as u32};
 let checked=eda_engine::active_bom::procurement(&state,boards);
 return Ok(CallToolResult::structured(json!({"project_revision":response.project_revision,"document":state.active_bom,"boards":boards,"lines":eda_engine::active_bom::report(&state,boards),"csv":checked.as_ref().ok(),"error":checked.err()})))
 },
 "eda.generic_preview"=>{
    let spec:eda_engine::generic::Spec=strict::decode(&args["spec"])?;
    spec.validate().map_err(|e|e.to_string())?;
    let state=self.client.snapshot().map_err(|e|e.to_string())?;
    let id=args.contains_key("component_id").then(||arg_id(&args,"component_id")).transpose()?;
    let part=spec.project_part_for(&state,id).map_err(|e|e.to_string())?;
    let fp=spec.footprint().map_err(|e|e.to_string())?;
    spec.check_geometry_for(&state,id).map_err(|e|e.to_string())?;
    let review=if spec.physical.is_some(){
        Some(eda_engine::generic::physical::review(&state,id,&spec).map_err(|e|e.to_string())?)
    }else{None};
    let include_step=args.remove("include_step").map(|v|v.as_bool().ok_or("include_step must be boolean")).transpose()?.unwrap_or(false);
    let model=if let Some(package)=fp.details.physical.as_ref().filter(|p|p.recipe.body.is_some()){
        let m=eda_engine::mechanical::package_model(package).map_err(|e|e.to_string())?;
        let step=include_step.then(||m.package_step(&fp.name)).transpose().map_err(|e|e.to_string())?;
        Some(json!({"bounds_mm":m.bounds(),"solids":m.solids.len(),"step":step}))
    }else if include_step{return Err("Enable spec.physical.body for STEP generation".into())}else{None};
    return Ok(CallToolResult::structured(json!({"array_mark_warning":eda_engine::generic::array_mark_warning(&fp),"generated_model":model,"review":review,"symbol":eda_engine::generic::display_symbol(&part.symbol,spec.mode.iec(false)),"footprint":fp})));
 },
 "eda.generic_search"=>{let query=args["query"].as_str().ok_or("Expected query string")?;
 let parts:Vec<_>=eda_engine::generic::search(query).into_iter().map(|spec|{let f=eda_engine::generic::family(&spec.family).unwrap();json!({"spec":spec,"physical_presets":f.physical_presets(),"calculation_example":eda_engine::generic::physical::calculation_example(f),"guided_presets":eda_engine::generic::guides(f,&spec.package),"array_preset":eda_engine::generic::array_preset(&spec.package).ok(),"alternate_modes":eda_engine::generic::has_modes(f),"name":f.name,"group":f.group,"pins":f.pins,"packages":f.packages,"prefix":f.prefix})}).collect();
 return Ok(CallToolResult::structured(json!({"parts":parts})))},
            "eda.schematic_copy_selection" => {
                let ids:Vec<Id>=serde_json::from_value(args.remove("object_ids").ok_or("missing object_ids")?).map_err(|e|e.to_string())?;
                let state=match self.client.snapshot(){Ok(s)=>s,Err(e)=>return Ok(transport_error(e))};
 state.manifest.require(&[eda_model::DocumentKind::Schematic])?;
                let portable:bool=serde_json::from_value(args.remove("portable").unwrap_or(Value::Bool(false))).map_err(|e|e.to_string())?;
                let block=if portable{eda_engine::schematic_selection::Block::snippet(&state,&ids)}else{eda_engine::schematic_selection::Block::capture(&state,&ids)}.map_err(|e|e.to_string())?;
                return Ok(CallToolResult::structured(json!({"block":block})));
            }
            "eda.project_open" => {
                let verified=match self.client.verify(){
                    Ok(r)=>r,
                    Err(e)=>return Ok(transport_error(e)),
                };
                return Ok(CallToolResult::structured(json!({"project_revision":verified.project_revision,"request_id":verified.request_id,"project_id":self.client.record.project_id,"session_id":self.client.record.session_id,"manifest_path":self.client.record.manifest_path,"mode":self.client.record.mode})))},
            "eda.library_search" | "eda.library_preview" | "eda.library_import" => {
                let field = |name: &str| args.get(name).and_then(Value::as_str).ok_or_else(||format!("missing {name}"));
                let source = eda_engine::library::open_source(field("provider")?, field("source")?).map_err(|e|format!("{e:#}"))?;
                if name == "eda.library_search" {
                    return Ok(CallToolResult::structured(json!({"devices":source.search_page(field("query")?,args.get("offset").map(|v|v.as_u64().and_then(|n|usize::try_from(n).ok()).ok_or("invalid offset")).transpose()?.unwrap_or(0)).map_err(|e|format!("{e:#}"))?})));
                }
                let part = source.resolve(field("key")?).map_err(|e|format!("{e:#}"))?;
                if name == "eda.library_preview" { return Ok(CallToolResult::structured(json!(part))); }
                self.client.execute(arg_revision(&mut args)?,Command::ImportLibraryPart{part:Box::new(part)})
            }
            "eda.mechanical_report"=>{
                let state=self.client.snapshot().map_err(|e|e.to_string())?;
                let scene=eda_engine::mechanical::Scene::build(&state,state.output_job.variant_id).map_err(|e|e.to_string())?;
                return Ok(CallToolResult::structured(scene.report()));
            }
            "eda.simulation_fit_diode" => {
                let fit:eda_engine::simulation::Fit=serde_json::from_value(args.remove("fit").ok_or("missing fit")?).map_err(|e|e.to_string())?;
                let (sat,n)=fit.parameters().map_err(|e|e.to_string())?;
                let candidate=eda_engine::simulation::spice::fitted_diode(&fit).map_err(|e|e.to_string())?;
                return Ok(CallToolResult::structured(json!({"spice_asset":candidate,"source":fit.source,"is_amps":sat,"n":n,"confidence":"two-point approximation at 27 °C, forward region only, zero series resistance","reviewed":false})));
            }
            "eda.simulation_parts"|"eda.simulation_models"|"eda.simulation_run" => {
                let project=self.client.snapshot().map_err(|e|e.to_string())?;
                project.manifest.require(&[eda_model::DocumentKind::Schematic])?;
                let (parts, targets)=eda_engine::simulation::schematic_targets(&project);
                if name=="eda.simulation_parts"{
                    let definitions=targets.models.iter().map(|(reference,assets)|(reference,assets.iter().map(|a| &a.definition).collect::<Vec<_>>())).collect::<std::collections::BTreeMap<_,_>>();
                    return Ok(CallToolResult::structured(json!({"parts":parts,"spice_models":definitions})));
                }
                if name=="eda.simulation_models" {
                    use eda_engine::simulation::spice;
                    let reference=args.get("reference").and_then(|s|s.as_str()).ok_or("missing reference")?;
                    let part=parts.get(reference).ok_or("unknown reference")?;
                    let mut models=Vec::new();
                    for asset in targets.models.get(reference).into_iter().flat_map(|a|a.iter()){
                        let terminals=spice::definition(asset).map_err(|e|e.to_string())?.terminals;
                        let proposed=spice::Assignment::suggest(asset.clone(),part).map_err(|e|e.to_string())?;
                        models.push(json!({"terminals":terminals,"assignment":proposed,"connected_pins":part.pins}));
                    }
                    return Ok(CallToolResult::structured(json!({"reference":reference,"models":models})));
                }
                let setup:eda_engine::simulation::Setup=serde_json::from_value(args.remove("setup").ok_or("missing setup")?).map_err(|e|e.to_string())?;
                let (parts,targets)=eda_engine::simulation::scoped_targets(&project,&setup.scope);
                let mut result=targets.simulate(&parts,&setup).map_err(|e|format!("{e:#}"))?;
                result["circuit"]=json!(targets.summary(&parts,&setup));
                return Ok(CallToolResult::structured(result));
            }
            "eda.project_git_status" | "eda.project_git_compare" => {
                let action=if name=="eda.project_git_status"{eda_engine::vcs::Action::Status}else{eda_engine::vcs::Action::Compare(args.get("commit").and_then(Value::as_str).ok_or("missing commit")?.into())};
                self.client.request(Operation::VersionControl{action,stamp:String::new(),expected_revision:self.client.request(Operation::DocumentStatus).map_err(|e|e.to_string())?.project_revision})
            }
            "eda.routing_start"|"eda.routing_status"|"eda.routing_cancel"|"eda.routing_pause"|"eda.routing_resume"|"eda.routing_stop"|"eda.routing_apply_batch"=>return self.routing_job(name,args),
            "eda.copper_report"=>{
 let s=self.client.snapshot().map_err(|e|e.to_string())?;
 s.manifest.require(&[eda_model::DocumentKind::Pcb])?;
 return Ok(CallToolResult::structured(json!({"islands":eda_engine::pours::report(&s)})));
}
"eda.copper_preview"=>{
 let s=self.client.snapshot().map_err(|e|e.to_string())?;
 s.manifest.require(&[eda_model::DocumentKind::Pcb])?;
 let spec=serde_json::from_value(args.remove("spec").ok_or("Missing spec")?).map_err(|e|e.to_string())?;
 let (next,summary)=eda_engine::pours::preview(&s,&spec).map_err(|e|e.to_string())?;
 return Ok(CallToolResult::structured(json!({"summary":summary,"islands":eda_engine::pours::report(&next),"vias":&next.pcb.vias[s.pcb.vias.len()..]})));
}
"eda.swap_suggestions"=>{
 let snapshot=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
 let s:eda_model::ProjectState=serde_json::from_value(snapshot.result.ok_or("No project")?).map_err(|e|e.to_string())?;
 s.manifest.require(&[eda_model::DocumentKind::Schematic,eda_model::DocumentKind::Pcb])?;
 let suggestions=eda_engine::signals::suggestions(&s,arg_id(&args,"component_id")?).map_err(|e|e.to_string())?;
 return Ok(CallToolResult::structured(json!({"project_revision":snapshot.project_revision,"suggestions":suggestions})));
}
"eda.signal_report"=>{
 use eda_engine::signals;
 let s=self.client.snapshot().map_err(|e|e.to_string())?;
 s.manifest.require(&[eda_model::DocumentKind::Pcb])?;
 let sheets=s.schematic.sheets.iter().map(|sh|json!({"sheet":sh.id,"pairs":sh.pairs,"choices":signals::drawings(&s,sh.id)})).collect::<Vec<_>>();
 return Ok(CallToolResult::structured(json!({"swap_groups":s.symbols.swap_groups,"timing":s.pcb.board.timing,"paths":signals::timing::reports(&s),"plan":s.pcb.board.signals,"reports":signals::reports(&s),"candidates":signals::discover(&s.pcb,"_P","_N"),"sheets":sheets})));
 }
 "eda.document_add"=>self.client.request(Operation::AddDocument{expected_revision:arg_revision(&mut args)?,kind:serde_json::from_value(args.remove("kind").ok_or("Required kind")?).map_err(|e|e.to_string())?,name:Some(args.get("name").and_then(Value::as_str).ok_or("Required relative name")?.into()),page:None}),
 "eda.constraints_get"=>self.client.request(Operation::Requirements), "eda.project_get" => {
     let mut reply = match self.client.request(Operation::ProjectGet){Ok(r)=>r,Err(e)=>return Ok(transport_error(e))};
     if let Some(result) = &mut reply.result {
         let manifest: eda_model::Manifest = serde_json::from_value(result.clone()).map_err(|e|e.to_string())?;
         result["parameters"] = json!(manifest.parameters()?);
     }
     Ok(reply)
 },
 "eda.project_set_parameters" => {
     if args.len()!=2 || args.get("expected_revision").and_then(Value::as_object).is_none_or(|o|o.len()!=2) {
         return Err("Expected only expected_revision (session_id, sequence) and parameters".into());
     }
     let expected = arg_revision(&mut args)?;
     let rows = args.remove("parameters").ok_or("Missing parameters")?;
     if rows.as_array().is_none_or(|rows|rows.iter().any(|r|!r.is_object())) { return Err("Expected an array of parameter objects".into()); }
     let parameters = serde_json::from_value(rows).map_err(|e|e.to_string())?;
     self.client.execute(expected, Command::SetProjectParameters{parameters})
 },
            "eda.document_status" => self.client.request(Operation::DocumentStatus),
            "eda.pcb_resolve_rules"=>self.client.request(Operation::ResolveRules{net_id:arg_id(&args,"net_id")?,layer:serde_json::from_value(args.remove("layer").ok_or("missing layer")?).map_err(|e|e.to_string())?}),
            "eda.document_get" => self.client.request(Operation::DocumentGet { document_id: arg_id(&args, "document_id")? }),
            "eda.object_get" => self.client.request(Operation::ObjectGet { object_id: arg_id(&args, "object_id")? }),
            "eda.testpoint_report"=>self.client.request(Operation::ProbeReport{stage:serde_json::from_value(args.remove("stage").ok_or("missing stage")?).map_err(|e|e.to_string())?}),
            "eda.filter_objects"=>self.client.request(Operation::FilterObjects{document_id:arg_id(&args,"document_id")?,expression:args.get("expression").and_then(Value::as_str).ok_or("missing expression")?.into()}),
            "eda.object_find" => self.client.request(Operation::ObjectFind {
                document_id: arg_id(&args, "document_id")?, kind: args.get("kind").and_then(Value::as_str).map(str::to_owned),
                cursor: args.get("cursor").and_then(Value::as_str).map(str::to_owned),
                limit: usize::try_from(args.get("limit").and_then(Value::as_u64).unwrap_or(100)).map_err(|_| "limit too large")?,
            }),
            "eda.eco_propose" => self.client.request(Operation::EcoPropose),
            "eda.eco_validate" => {
                let proposal: EcoProposal = strict::decode(args.get("proposal").ok_or("missing proposal")?)?;
                let enabled_row_ids: Vec<Id> = serde_json::from_value(args.remove("enabled_row_ids").ok_or("missing enabled_row_ids")?).map_err(|error| error.to_string())?;
                self.client.request(Operation::EcoValidate { proposal, enabled_row_ids })
            }
            "eda.erc_run" => self.client.request(Operation::ErcRun),
            "eda.pcb_gloss_tracks" => self.client.execute(arg_revision(&mut args)?, Command::GlossTracks),
            "eda.drc_review"=>{
                let snapshot=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
                let s:eda_model::ProjectState=serde_json::from_value(snapshot.result.ok_or("Missing project")?).map_err(|e|e.to_string())?;
 s.manifest.require(&[eda_model::DocumentKind::Pcb])?;
                use eda_engine::{checks,reporting as r};
                let base=checks::constraints(&s);
                let batch=checks::batch::run(&s);let raw=batch.findings;
                let review=r::WaiverReview::new(&s.manifest,&raw);
                let findings:Vec<_>=raw.into_iter().map(|f|{
                    let key=r::finding_key(&f);
                    json!({"key":key,"finding":f,"waived":review.applied.contains_key(&key),"ambiguous":review.ambiguous.contains(&key)})
                }).collect();
                let skipped:std::collections::BTreeMap<_,_>=r::DRC_RULES.iter().filter_map(|id|Some((*id,r::unavailable(&s,&base,id)?))).collect();
                let erc:std::collections::BTreeMap<_,_>=r::ERC_RULES.iter().map(|(id,_)|(*id,r::mode(&s.manifest,id))).collect();
                let mut pairs:std::collections::BTreeMap<_,_>=r::PIN_TYPES.iter().enumerate().flat_map(|(i,&a)|r::PIN_TYPES[..=i].iter().map(move|&b|(a,b))).map(|(a,b)|(r::pair_key(a,b),r::pair_mode(&s.manifest,a,b).0)).collect();
                pairs.extend(r::PIN_TYPES.iter().map(|&a|(r::unconnected_key(a),r::unconnected(&s.manifest,a).0)));
                return Ok(CallToolResult::structured(json!({"project_revision":snapshot.project_revision,"findings":findings,"coverage":batch.notes,"incomplete":batch.incomplete,"waivers":r::waivers(&s.manifest),"waiver_metadata":r::waiver_metadata(&s.manifest),"active_count":findings.len()-review.applied.len(),"raw_count":findings.len(),"unavailable":skipped,"erc":erc,"matrix":pairs})));
            }
            "eda.operation_status" => self.client.request(Operation::OperationStatus),
            "eda.drc_run" => self.client.request(Operation::DrcRun),
            "eda.project_save_all"|"eda.document_save" => {
                let document_id=if name=="eda.document_save"{Some(arg_id(&args,"document_id")?)}else{None};
                let expected_revision=if let Some(value)=args.get("expected_revision"){
                    if !value.as_object().is_some_and(|o|o.len()==2 && value["session_id"].is_string() && value["sequence"].is_u64()){
                        return Err("Expected a session_id and nonnegative sequence".into())
                    }
                    Some(arg_revision(&mut args)?)
                }else{None};
                self.client.request(Operation::SaveCurrent{document_id,expected_revision})
            },
            "eda.local_versions"=>self.client.request(Operation::LocalVersions{document_id:arg_id(&args,"document_id")?}),
            "eda.restore_local_version"=>self.client.request(Operation::RestoreLocalVersion{expected_revision:arg_revision(&mut args)?,document_id:arg_id(&args,"document_id")?,key:args.get("key").and_then(Value::as_str).ok_or("missing version key")?.to_string()}),
            "eda.history_actions"=>self.client.request(Operation::HistoryActions),
            "eda.history_get" => self.client.request(Operation::HistoryGet),

            "eda.documentation_set" | "eda.documentation_get" | "eda.documentation_pdf" => {
                use eda_engine::publishing as docs;
                let snapshot=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
                let rev=snapshot.project_revision;
                let s=serde_json::from_value(snapshot.result.ok_or("Missing project")?).map_err(|e|e.to_string())?;
                let s:eda_model::ProjectState=s;
                if name!="eda.documentation_pdf"{s.manifest.require(&[eda_model::DocumentKind::Pcb])?;}
                let book=docs::Book::read(&s).map_err(|e|e.to_string())?;
                if name=="eda.documentation_get"{
                    let stale:Vec<_>=book.documents.iter().map(|d|d.stale(&s)).collect();
                    return Ok(CallToolResult::structured(json!({"project_revision":rev,"book":book,"stale":stale,"standard":docs::Drawing::standard(&s),"features":docs::features(&s),"kinds":docs::Kind::ALL.as_slice()})));
                }
                let expected=arg_revision(&mut args)?;
                if expected!=rev{return Err("Stale project revision".into());}
                if name=="eda.documentation_pdf" {
                    let path=std::path::PathBuf::from(args.get("destination").and_then(Value::as_str).ok_or("Missing path")?);
                    if path.extension().is_none_or(|x| !x.eq_ignore_ascii_case("pdf")){return Err("Choose a new .pdf file".into());}
                    let source=args.get("source").and_then(Value::as_str).ok_or("Missing source")?;
                    let profile=if let Some(v)=args.get("profile"){serde_json::from_value(v.clone()).map_err(|e|e.to_string())?}else if source=="pcb"{book.effective_board_print(&s)}else{book.schematic};
                    let pages=docs::pages(&s,source,&profile).map_err(|e|e.to_string())?;
                    docs::save_pdf_checked(&pages,&path,||{
                        anyhow::ensure!(self.client.verify()?.project_revision==expected,"Project changed during publication");
                        Ok(())
                    }).map_err(|e|e.to_string())?;
                    return Ok(CallToolResult::structured(json!({"project_revision":rev,"pages":pages.len(),"file":path})));
                }
                let next=documentation::proposal(&s,&book,&mut args).map_err(|e|e.to_string())?;
                self.client.execute(expected,Command::SetDocumentation{book:json!(next)})
            }
            "eda.outputs_get"=>{
 let snapshot=self.client.request(Operation::Snapshot).map_err(|e|e.to_string())?;
 let s:eda_model::ProjectState=serde_json::from_value(snapshot.result.ok_or("No project")?).map_err(|e|e.to_string())?;
 s.manifest.require(&[eda_model::DocumentKind::OutputJob])?;
 let files=eda_engine::outputs::directory(&s);
 let s=if args.contains_key("job_id"){s.job_view(arg_id(&args,"job_id")?)?}else{s};
 if s.output_job.id.is_nil(){return Ok(CallToolResult::structured(json!({"project_revision":snapshot.project_revision,"files":files,"job":null})));}
 return Ok(CallToolResult::structured(json!({"project_revision":snapshot.project_revision,"files":files,"registration":eda_engine::export::effective_registration(&s).unwrap_or_default(),"active":eda_engine::outputs::profile(&s),"job":s.output_job})));
 }
            "eda.ipc2581" => {
                let checked_revision=arg_revision(&mut args)?;
                let destination:std::path::PathBuf=serde_json::from_value(args.remove("destination").ok_or("missing destination")?).map_err(|e|e.to_string())?;
                if !destination.is_absolute(){return Err("Choose an absolute IPC-2581 destination path".into());}
                let settings=serde_json::from_value(Value::Object(args)).map_err(|e|e.to_string())?;
                self.client.request(Operation::Ipc2581{checked_revision,destination,settings})
            }
            "eda.release_prepare"|"eda.release_inspect"|"eda.release_publish"|"eda.release_cancel"=>{
                use eda_session::ipc::Release;
                let expected_revision=arg_revision(&mut args)?;
                let allowed:&[&str]=match name {
                    "eda.release_prepare"=>&["config"],
                    "eda.release_inspect"=>&["token","path"],
                    _=>&["token"],
                };
                if let Some(key)=args.keys().find(|k| !allowed.contains(&k.as_str())) {
                    return Err(format!("Unexpected release argument {key}"));
                }
                let token=if name=="eda.release_prepare"{Id::new_v4()}else{arg_id(&args,"token")?};
                let action=match name{
                    "eda.release_prepare"=>Release::Prepare{config:serde_json::from_value(args.remove("config").ok_or("missing config")?).map_err(|e|e.to_string())?,bypass:false},
                    "eda.release_inspect"=>Release::Inspect{path:args.remove("path").map(serde_json::from_value).transpose().map_err(|e|e.to_string())?},
                    "eda.release_cancel"=>Release::Cancel,
                    _=>Release::Publish,
                };
                self.client.request(Operation::Release{expected_revision,token,action})
            }
            "eda.outputs_generate" => {
                let checked_revision = arg_revision(&mut args)?;
                let path = args.get("destination").and_then(Value::as_str).ok_or("missing destination")?;
                self.client.request(Operation::OutputsGenerate {job_id:args.contains_key("job_id").then(||arg_id(&args,"job_id")).transpose()?, destination: std::path::absolute(path).map_err(|e|e.to_string())?, checked_revision })
            }
            "eda.eco_execute" => {
                let expected_revision = arg_revision(&mut args)?;
                let proposal = strict::decode(args.get("proposal").ok_or("missing proposal")?)?;
                let enabled_row_ids = serde_json::from_value(args.remove("enabled_row_ids").ok_or("missing enabled_row_ids")?).map_err(|error| error.to_string())?;
                self.client.execute(expected_revision, Command::ApplyEco { proposal, enabled_row_ids })
            }
            "eda.history_redo_tip" => self.client.request(Operation::RedoTip),
            "eda.history_redo" => {
                let expected_revision = arg_revision(&mut args)?;
                self.client.execute(expected_revision, Command::Redo { transaction_id: arg_id(&args, "transaction_id")? })
            }
            "eda.history_undo" => {
                let expected_revision = arg_revision(&mut args)?;
                self.client.execute(expected_revision, Command::Undo { transaction_id: arg_id(&args, "transaction_id")? })
            }
            _ => {
                let command_name = match name {
                    "eda.footprint_batch_generate"=>"generate_footprints",
                    "eda.set_active_bom"=>"set_active_bom","eda.edit_solutions"=>"edit_solutions",

                    "eda.library_use_revision"=>"use_revision",
                    "eda.variant_create"=>"create_variant",
                    "eda.variant_edit"=>"edit_variant",
                    "eda.variant_set_paste"=>"set_variant_paste",
                    "eda.variant_delete"=>"delete_variant",
                    "eda.variant_set_components"=>"vary_components",
                    "eda.outputs_set_variant"=>"set_output_variant",
                    "eda.schematic_place_sheet_instance"=>"place_sheet_instance",
                    "eda.schematic_add_child_sheet"=>"add_child_sheet",
                    "eda.schematic_refactor_to_sheet"=>"refactor_to_sheet",
                    "eda.schematic_set_sheet_geometry"=>"set_sheet_geometry",
                    "eda.schematic_transfer_to_sheet"=>"transfer_to_sheet",
                    "eda.schematic_place_sheet_terminal"=>"place_sheet_terminal",
                    "eda.schematic_edit_sheet_terminal"=>"edit_sheet_terminal",
                    "eda.schematic_synchronize_channel_entries"=>"synchronize_channel_entries",
                    "eda.schematic_synchronize_sheet_terminals"=>"synchronize_sheet_terminals",
                    "eda.library_update_units"=>"update_library_units",
                    "eda.schematic_set_directive"=>"set_directive","eda.schematic_set_part_options"=>"set_part_options",
                    "eda.schematic_pack_components"=>"pack_components",
                    "eda.pcb_stage_gate_swap"=>"stage_board_gate_swap",
                    "eda.pcb_resolve_gate_swap"=>"resolve_board_gate_swap",
                    "eda.schematic_swap_package_units"=>"swap_package_units",
                    "eda.schematic_set_component_unit"=>"set_component_unit",
                    "eda.schematic_set_symbol_mode"=>"set_symbol_mode","eda.schematic_put_generic"=>"put_generic","eda.schematic_add_component" => "add_component",
                    "eda.pcb_set_via_tenting"=>"set_via_tenting",
                    "eda.pcb_set_pad_probe_access"=>"set_pad_probe_access",
                    "eda.arrange_components"=>"arrange_components",
                    "eda.outputs_set_fabrication"=>"set_fabrication_output",
                    "eda.set_probe_style"=>"set_probe_style",
                    "eda.set_probe_usage"=>"set_probe_usage",
                    "eda.pcb_set_testpoint"=>"set_testpoint",
                    "eda.pcb_manage_testpoints"=>"manage_testpoints",
                    "eda.pcb_set_pad_expansions"=>"set_pad_expansions",
                    "eda.pcb_set_designator_stroke"=>"set_designator_stroke",
                    "eda.pcb_set_designator_style" => "set_designator_style",
                    "eda.pcb_set_via_dimensions" => "set_via_dimensions",
                    "eda.pcb_set_mounting_hole" => "set_mounting_hole",
                    "eda.pcb_remove_mounting_hole" => "remove_mounting_hole",
                    "eda.outputs_set_assembly" => "set_assembly_output",
                    "eda.schematic_move_junction" => "move_junction",
                    "eda.schematic_delete_junction" => "delete_junction",
                    "eda.drc_set_waiver"=>"set_drc_waiver",
                    "eda.project_set_erc_mode" => "set_erc_mode",
                    "eda.schematic_annotate" => "annotate_schematic",
                    "eda.schematic_break_wire" => "break_wire",
                    "eda.pcb_move_board_edge" => "move_board_edge",
                    "eda.pcb_review_copper_text"=>"review_copper_text",
                    "eda.pcb_edit_primitive" if explicit_via=>"place_via_with_tenting",
                    "eda.pcb_edit_primitive"=>"edit_primitive","eda.pcb_set_fixed_copper"=>"set_fixed_copper",
                    "eda.pcb_remove_fixed_copper"=>"remove_fixed_copper",
                    "eda.routing_set_plan"=>"set_routing_plan","eda.routing_apply"=>"apply_route_trial","eda.routing_apply_guided"=>"apply_guided_routes","eda.copper_tools"=>"copper_tools","eda.connections"=>"connections","eda.signal_tools"=>"signal_tools","eda.pcb_board_tools"=>"board_tools","eda.pcb_set_routing_policy"=>"set_routing_policy","eda.pcb_set_stack"=>"set_stack","eda.pcb_set_polygons"=>"set_polygons",
                    "eda.pcb_set_board_outline" => "set_board_outline",
                    "eda.pcb_move_board" => "move_board",
                    "eda.pcb_set_via_drills" => "set_via_drills",
                    "eda.pcb_unroute_room" => "unroute_room",
                    "eda.pcb_unroute_component" => "unroute_component",
                    "eda.pcb_unroute_connection" => "unroute_connection",
                    "eda.pcb_set_copper_locked" => "set_copper_locked",
                    "eda.pcb_set_preserve_loops" => "set_preserve_loops",
                    "eda.pcb_clean_nets" => "clean_nets",
                    "eda.pcb_unroute_all" => "unroute_all",
                    "eda.pcb_unroute_net" => "unroute_net",
                    "eda.pcb_unwind_routes"=>"unwind_routes",
                    "eda.pcb_edit_routes"=>"edit_routes",
                    "eda.pcb_delete_routed_copper" => "delete_routed_copper",
                    "eda.schematic_set_component_values" => "set_component_values",
                    "eda.pcb_set_track_widths" => "set_track_widths",
                    "eda.schematic_set_component" => "set_component",
                    "eda.schematic_transform_component" => "transform_schematic_component",
                    "eda.schematic_set_appearance"=>"set_schematic_appearance",
                    "eda.schematic_reposition_selection" => "reposition_schematic_selection",
                    "eda.schematic_paste_selection" => "paste_schematic_selection",
                    "eda.schematic_move_component" => "move_schematic_component",
                    "eda.schematic_set_drawing"=>"set_sheet_drawing",
                    "eda.schematic_set_page" => "set_schematic_page",
                    "eda.schematic_set_grid" => "set_schematic_grid",
                    "eda.schematic_delete_component" => "delete_schematic_component",
                    "eda.schematic_place_signal_harness"=>"place_signal_harness",
                    "eda.schematic_set_bus" => "set_schematic_bus",
                    "eda.schematic_place_wire" => "place_wire",
                    "eda.schematic_set_wire_vertices" => "set_wire_vertices",
                    "eda.schematic_move_wire_segment" => "move_schematic_wire_segment",
                    "eda.schematic_delete_wire_segments" => "delete_wire_segments",
                    "eda.schematic_delete_wire" => "delete_schematic_wire",
                    "eda.schematic_place_junction" => "place_junction",
                    "eda.schematic_place_power_port" => "place_power_port",
                    "eda.schematic_set_text_position" => "set_schematic_text_position",
                    "eda.schematic_set_power_port" => "set_power_port",
                    "eda.schematic_set_net_label" => "set_net_label",
                    "eda.schematic_delete_net_label" => "delete_net_label",
                    "eda.schematic_place_net_label" => "place_net_label",
                    "eda.constraints_remove" => "remove_constraint",
                    "eda.constraints_replace"=>"replace_requirements","eda.constraints_set" => "set_constraint",
                    "eda.outputs_edit"=>"edit_outputs",
                    "eda.outputs_set" => "set_output_job",
                    "eda.pcb_slide_track_segment" => "slide_track_segment",
                    "eda.pcb_deform_route_corner" => "deform_route_corner",
                    "eda.pcb_drag_route_junction" => "drag_route_junction",
                    "eda.pcb_drag_via" => "drag_via",
                    "eda.pcb_drag_component" => "drag_pcb_component",
                    "eda.pcb_move_component" => "move_pcb_component",
                    "eda.pcb_commit_route_with_vias" => "commit_route_with_vias",
                    "eda.pcb_commit_route" => "commit_route",
                    _ => return Err(format!("unknown tool {name}")),
                };
                let expected_revision = arg_revision(&mut args)?;
                if name == "eda.schematic_set_part_options" {
                    // Older clients only send package locks and PartId. Keep the
                    // rest of the occurrence properties at the guarded revision.
                    let id = arg_id(&args, "component_id")?;
                    let state = match self.client.snapshot(){Ok(s)=>s,Err(e)=>return Ok(transport_error(e))};
                    if let Some(c) = state.schematic.components.iter().find(|c| c.id == id)
                        && let Some(patch) = args.get_mut("options").and_then(Value::as_object_mut)
                        && let Value::Object(existing) = json!(c.part_options)
                    {
                        for (key, value) in existing {
                            patch.entry(key).or_insert(value);
                        }
                    }
                }
                let review=if name=="eda.library_use_revision"{Some(args.remove("review").ok_or(REVIEW_RETRY)?)}else{None};
                let job_id=if name.starts_with("eda.outputs_"){args.remove("job_id").map(serde_json::from_value).transpose().map_err(|e|e.to_string())?}else{None};
                let payload = json!({"operation":command_name,"args":args});
                let mut command: Command = if matches!(name,"eda.pcb_move_component"|"eda.pcb_board_tools"|"eda.connections"|"eda.schematic_put_generic"|"eda.schematic_paste_selection"|"eda.library_update_units"|"eda.library_use_revision"){
                    strict::decode(&payload)?
                }else{
                    serde_json::from_value(payload).map_err(|error|error.to_string())?
                };
                if let Some(job_id)=job_id{command=Command::ForOutputJob{job_id,operation:Box::new(command)};}
                if let Command::UseRevision{entry,target}=&command {
                    let expected=revision_review(self.client.record.project_id,expected_revision,entry,target)?;
                    if review.as_ref().and_then(Value::as_str)!=Some(expected.as_str()){return Err(REVIEW_RETRY.into());}
                }
                if matches!(name,"eda.routing_apply"|"eda.routing_apply_guided")
                    && let Some(session)=self.routing.lock().map_err(|_|"Routing worker unavailable")?.as_ref() && session.requires_review{
                    session.job.check_review(expected_revision,&command)?;
                }
                // A read-modify-write client may simply be echoing the old review.
                // Unlike the interactive Apply button it carries no fresh confirmation.
                if let Command::PutGeneric { spec, target: eda_engine::generic::Target::Edit{component_id,..} } = &mut command
                    && spec.ratings.reviewed {
                    let state = self.client.snapshot().map_err(|e|e.to_string())?;
                    let c = state.schematic.components.iter().find(|c| c.id == *component_id).ok_or("Unknown component")?;
                    if c.part_options.generic.as_ref().is_some_and(|r|r.reviewed) && spec.requirements_changed(c, spec.footprint().map_err(|e|e.to_string())?.id) {
                        spec.ratings.reviewed = false;
                    }
                }
                self.client.execute(expected_revision, command)
            }
        }.map_or_else(transport_error,response_result);
        Ok(response)
    }
}

impl ServerHandler for EdaMcp {
    fn get_info(&self) -> InitializeResult {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(env!("CARGO_PKG_NAME"), crate::update::VERSION).with_title("Copperfold"))
            .with_instructions("Use eda.project_get and object queries to discover IDs and revisions. Every edit requires expected_revision. Save calls accept an optional guard. The project owner serializes desktop and agent edits. Use eda.schematic_inspect, place nearby parts with visible orthogonal wires and junctions, then eda.schematic_check and eda.erc_run. Use eda.simulation_inspect, simulation_verify, simulation_experiment and simulation_measure in order. For missing diode models use simulation_fit_curve then simulation_draft only by request. Approval belongs to the engineer in Edit Model.")
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult {
            tools: definitions(),
            ..Default::default()
        })
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        definitions().into_iter().find(|tool| tool.name == name)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        match self.call(&request.name, request.arguments.unwrap_or_default()) {
            Ok(result) => Ok(result.into()),
            Err(message) => Ok(CallToolResult::structured_error(
                json!({"error_code":"InvalidArguments","message":message}),
            )
            .into()),
        }
    }
}

pub async fn run(path: &Path, mode: &str) -> Result<()> {
    let host = match mode {
        "attach" => None,
        "background" | "visible" => {
            let requested = if mode == "visible" {
                SessionMode::Visible
            } else {
                SessionMode::Background
            };
            match if mode == "visible" {
                Host::prepare_visible(path)
            } else {
                Host::start(path, requested)
            } {
                Ok(host) => Some(host),
                Err(eda_session::host::HostError::Owner(OwnerError::AlreadyOwned)) => None,
                Err(error) => return Err(error.into()),
            }
        }
        _ => anyhow::bail!("MCP mode must be attach, background, or visible"),
    };
    let preparing = mode == "visible" && host.is_some();
    let client = if preparing {
        Client::attach_as(path, eda_engine::undo::Origin::Mcp)?
    } else {
        Client::wait_for_owner(path, eda_engine::undo::Origin::Mcp)?
    };
    if let Some(host) = &host {
        anyhow::ensure!(
            host.record == client.record,
            "Owner changed during startup. Reconnect."
        )
    }
    if mode == "visible" && client.record.mode != SessionMode::Visible {
        anyhow::bail!("background owner active; save and close it before opening visibly");
    }
    let server = EdaMcp {
        client: client.clone(),
        routing: Default::default(),
        assist: Default::default(),
        update_review: Default::default(),
    };
    if preparing {
        let desktop = Client::attach_as(path, eda_engine::undo::Origin::Desktop)?;
        anyhow::ensure!(
            desktop.record == client.record,
            "Owner changed during startup. Reconnect."
        );
        let task = tokio::spawn(async move {
            // A newly prepared window starts accepting only after its
            // initial model and reservations have loaded.
            if let Err(e) = server.client.wait_ready() {
                report_close(std::io::stderr(), format_args!("Cannot start MCP: {e}"));
                return;
            }
            if let Ok(service) = server.serve(rmcp::transport::stdio()).await {
                let _ = service.waiting().await;
            }
        });
        let result = crate::desktop::run_bound(desktop, host);
        task.abort();
        return result;
    }
    let run = async {
        let service = server.serve(rmcp::transport::stdio()).await?;
        service.waiting().await?;
        Ok(())
    };
    let result = tokio::select! {
        result=run=>result,
        signal=tokio::signal::ctrl_c()=>signal.map_err(Into::into),
    };
    if let Some(host) = host {
        close_background(&host).await;
    }
    result
}

// Launcher shutdown may close the diagnostic pipe before stdin. Logging
// must never abort a recovery retry or prematurely drop the dirty owner.
fn report_close(mut output: impl std::io::Write, message: std::fmt::Arguments<'_>) {
    let _ = writeln!(output, "{message}");
}

pub async fn close_background(host: &Host) {
    loop {
        match host.close_background() {
            Ok(path) => {
                if let Some(path) = path {
                    report_close(
                        std::io::stderr(),
                        format_args!(
                            "Original files unchanged on close. Open the unsaved recovery project at {}",
                            path.display()
                        ),
                    );
                }
                return;
            }
            Err(e) => {
                report_close(
                    std::io::stderr(),
                    format_args!(
                        "Cannot close safely: {e:#}. Owner still running. Save with copperfold cli {:?} save or fix the recovery location and press Ctrl+C to retry.",
                        host.record.manifest_path
                    ),
                );
                loop {
                    tokio::select! {
                        _=tokio::signal::ctrl_c()=>break,
                        _=tokio::time::sleep(std::time::Duration::from_millis(500))=>{
                            if host.engine.lock().unwrap().dirty_documents().is_empty(){break}
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod save_tests {
    use super::*;
    use eda_format::project_io::{load_project, save_all};

    #[test]
    fn routing_policy_schema_covers_document_get_fields() {
        use eda_model::{
            Id,
            routing::{Policy, Rule, RuleSet},
        };
        let spec = schema(
            "eda.pcb_set_routing_policy",
            &["expected_revision", "policy"],
        );
        let policy = &spec["properties"]["policy"];
        let mut p = Policy::default();
        let id = Id::new_v4();
        p.sets.push(RuleSet {
            id,
            name: "Manufacturer".into(),
            disabled: false,
            force: true,
        });
        p.rules.push(Rule {
            name: "Width".into(),
            id: Some(Id::new_v4()),
            set: Some(id),
            ..Default::default()
        });
        p.rules.push(Rule {
            name: "Imported".into(),
            imported: true,
            ..Default::default()
        });
        p.checker.master = true;
        let v = json!(p);
        let props = &policy["properties"];
        for (data, schema) in [
            (&v, policy),
            (&v["checker"], &props["checker"]),
            (&v["sets"][0], &props["sets"]["items"]),
            (&v["rules"][0], &props["rules"]["items"]),
            (&v["rules"][1], &props["rules"]["items"]),
        ] {
            for k in data.as_object().unwrap().keys() {
                assert!(!schema["properties"][k].is_null(), "missing {k}");
            }
        }
    }

    fn invoke(mcp: &EdaMcp, tool: &str, args: Value) -> Value {
        mcp.call(tool, args.as_object().unwrap().clone())
            .unwrap()
            .structured_content
            .unwrap()
    }

    #[test]
    fn variant_occurrences_mcp_are_independent_and_revision_guarded() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Dual.cfproj");
        let (s, _) = eda_engine::kicad_project::convert_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/variant_channels/Dual.kicad_pro"),
        )?;
        save_all(&path, &s)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let read = || invoke(&mcp, "eda.project_get", json!({}));
        let start = read();
        let rows = start["result"]["variant_occurrences"].as_array().unwrap();
        assert_eq!(rows.len(), 5);
        let d2 = rows.iter().find(|r| r["designator"] == "D2").unwrap();
        assert_ne!(d2["source_id"], d2["id"]);
        let variant = invoke(
            &mcp,
            "eda.variant_create",
            json!({"expected_revision":start["project_revision"],"name":"Test","description":""}),
        );
        let id = &variant["result"]["changed_object_ids"][0];
        let args = json!({"expected_revision":variant["project_revision"],"variant_id":id,"component_ids":[d2["id"]],"change":{"not_fitted":true}});
        let write = |args| invoke(&mcp, "eda.variant_set_components", args);
        let result = write(args.clone());
        assert!(result["error_code"].is_null(), "{result}");
        assert_eq!(write(args)["error_code"], "StaleRevision");
        let after = read();
        let parts = &after["result"]["variants"][id.as_str().unwrap()]["parts"];
        assert_eq!(parts.as_object().unwrap().len(), 1);
        assert_eq!(parts[d2["id"].as_str().unwrap()]["not_fitted"], true);
        let result = write(
            json!({"expected_revision":after["project_revision"],"variant_id":id,"component_ids":[d2["id"]],"change":{"parameter":{"name":"Finish","value":""}}}),
        );
        assert!(result["error_code"].is_null(), "{result}");
        Ok(())
    }

    #[test]
    fn copper_lettering_mcp_roundtrip_checks_revision_and_review() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("Dual.kicad_pcb");
        let original = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules/Dual.kicad_pcb"),
        )?;
        std::fs::write(&file,original.replace("(gr_rect",r#"(gr_text "TEST"(at 55 45)(layer B.Cu)(effects(font(size 1 1)(thickness 0.15))))(gr_rect"#))?;
        let (state, _) = eda_engine::kicad_project::convert_project(&file)?;
        let path = dir.path().join("out/Test.edaproj");
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let read = || invoke(&mcp, "eda.pcb_copper_text", json!({}));
        let before = read();
        let row = &before["items"][0];
        assert_eq!(row["pending"], true);
        let id = &row["item"]["id"];
        let cmd = json!({"expected_revision":before["project_revision"],"object_id":id,"disposition":"metal"});
        let r = invoke(&mcp, "eda.pcb_review_copper_text", cmd.clone());
        assert!(r["error_code"].is_null(), "{r}");
        let after = read();
        assert_eq!(after["items"][0]["pending"], false);
        let mut item = after["items"][0]["item"].clone();
        item["text"] = json!("Changed");
        let edit = invoke(
            &mcp,
            "eda.pcb_edit_primitive",
            json!({"expected_revision":after["project_revision"],"object_id":id,"item":item}),
        );
        assert!(edit["error_code"].is_null(), "{edit}");
        let stale = invoke(&mcp, "eda.pcb_review_copper_text", cmd);
        assert!(!stale["error_code"].is_null(), "{stale}");
        assert_eq!(read()["items"][0]["pending"], true);
        Ok(())
    }

    #[test]
    fn via_protection_mcp_preserves_explicit_equal_and_omitted_choices() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Test.edaproj");
        let mut state = load_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        state.pcb.board.via_tenting = [true, false];
        let via = &state.pcb.vias[0];
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let mut rev = invoke(&mcp, "eda.project_open", json!({}))["project_revision"].clone();
        for (x, explicit) in [(6_000_000, true), (7_000_000, false)] {
            let mut item = json!({"kind":"via","face":"multi","points":[{"x":x,"y":6000000}],"width":via.diameter,"drill":via.drill,"net_id":via.net_id});
            if explicit {
                item["tented"] = json!([true, false]);
            }
            let mut args = json!({"item":item});
            for edit in 0..3 {
                args["expected_revision"] = rev;
                let r = invoke(&mcp, "eda.pcb_edit_primitive", args.clone());
                assert!(r["error_code"].is_null(), "{r}");
                rev = r["project_revision"].clone();
                let pcb = mcp.client.snapshot()?.pcb;
                let added = pcb.vias.last().unwrap();
                assert_eq!(added.tented, [true, false]);
                assert_eq!(added.protection.inherit_tenting, [!explicit; 2]);
                args["object_id"] = json!(added.id);
                args["item"]["points"][0]["x"] = json!(x + edit + 1);
                if edit == 0 {
                    args["item"]["tented"] = json!([true, false]);
                } else {
                    args["item"].as_object_mut().unwrap().remove("tented");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn snippet_mcp_portable_copy_and_cross_project_paste() -> Result<()> {
        let source = tempfile::tempdir()?;
        let target = tempfile::tempdir()?;
        let mut s = eda_engine::fixture::power_io();
        let c = &s.schematic.components[0];
        let mask = eda_model::schematic::CompileMask {
            id: eda_model::Id::new_v4(),
            sheet_id: c.sheet_id,
            start: eda_model::Point::new(0, 0),
            end: eda_model::Point::new(1000, 2000),
            width_um: 100,
            border: [120, 0, 0],
            fill: [200; 3],
            collapsed: true,
            locked: false,
        };
        s.schematic
            .sheets
            .iter_mut()
            .find(|p| p.id == c.sheet_id)
            .unwrap()
            .masks
            .push(mask);
        let t = eda_engine::fixture::empty_project("Target");
        let start = |dir: &Path, state: &eda_model::ProjectState| -> Result<_> {
            let path = dir.join("Test.edaproj");
            save_all(&path, state)?;
            let host = Host::start(&path, SessionMode::Visible)?;
            let mcp = EdaMcp {
                client: Client::attach(&path)?,
                routing: Default::default(),
                assist: Default::default(),
                update_review: Default::default(),
            };
            Ok((host, mcp))
        };
        let (_source, a) = start(source.path(), &s)?;
        let (_target, b) = start(target.path(), &t)?;
        let revision = invoke(&b, "eda.project_open", json!({}))["project_revision"].clone();
        let legacy = invoke(
            &a,
            "eda.schematic_copy_selection",
            json!({"object_ids":[c.id],"portable":true}),
        );
        assert!(legacy["block"].get("masks").is_none());
        for portable in [false, true] {
            let copied = invoke(
                &a,
                "eda.schematic_copy_selection",
                json!({"object_ids":[c.id,mask.id],"portable":portable}),
            );
            let args = json!({"expected_revision":revision,"sheet_id":t.schematic.sheets[0].id,"block":copied["block"],"transform":{"anchor":c.position,"destination":c.position,"rotation":0},"reset_designators":true});
            if portable {
                for pointer in [
                    "/block/components/0/position/x",
                    "/transform/anchor/y",
                    "/transform/destination/x",
                ] {
                    let mut bad = args.clone();
                    *bad.pointer_mut(pointer).unwrap() = i64::MAX.into();
                    let failure = invoke(&b, "eda.schematic_paste_selection", bad);
                    assert!(!failure["error_code"].is_null(), "{failure}");
                    assert_eq!(b.client.snapshot()?, t);
                }
            }
            let result = invoke(&b, "eda.schematic_paste_selection", args);
            assert_eq!(result["error_code"].is_null(), portable, "{result}");
            let after = b.client.snapshot()?;
            if portable {
                assert_eq!(after.schematic.components.len(), 1);
                assert_eq!(after.schematic.components[0].symbol_id, c.symbol_id);
                assert_ne!(after.schematic.components[0].id, c.id);
                let masks = &after.schematic.sheets[0].masks;
                assert_eq!(masks.len(), 1);
                assert_ne!(masks[0].id, mask.id);
                assert_eq!(
                    masks[0],
                    eda_model::schematic::CompileMask {
                        id: masks[0].id,
                        sheet_id: t.schematic.sheets[0].id,
                        ..mask
                    }
                );
                let revision =
                    invoke(&b, "eda.project_open", json!({}))["project_revision"].clone();
                let legacy_args = json!({"expected_revision":revision,"sheet_id":t.schematic.sheets[0].id,"block":legacy["block"],"transform":{"anchor":c.position,"destination":c.position,"rotation":0},"reset_designators":true});
                let result = invoke(&b, "eda.schematic_paste_selection", legacy_args);
                assert!(result["error_code"].is_null(), "{result}");
                assert_eq!(b.client.snapshot()?.schematic.sheets[0].masks, *masks);
            } else {
                assert_eq!(after, t);
            }
        }
        Ok(())
    }

    #[test]
    fn waiver_review_keeps_legacy_strings_and_checks_optional_author() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Review.edaproj");
        let state = load_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/compat/0.1.0/power_io.edaproj"),
        )?;
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let review = || invoke(&mcp, "eda.drc_review", json!({}));
        let first = review();
        let key = first["findings"][0]["key"].as_str().unwrap();
        let tool = "eda.drc_set_waiver";
        let raw = || invoke(&mcp, "eda.drc_run", json!({}))["result"].clone();
        let baseline = raw();
        let mut args = json!({"expected_revision":first["project_revision"],"key":key,"enabled":true,"reason":" reason "});
        for bad in [
            json!({"author":4}),
            json!({"created_unix_ns":0}),
            json!({"enabled":1}),
        ] {
            let mut payload = args.as_object().unwrap().clone();
            payload.extend(bad.as_object().unwrap().clone());
            assert!(mcp.call(tool, payload).is_err());
            assert_eq!(review(), first);
        }
        assert!(invoke(&mcp, tool, args.clone())["error_code"].is_null());
        let second = review();
        assert_eq!(second["waivers"][key], "reason");
        assert_eq!(second["waiver_metadata"][key]["author"], "");
        assert_eq!(second["findings"][0]["waived"], true);
        assert_eq!(raw(), baseline);
        args["author"] = json!("Ada");
        assert_eq!(
            invoke(&mcp, tool, args.clone())["error_code"],
            "StaleRevision"
        );
        args["expected_revision"] = second["project_revision"].clone();
        assert!(invoke(&mcp, tool, args)["error_code"].is_null());
        let third = review();
        assert_eq!(third["waiver_metadata"][key]["author"], "Ada");
        assert!(invoke(&mcp,tool,json!({"expected_revision":third["project_revision"],"key":key,"enabled":false,"reason":""}))["error_code"].is_null());
        assert_eq!(review()["waiver_metadata"], json!({}));
        Ok(())
    }

    #[test]
    fn internal_connections_mcp_is_revision_guarded() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Connections.edaproj");
        let state = eda_engine::fixture::power_io();
        let footprint = &state
            .footprints
            .footprints
            .iter()
            .find(|f| f.pads.len() >= 2)
            .unwrap();
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let review = || invoke(&mcp, "eda.drc_review", json!({}));
        let rev = review()["project_revision"].clone();
        let write = |n: u16| {
            invoke(
                &mcp,
                "eda.connections",
                json!({"expected_revision":rev,"edit":{"kind":"footprint","footprint":footprint.id,"settings":{"duplicates":false,"groups":[]},"jumpers":{(footprint.pads[0].id.to_string()):n}}}),
            )
        };
        assert!(!write(1001)["error_code"].is_null());
        let result = write(1);
        assert!(result["error_code"].is_null(), "{result}");
        assert_eq!(write(1)["error_code"], "StaleRevision");
        assert_ne!(review()["project_revision"], rev);
        Ok(())
    }
    #[test]
    fn matrix_commands_guard_revisions_and_review_effective_modes() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Matrix.edaproj");
        save_all(&path, &eda_engine::fixture::power_io())?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let review = || invoke(&mcp, "eda.drc_review", json!({}));
        let first = review();
        let rev = &first["project_revision"];
        let tool = "eda.project_set_erc_mode";
        let key = "pair_OpenCollector_Output";
        let command = |rev: &Value, rule: &str, mode: &str| {
            invoke(
                &mcp,
                tool,
                json!({"expected_revision":rev,"rule_id":rule,"mode":mode}),
            )
        };
        assert_eq!(first["matrix"][key], "no_report");
        assert_eq!(first["matrix"]["pair_Passive_Unconnected"], "no_report");
        assert!(!command(rev, "pair_Output_OpenCollector", "error")["error_code"].is_null());
        assert_eq!(review(), first);
        assert!(command(rev, key, "error")["error_code"].is_null());
        assert_eq!(command(rev, key, "inherit")["error_code"], "StaleRevision");
        let second = review();
        assert_eq!(second["matrix"][key], "error");
        let result = invoke(&mcp, "eda.erc_run", json!({}));
        assert_eq!(result["project_revision"], second["project_revision"]);
        assert_eq!(
            result["result"],
            json!(eda_engine::checks::erc(&mcp.client.snapshot()?))
        );
        assert!(command(&second["project_revision"], key, "inherit")["error_code"].is_null());
        assert_eq!(review()["matrix"], first["matrix"]);
        Ok(())
    }

    #[test]
    fn drawing_review_uses_current_snapshot_and_guarded_edit() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Drawing.edaproj");
        let state = eda_engine::fixture::empty_project("Drawing");
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let mut spec = eda_engine::generic::family("electro").unwrap().draft();
        spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 12500)));
        let name = "eda.datasheet_dimensions";
        let fields = invoke(&mcp, name, json!({"spec":spec}));
        assert_eq!(fields["fields"][1], "height");
        assert!(fields.get("proposal").is_none());
        let evidence =
            json!({"document":"RG","drawing":"C","page":4,"unit":"mm","table":"height = 12 ± 0.5"});
        let args = json!({"spec":spec,"evidence":evidence});
        for (path, bad) in [
            ("/evidence/page", json!(100001)),
            ("/evidence/unit", json!("mils")),
            ("/spec/ratings", json!({"unknown":true})),
            ("/evidence", json!(["RG", "B", 4, "C", "mm", "height = 12"])),
        ] {
            let mut invalid = args.clone();
            *invalid.pointer_mut(path).unwrap() = bad;
            assert!(
                mcp.call(name, invalid.as_object().unwrap().clone())
                    .is_err()
            );
        }
        for mut invalid in [args.clone(), json!({"spec":spec})] {
            invalid["component_id"] = json!(Id::new_v4());
            assert!(
                mcp.call(name, invalid.as_object().unwrap().clone())
                    .is_err()
            );
        }
        let out = invoke(&mcp, name, args.clone());
        let rev = &out["project_revision"];
        assert!(rev.is_object());
        let target = json!({"action":"place","designator":"C1","sheet_id":state.schematic.sheets[0].id,"position":{"x":"25","y":"25","unit":"millimeter"}});
        let placed = invoke(
            &mcp,
            "eda.schematic_put_generic",
            json!({"expected_revision":rev,"target":target,"spec":spec}),
        );
        let id = &placed["result"]["changed_object_ids"][0];
        let target = json!({"action":"edit","component_id":id});
        let put = |preview: &Value| {
            invoke(
                &mcp,
                "eda.schematic_put_generic",
                json!({"expected_revision":preview["project_revision"],"target":target,"spec":preview["proposal"]["spec"]}),
            )
        };
        assert_eq!(put(&out)["error_code"], "StaleRevision");
        let fresh = invoke(
            &mcp,
            name,
            json!({"spec":spec,"evidence":evidence,"component_id":id}),
        );
        assert_eq!(&fresh["component_id"], id);
        assert_eq!(fresh["project_revision"], placed["project_revision"]);
        assert!(fresh["review"]["unknown"].is_array());
        let applied = put(&fresh);
        assert!(applied["error_code"].is_null(), "{applied}");
        Ok(())
    }

    #[test]
    fn revision_compare_pins_session_and_sequence() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Compare.edaproj");
        let state = eda_engine::fixture::empty_project("Compare");
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let spec = eda_engine::generic::family("r").unwrap().draft();
        let capture = invoke(&mcp, "eda.library_capture_revision", json!({"spec":spec}));
        let entry = &capture["entry"];
        let inspect = invoke(&mcp, "eda.library_compare_revision", json!({"entry":entry}));
        assert!(inspect.get("review").is_none());
        let target = json!({"action":"place","designator":"R1","sheet_id":state.schematic.sheets[0].id,
                        "position":{"x":"25","y":"25","unit":"millimeter"}});
        let comparison = invoke(
            &mcp,
            "eda.library_compare_revision",
            json!({"entry":entry,"target":target}),
        );
        let revision = &comparison["project_revision"];
        assert_eq!(*revision, capture["project_revision"]);
        assert_eq!(comparison["identity"], entry["identity"]);
        let request = json!({"expected_revision":revision,"entry":entry,"target":target,"review":comparison["review"]});
        let other = invoke(&mcp, "eda.library_capture_revision", json!({"spec":spec}));
        for (path, value) in [
            ("/target/sheet_id", json!(Id::new_v4())),
            ("/target/designator", json!("R2")),
            ("/target/position/x", json!("26")),
            ("/entry", other["entry"].clone()),
            ("/expected_revision/session_id", json!(Id::new_v4())),
            ("/expected_revision/sequence", json!(42)),
            ("/review", Value::Null),
        ] {
            let mut bad = request.clone();
            *bad.pointer_mut(path).unwrap() = value;
            if path == "/review" {
                bad.as_object_mut().unwrap().remove("review");
            }
            assert_eq!(
                mcp.call("eda.library_use_revision", bad.as_object().unwrap().clone())
                    .unwrap_err(),
                REVIEW_RETRY
            );
        }
        assert!(mcp.client.snapshot()?.schematic.components.is_empty());
        assert!(invoke(&mcp, "eda.library_use_revision", request.clone())["error_code"].is_null());
        assert_eq!(
            invoke(&mcp, "eda.library_use_revision", request)["error_code"],
            "StaleRevision"
        );
        assert_eq!(mcp.client.snapshot()?.schematic.components.len(), 1);
        Ok(())
    }

    #[test]
    fn generic_review_requires_fresh_confirmation() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Generic.edaproj");
        let state = eda_engine::fixture::empty_project("Generic");
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        for query in [Value::Null, json!(17)] {
            assert!(
                mcp.call(
                    "eda.generic_search",
                    json!({"query":query}).as_object().unwrap().clone()
                )
                .is_err()
            );
        }
        let mut spec = invoke(&mcp, "eda.generic_search", json!({"query":"20k 0603"}))["parts"][0]
            ["spec"]
            .clone();
        spec["ratings"]["reviewed"] = json!(true);
        let mut invalid = spec.clone();
        invalid["ratings"]["tolerance_percent"] = json!(1);
        assert!(
            mcp.call(
                "eda.generic_preview",
                json!({"spec":invalid}).as_object().unwrap().clone()
            )
            .is_err()
        );
        let put = |target: Value, spec: &Value| {
            let rev = mcp
                .client
                .request(Operation::DocumentStatus)
                .unwrap()
                .project_revision;
            invoke(
                &mcp,
                "eda.schematic_put_generic",
                json!({"expected_revision":rev,"target":target,"spec":spec}),
            )
        };
        let result = put(
            json!({"action":"place","designator":"R1","sheet_id":state.schematic.sheets[0].id,"position":{"x":"25","y":"25","unit":"millimeter"}}),
            &spec,
        );
        assert!(result["error_code"].is_null(), "{result}");
        let target = json!({"action":"edit","component_id":result["result"]["changed_object_ids"][0],"reselected_order":true});
        let reviewed = || {
            mcp.client.snapshot().unwrap().schematic.components[0]
                .part_options
                .generic
                .as_ref()
                .unwrap()
                .reviewed
        };
        assert!(reviewed());
        spec["value"] = json!("10k");
        put(target.clone(), &spec);
        assert!(!reviewed());
        put(target.clone(), &spec);
        assert!(reviewed());
        spec["mode"] = json!("iec");
        put(target.clone(), &spec);
        assert!(reviewed());
        spec["ratings"]["power_mw"] = json!(200);
        put(target, &spec);
        assert!(!reviewed());
        Ok(())
    }

    #[test]
    fn radial_reversal_needs_fresh_review_at_current_revision() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Radial.edaproj");
        let state = eda_engine::fixture::empty_project("Radial");
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let family = &invoke(&mcp, "eda.generic_search", json!({"query":"electro"}))["parts"][0];
        let mut spec = family["spec"].clone();
        spec["physical"] = family["physical_presets"][0].clone();
        spec["ratings"]["reviewed"] = json!(true);
        let revision = || {
            mcp.client
                .request(Operation::DocumentStatus)
                .unwrap()
                .project_revision
        };
        let put = |rev: ProjectRevision, target: &Value, s: &Value| {
            invoke(
                &mcp,
                "eda.schematic_put_generic",
                json!({"expected_revision":rev,"target":target,"spec":s}),
            )
        };
        let placed = put(
            revision(),
            &json!({"action":"place","designator":"C1","sheet_id":state.schematic.sheets[0].id,"position":{"x":"25","y":"25","unit":"millimeter"}}),
            &spec,
        );
        assert!(placed["error_code"].is_null(), "{placed}");
        let id = &placed["result"]["changed_object_ids"][0];
        let target = json!({"action":"edit","component_id":id});
        let before = mcp.client.snapshot()?;
        let rev = revision();
        let mut reversed = spec.clone();
        reversed["physical"]["housing"]["positive_right"] = json!(true);
        let preview = invoke(
            &mcp,
            "eda.generic_preview",
            json!({"spec":reversed,"component_id":id}),
        );
        assert!(
            preview["review"]["electrical"]
                .to_string()
                .contains("Polarity")
        );
        let rejected = put(rev, &target, &reversed);
        assert!(
            rejected.to_string().contains("reversed polarity"),
            "{rejected}"
        );
        assert_eq!(before, mcp.client.snapshot()?);
        assert_eq!(revision(), rev);
        spec["ratings"]["reviewed"] = json!(false);
        assert!(put(rev, &target, &spec)["error_code"].is_null());
        assert!(!put(rev, &target, &reversed)["error_code"].is_null());
        assert!(put(revision(), &target, &reversed)["error_code"].is_null());
        let after = mcp.client.snapshot()?;
        let c = &after.schematic.components[0];
        assert!(c.part_options.generic.as_ref().unwrap().reviewed);
        assert_eq!(json!(c.footprint_id), preview["footprint"]["id"]);
        assert_ne!(c.footprint_id, before.schematic.components[0].footprint_id);
        Ok(())
    }

    #[test]
    fn j4_mcp_sets_plain_pin_display() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Power.edaproj");
        let state = eda_engine::fixture::power_io();
        let c = &state.schematic.components[0];
        assert_eq!(c.designator, "J1");
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let client = Client::attach(&path)?;
        let rev = client.request(Operation::DocumentStatus)?.project_revision;
        let mcp = EdaMcp {
            client,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let result = invoke(
            &mcp,
            "eda.schematic_set_part_options",
            json!({"expected_revision":rev,"component_id":c.id,"options":{"pin_assignments":{"1":{"display":{"literal":"SENSE"},"show_number":false}}}}),
        );
        assert!(result["error_code"].is_null(), "{result}");
        let after = mcp.client.snapshot()?;
        let sym = after
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == c.symbol_id)
            .unwrap();
        assert!(sym.artwork.is_empty());
        let display = eda_engine::pin_functions::placed(
            sym,
            Some(&after.schematic.components[0].part_options),
        );
        let p = &display.pins[0];
        assert_eq!(p.id, sym.pins[0].id);
        assert_eq!(p.name, "SENSE");
        let labels = eda_engine::parameters::pin_labels(&display, p, (0, false)).unwrap();
        assert_eq!(labels.len(), 1);
        assert!(labels[0].0);
        assert_eq!(sym.pins[0].name, "VIN");
        Ok(())
    }

    #[test]
    fn legacy_options_preserve_lock_and_captions() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Power.edaproj");
        let mut state = eda_engine::fixture::power_io();
        let c = &mut state.schematic.components[0];
        c.part_options.locked = true;
        c.part_options.comment = Some("test".into());
        c.part_options.hide_value = true;
        let id = c.id;
        let mut expected = c.part_options.clone();
        expected.lock_designator = true;
        save_all(&path, &state)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let client = Client::attach(&path)?;
        let rev = client.request(Operation::DocumentStatus)?.project_revision;
        let mcp = EdaMcp {
            client,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        invoke(
            &mcp,
            "eda.schematic_set_part_options",
            json!({"expected_revision":rev,"component_id":id,"options":{"lock_part":false,"lock_designator":true,"matching_id":""}}),
        );
        assert_eq!(
            mcp.client.snapshot()?.schematic.components[0].part_options,
            expected
        );
        Ok(())
    }

    #[test]
    fn historical_save_calls_are_scoped_to_one_owner() -> Result<()> {
        let root = tempfile::tempdir()?;
        let state = eda_engine::fixture::power_io();
        let open = |side: &str| -> Result<_> {
            let path = root.path().join(side).join("Power.edaproj");
            save_all(&path, &state)?;
            let host = Host::start(&path, SessionMode::Visible)?;
            let client = Client::attach(&path)?;
            let rev = client.request(Operation::DocumentStatus)?.project_revision;
            let edit = client.execute(
                rev,
                Command::SetNetLabel {
                    label_id: state.schematic.labels[0].id,
                    name: Some(side.into()),
                    position: None,
                },
            )?;
            assert_eq!(edit.error_message, None);
            Ok((
                host,
                EdaMcp {
                    client,
                    routing: Default::default(),
                    assist: Default::default(),
                    update_review: Default::default(),
                },
                path,
                rev,
                edit.project_revision,
            ))
        };
        let (_left, a, path, old, rev) = open("LEFT")?;
        let (_right, b, other, _, foreign) = open("RIGHT")?;
        let sheet = state.schematic.id;
        for name in ["eda.document_save", "eda.project_save_all"] {
            let defs = definitions();
            let tool = defs.iter().find(|t| t.name == name).unwrap();
            assert_eq!(
                tool.input_schema["properties"]["expected_revision"],
                revision_schema()
            );
            let mut args = if name == "eda.document_save" {
                json!({"document_id":sheet})
            } else {
                json!({})
            };
            assert_eq!(
                tool.input_schema["required"].as_array().unwrap().len(),
                args.as_object().unwrap().len()
            );
            for value in [
                Value::Null,
                json!([rev.session_id, rev.sequence]),
                json!({"sequence":1}),
                json!({"session_id":rev.session_id,"sequence":rev.sequence,"extra":0}),
            ] {
                args["expected_revision"] = value;
                assert!(a.call(name, args.as_object().unwrap().clone()).is_err());
            }
            for guard in [old, foreign] {
                args["expected_revision"] = json!(guard);
                assert_eq!(
                    invoke(&a, name, args.clone())["error_code"],
                    "StaleRevision"
                );
            }
        }
        assert_eq!(
            invoke(&a, "eda.document_save", json!({"document_id":Id::new_v4()}))["error_code"],
            "MissingDocument"
        );
        assert_eq!(load_project(&path)?, state);
        assert_eq!(
            invoke(
                &a,
                "eda.document_save",
                json!({"document_id":sheet,"expected_revision":rev})
            )["error_code"],
            Value::Null
        );
        assert_eq!(load_project(&path)?.schematic.labels[0].name, "LEFT");
        assert_eq!(
            invoke(&a, "eda.document_status", json!({}))["result"],
            json!([])
        );
        assert_eq!(
            invoke(&b, "eda.document_status", json!({}))["result"],
            json!([sheet])
        );
        assert_eq!(load_project(&other)?, state);
        assert_eq!(
            invoke(&b, "eda.document_save", json!({"document_id":sheet}))["error_code"],
            Value::Null
        );
        assert_eq!(load_project(&other)?.schematic.labels[0].name, "RIGHT");
        for (owner, r, checked) in [(&a, rev, true), (&b, foreign, false)] {
            let part = eda_engine::library::authoring::blank();
            let result = owner.client.execute(
                r,
                Command::SaveCustomPart {
                    part: Box::new(part.clone()),
                    previous: None,
                },
            )?;
            assert_eq!(result.error_message, None);
            for id in [state.symbols.id, state.footprints.id] {
                assert_eq!(
                    invoke(owner, "eda.document_save", json!({"document_id":id}))["error_code"],
                    "LinkedDocuments"
                );
            }
            let args = if checked {
                json!({"expected_revision":result.project_revision})
            } else {
                json!({})
            };
            assert_eq!(
                invoke(owner, "eda.project_save_all", args)["error_code"],
                Value::Null
            );
            assert_eq!(
                invoke(owner, "eda.document_status", json!({}))["result"],
                json!([])
            );
            let saved = load_project(&owner.client.record.manifest_path)?;
            assert!(saved.symbols.symbols.contains(&part.symbol));
            assert!(saved.footprints.footprints.contains(&part.footprint));
        }
        Ok(())
    }

    #[test]
    fn mcp_cannot_name_a_desktop_draft_or_publish_it_through_another_save() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("Bare.edaproj");
        let original = eda_engine::fixture::project_only("Bare");
        save_all(&path, &original)?;
        let _host = Host::start(&path, SessionMode::Visible)?;
        let desktop = Client::attach_as(&path, eda_engine::undo::Origin::Desktop)?;
        let mcp = EdaMcp {
            client: Client::attach(&path)?,
            routing: Default::default(),
            assist: Default::default(),
            update_review: Default::default(),
        };
        let r = desktop.request(Operation::AddDocument {
            expected_revision: desktop.request(Operation::DocumentStatus)?.project_revision,
            kind: eda_model::DocumentKind::Schematic,
            page: None,
            name: None,
        })?;
        assert_eq!(r.error_message, None);
        let draft = desktop.snapshot()?;
        let before = invoke(&mcp, "eda.document_status", json!({}))["result"].clone();
        for id in [draft.schematic.id, draft.manifest.id] {
            assert_eq!(
                invoke(&mcp, "eda.document_save", json!({"document_id":id}))["error_code"],
                "LinkedDocuments"
            );
        }
        let save = invoke(
            &mcp,
            "eda.project_save_all",
            json!({"expected_revision":r.project_revision}),
        );
        assert!(save["error_message"].as_str().unwrap().contains("Save As"));
        assert_eq!(
            invoke(&mcp, "eda.document_status", json!({}))["result"],
            before
        );
        assert_eq!(load_project(&path)?, original);
        Ok(())
    }
}

#[test]
fn r14_closed_diagnostics_do_not_abort_shutdown() {
    struct Closed;
    impl std::io::Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    report_close(Closed, format_args!("Cannot close safely"));
}

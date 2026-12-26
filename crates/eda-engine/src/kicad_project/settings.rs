//! Keep duplicate settings visible before normal JSON object construction.
//! A repeated class, rule collection or field can hide the binding minimum.
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, SeqAccess, Visitor},
};
use serde_json::Value;

struct Setting(Value);

impl<'de> Deserialize<'de> for Setting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SettingsVisitor).map(Self)
    }
}
struct SettingsVisitor;
impl<'de> Visitor<'de> for SettingsVisitor {
    type Value = Value;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a KiCad project setting")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Self::Value, A::Error> {
        let mut result = serde_json::Map::new();
        while let Some(key) = fields.next_key::<String>()? {
            if result.contains_key(&key) {
                return Err(A::Error::custom(format!(
                    "Duplicate KiCad project setting {key}"
                )));
            }
            result.insert(key, fields.next_value::<Setting>()?.0);
        }
        Ok(Value::Object(result))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        let mut result = Vec::new();
        while let Some(Setting(value)) = entries.next_element()? {
            result.push(value);
        }
        Ok(Value::Array(result))
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
}
pub(super) fn read(path: &std::path::Path) -> anyhow::Result<Value> {
    if super::legacy::ext(path, "pro")
        || super::legacy::ext(path, "kicad_sch")
        || super::legacy::ext(path, "sch")
    {
        return Ok(serde_json::json!({}));
    }
    let data = std::fs::read(path)?;
    super::batch::observe(path, &data);
    Ok(serde_json::from_slice::<Setting>(&data)?.0)
}

/// Only full modern project conversion supplies KiCad defaults. An
/// independent PCB, legacy setup and the existing-board overlay keep their
/// own rules. A JSON null is not an absent board or class declaration.
pub(super) fn complete_board_settings(
    project: &mut Value,
    notes: &mut std::collections::BTreeSet<String>,
) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use serde_json::json;
    const LIMITS: [(&str, f64); 10] = [
        ("min_track_width", 0.2),
        ("min_clearance", 0.),
        ("min_copper_edge_clearance", 0.5),
        ("min_hole_clearance", 0.25),
        ("min_hole_to_hole", 0.25),
        ("min_via_diameter", 0.5),
        ("min_through_hole_diameter", 0.3),
        ("min_via_annular_width", 0.1),
        ("min_microvia_diameter", 0.2),
        ("min_microvia_drill", 0.1),
    ];
    const ROUTING: [(&str, f64); 6] = [
        ("clearance", 0.2),
        ("track_width", 0.2),
        ("via_diameter", 0.6),
        ("via_drill", 0.3),
        ("diff_pair_width", 0.2),
        ("diff_pair_gap", 0.25),
    ];
    for path in [
        "/board",
        "/board/design_settings",
        "/board/design_settings/rules",
        "/net_settings",
    ] {
        ensure!(
            project.pointer(path).is_none_or(Value::is_object),
            "Expected a KiCad settings object at {path}"
        );
    }
    let settings = project.get("net_settings");
    if let Some(n) = settings {
        ensure!(
            n.get("netclass_assignments")
                .is_none_or(|v| v.is_object() || v.is_null()),
            "Invalid KiCad netclass_assignments"
        );
        ensure!(
            n.get("netclass_patterns")
                .is_none_or(|v| v.is_array() || v.is_null()),
            "Invalid KiCad netclass_patterns"
        );
    }
    let classes = settings
        .and_then(|n| n.get("classes"))
        .map(|v| {
            v.as_array()
                .context("Expected an array of KiCad net classes")
        })
        .transpose()?;
    let mut names = std::collections::BTreeSet::new();
    for c in classes.into_iter().flatten() {
        let name = c["name"].as_str().context("Unnamed KiCad class")?;
        ensure!(
            !name.trim().is_empty() && names.insert(name),
            "Empty or duplicate KiCad class {name}"
        );
        ensure!(
            c.get("nets").is_none_or(Value::is_array),
            "Invalid nets in KiCad class {name}"
        );
        // Check explicitly authored integers before sorting. Treating a
        // malformed priority as absent can select a weaker clearance.
        for key in ["priority", "line_style"] {
            if let Some(v) = c.get(key) {
                ensure!(
                    v.as_i64().is_some_and(|n| i32::try_from(n).is_ok()),
                    "Expected signed 32-bit integer {key} in KiCad class {name}"
                );
            }
        }
        // KiCad stores PCB sizes in mm and schematic sizes in mils.
        // Validate even review-only fields against their source IU range.
        for (key, scale) in [
            ("microvia_diameter", 1e6),
            ("microvia_drill", 1e6),
            ("diff_pair_via_gap", 1e6),
            ("wire_width", 254.),
            ("bus_width", 254.),
        ] {
            if let Some(v) = c.get(key) {
                ensure!(
                    v.as_f64()
                        .is_some_and(|n| n >= 0. && n * scale <= f64::from(i32::MAX)),
                    "Invalid rule parameter {key} in class {name}"
                );
            }
        }
        for (key, _) in ROUTING {
            ensure!(
                c.get(key).is_none_or(Value::is_number),
                "Invalid rule parameter {key} in class {name}"
            );
        }
    }
    let missing_default = !names.contains("Default");
    let supplied = project
        .pointer("/board/design_settings/rules")
        .and_then(Value::as_object);
    if let Some(rules) = supplied {
        for key in ["allow_microvias", "allow_blind_buried_vias"] {
            ensure!(
                rules.get(key).is_none_or(Value::is_boolean),
                "Invalid board rule parameter {key}"
            );
        }
        for (key, _) in LIMITS {
            ensure!(
                rules.get(key).is_none_or(Value::is_number),
                "Invalid board rule parameter {key}"
            );
        }
    }
    // Existing partial maps with a declared Default retain their explicit
    // scope. Make any unprovided native zero floors visible in the report.
    if !missing_default && let Some(rules) = supplied.filter(|r| !r.is_empty()) {
        let missing: Vec<_> = [
            "min_track_width",
            "min_clearance",
            "min_copper_edge_clearance",
            "min_hole_clearance",
        ]
        .into_iter()
        .filter(|key| !rules.contains_key(*key))
        .collect();
        if !missing.is_empty() {
            notes.insert(format!("Partial board rules. No project minimum supplied for {}. These native board floors remain zero. Review effective class and custom rules before manufacture.",missing.join(", ")));
        }
        return Ok(());
    }
    if missing_default {
        if classes.is_none() {
            project["net_settings"]["classes"] = json!([]);
        }
        project["net_settings"]["classes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":"Default"}));
    }
    let default = project["net_settings"]["classes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["name"] == "Default")
        .unwrap();
    let mut fallback = Vec::new();
    for (key, n) in ROUTING {
        if default.get(key).is_none() {
            default[key] = json!(n);
            fallback.push(format!("Default.{key}={n}"));
        }
    }
    let rules = &mut project["board"]["design_settings"]["rules"];
    for (key, n) in LIMITS {
        if rules.get(key).is_none() {
            rules[key] = json!(n);
            fallback.push(format!("{key}={n}"));
        }
    }
    notes.insert(format!("Project settings incomplete. Applied KiCad 10.0.6 defaults in mm for omitted values · {}. Original settings unavailable for these fields. Review class membership and fabrication rules before production. Native DRC can differ.",fallback.join(", ")));
    Ok(())
}

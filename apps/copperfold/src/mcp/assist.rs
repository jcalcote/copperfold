//! Read-only operations on one owner snapshot. Handles have the lifetime of
//! the stdio connection. Keep one of each, including on a visible owner.
mod curve;
mod experiment;
mod schematic;
use super::*;
use anyhow::{Context, bail, ensure};
use eda_engine::simulation as sim;
use eda_model::ProjectState;
use sim::{Analysis, Setup, extraction::Curve};
use std::collections::{BTreeMap, BTreeSet};

fn native<T: schemars::JsonSchema>(root: &mut Value) -> Value {
    let mut schema = json!(schemars::schema_for!(T));
    if let Some(defs) = schema.as_object_mut().unwrap().remove("$defs") {
        if root.get("$defs").is_none() {
            root["$defs"] = json!({});
        }
        root["$defs"]
            .as_object_mut()
            .unwrap()
            .extend(defs.as_object().unwrap().clone());
    }
    schema.as_object_mut().unwrap().remove("$schema");
    schema
}

fn definition(name: &'static str, description: &'static str, required: &[&str]) -> Tool {
    let mut root =
        json!({"type":"object","additionalProperties":false,"required":required,"properties":{}});
    let id = json!({"type":"string","format":"uuid"});
    let text = json!({"type":"string","minLength":1});
    let pin = json!({"oneOf":[
        {"type":"object","additionalProperties":false,"required":["component_id","symbol_pin_id"],"properties":{"component_id":id,"symbol_pin_id":id}},
        {"type":"object","additionalProperties":false,"required":["reference","pin"],"properties":{"reference":text,"pin":text}}
    ]});
    let pins = json!({"type":"array","minItems":1,"maxItems":512,"items":pin});
    let scale = json!({"type":"string","enum":["linear","log"]});
    if name.starts_with("eda.schematic_") {
        root["properties"] = json!({"sheet_id":id,"occurrence":id});
        if name.ends_with("_inspect") {
            root["properties"]["endpoints"] = pins;
        } else {
            root["properties"]["groups"] =
                json!({"type":"array","minItems":1,"maxItems":128,"items":pins});
        }
    } else {
        if name != "eda.simulation_inspect" {
            root["properties"]["expected_revision"] = revision_schema();
        }
        if required.contains(&"setup") || name == "eda.simulation_inspect" {
            let setup = native::<Setup>(&mut root);
            root["$defs"]["Setup"] = setup;
            // Native geometry permits legacy extensions. The MCP adapter
            // rejects unexpected point fields through strict::decode.
            root["$defs"]["Point"]["additionalProperties"] = json!(false);
            root["properties"]["setup"] = json!({"type":"object","$ref":"#/$defs/Setup"});
        }
        match name {
            "eda.simulation_fit_curve" | "eda.simulation_draft" => {
                let mut curve = native::<Curve>(&mut root);
                curve["properties"]["volts"]["enum"] = json!(["V", "mV"]);
                curve["properties"]["amps"]["enum"] = json!(["A", "mA", "uA", "µA", "μA"]);
                curve["properties"]["points"]["minItems"] = json!(5);
                curve["properties"]["points"]["maxItems"] = json!(256);
                let mut fields = json!({"curve":curve,"reference":text,"pins":{"type":"array","items":text,"minItems":2,"maxItems":2},"voltage_scale":scale,"current_scale":scale});
                if name.ends_with("_draft") {
                    fields["id"] = id.clone();
                    fields["model_sha256"] = text.clone();
                    fields["setup_digest"] = text;
                    fields["target"] = id;
                    let keys = fields.as_object().unwrap().keys().collect::<Vec<_>>();
                    root["properties"]["proposal"] = json!({"type":"object","required":keys,"additionalProperties":false,"properties":fields});
                    root["properties"]["request_review"] = json!({"const":true,"type":"boolean"});
                } else {
                    root["properties"]
                        .as_object_mut()
                        .unwrap()
                        .extend(fields.as_object().unwrap().clone());
                }
            }
            "eda.simulation_experiment" => root["properties"]["verification"] = id,
            "eda.simulation_measure" => {
                root["properties"]["run_id"] = id;
                root["properties"]["analysis"] = native::<Analysis>(&mut root);
                root["properties"]["pass"] = json!({"type":"integer","minimum":0});
            }
            _ => {}
        }
    }
    Tool::new(name, description, root.as_object().unwrap().clone())
}
fn registry() -> &'static [Tool] {
    static TOOLS: std::sync::OnceLock<Vec<Tool>> = std::sync::OnceLock::new();
    TOOLS.get_or_init(||vec![
        definition("eda.schematic_inspect","Read native sheet geometry, physical occurrences and compiled pin membership. Optional sheet_id, occurrence and endpoints. Wire nearby pins visibly before schematic_check.",&[]),
        definition("eda.schematic_check","Check complete expected groups of pins on a sheet against compiled nets. Also report short label-only links. Inspect before edits and run erc_run separately.",&["sheet_id","groups"]),
        definition("eda.simulation_inspect","Discover scoped physical and simulation-only parts, models, pins, assignments and issues. Optional native setup. Use simulation_verify next.",&[]),
        definition("eda.simulation_verify","Verify the complete typed setup without a solver. Only ready replies grant a verification for simulation_experiment. Reverify after edits.",&["expected_revision","setup"]),
        definition("eda.simulation_experiment","Run only the last verified setup once. Returns studies and a run_id for simulation_measure on this connection until the next verification or experiment.",&["expected_revision","verification"]),
        definition("eda.simulation_measure","Retrieve one complete pass, expressions, measurements and limits without solving again. Use analysis name and zero-based pass from simulation_experiment.",&["expected_revision","run_id","analysis","pass"]),
        definition("eda.simulation_fit_curve","Estimate a 27 °C forward diode from attributed physical readings, at least four training points and one withheld. Provide both axis scales, anode/cathode pins and the base setup. No approval or edit.",&["expected_revision","setup","reference","pins","curve","voltage_scale","current_scale"]),
        definition("eda.simulation_draft","Only on explicit request, echo the exact simulation_fit_curve proposal for a new unreviewed .cfsim draft. Save separately, review in desktop Edit Model. No writes or approval.",&["expected_revision","proposal","request_review"])
    ])
}
pub(super) fn tools() -> impl Iterator<Item = Tool> {
    registry().iter().cloned()
}
pub(super) fn find(name: &str) -> Option<&'static Tool> {
    registry().iter().find(|t| t.name == name)
}

#[derive(Default)]
pub(super) struct Session {
    verified: Option<experiment::Verified>,
    run: Option<experiment::Run>,
    proposal: Option<curve::Proposal>,
}
fn decode<T: serde::de::DeserializeOwned>(v: &Value) -> Result<T> {
    strict::decode(v).map_err(anyhow::Error::msg)
}
/// Serde also accepts unit variants encoded as one-key objects with a
/// null payload and silently deduplicates sets. Neither is a valid MCP
/// setup. Compare container shapes after decoding, allowing native defaults.
fn check_shape(raw: &Value, typed: &Value) -> Result<()> {
    match (raw, typed) {
        (Value::Object(_), Value::String(_)) => bail!("Use a string for a unit enum"),
        (Value::Object(fields), Value::Object(values)) => {
            for (key, v) in fields {
                if let Some(actual) = values.get(key) {
                    check_shape(v, actual).with_context(|| key.clone())?;
                }
            }
        }
        (Value::Array(items), Value::Array(values)) => {
            ensure!(items.len() == values.len(), "Duplicate set member");
            for (i, (v, actual)) in items.iter().zip(values).enumerate() {
                check_shape(v, actual).with_context(|| format!("item {i}"))?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn setup_input(v: &Value) -> Result<Setup> {
    ensure!(
        serde_json::to_vec(v)?.len() <= 4 * 1024 * 1024,
        "Reduce setup below 4 MiB"
    );
    let setup = decode::<Setup>(v)?;
    let mut encoded = serde_json::to_value(&setup)?;
    // The native serializer omits a default variation block, even when
    // the client explicitly supplied its spacing or distribution enums.
    if v.get("variation").is_some() && encoded.get("variation").is_none() {
        encoded["variation"] = serde_json::to_value(&setup.variation)?;
    }
    check_shape(v, &encoded)?;
    Ok(setup)
}

impl Session {
    pub(super) fn call(&mut self, client: &Client, name: &str, args: Value) -> Result<Value> {
        let snapshot = client.request(Operation::Snapshot)?;
        let rev = snapshot.project_revision;
        if let Some(guard) = args.get("expected_revision") {
            ensure!(
                decode::<ProjectRevision>(guard)? == rev,
                "Stale revision · inspect again and repeat verification or fitting"
            );
        }
        let state: ProjectState =
            serde_json::from_value(snapshot.result.context("Missing project snapshot")?)?;
        state
            .manifest
            .require(&[eda_model::DocumentKind::Schematic])
            .map_err(anyhow::Error::msg)?;
        let mut out = if name.starts_with("eda.schematic_") {
            schematic::inspect(&state, &args)?
        } else {
            if name == "eda.simulation_verify" {
                self.verified = None;
                self.run = None;
            }
            if name == "eda.simulation_fit_curve" {
                self.proposal = None;
            }
            let setup = match args.get("setup") {
                Some(v) => setup_input(v).context("Invalid setup")?,
                None => Setup::default(),
            };
            match name {
                "eda.simulation_fit_curve" => self.fit(&state, rev, setup, &args)?,
                "eda.simulation_draft" => self.draft(&state, rev, &args)?,
                "eda.simulation_inspect" => experiment::inspect(&state, &setup)?,
                "eda.simulation_verify" => self.verify(&state, rev, setup)?,
                "eda.simulation_experiment" => self.experiment(client, &state, rev, &args)?,
                "eda.simulation_measure" => self.measure(rev, &args)?,
                _ => bail!("Unknown inspection"),
            }
        };
        out["project_revision"] = json!(rev);
        out["project_id"] = json!(client.record.project_id);
        Ok(out)
    }
}

#[cfg(test)]
mod tests;

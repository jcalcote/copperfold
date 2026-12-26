//! CLI inspection always retains the raw reader result. Conversion evidence
//! is additional, and refusal never implies a clean or empty comparison.
use super::*;
use serde_json::{Value, json};

impl Conversion {
    pub fn evidence(&self) -> Result<Value> {
        let mut output = serde_json::to_value(self)?;
        if !self.comparison_available {
            output["matching_groups"] = Value::Null;
            output["pcb_groups"] = Value::Null;
            if self.input != Input::Schematic {
                output["schematic_groups"] = Value::Null;
            }
        }
        if self.board_summary.is_none() {
            output["drc_count"] = Value::Null;
        }
        output["outstanding_terminals"] = json!(self.membership.outstanding);
        output["comparison"] = if !self.comparison_available {
            "unavailable"
        } else if !self.disagreements.is_empty() {
            "source differences"
        } else {
            "exact multi-contact comparison · singletons and unlinked sites listed separately"
        }
        .into();
        output["verification"] =
            "partial · import time only · review notices and verify CAM independently".into();
        Ok(output)
    }
}

pub fn refusal(path: &Path, error: &anyhow::Error) -> Value {
    json!({"source":path.file_name().unwrap_or_default().to_string_lossy(),"severity":"Error","conversion":"refused",
        "reason":format!("{error:#}"),"recovery":"Correct the named source and retry. For a project try import-kicad-schematic, or select the root schematic alone for an unbound design."})
}

pub fn inspect_analysis(path: &Path, prior: Prior<'_>) -> Result<Value> {
    let raw = super::raw_inspection(path, prior)?;
    let mut result = serde_json::to_value(&raw.report)?;
    result["inspection"] = "raw · conversion checked separately".into();
    match convert_project_with_prior(path, prior) {
        Ok((_, r)) => {
            if raw.kind != Input::Project {
                result["diagnostics"] = json!(r.notices);
            }
            result["conversion"] = "analyzed · no files written".into();
            result["evidence"] = r.evidence()?;
        }
        Err(error) => {
            result["conversion"] = "refused".into();
            result["blocker"] = refusal(path, &error);
            result["comparison"] = "unavailable".into();
            if raw.kind == Input::Project
                && let Ok((_, r)) = convert_schematic_with_prior(path, prior)
            {
                result["comparison"] = if r.comparison_available {
                    "partial · schematic only against source PCB"
                } else {
                    "unavailable"
                }
                .into();
                result["schematic_only"] = r.evidence()?;
            }
        }
    }
    Ok(result)
}

//! Instance values overlay an intact, independently parsed supplier snapshot.
use super::*;

#[derive(Debug)]
pub struct Parameter {
    pub name: String,
    pub expression: String,
    pub value: f64,
    pub unit: &'static str,
}

/// A sequence (rather than a JSON object) makes duplicate keys detectable.
#[derive(schemars::JsonSchema, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Setting {
    pub name: String,
    pub value: String,
    pub show: bool,
}

pub(super) fn unit(key: &str) -> &'static str {
    match key {
        "IS" | "IBV" | "IKF" | "IKR" | "ISE" | "ISC" | "IRB" | "ITF" | "IT" | "IH" => "A",
        "VJ" | "BV" | "VAF" | "VAR" | "VJE" | "VJC" | "VJS" | "VTF" | "VTO" | "PHI" | "PB"
        | "VT" | "VH" => "V",
        "RD" | "RS" | "RB" | "RBM" | "RE" | "RC" | "RON" | "ROFF" => "Ω",
        "TT" | "TF" | "TR" => "s",
        "CJO" | "CJE" | "CJC" | "CJS" | "CBD" | "CBS" | "CGS" | "CGD" => "F",
        "CGSO" | "CGDO" | "CGBO" | "CJSW" => "F/m",
        "CJ" => "F/m²",
        "JS" => "A/m²",
        "KP" | "BETA" => "A/V²",
        "TNOM" => "°C",
        "LAMBDA" => "1/V",
        "LD" | "TOX" => "m",
        "EG" => "eV",
        "RSH" => "Ω/sq",
        "UO" => "cm²/Vs",
        "GAMMA" => "√V",
        "PTF" => "°",
        _ => "",
    }
}

pub fn configured(asset: &SpiceAsset, settings: &[Setting]) -> Result<Definition> {
    // Validate even the overridden defaults. A custom value must never
    // conceal a malformed definition, cycle, or unsupported supplier syntax.
    let mut def = definition(asset)?;
    let mut seen = BTreeSet::new();
    let mut custom = BTreeMap::new();
    let primitive = def.kind() != ".SUBCKT";
    for setting in settings {
        let key = setting.name.to_ascii_uppercase();
        ensure!(seen.insert(key.clone()), "Duplicate parameter {key}");
        let param = def
            .parameters
            .iter_mut()
            .find(|p| p.name == key)
            .with_context(|| format!("Unknown parameter {key} · check the selected definition"))?;
        if setting.value.trim().is_empty() {
            continue;
        }
        let v = analysis_number(&setting.value)
            .with_context(|| format!("{key} · enter a SPICE number or clear the override"))?;
        if primitive {
            validate_range(&key, v)?;
            param.value = v;
            def.models
                .get_mut(&asset.definition)
                .unwrap()
                .params
                .insert(key, v);
        } else {
            custom.insert(key, v);
        }
    }
    if custom.is_empty() {
        return Ok(def);
    }
    parse_with(&asset.contents, &asset.definition, &custom)
        .with_context(|| {
            format!(
                "Check override(s) {}",
                custom.keys().cloned().collect::<Vec<_>>().join(", ")
            )
        })?
        .into_iter()
        .find(|d| d.name == asset.definition)
        .context("Model definition missing")
}

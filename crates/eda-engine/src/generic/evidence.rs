//! Import mapped drawing rows. The agent or engineer resolves the drawing's
//! symbol names. No inference from package codes, pin numbers or unrelated text.
use super::Spec;
use anyhow::{Context, Result, ensure};
use eda_model::physical::{Dimension, Housing, Origin, Source};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub document: String,
    #[serde(default)]
    pub revision: String,
    pub page: u32,
    pub drawing: String,
    pub unit: String,
    pub table: String,
}
#[derive(Serialize)]
pub struct Proposal {
    pub spec: Spec,
    pub changes: Vec<String>,
    pub unchanged: Vec<String>,
}
pub fn keys(spec: &Spec) -> Result<Vec<String>> {
    let h = &spec
        .physical
        .as_ref()
        .context("Choose a physical package first")?
        .housing;
    Ok(match h {
        Housing::RadialCan(_) => ["diameter", "height", "standoff", "pitch", "lead"]
            .into_iter()
            .map(String::from)
            .collect(),
        Housing::Pattern(p) => p
            .dimensions
            .keys()
            .map(|k| {
                serde_json::to_value(k)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect(),
    })
}
// Exact decimal input avoids a nominal 1.1 mm becoming 1101 µm at an upper limit.
fn decimal(s: &str) -> Result<i64> {
    let (a, b) = s.split_once('.').unwrap_or((s, ""));
    ensure!(
        !s.is_empty()
            && s != "."
            && a.len() <= 6
            && b.len() <= 6
            && a.bytes().chain(b.bytes()).all(|x| x.is_ascii_digit()),
        "Invalid unsigned decimal {s}"
    );
    Ok(format!("{a}{b:0<6}").parse()?)
}
fn parse(text: &str, scale: i64) -> Result<Dimension> {
    let normalized = text
        .replace("+/-", "±")
        .replace('±', " ± ")
        .replace('|', " ");
    let words = normalized.split_whitespace().collect::<Vec<_>>();
    let read = |s: &str| {
        if matches!(s, "-" | "—" | "–") {
            Ok(None)
        } else {
            decimal(s).map(Some)
        }
    };
    let (lo, n, hi) = match words.as_slice() {
        [n] => (None, Some(decimal(n)?), None),
        [n, "±", tol] => {
            let n = decimal(n)?;
            let t = decimal(tol)?;
            ensure!(n >= t, "Negative lower limit");
            (Some(n - t), Some(n), Some(n + t))
        }
        [lo, n, hi] => (read(lo)?, read(n)?, read(hi)?),
        _ => anyhow::bail!("Use nominal, nominal ± tolerance, or min nominal max"),
    };
    ensure!(
        lo.is_some() || n.is_some() || hi.is_some(),
        "No measurement"
    );
    ensure!(
        [lo, n, hi].into_iter().flatten().is_sorted(),
        "Unordered limits"
    );
    let convert = |x: i64, bias: i64| -> Result<u32> {
        let v = x.checked_mul(scale).context("Measurement overflow")?;
        ensure!(v <= 500000 * 10_000_000, "Measurement exceeds 500 mm");
        Ok(((v + bias) / 10_000_000) as u32)
    };
    Ok(Dimension {
        min_um: lo.map(|x| convert(x, 0)).transpose()?,
        nominal_um: n.map(|x| convert(x, 5_000_000)).transpose()?,
        max_um: hi.map(|x| convert(x, 9_999_999)).transpose()?,
        source: None,
    })
}
pub fn propose(spec: &Spec, e: &Evidence) -> Result<Proposal> {
    ensure!(
        e.page > 0 && !e.document.trim().is_empty() && !e.drawing.trim().is_empty(),
        "Identify the document, drawing and page"
    );
    let scale = match e.unit.as_str() {
        "mm" => 10000,
        "mil" => 254,
        "um" | "µm" => 10,
        "in" => 254000,
        _ => anyhow::bail!("Choose mm, µm, mil or in"),
    };
    ensure!(
        e.table.len() <= 16384,
        "Select only the relevant table rows"
    );
    let mut missing = keys(spec)?.into_iter().collect::<BTreeSet<_>>();
    let mut draft = spec.clone();
    draft.ratings.invalidate();
    let recipe = draft.physical.as_mut().unwrap();
    let mut fields = BTreeMap::new();
    match &mut recipe.housing {
        Housing::RadialCan(c) => {
            for (k, d) in [
                ("diameter", &mut c.diameter),
                ("height", &mut c.height),
                ("standoff", &mut c.standoff),
                ("pitch", &mut c.pitch),
                ("lead", &mut c.lead),
            ] {
                fields.insert(k.to_string(), d);
            }
        }
        Housing::Pattern(p) => {
            for (k, d) in &mut p.dimensions {
                fields.insert(serde_json::to_value(k)?.as_str().unwrap().to_owned(), d);
            }
        }
    }
    let mut changes = vec![];
    for (i, raw) in e.table.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (field, values) = line
            .split_once('=')
            .with_context(|| format!("Row {} needs field = measurements", i + 1))?;
        let field = field.trim();
        ensure!(
            missing.remove(field),
            "Unknown or repeated dimension {field}"
        );
        let d = fields.remove(field).context("Unknown measurement")?;
        let mut next = parse(values, scale).with_context(|| format!("Row {} · {field}", i + 1))?;
        next.source = Some(Source {
            document: e.document.clone(),
            revision: e.revision.clone(),
            page: Some(e.page),
            drawing: format!("{} · {} {}", e.drawing, line, e.unit),
            method: Origin::Agent,
            confirmed: false,
        });
        let describe = |v: &Dimension| {
            [v.min_um, v.nominal_um, v.max_um]
                .map(|n| n.map_or("–".into(), |x| x.to_string()))
                .join(" / ")
        };
        changes.push(format!(
            "{field} · {} to {} µm",
            describe(d),
            describe(&next)
        ));
        *d = next;
    }
    ensure!(!changes.is_empty(), "Supply at least one dimension");
    draft.validate()?;
    Ok(Proposal {
        spec: draft,
        changes,
        unchanged: missing.into_iter().collect(),
    })
}

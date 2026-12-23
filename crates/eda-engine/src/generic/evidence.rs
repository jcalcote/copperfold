//! Import mapped drawing rows. The agent or engineer resolves the drawing's
//! symbol names. No inference from package codes, pin numbers or unrelated text.
use super::Spec;
use anyhow::{Context, Result, ensure};
use eda_model::physical::{Dimension, Housing, Measure, Origin, Source};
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
pub const MAX_PAGE: u32 = 100_000;
pub const TABLE_BYTES: usize = 16_384;

#[derive(Debug)]
pub struct Row(pub usize);
impl std::fmt::Display for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Row {}", self.0)
    }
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
    let normalized;
    let delimited = text.contains(['|', '\t']);
    let words = if delimited {
        let separator = if text.contains('|') { '|' } else { '\t' };
        let cells = text.split(separator).map(str::trim).collect::<Vec<_>>();
        ensure!(
            cells.len() == 3
                && cells
                    .iter()
                    .all(|v| !v.is_empty() && !v.contains(char::is_whitespace))
                && !(separator == '|' && text.contains('\t')),
            "Use three separate cells for min, nominal and max. Enter - for a blank."
        );
        cells
    } else {
        normalized = text.replace("+/-", "±").replace('±', " ± ");
        normalized.split_whitespace().collect::<Vec<_>>()
    };
    let read = |s: &str| {
        if matches!(s, "-" | "—" | "–") {
            Ok(None)
        } else {
            decimal(s).map(Some)
        }
    };
    let (lo, n, hi) = match words.as_slice() {
        [n] => (None, Some(decimal(n)?), None),
        [n, "±", tol] if !delimited => {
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
fn unit_scale(unit: &str) -> Result<i64> {
    Ok(match unit {
        "mm" => 10000,
        "mil" => 254,
        "um" | "µm" => 10,
        "in" => 254000,
        _ => anyhow::bail!("Choose mm, µm, mil or in"),
    })
}

// P9 stored the mapped row in the drawing reference. Recognize only
// generated rows, leaving free-form references and older syntax readable.
pub(super) fn check_rows(spec: &Spec) -> Result<()> {
    let Some(recipe) = &spec.physical else {
        return Ok(());
    };
    for (field, (_, d)) in keys(spec)?
        .into_iter()
        .zip(super::physical::measurements(&recipe.housing))
    {
        let Some(source) = &d.source else { continue };
        if source.method == Origin::Agent
            && source.page.is_some()
            && let Some((_, row)) = source.drawing.rsplit_once(" · ")
            && let Some((row, unit)) = row.rsplit_once(' ')
            && let Ok(scale) = unit_scale(unit)
            && let Some((key, values)) = row.split_once('=')
            && Measure::deserialize(serde_json::Value::String(key.trim().to_owned())).is_ok()
            // P9 collapsed empty pipe cells. Decode the old meaning only
            // when comparing an existing source, never for new mappings.
            && let Ok(expected) = parse(&values.replace('|', " "), scale)
        {
            ensure!(
                key.trim() == field
                    && (d.min_um, d.nominal_um, d.max_um)
                        == (expected.min_um, expected.nominal_um, expected.max_um),
                "{field} differs from the drawing row. Remap it or replace the local source with a manual source."
            );
        }
    }
    Ok(())
}

pub fn propose(spec: &Spec, e: &Evidence) -> Result<Proposal> {
    ensure!(!e.document.trim().is_empty(), "Identify the document");
    ensure!(!e.drawing.trim().is_empty(), "Identify the drawing");
    ensure!(
        (1..=MAX_PAGE).contains(&e.page),
        "Enter a page from 1 to {MAX_PAGE}"
    );
    for (name, text) in [
        ("Document", &e.document),
        ("Revision", &e.revision),
        ("Drawing", &e.drawing),
    ] {
        ensure!(
            text.len() <= 256 && !text.contains(char::is_control),
            "{name} must fit 256 bytes without control characters"
        );
    }
    let scale = unit_scale(&e.unit)?;
    ensure!(
        e.table.len() <= TABLE_BYTES,
        "Select only the relevant rows (up to {TABLE_BYTES} bytes)"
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
        let line = raw.trim_matches(' ');
        if line.trim().is_empty() {
            continue;
        }
        let (field, values) = line
            .split_once('=')
            .context("Use field = measurements")
            .context(Row(i + 1))?;
        let field = field.trim_matches(' ');
        let d = fields
            .remove(field)
            .with_context(|| format!("Unknown or repeated dimension {field}"))
            .context(Row(i + 1))?;
        missing.remove(field);
        let mut next = parse(values, scale)
            .context(field.to_string())
            .context(Row(i + 1))?;
        let drawing = format!("{} · {} {}", e.drawing, line.replace('\t', "|"), e.unit);
        if drawing.len() > 256 || drawing.contains(char::is_control) {
            return Err(anyhow::anyhow!(
                "{field} drawing, row and unit must fit 256 bytes without control characters"
            )
            .context(Row(i + 1)));
        }
        next.source = Some(Source {
            document: e.document.clone(),
            revision: e.revision.clone(),
            page: Some(e.page),
            drawing,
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

#[cfg(test)]
mod tests {
    use super::*;
    use eda_model::physical::Recipe;

    fn radial() -> (Spec, Evidence) {
        let mut spec = crate::generic::family("electro").unwrap().draft();
        spec.physical = Some(Box::new(Recipe::radial(10000, 12500)));
        (
            spec,
            Evidence {
                document: "RG".into(),
                revision: "B".into(),
                page: 4,
                drawing: "C".into(),
                unit: "mm".into(),
                table: "height = 12".into(),
            },
        )
    }

    #[test]
    fn delimiters_preserve_blank_cells_and_row_errors() {
        let (spec, mut input) = radial();
        let original = spec.clone();
        for values in [
            "|12|",
            "10||12|13",
            "10 | 12 13",
            "10| |13",
            "10|1 2|13",
            "10|±|1",
            "10\t\t13",
            "10\t12\t",
            "\t12\t13",
            "10 | 12\t13",
            "10\t12\t13\t",
            "12.000002 12.000001 13",
            "12.0000001",
            "1 ± 2",
            "9999999999999999999",
        ] {
            input.table = format!("pitch = 5\n\nheight = {values}");
            let error = propose(&spec, &input).err().unwrap();
            assert_eq!(error.downcast_ref::<Row>().unwrap().0, 3, "{values}");
            assert!(format!("{error:#}").contains("height"));
            assert_eq!(spec, original);
        }
        for bad in ["\theight = 12", "height\t= 12"] {
            input.table = bad.into();
            assert!(propose(&spec, &input).is_err());
        }
        for values in ["- | 12 | 13", "-\t12\t13", "-   12 13", "12±1", "12 +/- 1"] {
            input.table = format!("pitch = 5\n\nheight = {values}");
            let mapped = propose(&spec, &input).unwrap();
            assert_eq!(mapped.changes.len(), 2);
            assert!(mapped.changes[1].contains("12000 / 13000"));
        }
    }

    #[test]
    fn decimal_and_source_boundaries() {
        for (text, expected) in [
            ("12.000499", 12000),
            ("12.000500", 12001),
            ("12.000501", 12001),
            ("499.999999", 500000),
            ("500", 500000),
        ] {
            assert_eq!(parse(text, 10000).unwrap().nominal_um, Some(expected));
        }
        assert!(parse("500.000001", 10000).is_err());
        let (spec, mut input) = radial();
        input.page = MAX_PAGE;
        input.table = "height = 12 ± 1".into();
        input
            .table
            .push_str(&" ".repeat(TABLE_BYTES - input.table.len()));
        assert!(propose(&spec, &input).is_ok());
        input.table.push(' ');
        assert!(propose(&spec, &input).is_err());
        input.table = "pitch = 5".into();
        for page in [0, MAX_PAGE + 1] {
            input.page = page;
            assert!(propose(&spec, &input).is_err());
        }
    }

    #[test]
    fn legacy_pipe_rows_reopen_but_cannot_attest_to_other_measurements() {
        let (spec, mut input) = radial();
        let mut mapped = propose(&spec, &input).unwrap().spec;
        let Housing::RadialCan(c) = &mut mapped.physical.as_mut().unwrap().housing else {
            unreachable!()
        };
        let source = c.height.source.as_mut().unwrap();
        source.drawing = "C · height=|12| mm".into();
        source.confirmed = true;
        let reopened: Spec = serde_json::from_slice(&serde_json::to_vec(&mapped).unwrap()).unwrap();
        assert!(reopened.validate().is_ok());
        input.table = "pitch=5".into();
        assert!(propose(&reopened, &input).is_ok());
        for (drawing, nominal) in [
            ("C · height=|12| mm", 14000),
            ("C · pitch=12 mm", 12000),
            ("C · pitch=12 mm", 14000),
        ] {
            let mut stale = reopened.clone();
            let Housing::RadialCan(c) = &mut stale.physical.as_mut().unwrap().housing else {
                unreachable!()
            };
            c.height.source.as_mut().unwrap().drawing = drawing.into();
            c.height.nominal_um = Some(nominal);
            assert!(propose(&stale, &input).is_err());
            let remap = Evidence {
                table: "height=14".into(),
                ..input.clone()
            };
            assert!(propose(&stale, &remap).is_ok());
        }
    }

    #[test]
    fn retained_sources_and_stale_rows() {
        let (spec, mut input) = radial();
        for (unit, values) in [
            ("in", "0.45 0.475 0.500001"),
            ("mil", "400.1 401 401.1"),
            ("µm", "12000 ± 50"),
            ("um", "12000"),
            ("mm", "- | 12 | 13"),
        ] {
            input.table = format!("height = {values}");
            input.unit = unit.into();
            let mut mapped = propose(&spec, &input).unwrap().spec;
            let Housing::RadialCan(c) = &mut mapped.physical.as_mut().unwrap().housing else {
                unreachable!()
            };
            c.height.nominal_um = Some(c.height.nominal_um.unwrap() + 1);
            assert!(
                mapped
                    .validate()
                    .err()
                    .unwrap()
                    .to_string()
                    .contains("Remap")
            );
            assert!(propose(&mapped, &input).is_ok());
        }
        input.table = "height = 12 ± 1\npitch = 5".into();
        let mut draft = propose(&spec, &input).unwrap().spec;
        draft.ratings.reviewed = true;
        draft.ratings.mpn = "old".into();
        draft.ratings.manufacturer = "fixture".into();
        input.revision = "C".into();
        let remapped = propose(&draft, &input).unwrap().spec;
        assert!(!remapped.ratings.reviewed && remapped.ratings.mpn.is_empty());
        input.table = "height = 12".into();
        let mapped = propose(&draft, &input).unwrap().spec;
        let Housing::RadialCan(c) = &mapped.physical.unwrap().housing else {
            unreachable!()
        };
        assert_eq!((c.height.min_um, c.height.max_um), (None, None));
        assert_eq!(c.pitch.source.as_ref().unwrap().revision, "B");
        assert_eq!(c.height.source.as_ref().unwrap().revision, "C");
        assert!(!c.height.source.as_ref().unwrap().confirmed);
    }
}

//! Versioned spreadsheet templates derived from the single-package wizard.
use super::*;
use eda_model::{
    Footprint,
    physical::{Density, GeneratedBody, Recipe},
};
use serde_json::Value;
use std::collections::BTreeMap;

pub const LIMIT: usize = 256;
pub const MAX_BYTES: usize = 2_000_000;

fn presets() -> Vec<(&'static str, Recipe)> {
    let mut rows = Vec::new();
    for (family_key, names) in [
        ("electro", &["radial"][..]),
        ("r", &["axial", "chip"]),
        ("d", &["diode"]),
        ("film", &["film"]),
        ("terminal", &["terminal"]),
        ("555", &["dip", "soic"]),
        ("qfn", &["qfn"]),
    ] {
        let f = family(family_key).unwrap();
        rows.extend(names.iter().copied().zip(f.physical_presets()));
        if let Some(r) = physical::calculation_example(f) {
            rows.push((
                if family_key == "r" {
                    "chip_calc"
                } else {
                    "soic_calc"
                },
                r,
            ));
        }
    }
    rows
}

// Keep structural choices (including land method) fixed by the template.
// Expose every numeric measurement, even absent tolerance bounds.
fn fields(v: &Value, path: &str, columns: &mut BTreeMap<String, String>) {
    if let Some(obj) = v.as_object() {
        for (k, v) in obj {
            fields(v, &format!("{path}/{k}"), columns);
        }
    } else if !matches!(
        path,
        "/generator"
            | "/housing/family"
            | "/housing/kind"
            | "/lands/method"
            | "/calculation/override_size"
            | "/source/confirmed"
    ) && !path.ends_with("/source")
    {
        let key = path
            .trim_start_matches('/')
            .trim_start_matches("housing/")
            .trim_start_matches("dimensions/")
            .replace('/', ".");
        columns.insert(key, path.into());
    }
}
fn columns(v: &Value) -> BTreeMap<String, String> {
    let mut c = BTreeMap::new();
    fields(v, "", &mut c);
    c
}
pub fn templates() -> BTreeMap<String, String> {
    presets()
        .into_iter()
        .map(|(key, r)| {
            let v = serde_json::to_value(r).unwrap();
            let c = columns(&v);
            let mut w = csv::Writer::from_writer(vec![]);
            w.write_record(
                ["package_v1", "designation", "revision", "below_face_um"]
                    .into_iter()
                    .chain(
                        c.keys()
                            .map(String::as_str)
                            .filter(|k| !matches!(*k, "designation" | "revision")),
                    ),
            )
            .unwrap();
            let mut row = vec![
                key.to_string(),
                v["designation"].as_str().unwrap().into(),
                v["revision"].as_str().unwrap().into(),
                String::new(),
            ];
            for (name, path) in c {
                if matches!(name.as_str(), "designation" | "revision") {
                    continue;
                }
                row.push(match v.pointer(&path).unwrap() {
                    Value::Null => String::new(),
                    Value::String(_) if name == "calculation.density" => "all".into(),
                    Value::String(s) => s.clone(),
                    value => value.to_string(),
                });
            }
            w.write_record(row).unwrap();
            (
                key.into(),
                String::from_utf8(w.into_inner().unwrap()).unwrap(),
            )
        })
        .collect()
}

fn parse(
    base: &Value,
    c: &BTreeMap<String, String>,
    headers: &csv::StringRecord,
    row: &csv::StringRecord,
) -> Result<Vec<Recipe>> {
    ensure!(
        headers.len() == row.len(),
        "Expected {} columns, found {}",
        headers.len(),
        row.len()
    );
    let mut value = base.clone();
    let mut body = None;
    let mut all = false;
    for (name, cell) in headers.iter().zip(row.iter()) {
        match name {
            "package_v1" => continue,
            "below_face_um" => {
                if !cell.is_empty() {
                    body = Some(GeneratedBody {
                        below_face_um: cell.parse().context("Check below_face_um")?,
                    })
                }
                continue;
            }
            _ => (),
        }
        let target = value.pointer_mut(&c[name]).unwrap();
        *target = match &*target {
            Value::String(_) if name == "calculation.density" && cell == "all" => {
                all = true;
                Value::String("nominal".into())
            }
            Value::String(_) => Value::String(cell.into()),
            Value::Bool(_) => Value::Bool(
                cell.parse()
                    .with_context(|| format!("{name} must be true or false"))?,
            ),
            _ if cell.is_empty() => Value::Null,
            _ => Value::from(
                cell.parse::<u32>()
                    .with_context(|| format!("Check {name} (unsigned integer)"))?,
            ),
        };
    }
    let mut recipe: Recipe = serde_json::from_value(value)?;
    recipe.body = body;
    if !all {
        return Ok(vec![recipe]);
    }
    Ok([Density::Most, Density::Nominal, Density::Least]
        .into_iter()
        .map(|d| {
            let mut r = recipe.clone();
            r.calculation.as_mut().unwrap().density = d;
            r
        })
        .collect())
}

#[derive(Serialize)]
pub struct Row {
    pub table: usize,
    pub row: usize,
    pub status: &'static str,
    pub message: String,
    pub id: Option<Id>,
}
#[derive(Default, Serialize)]
pub struct Preview {
    pub rows: Vec<Row>,
    pub created: usize,
    pub errors: usize,
    #[serde(skip)]
    pub footprints: Vec<Footprint>,
}
impl Preview {
    fn check(&mut self, state: &ProjectState, fp: Footprint) -> Result<&'static str> {
        for old in state.footprints.footprints.iter().chain(&self.footprints) {
            if old.id == fp.id {
                let mut expected = fp.clone();
                expected.details.step.clone_from(&old.details.step);
                expected
                    .details
                    .step_before_override
                    .clone_from(&old.details.step_before_override);
                ensure!(
                    old == &expected,
                    "{} has local edits. Change revision",
                    fp.name
                );
                return Ok(if old.details.step.is_some() {
                    "linked STEP"
                } else {
                    "reuse"
                });
            }
            ensure!(
                !old.name.eq_ignore_ascii_case(&fp.name),
                "{} already names another footprint. Change designation or revision",
                fp.name
            );
        }
        self.footprints.push(fp);
        self.created += 1;
        Ok("create")
    }
    fn error(&mut self, table: usize, row: usize, message: String) {
        self.errors += 1;
        self.rows.push(Row {
            table,
            row,
            status: "error",
            message,
            id: None,
        });
    }
}
pub fn preview(state: &ProjectState, tables: &[String]) -> Result<Preview> {
    ensure!(
        !tables.is_empty()
            && tables.len() <= LIMIT
            && tables.iter().map(String::len).sum::<usize>() <= MAX_BYTES,
        "Supply 1–256 CSV tables, maximum 2 MB total"
    );
    let mut plan = Preview::default();
    let choices = presets();
    for (i, text) in tables.iter().enumerate() {
        let table = i + 1;
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .flexible(true)
            .from_reader(text.as_bytes());
        let h = reader.headers()?.clone();
        let package = h.iter().position(|s| s == "package_v1");
        let mut bad_header = false;
        let mut seen = false;
        let mut kind = None;
        for (j, record) in reader.records().enumerate() {
            seen = true;
            let row = j + 2;
            if bad_header {
                plan.error(table, row, "Correct the header first".into());
                check_limit(&plan)?;
                continue;
            }
            let parsed = (|| -> Result<Vec<Recipe>> {
                let record = record?;
                bad_header = true;
                let index = package.context("Missing package_v1 header")?;
                bad_header = false;
                let key = record.get(index).context("Missing package type")?;
                ensure!(
                    *kind.get_or_insert_with(|| key.to_string()) == key,
                    "Use one package type per CSV"
                );
                let base = serde_json::to_value(
                    &choices
                        .iter()
                        .find(|(k, _)| *k == key)
                        .context("Unknown package_v1 template")?
                        .1,
                )?;
                let c = columns(&base);
                let mut expected = c
                    .keys()
                    .map(String::as_str)
                    .chain(["package_v1", "below_face_um"])
                    .collect::<std::collections::BTreeSet<_>>();
                bad_header = true;
                for name in &h {
                    ensure!(expected.remove(name), "Unknown or repeated column {name}");
                }
                ensure!(expected.is_empty(), "Missing columns {expected:?}");
                bad_header = false;
                parse(&base, &c, &h, &record)
            })();
            match parsed {
                Err(e) => {
                    plan.error(table, if bad_header { 1 } else { row }, e.to_string());
                }
                Ok(recipes) => {
                    for recipe in recipes {
                        match physical::generate(&recipe).and_then(|fp| {
                            let id = fp.id;
                            let message = format!("{} · {} pads", fp.name, fp.pads.len());
                            let status = plan.check(state, fp)?;
                            Ok(Row {
                                table,
                                row,
                                status,
                                message,
                                id: Some(id),
                            })
                        }) {
                            Ok(r) => plan.rows.push(r),
                            Err(e) => plan.error(
                                table,
                                row,
                                match recipe.calculation {
                                    Some(calc) => format!("{:?} · {e}", calc.density),
                                    None => e.to_string(),
                                },
                            ),
                        }
                    }
                }
            }
            check_limit(&plan)?;
        }
        if !seen {
            plan.error(table, 1, "No data rows".into());
        }
        check_limit(&plan)?;
    }
    Ok(plan)
}

fn check_limit(plan: &Preview) -> Result<()> {
    ensure!(
        plan.rows.len() <= LIMIT,
        "Limit batch to 256 outputs including densities"
    );
    Ok(())
}

pub(crate) fn apply_batch(
    state: &mut ProjectState,
    tables: &[String],
) -> Result<ApplyEffects, EngineError> {
    let plan = preview(state, tables).map_err(|e| EngineError::LibraryImport(e.to_string()))?;
    if let Some(r) = plan.rows.iter().find(|r| r.status == "error") {
        return Err(EngineError::LibraryImport(format!(
            "CSV {} row {}: {}",
            r.table, r.row, r.message
        )));
    }
    if plan.created == 0 {
        return Err(EngineError::LibraryImport(
            "All footprints already exist".into(),
        ));
    }
    let mut effects = ApplyEffects::default();
    effects.1.push(state.footprints.id);
    for fp in plan.footprints {
        effects.0.push(fp.id);
        effects.0.extend(fp.pads.iter().map(|p| p.id));
        effects.0.extend(fp.legend.iter().map(|l| l.id));
        state.footprints.footprints.push(fp);
    }
    Ok(effects)
}

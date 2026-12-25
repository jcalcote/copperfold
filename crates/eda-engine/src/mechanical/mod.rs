//! Shared mechanical geometry, expressed in mm. The top face is at z=0.
mod board;
mod exchange;
pub mod measure;
pub use exchange::{STEP_LIMITS, save_new};
mod package;
mod sheet;
use crate::library::authoring::{length, mesh};
use anyhow::{Context, Result, ensure};
use eda_model::{BoardComponent, Id, ProjectState, schematic::StepModel};
pub use package::package_model;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path, sync::Arc};
pub type V = [f64; 3];
pub type Tri = [V; 3];
pub type Bounds = [V; 2];
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Placement {
    pub offset: V,
    pub rotation: V,
    pub scale: V,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            offset: [0.; 3],
            rotation: [0.; 3],
            scale: [1.; 3],
        }
    }
}
impl Placement {
    pub fn parse(s: &str) -> Result<Self> {
        let mut p = Self::default();
        if s.trim_start().starts_with('{') {
            p = serde_json::from_str(s)?
        } else {
            let mut rest = s.trim();
            while !rest.is_empty() {
                let (key, xyz) = rest.split_once("(xyz ").context("Invalid STEP placement")?;
                let (values, tail) = xyz.split_once("))").context("Incomplete STEP placement")?;
                let v: V = values
                    .split_whitespace()
                    .map(str::parse)
                    .collect::<Result<Vec<f64>, _>>()?
                    .try_into()
                    .ok()
                    .context("Expected XYZ")?;
                match key.trim() {
                    "(at" => p.offset = v.map(|x| x * 25.4),
                    "(offset" => p.offset = v,
                    "(rotate" => p.rotation = v.map(|x| -x),
                    "(scale" => p.scale = v,
                    _ => anyhow::bail!("Unknown STEP transform"),
                }
                rest = tail.trim();
            }
        }
        ensure!(
            p.offset
                .iter()
                .chain(&p.rotation)
                .all(|v| v.is_finite() && v.abs() <= 1e6)
                && p.scale.iter().all(|v| *v > 0. && *v <= 1000.),
            "Invalid STEP transform"
        );
        Ok(p)
    }
    pub fn apply(self, mut v: V) -> V {
        for (x, k) in v.iter_mut().zip(self.scale) {
            *x *= k
        }
        for (i, angle) in self.rotation.into_iter().enumerate() {
            let a = (i + 1) % 3;
            let b = (i + 2) % 3;
            let (s, c) = angle.to_radians().sin_cos();
            (v[a], v[b]) = (v[a] * c - v[b] * s, v[b] * c + v[a] * s)
        }
        std::array::from_fn(|i| v[i] + self.offset[i])
    }
    pub fn mounted(self, c: &BoardComponent, t: f64, v: V) -> V {
        let [mut x, y, mut z] = self.apply(v);
        if c.bottom {
            x = -x;
            z = -t - z
        }
        let (s, k) = f64::from(c.rotation).to_radians().sin_cos();
        [
            length(c.position.x) + k * x - s * y,
            length(c.position.y) + s * x + k * y,
            z,
        ]
    }
}
pub fn read(path: &Path) -> Result<StepModel> {
    let name = path
        .file_name()
        .context("Missing filename")?
        .to_string_lossy()
        .into_owned();
    ensure!(
        matches!(
            path.extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "stp" | "step"
        ),
        "Select STEP or STP"
    );
    ensure!(
        path.metadata()?.len() <= 16 * 1024 * 1024,
        "STEP exceeds 16 MiB"
    );
    Ok(StepModel {
        additional_placements: vec![],
        name,
        contents: std::fs::read_to_string(path)?,
        placement: String::new(),
    })
}
#[derive(Clone, Default)]
pub struct Model {
    pub solids: Vec<Vec<Tri>>,
    sheets: Vec<Vec<Tri>>,
    pub surface_faces: usize,
}
impl Model {
    pub fn meshes(&self) -> impl Iterator<Item = &Vec<Tri>> {
        self.solids.iter().chain(&self.sheets)
    }
    pub fn preview_only(&self) -> bool {
        !self.sheets.is_empty()
    }
}
pub(crate) const MAX_PLACEMENTS: usize = 64;
fn placements(m: &StepModel) -> Result<Vec<Placement>> {
    ensure!(
        m.additional_placements.len() < MAX_PLACEMENTS,
        "Too many STEP placements"
    );
    std::iter::once(&m.placement)
        .chain(&m.additional_placements)
        .map(|p| Placement::parse(p))
        .collect()
}
pub fn decode(m: &StepModel) -> Result<Arc<Model>> {
    let count = placements(m)?.len();
    let model = decode_asset(m)?;
    ensure!(
        model.meshes().map(Vec::len).sum::<usize>() <= 500000 / count,
        "Repeated STEP bodies exceed mesh limit"
    );
    Ok(model)
}
fn decode_asset(m: &StepModel) -> Result<Arc<Model>> {
    ensure!(m.contents.len() <= 16 * 1024 * 1024, "STEP exceeds 16 MiB");
    use sha2::{Digest, Sha256};
    type Cache = Vec<([u8; 32], Arc<Model>)>;
    static CACHE: std::sync::Mutex<Cache> = std::sync::Mutex::new(Vec::new());
    let key = Sha256::digest(m.contents.as_bytes()).into();
    if let Some((_, hit)) = CACHE.lock().unwrap().iter().find(|(k, _)| k == &key) {
        return Ok(hit.clone());
    }
    let model = Arc::new(match sheet::preview(m.contents.as_bytes())? {
        Some(sheet) => sheet,
        None => solid_model(m)?,
    });
    let mut cache = CACHE.lock().unwrap();
    cache.push((key, model.clone()));
    while cache.len() > 32
        || cache
            .iter()
            .flat_map(|(_, m)| m.meshes())
            .map(Vec::len)
            .sum::<usize>()
            > 500000
    {
        cache.remove(0);
    }
    Ok(model)
}
fn solid_model(m: &StepModel) -> Result<Model> {
    let parse = |linear_deflection, angular_deflection| {
        stepmesh::read_step(
            m.contents.as_bytes(),
            &stepmesh::Options {
                linear_deflection,
                angular_deflection,
                max_triangles: Some(200000),
            },
        )
    };
    let parsed = match parse(0.04, 0.5) {
        Err(stepmesh::Error::NotWatertight { .. }) => parse(0.01, 0.2)?,
        r => r?,
    };
    ensure!(
        !parsed.solids.is_empty()
            && parsed.solids.iter().all(|s| !s.triangles.is_empty()
                && s.positions
                    .iter()
                    .flatten()
                    .all(|x| x.is_finite() && x.abs() < 1e6)),
        "Missing or invalid STEP solid"
    );
    Ok(Model {
        solids: parsed
            .solids
            .into_iter()
            .map(|s| {
                s.triangles
                    .into_iter()
                    .map(|t| t.map(|i| s.positions[i as usize]))
                    .collect()
            })
            .collect(),
        ..Default::default()
    })
}
pub(crate) fn possible_conflict(a: Bounds, b: Bounds, gap: f64) -> bool {
    let d: V = std::array::from_fn(|i| (a[0][i] - b[1][i]).max(b[0][i] - a[1][i]));
    d.iter().all(|x| *x < -1e-7)
        || d.iter().map(|x| x.max(0.).powi(2)).sum::<f64>().sqrt() + 1e-9 < gap
}

pub fn bounds(points: impl Iterator<Item = V>) -> Bounds {
    points.fold([[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]], |mut b, v| {
        for (i, x) in v.into_iter().enumerate() {
            b[0][i] = b[0][i].min(x);
            b[1][i] = b[1][i].max(x)
        }
        b
    })
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Layer {
    Board,
    Copper,
    Mask,
    Silk,
    Body,
}
pub struct Surface {
    pub layer: Layer,
    pub owner: Option<Id>,
    pub triangles: Vec<Tri>,
}
#[derive(Serialize)]
pub struct Part {
    pub id: Id,
    pub footprint: Id,
    pub name: String,
    pub package: String,
    pub model: String,
    pub fitted: bool,
    pub bounds: Option<Bounds>,
    pub occurrences: Vec<Bounds>,
    pub preview_only: bool,
    pub surface_faces: usize,
}
pub struct Scene {
    contours: Vec<board::Area>,
    pub variant: Option<Id>,
    pub surfaces: Vec<Surface>,
    pub parts: Vec<Part>,
    pub issues: Vec<String>,
    pub rules: V,
    pub bounds: Bounds,
}
pub fn rules(s: &ProjectState) -> V {
    [
        ("ThicknessUm", 1600.),
        ("HeightUm", 0.),
        ("ClearanceUm", 0.),
    ]
    .map(|(key, d)| {
        if key == "ThicknessUm" && !s.pcb.board.stack.is_empty() {
            return s
                .pcb
                .board
                .stack
                .iter()
                .map(|r| f64::from(r.copper_um + r.dielectric_um))
                .sum::<f64>()
                / 1000.;
        }
        s.manifest
            .extensions
            .get("extension.mechanical")
            .and_then(|v| v.get(key))
            .and_then(|v| v.parse::<u32>().ok())
            .map(f64::from)
            .unwrap_or(d)
            / 1000.
    })
}
pub fn linked(s: &ProjectState, fp: Id) -> Option<&StepModel> {
    s.footprints
        .footprints
        .iter()
        .find(|f| f.id == fp)?
        .details
        .step
        .as_ref()
        .or_else(|| {
            s.symbols
                .symbols
                .iter()
                .filter_map(|s| s.import.as_ref())
                .filter(|o| o.footprint_id == fp)
                .find_map(|o| o.step_model.as_ref())
        })
}
pub(crate) fn footprint_model(
    s: &ProjectState,
    fp: &eda_model::Footprint,
) -> Result<(String, Arc<Model>, Vec<Placement>)> {
    if let Some(m) = linked(s, fp.id) {
        return Ok((m.name.clone(), decode(m)?, placements(m)?));
    }
    if let Some(p) = &fp.details.physical {
        if p.recipe.body.is_some() {
            return Ok((
                "Generated package".into(),
                Arc::new(package_model(p)?),
                vec![Placement::default()],
            ));
        }
        return Ok((
            "Package envelope".into(),
            Arc::new(Model {
                solids: vec![mesh(&p.envelope)],
                ..Default::default()
            }),
            vec![Placement::default()],
        ));
    }
    let bodies = &s
        .symbols
        .symbols
        .iter()
        .filter_map(|s| s.import.as_ref())
        .find(|o| o.footprint_id == fp.id && !o.bodies.is_empty())
        .context("No 3D body")?
        .bodies;
    Ok((
        "Custom".into(),
        Arc::new(Model {
            solids: bodies.iter().map(mesh).collect(),
            ..Default::default()
        }),
        vec![Placement::default()],
    ))
}
impl Scene {
    pub fn build(s: &ProjectState, variant: Option<Id>) -> Result<Self> {
        s.manifest
            .require(&[eda_model::DocumentKind::Pcb])
            .map_err(anyhow::Error::msg)?;
        let rules = rules(s);
        let [thick, height, gap] = rules;
        ensure!((0.01..=50.).contains(&thick), "Invalid board thickness");
        let variant_id = variant;
        let variant = variant
            .map(|id| s.manifest.variants.get(&id).context("Unknown variant"))
            .transpose()?;
        let (mut surfaces, contours) = board::build(s, thick)?;
        let bounds_board = bounds(
            surfaces
                .iter()
                .filter(|s| s.layer == Layer::Board)
                .flat_map(|s| s.triangles.iter().flatten().copied()),
        );
        ensure!(
            bounds_board.iter().flatten().all(|x| x.is_finite()),
            "Empty board solid"
        );
        let mut parts = Vec::new();
        let mut issues = Vec::new();
        let mut models = HashMap::new();
        for c in &s.pcb.components {
            let fp = s
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == c.footprint_id)
                .context("Missing footprint")?;
            let fitted = crate::variants::effective(variant, c.source_component_id, "").0;
            let mut part = Part {
                id: c.id,
                footprint: fp.id,
                name: c.designator.clone(),
                package: fp.name.clone(),
                model: String::new(),
                fitted,
                bounds: None,
                occurrences: vec![],
                preview_only: false,
                surface_faces: 0,
            };
            if fitted
                && let Some(alt) = variant
                    .and_then(|v| v.parts.get(&c.source_component_id))
                    .and_then(|p| p.alternate.as_ref())
            {
                part.model = format!("Alternate {} · geometry unavailable", alt.mpn);
            } else if fitted {
                let result = models
                    .entry(fp.id)
                    .or_insert_with(|| footprint_model(s, fp));
                match result {
                    Err(e) => part.model = e.to_string(),
                    Ok((name, model, placements)) => {
                        part.model = name.clone();
                        part.preview_only = model.preview_only();
                        part.surface_faces = model.surface_faces;
                        let start = surfaces.len();
                        for p in placements {
                            let first = surfaces.len();
                            for solid in model.meshes() {
                                surfaces.push(Surface {
                                    layer: Layer::Body,
                                    owner: Some(c.id),
                                    triangles: solid
                                        .iter()
                                        .map(|tri| tri.map(|v| p.mounted(c, thick, v)))
                                        .collect(),
                                });
                            }
                            part.occurrences.push(bounds(
                                surfaces[first..]
                                    .iter()
                                    .flat_map(|s| s.triangles.iter().flatten().copied()),
                            ));
                        }
                        let b = bounds(
                            surfaces[start..]
                                .iter()
                                .flat_map(|s| s.triangles.iter().flatten().copied()),
                        );
                        part.bounds = Some(b);
                        let h = if c.bottom { -thick - b[0][2] } else { b[1][2] };
                        if height > 0. && h > height + 1e-9 {
                            issues.push(format!("{} height {h:.3} > {height:.3} mm", part.name))
                        }
                        for other in &parts {
                            let other: &Part = other;
                            if other.occurrences.iter().any(|&a| {
                                part.occurrences
                                    .iter()
                                    .any(|&b| possible_conflict(a, b, gap))
                            }) {
                                issues.push(format!(
                                    "{} / {} possible clearance conflict",
                                    other.name, part.name
                                ));
                            }
                        }
                    }
                }
            }
            parts.push(part)
        }
        Ok(Self {
            contours,
            variant: variant_id,
            parts,
            surfaces,
            rules,
            bounds: bounds_board,
            issues,
        })
    }
    pub fn visible_bounds(&self) -> Bounds {
        bounds(
            self.bounds
                .into_iter()
                .chain(self.parts.iter().filter_map(|p| p.bounds).flatten()),
        )
    }
    pub fn previews(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|p| p.preview_only)
    }
    pub fn export_summary(&self, faceted: usize) -> String {
        let mut message = format!("{} missing · {faceted} faceted components", self.missing());
        if self.previews().next().is_some() {
            let omitted = self
                .previews()
                .map(|p| format!("{} ×{}", p.name, p.occurrences.len()))
                .collect::<Vec<_>>();
            message.push_str(&format!(
                " · Omitted {} preview-only {} (surface without solid) · {}",
                omitted.len(),
                if omitted.len() == 1 {
                    "component"
                } else {
                    "components"
                },
                omitted.join(", ")
            ));
        }
        message
    }
    pub fn report(&self) -> serde_json::Value {
        let mut missing = std::collections::BTreeMap::new();
        for p in self.parts.iter().filter(|p| p.fitted && p.bounds.is_none()) {
            missing
                .entry(&p.package)
                .or_insert_with(Vec::new)
                .push(&p.name);
        }
        serde_json::json!({
            "variant_id":self.variant,
            "fitted":self.parts.iter().filter(|p|p.fitted).count(),
            "modeled":self.parts.iter().filter(|p|p.bounds.is_some()).count(),
            "preview_only":self.previews().count(),
            "preview_only_occurrences":self.previews().map(|p|p.occurrences.len()).sum::<usize>(),
            "solid_components":self.parts.iter().filter(|p|p.bounds.is_some() && !p.preview_only).count(),
            "body_occurrences":self.parts.iter().map(|p|p.occurrences.len()).sum::<usize>(),
            "solid_coverage_complete":self.missing()==0 && self.previews().next().is_none(),
            "screening":"Bounding boxes only. Missing models unchecked. Preview-only surfaces have no solid coverage and are omitted from STEP export.",
            "visible_mm":self.visible_bounds(),
            "rules_mm":{"thickness":self.rules[0],"height":self.rules[1],"clearance":self.rules[2]},
            "board_mm":self.bounds,"components":self.parts,"missing":self.missing(),
            "missing_by_package":missing,"possible_conflicts":self.issues
        })
    }
    pub fn missing(&self) -> usize {
        self.parts
            .iter()
            .filter(|p| p.fitted && p.bounds.is_none())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagonal_gap_equality_and_zero_clearance_overlap() {
        let a = [[0.; 3], [1.; 3]];
        let b = [[1.3, 1.4, 0.], [2.; 3]];
        assert!(!possible_conflict(a, b, 0.5));
        assert!(possible_conflict(a, b, 0.501));
        assert!(possible_conflict(a, a, 0.));
        assert!(!possible_conflict(a, [[1.; 3], [2.; 3]], 0.));
    }
}

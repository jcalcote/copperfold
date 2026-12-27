//! Shared mechanical geometry, expressed in mm. The top face is at z=0.
mod board;
mod clearance;
mod free;
pub use clearance::Check;
pub(crate) use free::edit;
pub use free::{free_body, free_model, free_transform};
mod exchange;
pub mod measure;
pub use exchange::{STEP_LIMITS, save_new};
mod oriented;
mod package;
mod sheet;
mod subdivision;
mod vrml;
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
pub(crate) const STEP_BYTES: usize = 32 * 1024 * 1024;
// A legacy STEP literal may contain vendor bytes in an unspecified code page.
// Keep them exactly. A NUL is never legal at the start of a Part 21 record.
const RAW_STEP: &str = "\0cf-step-base64:";
pub(crate) fn step_text(bytes: Vec<u8>) -> Result<String> {
    use base64::Engine;
    if bytes.starts_with(&[0]) {
        // Quarantine malformed source bytes, including a forged wrapper
        // prefix, without ever interpreting them as a native encoding.
        return Ok(format!(
            "{RAW_STEP}{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ));
    }
    Ok(String::from_utf8(bytes).unwrap_or_else(|e| {
        format!(
            "{RAW_STEP}{}",
            base64::engine::general_purpose::STANDARD.encode(e.as_bytes())
        )
    }))
}
pub fn step_bytes(contents: &str) -> Result<std::borrow::Cow<'_, [u8]>> {
    use base64::Engine;
    if let Some(encoded) = contents.strip_prefix(RAW_STEP) {
        ensure!(
            encoded.len() <= STEP_BYTES.div_ceil(3) * 4,
            "STEP exceeds 32 MiB"
        );
        Ok(base64::engine::general_purpose::STANDARD
            .decode(encoded)?
            .into())
    } else {
        Ok(contents.as_bytes().into())
    }
}
pub fn read(path: &Path) -> Result<StepModel> {
    read_source(path, false)
}
pub(crate) fn read_source(path: &Path, kicad: bool) -> Result<StepModel> {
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
        ) || (kicad && name.to_ascii_lowercase().ends_with(".wrl")),
        "Select STEP or STP"
    );
    ensure!(
        path.metadata()?.len() <= STEP_BYTES as u64,
        "STEP exceeds 32 MiB"
    );
    use std::io::Read;
    let mut contents = Vec::new();
    std::fs::File::open(path)?
        .take(STEP_BYTES as u64 + 1)
        .read_to_end(&mut contents)?;
    ensure!(contents.len() <= STEP_BYTES, "STEP exceeds 32 MiB");
    if kicad {
        crate::kicad_project::batch::observe(path, &contents)
    }
    Ok(StepModel {
        bindings: vec![],
        assets: vec![],
        missing: false,
        additional_placements: vec![],
        name,
        contents: step_text(contents)?,
        placement: String::new(),
    })
}
#[derive(Clone, Default)]
pub struct Model {
    pub solids: Vec<Vec<Tri>>,
    // Each indexed STEP solid retains its original topological identity.
    // Separate vertices can coincide, even before placement or rounding.
    indices: Vec<Vec<[u32; 3]>>,
    sheets: Vec<Vec<Tri>>,
    styles: Vec<([u8; 3], f64)>,
    notes: Vec<String>,
    pub approximate_faces: usize,
    pub surface_faces: usize,
}
impl Model {
    pub fn meshes(&self) -> impl Iterator<Item = &Vec<Tri>> {
        self.solids.iter().chain(&self.sheets)
    }
    pub fn style(&self, index: usize) -> (Option<[u8; 3]>, f64) {
        self.styles
            .get(index)
            .map_or((None, 1.), |&(rgb, alpha)| (Some(rgb), alpha))
    }
    fn note(&self) -> Option<String> {
        if self.approximate_faces > 0 {
            Some(format!(
                "{} off-surface cone faces approximated from boundary samples. Measurements approximate. No solid clearance or exchange.",
                self.approximate_faces
            ))
        } else if self.notes.is_empty() {
            None
        } else {
            Some(self.notes.join(", "))
        }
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

#[derive(Clone, Serialize)]
pub struct Body {
    pub number: usize,
    pub asset: usize,
    pub name: String,
    pub placement: Placement,
    pub hidden: bool,
    pub opacity: f64,
    pub missing: bool,
    pub error: Option<String>,
    pub sha256: Option<String>,
    pub note: Option<String>,
    pub preview_only: bool,
    pub surface_faces: usize,
    pub bounds: Option<Bounds>,
    pub disposition: &'static str,
    pub source_status: &'static str,
    #[serde(skip)]
    pub(crate) open_shell: bool,
    #[serde(skip)]
    pub model: Option<Arc<Model>>,
}

impl Body {
    pub fn solid(&self) -> bool {
        !self.hidden && self.model.is_some() && !self.preview_only
    }
}

/// Validate and decode each unique asset once, charging geometry per placement
/// even when hidden. Unavailable geometry is a local diagnostic, never a reason
/// to fabricate a fallback or drop a valid sibling.
pub fn step_bodies(m: &StepModel) -> Result<Vec<Body>> {
    let placements = placements(m)?;
    ensure!(
        (m.bindings.is_empty() || m.bindings.len() == m.count()) && m.assets.len() < m.count(),
        "Invalid STEP collection"
    );
    let mut bytes = 0;
    let mut triangles = 0;
    let mut decoded = HashMap::new();
    let mut bodies = Vec::new();
    for (index, placement) in placements.into_iter().enumerate() {
        let binding = m.binding(index);
        let asset = binding.asset;
        let (name, data) = m.asset(asset).context("Invalid STEP attachment")?;
        let opacity = binding.opacity.parse::<f64>()?;
        ensure!((0.0..=1.0).contains(&opacity), "Invalid STEP opacity");
        let wrl = name.to_ascii_lowercase().ends_with(".wrl");
        let (digest, result) = match decoded.entry(asset) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let raw = data.map(step_bytes).transpose()?;
                bytes += raw.as_deref().map_or(0, <[u8]>::len);
                ensure!(bytes <= STEP_BYTES, "STEP collection exceeds 32 MiB");
                use sha2::{Digest, Sha256};
                let key = raw.as_deref().map(Sha256::digest);
                entry.insert((
                    key.map(|key| format!("{key:x}")),
                    raw.as_deref()
                        .zip(key)
                        .map(|(bytes, k)| decode_asset(bytes, (k.into(), wrl)))
                        .transpose(),
                ))
            }
        };
        let model = result.as_ref().ok().cloned().flatten();
        let error = result.as_ref().err();
        if let Some(error) = error
            && (error.is::<sheet::ShellLimit>()
                || vrml::excessive(error)
                || matches!(
                    error.downcast_ref::<stepmesh::Error>(),
                    Some(stepmesh::Error::TriangleLimit { .. })
                ))
        {
            anyhow::bail!("{error}")
        }
        let preview_only = model.as_ref().is_some_and(|m| m.preview_only());
        if let Some(mesh) = &model {
            triangles += mesh.meshes().map(Vec::len).sum::<usize>();
            ensure!(
                triangles <= 500000,
                "Repeated STEP or VRML bodies exceed mesh limit"
            );
            check_geometry(mesh, name, |v| placement.apply(v))?;
        }
        let hidden = binding.hidden;
        let missing = data.is_none();
        let source_status = if missing && binding.denied {
            "location denied"
        } else if missing {
            "missing"
        } else if let Some(e) = error {
            if e.to_string().starts_with("Unsupported")
                || matches!(
                    e.downcast_ref::<stepmesh::Error>(),
                    Some(stepmesh::Error::Unsupported { .. })
                )
            {
                "unsupported"
            } else {
                "invalid"
            }
        } else if preview_only {
            if wrl {
                "VRML display mesh only"
            } else {
                "surface preview only"
            }
        } else {
            "solid"
        };
        bodies.push(Body {
            number: index + 1,
            asset,
            name: name.into(),
            placement,
            hidden,
            opacity,
            missing,
            open_shell: matches!(
                error.and_then(|e| e.downcast_ref::<stepmesh::Error>()),
                Some(stepmesh::Error::OpenShell { .. })
            ),
            error: error.map(ToString::to_string),
            sha256: digest.clone(),
            note: model.as_ref().and_then(|m| m.note()),
            preview_only,
            surface_faces: model.as_ref().map_or(0, |m| m.surface_faces),
            bounds: None,
            source_status,
            disposition: if hidden { "hidden" } else { source_status },
            model,
        });
    }
    ensure!(
        decoded.len() == m.assets.len() + 1,
        "Unreferenced STEP attachment"
    );
    Ok(bodies)
}

pub fn validate_edit(m: &StepModel) -> Result<()> {
    validate_replacement(m, None)
}

pub(crate) fn validate_replacement(m: &StepModel, previous: Option<&StepModel>) -> Result<()> {
    for body in step_bodies(m)? {
        if let Some(error) = body.error {
            // An unrelated unsupported attachment imported with the
            // footprint must not prevent repair of a different occurrence.
            if previous.is_some_and(|old| {
                body.number <= old.count()
                    && old.asset(old.binding(body.number - 1).asset) == m.asset(body.asset)
            }) {
                continue;
            }
            anyhow::bail!("Body #{} · {} · {error}", body.number, body.name)
        }
    }
    Ok(())
}
pub fn decode(m: &StepModel) -> Result<Arc<Model>> {
    let bodies = step_bodies(m)?;
    ensure!(m.assets.is_empty(), "Choose a STEP occurrence");
    bodies[0].model.clone().with_context(|| {
        bodies[0]
            .error
            .clone()
            .unwrap_or_else(|| "Missing STEP".into())
    })
}

fn decode_asset(contents: &[u8], key: ([u8; 32], bool)) -> Result<Arc<Model>> {
    type Cache = Vec<(([u8; 32], bool), Arc<Model>)>;
    static CACHE: std::sync::Mutex<Cache> = std::sync::Mutex::new(Vec::new());

    if let Some((_, hit)) = CACHE.lock().unwrap().iter().find(|(k, _)| k == &key) {
        return Ok(hit.clone());
    }
    let model = Arc::new(if key.1 {
        vrml::preview(contents)?
    } else {
        match sheet::preview(contents)? {
            Some(sheet) => sheet,
            None => solid_model(contents)?,
        }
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
fn solid_model(contents: &[u8]) -> Result<Model> {
    let parse = |linear_deflection, angular_deflection| {
        stepmesh::read_step(
            contents,
            &stepmesh::Options {
                linear_deflection,
                angular_deflection,
                max_triangles: Some(200000),
            },
        )
    };
    let mut parsed = match parse(0.04, 0.5) {
        Err(stepmesh::Error::NotWatertight { .. }) => match parse(0.01, 0.2) {
            Err(stepmesh::Error::NotWatertight { .. }) => return oriented::recover(contents),
            r => r?,
        },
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
    for solid in &mut parsed.solids {
        subdivision::resolve(solid)?;
    }
    let mut model = Model::default();
    for solid in parsed.solids {
        model.solids.push(
            solid
                .triangles
                .iter()
                .map(|t| t.map(|i| solid.positions[i as usize]))
                .collect(),
        );
        model.indices.push(solid.triangles);
    }
    Ok(model)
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
    pub color: Option<[u8; 3]>,
    pub occurrence: usize,
    pub opacity: f64,
    pub layer: Layer,
    pub owner: Option<Id>,
    pub triangles: Vec<Tri>,
}
#[derive(Serialize)]
pub struct Mount {
    pub bottom: bool,
    pub mirror: [bool; 2],
    pub standoff_mm: f64,
    pub locked: bool,
    pub origin_mm: [f64; 2],
}
#[derive(Serialize)]
pub struct Part {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mount: Option<Mount>,
    pub free: bool,
    pub bodies: Vec<Body>,
    pub attachments: usize,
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
impl Part {
    /// A repeated standalone model has no component designator.
    pub fn occurrence_label(&self) -> String {
        if self.free {
            format!("{} [{}]", self.name, &self.id.to_string()[..8])
        } else {
            self.name.clone()
        }
    }
    pub fn missing(&self) -> bool {
        self.fitted
            && (self.bodies.is_empty()
                || self.bodies.iter().any(|b| b.missing || b.error.is_some()))
    }
    pub fn previews(&self) -> usize {
        self.bodies
            .iter()
            .filter(|b| b.preview_only && !b.hidden)
            .count()
    }
    pub fn solids(&self) -> usize {
        self.bodies.iter().filter(|b| b.solid()).count()
    }
    pub fn hidden(&self) -> usize {
        self.bodies.iter().filter(|b| b.hidden).count()
    }
}
// A PCB revision alone misses changes to the manifest thickness, variant
// population and library geometry. Check the actual scene inputs, including
// unsaved edits made before a document revision is assigned.
fn assembly_fingerprint(s: &ProjectState, variant: Option<Id>) -> Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    serde_json::to_writer(
        &mut hash,
        &(
            &s.pcb,
            &s.manifest,
            &s.schematic,
            &s.symbols,
            &s.footprints,
            s.output_job.variant_id,
            variant,
        ),
    )?;
    Ok(hash.finalize().into())
}

pub struct Scene {
    assembly_fingerprint: [u8; 32],
    pub checks: Vec<Check>,
    pub clearance_rules: Vec<eda_model::mechanical::Clearance>,
    pub variant_name: String,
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
                .map(|r| r.copper_um.um() + r.dielectric_um.um())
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
pub(crate) fn footprint_bodies(s: &ProjectState, fp: &eda_model::Footprint) -> Result<Vec<Body>> {
    if let Some(m) = linked(s, fp.id) {
        return step_bodies(m);
    }
    let (name, model) = generated_model(s, fp)?;
    Ok(vec![Body {
        number: 1,
        asset: 0,
        name,
        model: Some(Arc::new(model)),
        placement: Placement::default(),
        opacity: 1.,
        hidden: false,
        missing: false,
        error: None,
        sha256: None,
        note: None,
        open_shell: false,
        preview_only: false,
        surface_faces: 0,
        bounds: None,
        disposition: "solid",
        source_status: "solid",
    }])
}
fn generated_model(s: &ProjectState, fp: &eda_model::Footprint) -> Result<(String, Model)> {
    if let Some(p) = &fp.details.physical {
        if p.recipe.body.is_some() {
            return Ok(("Generated package".into(), package_model(p)?));
        }
        return Ok((
            "Package envelope".into(),
            Model {
                solids: vec![mesh(&p.envelope)],
                ..Default::default()
            },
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
        Model {
            solids: bodies.iter().map(mesh).collect(),
            ..Default::default()
        },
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
        let mut total = 0;
        let absent = crate::variants::absent(s, variant);
        for c in &s.pcb.components {
            let fp = s
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == c.footprint_id)
                .context("Missing footprint")?;
            let fitted = c.assembly_flags().map_or_else(
                || !absent.contains(&c.source_component_id),
                |flags| {
                    crate::variants::population(variant, c.source_component_id, "", flags.dnp).0
                },
            );
            let mut part = Part {
                mount: None,
                free: false,
                bodies: vec![],
                attachments: 0,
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
                    .or_insert_with(|| footprint_bodies(s, fp));
                match result {
                    Err(e) => part.model = e.to_string(),
                    Ok(bodies) => {
                        charge(&mut total, bodies, 1)?;
                        part.attachments = linked(s, fp.id).map_or(0, |m| {
                            (0..=m.assets.len())
                                .filter(|&id| m.asset(id).is_some_and(|(_, data)| data.is_some()))
                                .count()
                        });
                        part.bodies = bodies.clone();
                        for body in &mut part.bodies {
                            let Some(model) = &body.model else { continue };
                            let mounted = |v| body.placement.mounted(c, thick, v);
                            if body.hidden {
                                body.bounds = Some(check_geometry(model, &body.name, mounted)?);
                                continue;
                            }
                            let first = surfaces.len();
                            for (index, solid) in model.meshes().enumerate() {
                                let (color, alpha) = model.style(index);
                                let triangles: Vec<_> =
                                    solid.iter().map(|tri| tri.map(mounted)).collect();
                                surfaces.push(Surface {
                                    layer: Layer::Body,
                                    owner: Some(c.id),
                                    occurrence: body.number - 1,
                                    color,
                                    opacity: body.opacity * alpha,
                                    triangles,
                                });
                            }
                            let b = checked_bounds(
                                &body.name,
                                surfaces[first..]
                                    .iter()
                                    .flat_map(|s| s.triangles.iter().copied()),
                            )?;
                            body.bounds = Some(b);
                            part.occurrences.push(b);
                        }
                        part.preview_only = part.previews() > 0 && part.solids() == 0;
                        part.surface_faces = part.bodies[0].surface_faces;
                        part.model = if part.bodies.len() == 1
                            || part.bodies.iter().all(|b| b.asset == 0 && !b.hidden)
                        {
                            let body = &part.bodies[0];
                            format!(
                                "{}{}{}",
                                body.name,
                                if body.hidden {
                                    " · hidden"
                                } else if body.missing {
                                    " · missing"
                                } else {
                                    ""
                                },
                                body.error
                                    .as_ref()
                                    .map(|e| format!(" · {e}"))
                                    .unwrap_or_default()
                            )
                        } else {
                            format!(
                                "{} solid · {} previews · {} hidden · {} unavailable",
                                part.solids(),
                                part.previews(),
                                part.hidden(),
                                part.bodies.iter().filter(|b| b.model.is_none()).count()
                            )
                        };
                        if !part.occurrences.is_empty() {
                            let b = bounds(part.occurrences.iter().flatten().copied());
                            part.bounds = Some(b);
                            let h = if c.bottom { -thick - b[0][2] } else { b[1][2] };
                            if height > 0. && h > height + 1e-9 {
                                issues.push(format!(
                                    "{} height {h:.3} > {height:.3} mm",
                                    part.occurrence_label()
                                ))
                            }
                        }
                    }
                }
            }
            parts.push(part)
        }
        for b in &s.pcb.board.assembly.bodies {
            let part = free::add(b, thick, &mut total, &mut surfaces)?;
            if let Some(bb) = part.bounds {
                let h = if b.bottom {
                    -thick - bb[0][2]
                } else {
                    bb[1][2]
                };
                if height > 0. && h > height + 1e-9 {
                    issues.push(format!(
                        "{} height {h:.3} > {height:.3} mm",
                        part.occurrence_label()
                    ));
                }
            }
            parts.push(part);
        }
        let checks = clearance::run(s, &parts, &surfaces, thick, gap, &mut issues);
        Ok(Self {
            assembly_fingerprint: assembly_fingerprint(s, variant_id)?,
            checks,
            clearance_rules: s.pcb.board.assembly.rules.clone(),
            variant_name: variant.map_or_else(|| "Base design".into(), |v| v.name.clone()),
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
        self.parts.iter().filter(|p| p.previews() > 0)
    }
    pub fn export_summary(&self, faceted: usize) -> String {
        self.export_details(faceted, false)
    }
    pub fn export_details(&self, faceted: usize, skip_free: bool) -> String {
        let exported = self
            .parts
            .iter()
            .filter(|p| !(skip_free && p.free))
            .map(Part::solids)
            .sum::<usize>();
        let mut message = format!(
            "{exported} solid placements · {} missing · {faceted} faceted placements",
            self.missing()
        );
        message.push_str(&format!(
            " · Variant {} · Skip Free {}",
            self.variant_name, skip_free
        ));
        let preview_count = self.previews().map(Part::previews).sum::<usize>();
        if preview_count > 0 {
            let omitted = self
                .previews()
                .map(|p| format!("{} ×{}", p.occurrence_label(), p.previews()))
                .collect::<Vec<_>>();
            message.push_str(&format!(
                " · Omitted {preview_count} preview-only surface {} (no solid) · {}",
                if preview_count == 1 {
                    "placement"
                } else {
                    "placements"
                },
                omitted.join(", ")
            ));
        }
        for p in &self.parts {
            if skip_free && p.free {
                message.push_str(&format!(" · Omitted {} (Skip Free)", p.occurrence_label()));
                continue;
            }
            if p.bodies.is_empty() {
                message.push_str(&format!(
                    " · Omitted {} ({})",
                    p.occurrence_label(),
                    if p.fitted { &p.model } else { "not fitted" }
                ));
            }
            for b in p.bodies.iter().filter(|b| !b.solid()) {
                message.push_str(&format!(
                    " · Omitted {} #{} {} ({})",
                    p.occurrence_label(),
                    b.number,
                    b.name,
                    b.disposition
                ));
            }
        }
        message
    }
    pub fn attachments(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        self.parts
            .iter()
            .filter(|p| p.fitted && seen.insert(p.footprint))
            .map(|p| p.attachments)
            .sum()
    }
    pub fn report(&self) -> serde_json::Value {
        let mut missing = std::collections::BTreeMap::new();
        for p in self.parts.iter().filter(|p| p.missing()) {
            missing
                .entry(&p.package)
                .or_insert_with(Vec::new)
                .push(&p.name);
        }
        let components = self.parts.iter().filter(|p| !p.free).collect::<Vec<_>>();
        let free = self.parts.iter().filter(|p| p.free).collect::<Vec<_>>();
        serde_json::json!({
            "variant_id":self.variant,"variant":self.variant_name,
            "free_bodies":free.len(),"free_occurrences":free,
            "component_clearance":self.checks,"clearance_rules":self.clearance_rules,
            "dnp":self.parts.iter().filter(|p|!p.fitted).count(),
            "fitted":components.iter().filter(|p|p.fitted).count(),
            "modeled":components.iter().filter(|p|p.bounds.is_some()).count(),
            "preview_only":self.parts.iter().filter(|p|p.preview_only).count(),
            "components_with_previews":self.previews().count(),
            "preview_only_occurrences":self.previews().map(Part::previews).sum::<usize>(),
            "solid_components":components.iter().filter(|p|p.solids()>0).count(),
            "partial_solid_components":components.iter().filter(|p|p.solids()>0 && p.solids()<p.bodies.len()).count(),
            "body_occurrences":self.parts.iter().map(|p|p.occurrences.len()).sum::<usize>(),
            "declared_occurrences":self.parts.iter().map(|p|p.bodies.len()).sum::<usize>(),
            "hidden_occurrences":self.parts.iter().map(Part::hidden).sum::<usize>(),
            "solid_occurrences":self.parts.iter().map(Part::solids).sum::<usize>(),
            "missing_occurrences":self.parts.iter().flat_map(|p|&p.bodies).filter(|b|b.model.is_none()).count(),
            "attachments":self.attachments(),
            "solid_coverage_complete":self.missing()==0 && self.previews().next().is_none() && self.parts.iter().all(|p|p.hidden()==0),
            "screening":clearance::NOTE,
            "mesh_limit_per_solid":{"triangles":2048,"planes":256,"cells":512},
            "pair_budget":{"cell_products":200000,"total_products":10000000,"scoped_pairs":50000},
            "visible_mm":self.visible_bounds(),
            "rules_mm":{"thickness":self.rules[0],"height":self.rules[1],"clearance":self.rules[2]},
            "board_mm":self.bounds,"components":components,"missing":self.missing(),
            "missing_by_package":missing,"possible_conflicts":self.issues
        })
    }
    pub fn missing(&self) -> usize {
        self.parts.iter().filter(|p| p.missing()).count()
    }
}

/// Bound retained content while accumulating new library entries. Charge
/// each owner, even when two filenames or their checksums happen to match.
pub(crate) fn collection_bytes(
    state: &ProjectState,
    extra: impl IntoIterator<Item = usize>,
) -> Result<()> {
    let loaded = state
        .footprints
        .footprints
        .iter()
        .filter_map(|f| f.details.step.as_ref())
        .chain(
            state
                .symbols
                .symbols
                .iter()
                .filter_map(|s| s.import.as_ref()?.step_model.as_ref()),
        );
    let mut bytes = 0usize;
    for n in loaded
        .map(attachment_bytes)
        .chain(
            state
                .pcb
                .board
                .assembly
                .bodies
                .iter()
                .map(|b| b.contents.len()),
        )
        .chain(extra)
    {
        bytes = bytes.saturating_add(n);
        ensure!(
            bytes <= 128 * 1024 * 1024,
            "3D model sources exceed 128 MiB project budget"
        );
    }
    Ok(())
}
pub(crate) fn attachment_bytes(m: &StepModel) -> usize {
    m.contents.len()
        + m.assets
            .iter()
            .filter_map(|a| a.contents.as_ref())
            .map(String::len)
            .sum::<usize>()
}
fn charge(total: &mut usize, bodies: &[Body], occurrences: usize) -> Result<()> {
    let triangles = bodies
        .iter()
        .filter_map(|b| b.model.as_ref())
        .flat_map(|m| m.meshes())
        .map(Vec::len)
        .sum::<usize>();
    *total = total.saturating_add(triangles.saturating_mul(occurrences));
    ensure!(
        *total <= 2_000_000,
        "3D geometry exceeds two million triangles across project placements"
    );
    Ok(())
}
fn check_geometry(mesh: &Model, name: &str, transform: impl Fn(V) -> V) -> Result<Bounds> {
    checked_bounds(name, mesh.meshes().flatten().map(|tri| tri.map(&transform)))
}
fn checked_bounds(name: &str, tris: impl Iterator<Item = Tri>) -> Result<Bounds> {
    let mut valid = true;
    let b = bounds(
        tris.take_while(|&tri| {
            valid = exchange::usable(tri);
            valid
        })
        .flatten(),
    );
    ensure!(
        valid,
        "{name} · invalid or degenerate placed geometry at STEP precision"
    );
    // Even if decimal points differ, an entire body smaller than the
    // declared AP214 uncertainty cannot give meaningful coverage.
    ensure!(
        (0..3).any(|i| b[1][i] - b[0][i] > 1e-7),
        "{name} · degenerate body below STEP resolution"
    );
    Ok(b)
}
pub(crate) fn check_placements(state: &ProjectState) -> Result<()> {
    let mut mounts = HashMap::new();
    for c in &state.pcb.components {
        mounts
            .entry(c.footprint_id)
            .or_insert_with(Vec::new)
            .push(c);
    }
    let thick = rules(state)[0];
    let mut total = 0;
    for b in &state.pcb.board.assembly.bodies {
        let m = free_model(b)?;
        check_geometry(&m, &b.name, free_transform(b, &m, thick))?;
        total += m.solids.iter().map(Vec::len).sum::<usize>();
        ensure!(
            total <= 2_000_000,
            "Project mesh exceeds two million triangles"
        );
    }
    for f in &state.footprints.footprints {
        if let Some(model) = linked(state, f.id) {
            let bodies = step_bodies(model)?;
            let components = mounts.get(&f.id).map_or(&[][..], Vec::as_slice);
            charge(&mut total, &bodies, components.len().max(1))?;
            for c in components {
                for body in &bodies {
                    if let Some(mesh) = &body.model {
                        check_geometry(mesh, &body.name, |v| body.placement.mounted(c, thick, v))?;
                    }
                }
            }
        }
    }
    Ok(())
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

pub mod protection;
mod registration;
use eda_model::outputs::{Registration, Zeroes};
pub(crate) use registration::{Cam, checked_footprints};
pub use registration::{default_registration, effective_registration};
mod silkscreen;
use crate::checks::drc;
use crate::geometry::{P, Shape, copper};
use eda_model::outputs::Generator as G;
use eda_model::{Id, ProjectRevision, ProjectState};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("Output Job: {0}")]
    Layout(&'static str),
    #[error("Documentation: {0}")]
    Documentation(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("coordinate is outside Gerber/NC Drill range. Change precision, units or origin")]
    CoordinateRange,
    #[error("drill diameter is below the NC Drill output resolution")]
    DrillDiameter,
    #[error("Electrical netlist: {0}")]
    Netlist(String),
    #[error("{0}")]
    Input(String),
    #[error("Assembly variant: {0}")]
    Variant(String),
    #[error("unrecognized or duplicate Gerber layer")]
    InvalidLayers,
    #[error("destination already exists and is not empty")]
    DestinationExists,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeneratedFile {
    pub path: String,
    pub size: usize,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Selection {
    pub id: Id,
    pub name: String,
    pub job_name: String,
    pub directory: PathBuf,
    pub sequence: Vec<G>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutputManifest {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub populations: Vec<crate::assembly::Population>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fabrication: Option<Fabrication>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<Selection>,
    pub project_id: Id,
    pub project_revision: ProjectRevision,
    pub document_revisions: BTreeMap<String, u64>,
    pub job_id: Id,
    pub job_settings_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assembly_variant: Option<ReleasedVariant>,
    /// Only checks actually run on this snapshot. Older manifests lack this detail.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub checks: BTreeMap<String, String>,
    pub validation_status: String,
    pub files: Vec<GeneratedFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleasedVariant {
    pub id: Id,
    pub name: String,
    pub manifest_revision: u64,
}

pub struct OutputInspection {
    pub matches_manifest: bool,
    pub size: u64,
    pub preview: String,
    pub truncated: bool,
}

impl GeneratedFile {
    pub fn inspect(&self, directory: &Path) -> std::io::Result<OutputInspection> {
        let name = Path::new(&self.path);
        if crate::release::check_names(std::slice::from_ref(&self.path)).is_err() {
            return Err(std::io::Error::other("Invalid output file name"));
        }
        let path = directory.join(name);
        reject_links(path.parent().unwrap()).map_err(std::io::Error::other)?;
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(std::io::Error::other("Expected a regular output file"));
        }
        let mut file = fs::File::open(path)?;
        let mut digest = Sha256::new();
        let mut size = 0_u64;
        let mut preview = Vec::new();
        let mut buf = [0; 8192];
        const LIMIT: usize = 16 * 1024;
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            digest.update(&buf[..n]);
            preview.extend_from_slice(&buf[..n.min(LIMIT - preview.len())]);
        }
        Ok(OutputInspection {
            matches_manifest: size == self.size as u64 && hex(&digest.finalize()) == self.sha256,
            size,
            preview: String::from_utf8_lossy(&preview).into_owned(),
            truncated: size > LIMIT as u64,
        })
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}
pub(crate) fn to_um(native: f64) -> Result<i64, ExportError> {
    let um = (native * 127.0 / 50_000.0).round();
    if !um.is_finite() || um.abs() > 9_999_999.0 {
        return Err(ExportError::CoordinateRange);
    }
    Ok(um as i64)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fabrication {
    pub registration: Registration,
    pub grid_nm: i64,
    pub layers: Vec<String>,
    pub programs: BTreeMap<String, Program>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_destination: Option<PathBuf>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Program {
    pub plated: bool,
    pub laser: bool,
    pub first: usize,
    pub last: usize,
    pub tools: Vec<Tool>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub number: usize,
    pub diameter_nm: i64,
    pub hits: usize,
}

#[derive(Clone)]
pub(crate) enum Item {
    Region(Vec<P>),
    Clear(Vec<P>),
    Flash {
        function: Option<&'static str>,
        exact: bool,
        shape: &'static str,
        width: f64,
        height: f64,
        at: P,
    },
    RoundedFlash {
        function: Option<&'static str>,
        angle: f64,
        width: f64,
        height: f64,
        radius: f64,
        at: P,
    },
    Draw {
        exact: bool,
        width: f64,
        from: P,
        to: P,
    },
}

impl Item {
    fn key(&self, cam: Cam) -> Result<(String, Option<&'static str>), ExportError> {
        let function = match self {
            Self::Flash { function, .. } | Self::RoundedFlash { function, .. }
                if cam.settings().x2 =>
            {
                *function
            }
            _ => None,
        };
        Ok((self.aperture(cam)?, function))
    }

    fn aperture(&self, cam: Cam) -> Result<String, ExportError> {
        let size_text = |x| cam.size(x).map(|n| cam.decimal(n));
        match self {
            Self::Region(_) | Self::Clear(_) => Ok(format!("C,{}", cam.decimal(1))),
            Self::RoundedFlash {
                width,
                height,
                radius,
                angle,
                ..
            } if *angle != 0. => {
                let (w, h) = (cam.size(*width)?, cam.size(*height)?);
                let dims = format!("{}X{}", cam.decimal(w), cam.decimal(h));
                if *radius == 0. {
                    return Ok(format!("TurnRect,{dims}X{angle:.6}"));
                }
                if (2. * radius - width.min(*height)).abs() < 0.01 {
                    let (w, h, a) = if w >= h {
                        (w, h, *angle)
                    } else {
                        (h, w, (*angle + 90.) % 360.)
                    };
                    if w == h {
                        return Ok(format!("C,{}", cam.decimal(w)));
                    }
                    return Ok(format!(
                        "TurnOval,{}X{}X{a:.6}",
                        cam.decimal(w),
                        cam.decimal(h)
                    ));
                }
                let r = cam.size(*radius)?;
                if 2 * r >= w.min(h) {
                    return Err(ExportError::Layout(
                        "Rounded corners collapse on output grid. Choose a finer grid",
                    ));
                }
                Ok(format!("TurnRound,{dims}X{}X{angle:.6}", cam.decimal(r)))
            }
            Self::RoundedFlash {
                width,
                height,
                radius,
                ..
            } if (2.0 * radius - width.min(*height)).abs() < 0.01 => {
                Ok(format!("O,{}X{}", size_text(*width)?, size_text(*height)?))
            }
            Self::RoundedFlash {
                width,
                height,
                radius,
                ..
            } => {
                let (w, h, r) = (cam.size(*width)?, cam.size(*height)?, cam.size(*radius)?);
                if 2 * r > w.min(h) {
                    return Err(ExportError::Layout(
                        "Rounded corners exceed land dimensions. Choose a finer grid",
                    ));
                }
                Ok(format!(
                    "RoundedPad,{}X{}X{}",
                    cam.decimal(w),
                    cam.decimal(h),
                    cam.decimal(r)
                ))
            }
            Self::Flash {
                shape: "R",
                width,
                height,
                ..
            } => Ok(format!("R,{}X{}", size_text(*width)?, size_text(*height)?)),
            Self::Flash { width, exact, .. } | Self::Draw { width, exact, .. } => {
                let nominal = if *exact {
                    cam.tool_decimal((width * 2.54).round() as i64)
                } else {
                    size_text(*width)?
                };
                Ok(format!("C,{nominal}"))
            }
        }
    }
}

/// Preview the same conservative inner-foil omission decisions used by CAM.
pub fn omitted_lands(state: &ProjectState) -> Vec<(Id, eda_model::Layer)> {
    let shapes = copper(state);
    let mut omitted = vec![];
    if !state.pcb.board.land_policies.is_empty() {
        for c in shapes.iter().filter(|c| {
            c.drill.is_some() && state.pcb.board.land_policies.contains_key(&c.object_id)
        }) {
            let removed = c.physical_layers(state) & !c.layers;
            omitted.extend(
                state
                    .pcb
                    .board
                    .layers()
                    .into_iter()
                    .filter(|l| l.bit() & removed != 0)
                    .map(|l| (c.object_id, l)),
            );
        }
    }
    for layer in state
        .pcb
        .board
        .layers()
        .into_iter()
        .filter(|l| matches!(l, eda_model::Layer::Inner(_)))
    {
        omitted.extend(
            unused_flashes(
                state,
                layer.bit(),
                &foil_copper(state, layer.bit(), shapes.clone()),
            )
            .into_iter()
            .map(|id| (id, layer)),
        );
    }
    omitted
}

fn unused_flashes(
    state: &ProjectState,
    bit: u64,
    shapes: &[crate::geometry::Copper],
) -> std::collections::HashSet<Id> {
    let b = &state.pcb.board;
    if !b.pours.polygons.is_empty()
        || !b.fixed_copper.is_empty()
        || !b.graphics.is_empty()
        || b.primitives
            .iter()
            .any(|p| !matches!(p.face, eda_model::primitive::Face::Drawing(_)))
        || b.stack
            .iter()
            .any(|l| l.layer.bit() == bit && l.plane.is_some())
        || state
            .footprints
            .footprints
            .iter()
            .any(|f| !f.details.copper.is_empty())
    {
        return Default::default();
    }
    shapes
        .iter()
        .filter(|c| {
            c.layers & bit != 0
                && b.placement
                    .inner
                    .get(&c.object_id)
                    .is_some_and(|v| v.iter().any(|(l, d)| l.bit() == bit && *d == 0))
                && !shapes.iter().any(|x| {
                    x.layers & bit != 0
                        && x.object_id != c.object_id
                        && crate::geometry::separation(c.shape, x.shape) <= 0.
                })
        })
        .map(|c| c.object_id)
        .collect()
}
fn foil_copper(
    state: &ProjectState,
    bit: u64,
    mut shapes: Vec<crate::geometry::Copper>,
) -> Vec<crate::geometry::Copper> {
    // The common barrel and its larger annuli form a single CAM flash per foil.
    if !state.pcb.board.placement.inner.is_empty()
        || state
            .pcb
            .board
            .stack
            .iter()
            .any(|r| r.via_types.iter().any(|v| !v.lands_um.is_empty()))
        || state
            .pcb
            .board
            .primitives
            .iter()
            .any(|p| !p.lands_um.is_empty())
    {
        let mut seen = std::collections::HashSet::new();
        let stacked: std::collections::HashSet<_> = shapes
            .iter()
            .filter(|s| s.drill.is_some())
            .map(|s| s.object_id)
            .collect();
        shapes.retain(|c| {
            !stacked.contains(&c.object_id) || c.layers & bit == 0 || seen.insert(c.object_id)
        });
    }
    shapes
}
/// Classification belongs to the installed land, independent of the
/// physical aperture dimensions. Use the same mask override as plotting.
fn flash_functions(s: &ProjectState, bit: u64) -> std::collections::HashMap<Id, &'static str> {
    use eda_model::schematic::PadFunction;
    let margins = crate::solder_mask::margins(s, bit, false);
    let rules = crate::checks::constraints(s);
    let inherited = if bit == 1 {
        rules.top_mask_expansion
    } else {
        rules.bottom_mask_expansion
    }
    .unwrap_or_default();
    let library: std::collections::HashMap<_, _> = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .map(|p| (p.id, p))
        .collect();
    s.pcb
        .pads
        .iter()
        .filter_map(|p| {
            let pad = library.get(&p.footprint_pad_id)?;
            let mask = margins
                .get(&p.id)
                .is_some_and(|m| m.unwrap_or(inherited) < 0);
            let function = match pad.frame.function {
                Some(PadFunction::Heatsink) => "HeatsinkPad",
                Some(PadFunction::Bga) if mask => "BGAPad,SMDef",
                Some(PadFunction::Bga) => "BGAPad,CuDef",
                None if pad.drill != 0 => "ComponentPad",
                None if mask => "SMDPad,SMDef",
                None => "SMDPad,CuDef",
            };
            Some((p.id, function))
        })
        .collect()
}
fn items_for_layer(
    state: &ProjectState,
    layer: &str,
    grid: Option<Cam>,
) -> Result<Vec<(Item, Vec<Id>)>, ExportError> {
    let shapes = copper(state);
    let bit = eda_model::Layer::from_plot(layer).map_or_else(
        || if layer.starts_with("top") { 1 } else { 2 },
        eda_model::Layer::bit,
    );
    let mut shapes = foil_copper(state, bit, shapes);
    // Preserve the drilled barrel and clearance envelope in the editor. Suppress
    // a flash only on explicitly requested, provably unconnected inner foils.
    if bit > 2 && !state.pcb.board.placement.inner.is_empty() {
        let omit = unused_flashes(state, bit, &shapes);
        shapes.retain(|c| !omit.contains(&c.object_id));
    }
    let mut shapes = if layer.ends_with("mask") {
        let rules = crate::checks::constraints(state);
        let expansion = if bit == 1 {
            rules.top_mask_expansion
        } else {
            rules.bottom_mask_expansion
        };
        crate::solder_mask::openings(state, &shapes, bit, expansion.unwrap_or_default())
    } else if layer.ends_with("_paste") {
        let rules = crate::checks::constraints(state);
        let expansion = if bit == 1 {
            rules.top_paste_expansion
        } else {
            rules.bottom_paste_expansion
        };
        crate::solder_mask::variant_paste_openings(
            state,
            &shapes,
            bit,
            expansion.unwrap_or_default(),
            crate::assembly::population(state, G::Gerber),
        )
    } else {
        shapes
    };
    let paste = layer.ends_with("_paste");
    let paths = if paste || layer.ends_with("_mask") {
        if crate::solder_mask::custom_windows(
            state,
            bit,
            paste,
            crate::assembly::population(state, G::Gerber),
        )
        .iter()
        .any(|w| w.vertices.is_empty())
        {
            return Err(ExportError::Input(format!(
                "{layer} expansion closes a custom aperture. Reduce negative expansion."
            )));
        }
        crate::solder_mask::process_artwork(
            state,
            bit,
            paste,
            crate::assembly::population(state, G::Gerber),
        )
    } else {
        Vec::new()
    };
    if paste && let Some(cam) = grid {
        crate::checks::check_plotted_paste(cam, layer, bit, &shapes, &paths)?;
    }
    let precise: std::collections::HashSet<_> = state
        .pcb
        .tracks
        .iter()
        .filter(|t| t.width_nm.is_some())
        .map(|t| t.id)
        .chain(
            state
                .pcb
                .vias
                .iter()
                .filter(|v| v.diameter_nm.is_some())
                .map(|v| v.id),
        )
        .chain(
            state
                .pcb
                .board
                .primitives
                .iter()
                .filter(|o| o.width_nm.is_some())
                .map(|o| o.id),
        )
        .collect();
    if layer.ends_with("_copper")
        && let Some(cam) = grid
    {
        let text = state
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| {
                (p.copper_text()
                    || p.mark
                        .as_ref()
                        .is_some_and(|m| m.film == eda_model::marks::Film::Drawing))
                    && p.layers() == bit
                    && !p.hidden_text()
            })
            .map(|p| p.id)
            .collect();
        cam.check_land_contacts(&shapes, bit, &precise, &text, state)?;
    }
    if layer.ends_with("_copper") {
        // Custom pads already include the complete anchor in their plotted
        // region. A second flash would change the inscribed circle contour.
        let custom = crate::solder_mask::custom_ids(state);
        shapes.retain(|c| !custom.contains(&c.object_id));
    }
    let functions = if layer.ends_with("_copper") && grid.is_some_and(|cam| cam.settings().x2) {
        flash_functions(state, bit)
    } else {
        Default::default()
    };
    let mut items: Vec<(Item, Vec<Id>)> = shapes
        .into_iter()
        .filter(|s| s.layers & bit != 0)
        .map(|shape| {
            let nets: Vec<Id> = shape.net_id.into_iter().collect();
            let item = match shape.shape {
                Shape::Circle(at, radius) => Item::Flash {
                    function: functions.get(&shape.object_id).copied(),
                    exact: precise.contains(&shape.object_id),
                    shape: "C",
                    width: 2.0 * radius,
                    height: 2.0 * radius,
                    at,
                },
                Shape::Oriented(min, max, radius, angle) => Item::RoundedFlash {
                    function: functions.get(&shape.object_id).copied(),
                    angle,
                    width: max.x - min.x,
                    height: max.y - min.y,
                    radius,
                    at: shape.shape.midpoint(),
                },
                Shape::RoundedRect(min, max, radius) => Item::RoundedFlash {
                    function: functions.get(&shape.object_id).copied(),
                    angle: 0.,
                    width: max.x - min.x,
                    height: max.y - min.y,
                    radius,
                    at: P {
                        x: (min.x + max.x) / 2.0,
                        y: (min.y + max.y) / 2.0,
                    },
                },
                Shape::Rect(min, max) => Item::Flash {
                    function: functions.get(&shape.object_id).copied(),
                    exact: false,
                    shape: "R",
                    width: max.x - min.x,
                    height: max.y - min.y,
                    at: P {
                        x: (min.x + max.x) / 2.0,
                        y: (min.y + max.y) / 2.0,
                    },
                },
                Shape::Capsule(from, to, radius) => Item::Draw {
                    exact: precise.contains(&shape.object_id),
                    width: 2.0 * radius,
                    from,
                    to,
                },
            };
            (item, nets)
        })
        .collect();
    for path in paths {
        let mut points: Vec<_> = path.vertices.into_iter().map(P::from).collect();
        if path.filled {
            points.push(points[0]);
            items.push((Item::Region(points.clone()), Vec::new()));
        }
        if path.width > 0 {
            items.extend(points.windows(2).map(|p| {
                (
                    Item::Draw {
                        exact: false,
                        width: path.width as f64,
                        from: p[0],
                        to: p[1],
                    },
                    Vec::new(),
                )
            }));
        }
    }
    Ok(items)
}

fn outline_items(state: &ProjectState) -> Vec<Item> {
    let outline: Vec<P> = state
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(P::from)
        .collect();
    if outline.len() < 2 {
        return Vec::new();
    }
    let mut items: Vec<_> = (0..outline.len())
        .map(|i| Item::Draw {
            exact: false,
            width: 39_370.0,
            from: outline[i],
            to: outline[(i + 1) % outline.len()],
        })
        .collect();
    for cut in state.pcb.board.primitives.iter().filter(|o| o.cut()) {
        let path = cut.path();
        for (&a, &b) in path.iter().zip(path.iter().cycle().skip(1)) {
            items.push(Item::Draw {
                exact: false,
                width: 39370.,
                from: a.into(),
                to: b.into(),
            });
        }
    }
    items
}

// A sub-grid jog on a repoured boundary can round to an exact retrace.
// Cancel only opposite, collinear travel on the integer output grid. This
// preserves winding everywhere off the path. Validate the final region as
// usual, including collapsed islands, crossings and non-adjacent contacts.
fn cancel_retraces(contour: &mut Vec<eda_model::Point>) {
    loop {
        let n = contour.len();
        if n < 3 {
            return;
        }
        let Some(i) = (0..n).find(|&i| {
            let (a, b, c) = (contour[(i + n - 1) % n], contour[i], contour[(i + 1) % n]);
            let [u, v, x, y] = [b.x - a.x, b.y - a.y, c.x - b.x, c.y - b.y].map(i128::from);
            u * y == v * x && u * x + v * y <= 0
        }) else {
            return;
        };
        contour.remove(i);
    }
}
// A derived pour offset can contain a very narrow jog B-C-D-E. Rounding
// both mouths to one point creates a spurious self-contact even though
// the tip C-D still spans adjacent grid points. On the finest grid, use the
// nearest *distinct* rounding of a single mouth coordinate. Never apply
// this to authored copper, exact pinches, crossings or collapsed tips.
fn round_pour_jogs(cam: Cam, raw: &[[f64; 2]], grid: &mut [eda_model::Point]) -> bool {
    let n = raw.len();
    if cam.nm() != 1 || n < 6 {
        return false;
    }
    let [ox, oy] = cam.settings().origin_nm;
    let in_nm = |i: usize| [raw[i][0] * 2.54 - ox as f64, raw[i][1] * 2.54 - oy as f64];
    let turn = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        let z = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if z == 0. { 0. } else { z.signum() }
    };
    // Decide against the unmodified nearest grid. Overlapping proposals
    // are ambiguous, never feed one endpoint's correction to another.
    let mut proposals = vec![];
    let mut occupied = BTreeSet::new();
    for b in 0..n {
        let ids = [b, (b + 1) % n, (b + 2) % n, (b + 3) % n];
        let [_, c, d, e] = ids;
        // A sub-nanometre tip can straddle both rounding boundaries.
        // Keep both distinct snapped tip points, even across a diagonal.
        if grid[b] != grid[e]
            || grid[c]
                .x
                .abs_diff(grid[d].x)
                .max(grid[c].y.abs_diff(grid[d].y))
                != 1
        {
            continue;
        }
        let source = ids.map(in_nm);
        let short = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1.;
        let sign = turn(source[0], source[1], source[2]);
        let convex =
            |p: [[f64; 2]; 4]| (0..4).all(|i| turn(p[i], p[(i + 1) % 4], p[(i + 2) % 4]) == sign);
        if sign == 0.
            || !short(source[0], source[3])
            || !short(source[1], source[2])
            || !convex(source)
        {
            continue;
        }
        let mut q = ids.map(|i| [grid[i].x as f64, grid[i].y as f64]);
        // Moving one tick toward the unrounded point increases squared
        // error by 1 - 2*|residual|. Reject ties including numeric noise.
        let mut choices =
            [(0, 0), (0, 1), (3, 0), (3, 1)].map(|(i, k)| (source[i][k] - q[i][k], i, k));
        choices.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        let [(delta, i, k), (next, ..), ..] = choices;
        if delta.abs() - next.abs() <= 1e-5 {
            continue;
        }
        let neighbor = if i == 0 { (b + n - 1) % n } else { (e + 1) % n };
        if grid[neighbor] == grid[b] {
            continue;
        }
        q[i][k] += delta.signum();
        if !convex(q) || (q[i][0] - source[i][0]).hypot(q[i][1] - source[i][1]) > 1. {
            continue;
        }
        let adjacent = [grid[neighbor].x as f64, grid[neighbor].y as f64];
        let outer = turn(
            in_nm(neighbor),
            source[i],
            source[if i == 0 { 1 } else { 2 }],
        );
        if outer == 0. || turn(adjacent, q[i], q[if i == 0 { 1 } else { 2 }]) != outer {
            continue;
        }
        if ids.into_iter().any(|j| !occupied.insert(j)) {
            return false;
        }
        proposals.push((
            ids[i],
            eda_model::Point::new(q[i][0] as i64, q[i][1] as i64),
        ));
    }
    if proposals.is_empty() {
        return false;
    }
    // Separate jogs may be adjacent on the same long edge. Validate
    // both ends of such edges against the simultaneous proposed positions
    // before accepting either change. Shared jog vertices still fail above.
    let mut adjusted = grid.to_vec();
    for &(index, point) in &proposals {
        adjusted[index] = point;
    }
    for &index in &occupied {
        let ids = [(index + n - 1) % n, index, (index + 1) % n];
        let [a, b, c] = ids.map(in_nm);
        let [x, y, z] = ids.map(|i| [adjusted[i].x as f64, adjusted[i].y as f64]);
        if turn(a, b, c) != turn(x, y, z) {
            return false;
        }
    }
    grid.copy_from_slice(&adjusted);
    true
}

/// Shared film contour in output ticks for contact checks and Gerber.
/// Only request reconstruction when normalization changes the boundary.
fn pour_contour(cam: Cam, ring: &[[f64; 2]]) -> Result<(Vec<eda_model::Point>, bool), ExportError> {
    let mut grid = ring
        .iter()
        .map(|&[x, y]| cam.point(P { x, y }))
        .collect::<Result<Vec<_>, _>>()?;
    let adjusted = round_pour_jogs(cam, ring, &mut grid);
    grid.dedup();
    if grid.first() == grid.last() {
        grid.pop();
    }
    let before = grid.len();
    cancel_retraces(&mut grid);
    let changed = adjusted || grid.len() != before;
    Ok((grid, changed))
}

/// Encode one CAD net name as an unquoted Ucamco X2 field (printable ASCII only).
/// Build an unquoted `.N` object attribute value from resolved raw net names.
/// Deduplicates and sorts raw names before escaping, then joins with `,` fields.
fn net_to_value<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    names
        .into_iter()
        .filter(|name| !name.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(net_field)
        .collect::<Vec<_>>()
        .join(",")
}

fn net_field(name: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for c in name.chars() {
        let code = c as u32;
        if (0x20..=0x7e).contains(&code) && !matches!(c, ',' | '%' | '*' | '\\') {
            out.push(c);
        } else if code <= 0xFFFF {
            let _ = write!(out, "\\u{code:04X}");
        } else {
            let _ = write!(out, "\\U{code:08X}");
        }
    }
    out
}

fn gerber(
    cam: Cam,
    state: &ProjectState,
    items: &[(Item, Vec<Id>)],
    title: &str,
) -> Result<Vec<u8>, ExportError> {
    if let Some(issue) = state.pcb.board.drops.unresolved.values().next() {
        return Err(ExportError::Input(issue.clone()));
    }
    if !state.valid_drop_hosts() {
        return Err(ExportError::Input(
            "Stale teardrop host. Remove and regenerate before output.".into(),
        ));
    }
    let mut keys = BTreeSet::new();
    for (item, _) in items {
        keys.insert(item.key(cam)?);
    }
    let aperture_ids: BTreeMap<_, _> = keys
        .into_iter()
        .enumerate()
        .map(|(i, key)| (key, i + 10))
        .collect();
    // Net object attributes (.N) are an opt-in extension on top of Gerber X2,
    // emitted only on copper layers when both flags are true.
    let copper_x2 = cam.settings().x2
        && cam.settings().net_attributes
        && eda_model::Layer::from_plot(title).is_some();
    let mut output = cam.header(state, title);
    let coord = |p| cam.coord(p, true);
    if items
        .iter()
        .any(|(item, _)| matches!(item, Item::RoundedFlash {width,height,radius,angle:0.,..} if (2.0*radius-width.min(*height)).abs()>=0.01))
    {
        // $1/$2 are the full extents, $3 the corner radius. Gerber macros use the selected file unit.
        output.push_str(concat!(
            "%AMRoundedPad*\n",
            "$4=$1/2-$3*\n$5=$2/2-$3*\n",
            "21,1,$1,$5x2,0,0,0*\n21,1,$4x2,$2,0,0,0*\n",
            "1,1,$3x2,$4,$5*\n1,1,$3x2,0-$4,$5*\n",
            "1,1,$3x2,$4,0-$5*\n1,1,$3x2,0-$4,0-$5*%\n"
        ));
    }
    if aperture_ids.keys().any(|(key, _)| key.starts_with("Turn")) {
        output.push_str(crate::cam::TURN_MACROS);
    }
    for ((key, function), id) in &aperture_ids {
        if let Some(name) = function {
            output.push_str(&format!("%TA.AperFunction,{name}*%\n"));
        }
        output.push_str(&format!("%ADD{id}{key}*%\n"));
        if function.is_some() {
            output.push_str("%TD*%\n");
        }
    }
    output.push_str("G01*\n");
    let net_names: BTreeMap<Id, &str> = if copper_x2 {
        state
            .pcb
            .nets
            .iter()
            .map(|n| (n.id, n.name.as_str()))
            .collect()
    } else {
        BTreeMap::new()
    };
    let mut last_to_field: Option<String> = None;
    for (item, net_ids) in items {
        let id = aperture_ids[&item.key(cam)?];
        output.push_str(&format!("D{id}*\n"));
        if copper_x2 {
            // Ucamco .N object attribute: empty field for netless/clear items so
            // no object inherits a previous net's dictionary value.
            let value = if matches!(item, Item::Clear(_)) {
                String::new()
            } else {
                net_to_value(net_ids.iter().filter_map(|id| net_names.get(id).copied()))
            };
            if last_to_field.as_deref() != Some(value.as_str()) {
                let line = format!("%TO.N,{value}*%");
                // Internal reader guard in cam/decode.rs: s.len() < 1024 excluding '\n'.
                if line.len() >= 1024 {
                    return Err(ExportError::Input(
                        "Net attribute exceeds Copperfold CAM reader line limit (1023 bytes max)"
                            .into(),
                    ));
                }
                output.push_str(&line);
                output.push('\n');
                last_to_field = Some(value);
            }
        }
        match item {
            Item::Region(points) | Item::Clear(points) => {
                let mut contour = points
                    .iter()
                    .map(|p| cam.point(*p))
                    .collect::<Result<Vec<_>, _>>()?;
                contour.dedup();
                if contour.first() == contour.last() {
                    contour.pop();
                }
                if !crate::board_shape::valid_outline(&contour) {
                    return Err(ExportError::Layout(
                        "Invalid or collapsed Gerber region. Repair or increase precision",
                    ));
                }
                if matches!(item, Item::Clear(_)) {
                    output.push_str("%LPC*%\n");
                }
                output.push_str("G36*\n");
                for (index, p) in points.iter().enumerate() {
                    output.push_str(&format!(
                        "{}{}*\n",
                        coord(*p)?,
                        if index == 0 { "D02" } else { "D01" }
                    ));
                }
                output.push_str("G37*\n");
                if matches!(item, Item::Clear(_)) {
                    output.push_str("%LPD*%\n");
                }
            }
            Item::Flash { at, .. } | Item::RoundedFlash { at, .. } => {
                output.push_str(&format!("{}D03*\n", coord(*at)?))
            }
            Item::Draw { from, to, .. } => {
                output.push_str(&format!("{}D02*\n{}D01*\n", coord(*from)?, coord(*to)?))
            }
        }
    }
    output.push_str("M02*\n");
    Ok(output.into_bytes())
}

fn drill_tools(
    cam: Cam,
    bores: impl Iterator<Item = (P, f64, Option<i64>)>,
) -> Result<BTreeMap<i64, Vec<P>>, ExportError> {
    let mut holes = BTreeMap::<i64, Vec<P>>::new();
    for (center, diameter, exact) in bores {
        let nm = match exact {
            Some(v) => v,
            None => cam.size(diameter)? * cam.nm(),
        };
        if nm <= 0 {
            return Err(ExportError::DrillDiameter);
        }
        holes.entry(nm).or_default().push(center);
    }
    Ok(holes)
}

type SlotPaths = BTreeMap<(i64, usize), (P, P)>;
/// Match the plated drill program by tool and ordinal, preserving pad identity
/// even when multiple objects happen to share a center.
pub(crate) fn slot_paths(
    state: &ProjectState,
    art: &crate::artwork::Artwork,
) -> Result<SlotPaths, ExportError> {
    slot_paths_for(Cam(effective_registration(state)), state, art)
}
fn exact_drills(s: &ProjectState) -> std::collections::HashMap<Id, i64> {
    s.pcb
        .vias
        .iter()
        .filter_map(|v| {
            Some((
                v.id,
                eda_model::dimension::retained_nm(v.drill, v.drill_nm)?,
            ))
        })
        .chain(
            s.pcb
                .board
                .primitives
                .iter()
                .filter(|p| p.kind == eda_model::primitive::Kind::Via)
                .filter_map(|p| {
                    Some((
                        p.id,
                        eda_model::dimension::retained_nm(p.drill, p.drill_nm)?,
                    ))
                }),
        )
        .collect()
}
fn slot_paths_for(
    cam: Cam,
    state: &ProjectState,
    art: &crate::artwork::Artwork,
) -> Result<SlotPaths, ExportError> {
    let mut slots = SlotPaths::new();
    if art.slots.is_empty() {
        return Ok(slots);
    }
    let drills = exact_drills(state);
    let mut ordinals = BTreeMap::<i64, usize>::new();
    for land in crate::geometry::physical_lands(state) {
        if land.layers & 3 == 3
            && let Some((_, r)) = land.drill
        {
            let tool = drills
                .get(&land.object_id)
                .copied()
                .unwrap_or(cam.size(r * 2.)? * cam.nm());
            let index = ordinals.entry(tool).or_default();
            if let Some((_, Shape::Capsule(a, b, _))) =
                art.slots.iter().find(|s| s.0 == land.object_id)
            {
                slots.insert((tool, *index), (*a, *b));
            }
            *index += 1;
        }
    }
    Ok(slots)
}
fn drill(
    cam: Cam,
    slots: Option<&SlotPaths>,
    holes: &BTreeMap<i64, Vec<P>>,
) -> Result<Vec<u8>, ExportError> {
    let r = cam.settings();
    let (a, b) = r.format.digits();
    let unit = if a == 4 { "METRIC" } else { "INCH" };
    let suffix = match r.zeroes {
        Zeroes::Keep => "",
        Zeroes::SuppressLeading => ",TZ",
        Zeroes::SuppressTrailing => ",LZ",
    };
    let mut output = if a == 2 {
        format!("M48\n;FILE_FORMAT={a}:{b}\n{unit}{suffix}\nFMAT,2\nG90\n")
    } else {
        format!("M48\n{unit}{suffix}\n;FILE_FORMAT={a}:{b}\nFMAT,2\nG90\n")
    };
    let coord = |p| cam.coord(p, false);
    for (index, diameter) in holes.keys().enumerate() {
        output.push_str(&format!(
            "T{:02}C{}\n",
            index + 1,
            cam.tool_decimal(*diameter)
        ));
    }
    output.push_str("%\n");
    for (index, (tool, points)) in holes.iter().enumerate() {
        output.push_str(&format!("T{:02}\n", index + 1));
        for (ordinal, point) in points.iter().enumerate() {
            if let Some(&(a, b)) = slots.and_then(|paths| paths.get(&(*tool, ordinal))) {
                output.push_str(&format!("{}G85{}\n", coord(a)?, coord(b)?));
            } else {
                output.push_str(&format!("{}\n", coord(*point)?));
            }
        }
    }
    output.push_str("M30\n");
    Ok(output.into_bytes())
}

type DrillFiles = Vec<(String, BTreeMap<i64, Vec<P>>)>;

pub(crate) fn board_drills(state: &ProjectState) -> Result<DrillFiles, ExportError> {
    drill_programs(state).map(|(files, _)| files)
}
pub(crate) fn drill_programs(
    state: &ProjectState,
) -> Result<(DrillFiles, BTreeMap<String, u64>), ExportError> {
    programs(Cam(effective_registration(state)), state)
}
fn programs(
    cam: Cam,
    state: &ProjectState,
) -> Result<(DrillFiles, BTreeMap<String, u64>), ExportError> {
    let mut spans = BTreeMap::from([("nonplated".to_owned(), state.pcb.board.mask())]);
    let mut plated = BTreeMap::<String, Vec<_>>::new();
    let board = &state.pcb.board;
    let lasers: std::collections::HashSet<_> = state
        .pcb
        .vias
        .iter()
        .filter(|v| board.laser(v))
        .map(|v| v.id)
        .chain(
            board
                .primitives
                .iter()
                .filter(|p| p.via_micro)
                .map(|p| p.id),
        )
        .collect();
    let drills = exact_drills(state);
    for c in crate::geometry::physical_lands(state) {
        let Some((p, r)) = c.drill else { continue };
        let mask = if c.layers & 3 == 3 { 3 } else { c.layers };
        let micro = lasers.contains(&c.object_id);
        let name = if mask == 3 && !micro {
            "plated".to_owned()
        } else {
            let mut indices = board
                .stack
                .iter()
                .enumerate()
                .filter(|(_, row)| row.layer.bit() & c.layers != 0)
                .map(|(i, _)| i + 1);
            let first = indices.next().ok_or(ExportError::DrillDiameter)?;
            let last = indices.next_back().ok_or(ExportError::DrillDiameter)?;
            format!(
                "{}-L{first}-L{last}",
                if micro { "micro" } else { "plated" }
            )
        };
        spans.insert(
            name.clone(),
            if mask == 3 { board.mask() } else { c.layers },
        );
        plated
            .entry(name)
            .or_default()
            .push((p, 2. * r, drills.get(&c.object_id).copied()));
    }
    let mut files = DrillFiles::new();
    for (name, holes) in plated {
        files.push((name, drill_tools(cam, holes.into_iter())?));
    }
    let nonplated = crate::geometry::nonplated_holes(state)
        .into_iter()
        .map(|h| (P::from(h.position), h.diameter as f64, None));
    files.push(("nonplated".into(), drill_tools(cam, nonplated)?));
    Ok((files, spans))
}

/// Physical nanometres after reversing registration. Keep G85 midpoint
/// half-steps and duplicate hits in NC tool and program order.
pub(crate) type HitList = Vec<(String, BTreeMap<i64, Vec<(i64, i64)>>)>;
fn centers(cam: Cam, files: &DrillFiles, slots: &SlotPaths) -> Result<HitList, ExportError> {
    let mut out = vec![];
    for (name, tools) in files {
        let mut table = BTreeMap::new();
        for (&tool, points) in tools {
            let mut hits = vec![];
            for (i, &p) in points.iter().enumerate() {
                let physical = |p| cam.point(p).map(|q| cam.physical(q));
                // Unconfigured jobs historically used the rounded pad center.
                let center = if cam.0.is_some()
                    && name == "plated"
                    && let Some(&(a, b)) = slots.get(&(tool, i))
                {
                    let (a, b) = (physical(a)?, physical(b)?);
                    ((a.0 + b.0) / 2, (a.1 + b.1) / 2)
                } else {
                    physical(p)?
                };
                hits.push(center);
            }
            table.insert(tool, hits);
        }
        out.push((name.clone(), table));
    }
    Ok(out)
}
pub(crate) fn hits(state: &ProjectState) -> Result<HitList, ExportError> {
    let cam = Cam(effective_registration(state));
    cam.check(state)?;
    let slots = slot_paths_for(cam, state, &crate::artwork::placed(state))?;
    centers(cam, &programs(cam, state)?.0, &slots)
}
fn tool_report(files: &HitList, configured: bool) -> String {
    let mut out = String::from("Program,Tool,Diameter (mm),Hits,Travel between hits (mm)\r\n");
    let d = if configured
        || files
            .iter()
            .any(|(_, tools)| tools.keys().any(|n| n % 1000 != 0))
    {
        6
    } else {
        3
    };
    for (name, tools) in files {
        for (i, (&diameter, hits)) in tools.iter().enumerate() {
            let travel = hits
                .windows(2)
                .map(|p| ((p[1].0 - p[0].0) as f64).hypot((p[1].1 - p[0].1) as f64))
                .fold(0., |sum, d| sum + d);
            out.push_str(&format!(
                "{name},T{:02},{:.d$},{},{:.d$}\r\n",
                i + 1,
                diameter as f64 / 1e6,
                hits.len(),
                travel / 1e6
            ));
        }
    }
    out
}
pub fn drill_report(state: &ProjectState) -> Result<String, ExportError> {
    Ok(tool_report(
        &hits(state)?,
        effective_registration(state).is_some(),
    ))
}

/// One geometry source for physical PCB prints and Gerber outputs.
pub(crate) fn plot_items(
    state: &ProjectState,
    layer: &str,
    art: &crate::artwork::Artwork,
) -> Result<Vec<Item>, ExportError> {
    plot_for(
        Cam(Some(default_registration(state))),
        state,
        layer,
        art,
        false,
    )
}
pub fn used_layers(state: &ProjectState, layers: &[String]) -> Result<Vec<String>, ExportError> {
    let art = crate::artwork::placed(state);
    let mut used = vec![];
    for layer in layers {
        // Select Used must retain intended note-only handoffs, even while
        // confirmation is pending. Plotting still validates every decision.
        let note = eda_model::Layer::from_plot(layer).is_some_and(|foil| {
            state.pcb.board.primitives.iter().any(|p| {
                p.face.signal_layer() == Some(foil)
                    && p.migrated_metal()
                    && crate::captions::proposal(&state.pcb, p)
                        == crate::captions::Proposal::Exterior
            })
        });
        if layer == "board_outline"
            || note
            || plot_for(
                Cam(effective_registration(state)),
                state,
                layer,
                &art,
                false,
            )?
            .iter()
            .any(|i| !matches!(i, Item::Clear(_)))
        {
            used.push(layer.clone())
        }
    }
    Ok(used)
}
fn plot_for(
    cam: Cam,
    state: &ProjectState,
    layer: &str,
    art: &crate::artwork::Artwork,
    gerber_grid: bool,
) -> Result<Vec<Item>, ExportError> {
    Ok(plot_for_net_items(cam, state, layer, art, gerber_grid)?
        .into_iter()
        .map(|(item, _)| item)
        .collect())
}
fn plot_for_net_items(
    cam: Cam,
    state: &ProjectState,
    layer: &str,
    art: &crate::artwork::Artwork,
    gerber_grid: bool,
) -> Result<Vec<(Item, Vec<Id>)>, ExportError> {
    use eda_model::primitive::Face;
    if let Some(foil) = eda_model::Layer::from_plot(layer) {
        crate::captions::check_film(&state.pcb, foil)?;
    }
    let face = match layer {
        "mechanical_1" => Some(Face::Mechanical),
        "top_silkscreen" => Some(Face::TopOverlay),
        "bottom_silkscreen" => Some(Face::BottomOverlay),
        _ => None,
    };
    if let Some(face) = face
        && state
            .pcb
            .board
            .primitives
            .iter()
            .any(|p| p.face == face && p.caption.is_some())
    {
        let ctx = eda_model::captions::Context::new(&state.pcb);
        for p in state
            .pcb
            .board
            .primitives
            .iter()
            .filter(|p| p.face == face && !p.hidden_text())
        {
            if let Some(c) = &p.caption {
                let result = ctx
                    .resolve(p)
                    .map_err(|reason| ExportError::Documentation(ctx.describe(p, &reason)))?;
                if c.display.as_ref().ok() != Some(&result) {
                    return Err(ExportError::Documentation(ctx.describe(p, "Stale text")));
                }
            }
        }
    }
    let mut items: Vec<(Item, Vec<Id>)> = if layer == "mechanical_1" {
        crate::legend::drawing(state, eda_model::primitive::Face::Mechanical)
            .into_iter()
            .map(|s| {
                (
                    Item::Draw {
                        exact: false,
                        width: s.width,
                        from: s.from,
                        to: s.to,
                    },
                    Vec::new(),
                )
            })
            .collect()
    } else if layer == "board_outline" {
        outline_items(state)
            .into_iter()
            .map(|item| (item, Vec::new()))
            .collect()
    } else if matches!(layer, "top_silkscreen" | "bottom_silkscreen") {
        crate::legend::strokes(state, layer == "bottom_silkscreen")
            .into_iter()
            .map(|s| {
                let item = if s.from.x == s.to.x && s.from.y == s.to.y {
                    Item::Flash {
                        function: None,
                        exact: false,
                        shape: "C",
                        width: s.width,
                        height: s.width,
                        at: s.from,
                    }
                } else {
                    Item::Draw {
                        exact: false,
                        width: s.width,
                        from: s.from,
                        to: s.to,
                    }
                };
                (item, Vec::new())
            })
            .collect()
    } else {
        items_for_layer(state, layer, gerber_grid.then_some(cam))?
    };
    let bit = eda_model::Layer::from_plot(layer).map_or_else(
        || if layer.starts_with("top") { 1 } else { 2 },
        eda_model::Layer::bit,
    );
    let silk = layer.ends_with("_silkscreen");
    if silk || layer.ends_with("_copper") {
        for r in art
            .regions
            .iter()
            .filter(|r| r.legend == silk && r.bit == bit)
        {
            let mut path: Vec<P> = r.points.iter().copied().map(Into::into).collect();
            let nets: Vec<Id> = if silk {
                Vec::new()
            } else {
                r.net.into_iter().collect()
            };
            if r.filled && !path.is_empty() {
                path.push(path[0]);
                items.push((Item::Region(path.clone()), nets.clone()));
            }
            if r.width > 0 {
                items.extend(path.windows(2).map(|p| {
                    (
                        Item::Draw {
                            exact: false,
                            width: r.width as f64,
                            from: p[0],
                            to: p[1],
                        },
                        nets.clone(),
                    )
                }));
            }
        }
    }
    if silk {
        let plain: Vec<Item> = items.drain(..).map(|(item, _)| item).collect();
        let clipped = silkscreen::clip(cam, plain, &state.pcb.board.outline)?;
        items = clipped.into_iter().map(|item| (item, Vec::new())).collect();
        for fill in &state.pcb.board.graphics {
            if fill.material == eda_model::pcb::GraphicMaterial::Overlay
                && fill.bottom == (bit == 2)
            {
                items.extend(
                    silkscreen::graphic(cam, fill, &state.pcb.board.outline)?
                        .into_iter()
                        .map(|item| (item, Vec::new())),
                );
            }
        }
        for cut in state.pcb.board.primitives.iter().filter(|o| o.cut()) {
            let mut path = cut.path();
            path.push(path[0]);
            items.push((
                Item::Clear(path.into_iter().map(Into::into).collect()),
                Vec::new(),
            ));
        }
    }
    if layer.ends_with("_copper") {
        let fills = crate::pours::film_with_nets(state, bit);
        let mut rings: Vec<_> = fills
            .iter()
            .flat_map(|(area, nets)| area.iter().enumerate().map(move |(idx, r)| (nets, idx, r)))
            .collect();
        rings.sort_by(|a, b| {
            crate::pours::area(b.2)
                .abs()
                .total_cmp(&crate::pours::area(a.2).abs())
        });
        let mut pours = Vec::with_capacity(rings.len());
        for (nets, hole, r) in rings {
            let mut points: Vec<_> = r
                .iter()
                .chain(r.first())
                .map(|&[x, y]| P { x, y })
                .collect();
            if gerber_grid {
                let (contour, changed) = pour_contour(cam, r)?;
                if changed {
                    points = contour
                        .iter()
                        .chain(contour.first())
                        .map(|&q| {
                            let (x, y) = cam.physical(q);
                            P {
                                x: x as f64 * 50. / 127.,
                                y: y as f64 * 50. / 127.,
                            }
                        })
                        .collect();
                }
            }
            pours.push(if hole == 0 {
                (Item::Region(points), nets.clone())
            } else {
                (Item::Clear(points), Vec::new())
            });
        }
        items.splice(..0, pours);
    }

    Ok(items)
}

pub fn reject_links(path: &Path) -> Result<(), ExportError> {
    let normalized: PathBuf = path.components().collect();
    for p in normalized.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        match fs::symlink_metadata(p) {
            Ok(m) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if m.file_attributes() & 0x400 != 0 {
                        return Err(ExportError::Layout(
                            "Choose a folder without reparse points",
                        ));
                    }
                }
                if !m.is_dir() {
                    return Err(ExportError::Layout(
                        "Choose a directory without symbolic links",
                    ));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub fn directory(
    root: &Path,
    folder: &eda_model::outputs::Folder,
    rev: ProjectRevision,
) -> Result<PathBuf, ExportError> {
    if root.as_os_str().is_empty() {
        return Err(ExportError::Layout("Choose a destination root"));
    }
    let mut dir = PathBuf::from(&folder.child);
    let base = if folder.child.is_empty() {
        root.to_owned()
    } else {
        root.join(&dir)
    };
    reject_links(&base)?;
    if base.try_exists()? && fs::read_dir(&base)?.next().is_some() {
        for serial in 1u64.. {
            let revision = format!("revision-{}-{serial}", rev.sequence);
            let next = base.join(&revision);
            reject_links(&next)?;
            if !next.try_exists()? {
                dir.push(revision);
                break;
            }
        }
    }
    Ok(dir)
}

pub fn generate(
    state: &ProjectState,
    revision: ProjectRevision,
    destination: &Path,
) -> Result<OutputManifest, ExportError> {
    generate_set(state, revision, destination, None, None)
}
/// Copies and worktrees may share a manifest UUID but not destinations.
pub fn direct_settings_name(project: Id, manifest: &Path) -> String {
    let key = hash(manifest.as_os_str().as_encoded_bytes());
    format!("fabrication-{project}-{key}.json")
}
/// Direct outputs own transient settings even when no job file is listed.
/// Keep the profile identity stable for repeatable settings hashes.
fn direct_snapshot(state: &ProjectState) -> ProjectState {
    let mut snapshot = state.clone();
    if !state.manifest.has(eda_model::DocumentKind::OutputJob) {
        let key = Sha256::digest(format!("{}:direct-output", state.manifest.id));
        snapshot.output_job = eda_model::OutputJob {
            id: Id::from_slice(&key[..16]).expect("16-byte profile identity"),
            name: "Direct output".into(),
            ..Default::default()
        };
    }
    snapshot
}

pub fn direct(
    state: &ProjectState,
    revision: ProjectRevision,
    destination: &Path,
    registration: Registration,
    layers: Vec<String>,
    drill: bool,
) -> Result<OutputManifest, ExportError> {
    let mut snapshot = direct_snapshot(state);
    let j = &mut snapshot.output_job;
    j.layout = None;
    j.extensions.clear();
    j.variant_id = None;
    j.registration = Some(registration);
    j.gerber_layers = layers;
    j.drc_enabled = false;
    j.drill_enabled = drill;
    generate_set(
        &snapshot,
        revision,
        destination,
        Some(if drill { G::Drill } else { G::Gerber }),
        None,
    )
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DirectReport {
    pub generator: G,
    pub report: eda_model::outputs::Report,
    pub flags: Vec<eda_model::project::AssemblyOutput>,
    pub variant: Option<Id>,
}
impl DirectReport {
    pub fn snapshot(&self, state: &ProjectState) -> Result<ProjectState, String> {
        use eda_model::DocumentKind;
        state.manifest.require(match self.generator {
            G::Bom => &[DocumentKind::Schematic],
            G::PickPlace => &[DocumentKind::Pcb],
            _ => return Err("Choose a BOM or pick and place report".into()),
        })?;
        let mut s = direct_snapshot(state);
        let j = &mut s.output_job;
        j.extensions.clear();
        j.registration = None;
        j.variant_id = self.variant;
        j.drill_enabled = false;
        j.drc_enabled = false;
        let mut active = eda_model::outputs::Profile::new(j.id, Id::from_u128(j.id.as_u128() ^ 1));
        active.rows.push(self.generator);
        active.folders[0].links.push(self.generator);
        crate::assembly::configure(
            j,
            &mut active,
            self.generator,
            self.report.clone(),
            &self.flags,
        )?;
        j.set_assembly_enabled(self.generator.assembly().unwrap(), true);
        j.layout = Some(eda_model::outputs::Layout {
            active,
            inactive: vec![],
        });
        Ok(s)
    }
    pub fn generate(
        &self,
        state: &ProjectState,
        revision: ProjectRevision,
        destination: &Path,
    ) -> Result<OutputManifest, ExportError> {
        let s = self.snapshot(state).map_err(ExportError::Input)?;
        generate_set(&s, revision, destination, Some(self.generator), None)
    }
}
fn validation_status(checks: &BTreeMap<String, String>) -> &'static str {
    if checks.values().any(|s| s == "failed") {
        "validation_failed"
    } else if checks.values().any(|s| s == "warnings") {
        "warnings"
    } else if checks.get("drc").is_some_and(|s| s == "passed") {
        "passed"
    } else {
        "not_checked"
    }
}

pub(crate) fn generate_set(
    state: &ProjectState,
    revision: ProjectRevision,
    destination: &Path,
    direct: Option<G>,
    copies: Option<&BTreeMap<String, Vec<u8>>>,
) -> Result<OutputManifest, ExportError> {
    stage_set(state, revision, destination, direct, copies, || Ok(()))
}

fn stage_set(
    state: &ProjectState,
    revision: ProjectRevision,
    destination: &Path,
    direct: Option<G>,
    copies: Option<&BTreeMap<String, Vec<u8>>>,
    before_publish: impl FnOnce() -> std::io::Result<()>,
) -> Result<OutputManifest, ExportError> {
    use eda_model::DocumentKind;
    if destination.as_os_str().is_empty() {
        return Err(ExportError::Layout("Choose a destination root"));
    }
    if direct.is_none() {
        state
            .manifest
            .require(&[DocumentKind::OutputJob])
            .map_err(ExportError::Input)?;
    }
    let job = &state.output_job;
    job.check_layout().map_err(ExportError::Layout)?;
    let profile = crate::outputs::profile(state);
    let f = profile
        .folder()
        .ok_or(ExportError::Layout("Missing folder"))?;
    let is_pdf = f.pdf.is_some() && direct.is_none();
    let mut order = f.links.clone();
    let mut actual = destination.to_owned();
    let cam = Cam(effective_registration(state));
    let mut pairs = BTreeMap::new();
    let container = if let Some(generator) = direct {
        order = vec![generator];
        None
    } else if job.layout.is_some() {
        if order.is_empty() {
            return Err(ExportError::Layout("Enable an output for this folder"));
        }
        let mut expanded = f.clone();
        let err = |e: anyhow::Error| ExportError::Documentation(e.to_string());
        crate::publishing::check_paths(state).map_err(err)?;
        if is_pdf {
            expanded.child = crate::publishing::pdf_paths(state, f).map_err(err)?.0;
        }
        let directory = directory(destination, &expanded, revision)?;
        if !directory.as_os_str().is_empty() {
            actual.push(&directory);
        }
        Some(Selection {
            id: f.id,
            name: f.name.clone(),
            job_name: job.name.clone(),
            directory,
            sequence: order.clone(),
        })
    } else {
        // Legacy generation always validates the publication profile.
        order.retain(|g| *g != G::Pdf);
        order.insert(0, G::Pdf);
        None
    };
    if order.iter().any(|g| {
        matches!(
            g,
            G::Gerber
                | G::Drill
                | G::Fabrication
                | G::FabTests
                | G::PickPlace
                | G::AssemblyTests
                | G::Drawings
        )
    }) && let Some(issue) = crate::simulation::virtual_parts::blocker(state)
    {
        return Err(ExportError::Input(issue));
    }
    for g in &order {
        let required: &[_] = match g {
            G::CopyFiles => &[],
            G::Draftsman => {
                let book = crate::publishing::Book::read(state)
                    .map_err(|e| ExportError::Documentation(e.to_string()))?;
                if book.documents.is_empty() {
                    return Err(ExportError::Layout(
                        "Add a drawing before generating Draftsman output",
                    ));
                }
                &[DocumentKind::Pcb]
            }
            G::SchematicPrints | G::Erc | G::Bom | G::Consolidated | G::Variants => {
                &[DocumentKind::Schematic]
            }
            G::Pdf => {
                let b = crate::publishing::Book::read(state)
                    .map_err(|e| ExportError::Documentation(e.to_string()))?;
                if b.drawing_pdf && b.documents.is_empty() {
                    return Err(ExportError::Layout(
                        "Add a drawing before generating drawing output",
                    ));
                }
                if b.schematic_pdf {
                    state
                        .manifest
                        .require(&[DocumentKind::Schematic])
                        .map_err(ExportError::Input)?;
                }
                if b.board_pdf || b.drawing_pdf {
                    &[DocumentKind::Pcb]
                } else {
                    &[]
                }
            }
            _ => &[DocumentKind::Pcb],
        };
        state
            .manifest
            .require(required)
            .map_err(ExportError::Input)?;
    }
    if direct.is_none()
        && ((order.contains(&G::Gerber) && crate::outputs::pending_plot_review(job, false))
            || (order.contains(&G::Drill) || order.contains(&G::Fabrication))
                && crate::outputs::pending_plot_review(job, true))
    {
        let issues = state
            .pcb
            .board
            .stack_details
            .source
            .as_ref()
            .map(|s| s.review.join(" "))
            .unwrap_or_default();
        return Err(ExportError::Input(format!(
            "{issues} Review Gerber and NC job Setup and explicitly accept the native replacement before generation."
        )));
    }
    let destination = &actual;
    reject_links(destination)?;
    let variant = crate::assembly::job_variant(state);
    let shared_population = !job
        .layout
        .as_ref()
        .is_some_and(|l| l.active.publication.separate);
    if (shared_population || order.contains(&G::Pdf) && job.layout.is_some())
        && job.variant_id.is_some()
        && variant.is_none()
    {
        return Err(ExportError::Variant(
            "The selected variant is missing. Choose another in the Output Job".into(),
        ));
    }
    let populations = order
        .iter()
        .copied()
        .filter(|g| g.population() || *g == G::Consolidated)
        .map(|g| {
            crate::assembly::review(state, g)
                .map_err(|msg| ExportError::Variant(format!("{g:?}: {msg}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if destination.exists() && fs::read_dir(destination)?.next().is_some() {
        return Err(ExportError::DestinationExists);
    }
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(".eda-output-{}", Id::new_v4()));
    fs::create_dir(&temp)?;
    let operation = (|| {
        let mut files = Vec::new();
        let mut names = Vec::new();
        let mut add = |name: &str, bytes: &[u8]| -> Result<(), ExportError> {
            names.push(name.to_owned());
            crate::release::check_names(&names)
                .map_err(|e| ExportError::Documentation(e.to_string()))?;
            let path = temp.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            let mut file = fs::File::create_new(&path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            files.push(GeneratedFile {
                path: name.into(),
                size: bytes.len(),
                sha256: hash(bytes),
            });
            Ok(())
        };
        let mut document_revisions = BTreeMap::from([
            (state.schematic.id.to_string(), state.schematic.revision),
            (state.pcb.id.to_string(), state.pcb.revision),
            (state.symbols.id.to_string(), state.symbols.revision),
            (state.footprints.id.to_string(), state.footprints.revision),
        ]);
        // The loaded schematic includes secondary files. Repeated instances
        // share the source file's identity and revision, independent of the root.
        document_revisions.extend(
            state
                .schematic
                .sheets
                .iter()
                .filter_map(|sheet| sheet.file)
                .map(|(id, revision)| (id.to_string(), revision)),
        );
        if state.manifest.has(DocumentKind::OutputJob) {
            document_revisions.insert(state.output_job.id.to_string(), state.output_job.revision);
        }
        document_revisions.remove(&Id::nil().to_string());
        if order.contains(&G::Pdf)
            && let Ok(book) = crate::publishing::Book::read(state)
            && book.drawing_pdf
        {
            document_revisions.extend(
                state
                    .drawings
                    .iter()
                    .filter(|(id, _)| book.drawing_output.includes(**id))
                    .map(|(id, file)| (id.to_string(), file.revision)),
            );
        }
        // A consolidated base-job BOM also consumes all manifest-owned populations.
        if populations.iter().any(|p| p.requested.is_some())
            || order.contains(&G::Consolidated)
            || shared_population && variant.is_some()
        {
            document_revisions.insert(state.manifest.id.to_string(), state.manifest.revision);
        }

        if order.contains(&G::Draftsman) {
            let settings = crate::publishing::print_settings(&profile, G::Draftsman)
                .map_err(|e| ExportError::Documentation(e.to_string()))?;
            if let crate::publishing::PrintSettings::Drawing { document, .. } = settings {
                document_revisions.extend(
                    state
                        .drawings
                        .iter()
                        .filter(|(id, _)| document.is_none_or(|d| d == **id))
                        .map(|(id, file)| (id.to_string(), file.revision)),
                );
            }
        }
        let mut checks = BTreeMap::new();
        if !is_pdf && let Some(name) = protection::planned_schedule(state, &order) {
            add(name, protection::schedule(cam, state)?.as_bytes())?;
        }
        if is_pdf {
            for (name, bytes) in crate::publishing::pdf_files(state, f, &profile)
                .map_err(|e| ExportError::Documentation(e.to_string()))?
            {
                add(&name, &bytes)?;
            }
        }
        for &generator in order.iter().filter(|_| !is_pdf) {
            let variant = crate::assembly::population(state, generator);
            match generator {
                G::Gerber => {
                    if job.gerber_layers.is_empty() {
                        return Err(ExportError::Layout("Configure at least one Gerber layer"));
                    }
                    if state
                        .output_job
                        .gerber_layers
                        .iter()
                        .filter_map(|l| eda_model::Layer::from_plot(l))
                        .any(|l| l.bit() & state.pcb.board.mask() == 0)
                        || !eda_model::OutputJob::valid_layers(&state.output_job.gerber_layers)
                    {
                        return Err(ExportError::InvalidLayers);
                    }
                    cam.check(state)?;
                    let art = crate::artwork::placed(state);
                    for layer in &state.output_job.gerber_layers {
                        let items = plot_for_net_items(cam, state, layer, &art, true)?;
                        add(&format!("{layer}.gbr"), &gerber(cam, state, &items, layer)?)?;
                    }
                    let notes = crate::captions::notes(&state.pcb, &state.output_job.gerber_layers);
                    if !notes.is_empty() {
                        add("fabrication-notes.txt", notes.as_bytes())?;
                    }
                    let details = &state.pcb.board.stack_details;
                    if details.source.is_some() || !details.finish.is_empty() {
                        let mut text = format!(
                            "Current finish (instruction only) · {}\n",
                            if details.finish.is_empty() {
                                "Unspecified"
                            } else {
                                &details.finish
                            }
                        );
                        for (i, m) in details.masks.iter().enumerate() {
                            text.push_str(&format!(
                                "{} mask · {} · {}\n",
                                if i == 0 { "Top" } else { "Bottom" },
                                if m.material.is_empty() {
                                    "material unspecified"
                                } else {
                                    &m.material
                                },
                                m.thickness_um
                                    .map_or_else(|| "unspecified".into(), |t| format!("{t} µm"))
                            ));
                        }
                        for row in state.pcb.board.stackup() {
                            text.push_str(&format!(
                                "{} · {} · {} µm · gap below {} µm {}\n",
                                row.name,
                                details
                                    .foils
                                    .get(&row.layer.key())
                                    .map_or("copper", String::as_str),
                                row.copper_um,
                                row.dielectric_um,
                                row.material
                            ));
                        }
                        if let Some(src) = &details.source {
                            text.push_str("\nOriginal KiCad data before mapping or edits (informational only, thickness in mm)\n");
                            text.push_str(&src.summary().join("\n"));
                        }
                        add("process-notes.txt", text.as_bytes())?;
                    }
                    if !state.pcb.board.stack.is_empty()
                        && !state.output_job.gerber_layers.is_empty()
                    {
                        let mut table = String::from(
                            "Layer,Plot,Copper (um),Dielectric below (um),Dk,Material,Name\r\n",
                        );
                        for (i, r) in state.pcb.board.stack.iter().enumerate() {
                            table.push_str(&format!(
                                "L{},{},{},{},{},\"{}\",\"{}\"\r\n",
                                i + 1,
                                r.layer.gerber(),
                                r.copper_um,
                                r.dielectric_um,
                                r.dk_milli as f64 / 1000.,
                                r.material.replace('"', "\"\""),
                                r.name.replace('"', "\"\"")
                            ));
                        }
                        add("stackup.csv", table.as_bytes())?;
                    }
                }
                G::Pdf => {
                    if job.layout.is_some()
                        && !crate::publishing::Book::read(state)
                            .map_err(|e| ExportError::Documentation(e.to_string()))?
                            .has_outputs()
                    {
                        return Err(ExportError::Layout(
                            "Choose PDF members in Documentation Outputs",
                        ));
                    }
                    for (file, bytes) in crate::publishing::job_files(state)
                        .map_err(|e| ExportError::Documentation(e.to_string()))?
                    {
                        add(&file, &bytes)?;
                    }
                }
                G::Drill => {
                    cam.check(state)?;
                    let art = crate::artwork::placed(state);
                    let (tools, spans) = programs(cam, state)?;
                    let paths = slot_paths_for(cam, state, &art)?;
                    for (name, holes) in &tools {
                        if !holes.is_empty() {
                            let mut ends = state
                                .pcb
                                .board
                                .layers()
                                .into_iter()
                                .enumerate()
                                .filter(|(_, l)| spans[name] & l.bit() != 0)
                                .map(|(i, _)| i + 1);
                            let first = ends
                                .next()
                                .ok_or(ExportError::Layout("Missing drill start layer"))?;
                            let last = ends
                                .next_back()
                                .ok_or(ExportError::Layout("Missing drill end layer"))?;
                            pairs.insert(
                                format!("{name}.drl"),
                                Program {
                                    plated: name != "nonplated",
                                    laser: name.starts_with("micro"),
                                    first,
                                    last,
                                    tools: holes
                                        .iter()
                                        .enumerate()
                                        .map(|(i, (d, h))| Tool {
                                            number: i + 1,
                                            diameter_nm: *d,
                                            hits: h.len(),
                                        })
                                        .collect(),
                                },
                            );

                            add(
                                &format!("{name}.drl"),
                                &drill(cam, (*name == "plated").then_some(&paths), holes)?,
                            )?;
                        }
                    }
                    if tools.iter().any(|(_, holes)| !holes.is_empty()) {
                        add(
                            "drill-report.csv",
                            tool_report(&centers(cam, &tools, &paths)?, cam.0.is_some()).as_bytes(),
                        )?;
                    }
                }
                G::Fabrication => {
                    if !crate::outputs::FAB
                        .iter()
                        .any(|k| job.fabrication_enabled(*k))
                    {
                        return Err(ExportError::Layout("Choose fabrication group members"));
                    }
                    use eda_model::project::FabricationOutput as F;
                    let enabled = |f| state.output_job.fabrication_enabled(f);
                    if [
                        F::DrillDrawingTop,
                        F::DrillDrawingBottom,
                        F::DrillGuide,
                        F::DrillCoordinates,
                    ]
                    .into_iter()
                    .any(enabled)
                    {
                        let plot = crate::drill_drawing::Plot::new(state)?;
                        for (key, file, bottom, guide) in [
                            (F::DrillDrawingTop, "drill-drawing-top.svg", false, false),
                            (
                                F::DrillDrawingBottom,
                                "drill-drawing-bottom.svg",
                                true,
                                false,
                            ),
                            (F::DrillGuide, "drill-guide.svg", false, true),
                        ] {
                            if enabled(key) {
                                add(file, plot.svg(bottom, guide).as_bytes())?;
                            }
                        }
                        if enabled(F::DrillCoordinates) {
                            add("drill-coordinates.csv", plot.coordinates().as_bytes())?;
                        }
                    }
                    if enabled(F::TestCoverage) {
                        add(
                            "testpoint-coverage.csv",
                            crate::testpoints::coverage_report(state).as_bytes(),
                        )?;
                    }
                    if enabled(F::IpcNetlist) {
                        add(
                            "electrical-test.ipc",
                            crate::ipc_netlist::generate(state)?.as_bytes(),
                        )?;
                    }
                }
                G::PickPlace => {
                    let report = job.report(generator);
                    if report.is_some_and(|r| r.text) {
                        add(
                            "pick-place.txt",
                            crate::assembly::placement_text(state).as_bytes(),
                        )?
                    }
                    if report.is_some_and(|r| r.omit_csv) {
                        continue;
                    }
                    add(
                        "pick-place.csv",
                        crate::assembly::pick_place(state).as_bytes(),
                    )?;
                }
                G::Bom => {
                    add(
                        "bill-of-materials.csv",
                        crate::assembly::bom_csv(state).as_bytes(),
                    )?;
                }
                G::Consolidated => {
                    add(
                        "consolidated-bom.csv",
                        crate::variants::consolidated_bom(state).as_bytes(),
                    )?;
                }
                G::Variants => {
                    add(
                        "variant-report.html",
                        crate::variants::detail_report(state, variant).as_bytes(),
                    )?;
                }
                G::Drawings => {
                    for (bottom, file) in
                        [(false, "assembly-top.svg"), (true, "assembly-bottom.svg")]
                    {
                        add(
                            file,
                            crate::assembly_drawing::drawing(state, bottom).as_bytes(),
                        )?;
                    }
                }
                G::FabTests => add(
                    "fabrication-testpoints.csv",
                    crate::testpoints::contacts(state, crate::testpoints::Stage::Fabrication)
                        .as_bytes(),
                )?,
                G::AssemblyTests => add(
                    "assembly-testpoints.csv",
                    crate::testpoints::contacts(state, crate::testpoints::Stage::Assembly)
                        .as_bytes(),
                )?,
                G::SchematicPrints | G::PcbPrints | G::Draftsman => {
                    return Err(ExportError::Layout("Choose a PDF container"));
                }
                G::CopyFiles => {
                    if profile.copies.is_empty() {
                        return Err(ExportError::Layout("Configure Copy Files"));
                    }
                    for n in &profile.copies {
                        add(
                            n,
                            copies.and_then(|m| m.get(n)).ok_or(ExportError::Layout(
                                "Missing project file for Copy Files",
                            ))?,
                        )?;
                    }
                }
                G::Drc | G::Erc => {
                    let findings = if generator == G::Drc {
                        drc(state)
                    } else {
                        crate::checks::erc(state)
                    };
                    let status = crate::release::status(&findings);
                    checks.insert(
                        if generator == G::Drc { "drc" } else { "erc" }.to_owned(),
                        status.to_owned(),
                    );
                    let report = serde_json::json!({ "project_revision": revision, "document_revisions": document_revisions, "findings": findings,"status":status });
                    add(
                        if generator == G::Drc {
                            "drc.json"
                        } else {
                            "erc.json"
                        },
                        &serde_json::to_vec_pretty(&report)?,
                    )?;
                }
            }
        }
        if (container.is_some() || direct.is_some()) && files.is_empty() {
            return Err(ExportError::Layout(
                "NC Drill found no holes. Add drilled features or enable another output.",
            ));
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let manifest = OutputManifest {
            fabrication: cam.0.map(|registration| Fabrication {
                registration,
                grid_nm: cam.nm(),
                layers: if order.contains(&G::Gerber) {
                    job.gerber_layers.clone()
                } else {
                    vec![]
                },
                programs: pairs,
                direct_destination: direct.map(|_| destination.to_owned()),
            }),
            project_id: state.manifest.id,
            project_revision: revision,
            document_revisions,
            job_id: profile.id,
            container,
            populations,
            assembly_variant: state
                .output_job
                .variant_id
                .zip(variant)
                .filter(|_| shared_population)
                .map(|(id, v)| ReleasedVariant {
                    id,
                    name: v.name.clone(),
                    manifest_revision: state.manifest.revision,
                }),
            job_settings_sha256: hash(&serde_json::to_vec(&state.output_job)?),
            validation_status: validation_status(&checks).into(),
            checks,
            files,
        };
        add_manifest(&temp, &manifest)?;
        Ok(manifest)
    })();
    match operation {
        Ok(manifest) => {
            let publish = || -> Result<(), ExportError> {
                before_publish()?;
                reject_links(destination)?;
                if destination.exists() {
                    fs::remove_dir(destination)?;
                }
                fs::rename(&temp, destination)?;
                Ok(())
            };
            if let Err(e) = publish() {
                let _ = fs::remove_dir_all(&temp);
                return Err(e);
            }
            Ok(manifest)
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&temp);
            Err(error)
        }
    }
}

fn add_manifest(directory: &Path, manifest: &OutputManifest) -> Result<(), ExportError> {
    let bytes = serde_json::to_vec_pretty(manifest)?;
    let mut file = fs::File::create_new(directory.join("output_manifest.json"))?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}

#[test]
fn one_nanometre_pour_jog_keeps_its_tip_and_unique_nearest_mouth() {
    use eda_model::outputs::Grid;
    let cam = Cam(Some(Registration {
        format: Grid::Mm46,
        absolute: false,
        origin_nm: [42_000_000, -11_000_000],
        ..Default::default()
    }));
    // Half a grid step off a long diagonal. Both endpoints round to
    // (0,0), but the two sides are distinct in the generated offset.
    let nm = [
        [-1000., -1000.],
        [-0.14, -0.35],
        [-185.39, 184.91],
        [-184.92, 185.54],
        [0.497, 0.122],
        [1000., 1000.],
        [-1000., 1000.],
    ];
    let grid = |raw: &[[f64; 2]]| {
        raw.iter()
            .map(|&[x, y]| cam.point(P { x, y }).unwrap())
            .collect::<Vec<_>>()
    };
    for rotation in 0..4 {
        for reverse in [false, true] {
            let mut raw = nm.map(|[mut x, mut y]| {
                for _ in 0..rotation {
                    (x, y) = (-y, x);
                }
                [(x + 42e6) / 2.54, (y - 11e6) / 2.54]
            });
            if reverse {
                raw.reverse();
            }
            raw.rotate_left(3);
            let mut result = grid(&raw);
            let before = result.clone();
            assert!(!crate::board_shape::valid_outline(&result));
            assert!(round_pour_jogs(cam, &raw, &mut result));
            assert!(crate::board_shape::valid_outline(&result));
            let corrections = result
                .iter()
                .zip(before)
                .filter(|(a, b)| **a != *b)
                .collect::<Vec<_>>();
            assert_eq!(corrections.len(), 1);
            let (q, original) = corrections[0];
            assert_eq!((q.x - original.x).abs() + (q.y - original.y).abs(), 1);
            for (at, &[x, y]) in result.iter().zip(&raw) {
                let (u, v) = cam.physical(*at);
                assert!((x * 2.54 - u as f64).abs() <= 1. && (y * 2.54 - v as f64).abs() <= 1.);
            }
        }
    }
    // Two candidate jogs share their best endpoint. A sequential pass
    // could move the same coordinate twice or depend on traversal order.
    let mut shared = nm[..5].to_vec();
    shared.extend([
        [185.39, -100.91],
        [184.92, -101.54],
        [-0.28, -0.07],
        nm[5],
        nm[6],
    ]);
    for p in &mut shared {
        *p = p.map(|x| x / 2.54);
    }
    for _ in 0..2 {
        let mut result = grid(&shared);
        assert!(!round_pour_jogs(cam, &shared, &mut result));
        assert_eq!(result, grid(&shared));
        shared.reverse();
    }
    for kind in ["pinch", "crossing", "ambiguous", "collapsed", "coarse"] {
        let mut raw = nm;
        match kind {
            "pinch" => raw[1] = raw[4],
            "crossing" => raw.swap(2, 3),
            "ambiguous" => {
                raw[1] = [-0.4, -0.1];
                raw[4] = [0.4, 0.1];
            }
            "collapsed" => raw[3] = raw[2],
            _ => (),
        }
        let raw = raw.map(|[x, y]| [x / 2.54, y / 2.54]);
        let mut result = grid(&raw);
        let selected = if kind == "coarse" {
            Cam::default()
        } else {
            cam
        };
        assert!(!round_pour_jogs(selected, &raw, &mut result), "{kind}");
        assert!(!crate::board_shape::valid_outline(&result));
    }
}

#[test]
fn diagonal_pour_tip_keeps_both_endpoints_and_rejects_ambiguous_mouths() {
    use eda_model::{Point, outputs::Grid};
    let cam = Cam(Some(Registration {
        format: Grid::Mm46,
        ..Default::default()
    }));
    // The tip is less than 1 nm across, yet straddles both half-grid
    // lines. Only the first mouth's x coordinate may change.
    let nm = [
        [-1500., 1500.],
        [-0.47, 0.17],
        [120.05, 120.69],
        [120.53, 120.05],
        [0.01, -0.46],
        [1500., -1500.],
        [1500., 1500.],
    ];
    for quarter in 0..4 {
        for mirror in [false, true] {
            for reverse in [false, true] {
                for start in 0..nm.len() {
                    let mut raw = nm.map(|[mut x, mut y]| {
                        if mirror {
                            x = -x;
                        }
                        for _ in 0..quarter {
                            (x, y) = (-y, x);
                        }
                        [x / 2.54, y / 2.54]
                    });
                    let mut expected = raw.map(|[x, y]| cam.point(P { x, y }).unwrap());
                    let mut dx = if mirror { 1 } else { -1 };
                    let mut dy = 0;
                    for _ in 0..quarter {
                        (dx, dy) = (-dy, dx);
                    }
                    expected[1] = Point::new(dx, dy);
                    if reverse {
                        raw.reverse();
                        expected.reverse();
                    }
                    raw.rotate_left(start);
                    expected.rotate_left(start);
                    let (grid, changed) = pour_contour(cam, &raw).unwrap();
                    assert!(changed && crate::board_shape::valid_outline(&grid));
                    assert_eq!(grid, expected);
                }
            }
        }
    }
    for kind in ["pinch", "crossing", "equal", "wide", "coarse"] {
        let mut points = nm;
        match kind {
            "pinch" => points[1] = points[4],
            "crossing" => points.swap(2, 3),
            "equal" => points[4][1] = -0.47,
            "wide" => points[3] = [120.96, 120.01],
            _ => (),
        }
        let raw = points.map(|p| p.map(|v| v / 2.54));
        let mut grid = raw.map(|[x, y]| cam.point(P { x, y }).unwrap());
        let before = grid;
        let selected = if kind == "coarse" {
            Cam::default()
        } else {
            cam
        };
        assert!(!round_pour_jogs(selected, &raw, &mut grid), "{kind}");
        assert_eq!(grid, before);
    }
}

#[test]
fn grid_retraces_cancel_without_repairing_invalid_copper() {
    use eda_model::Point as Q;
    let p = Q::new;
    let mut ring = vec![p(0, 0), p(9, 0), p(8, 0), p(9, 0), p(9, 9), p(0, 9)];
    cancel_retraces(&mut ring);
    assert_eq!(ring, [p(0, 0), p(8, 0), p(9, 0), p(9, 9), p(0, 9)]);
    for mut bad in [
        vec![p(0, 0), p(2, 0), p(1, 0)],
        vec![p(0, 0), p(5, 5), p(5, 0), p(0, 5)],
    ] {
        cancel_retraces(&mut bad);
        assert!(!crate::board_shape::valid_outline(&bad));
    }
}

#[test]
fn validation_requires_board_check_and_distinguishes_warnings() {
    let mut checks = BTreeMap::from([("erc".into(), "passed".into())]);
    assert_eq!(validation_status(&checks), "not_checked");
    checks.insert("drc".into(), "warnings".into());
    assert_eq!(validation_status(&checks), "warnings");
    checks.insert("erc".into(), "failed".into());
    assert_eq!(validation_status(&checks), "validation_failed");
}

#[test]
fn interruption_after_manifest_preserves_empty_destination_and_allows_retry() {
    let s = crate::fixture::power_io();
    let rev = ProjectRevision::new_session();
    let root = tempfile::tempdir().unwrap();
    let dest = root.path().join("empty");
    fs::create_dir(&dest).unwrap();
    let error = stage_set(&s, rev, &dest, None, None, || {
        assert!(
            root.path()
                .read_dir()?
                .flatten()
                .any(|d| d.path().join("output_manifest.json").is_file())
        );
        Err(std::io::ErrorKind::Interrupted.into())
    })
    .unwrap_err();
    assert!(matches!(error,ExportError::Io(e) if e.kind()==std::io::ErrorKind::Interrupted));
    assert_eq!(root.path().read_dir().unwrap().count(), 1);
    assert_eq!(dest.read_dir().unwrap().count(), 0);
    generate(&s, rev, &dest).unwrap();
}

#[test]
fn adjacent_distinct_jogs_keep_their_common_edge() {
    let cam = Cam(Some(Registration {
        format: eda_model::outputs::Grid::Mm46,
        ..Default::default()
    }));
    let mut nm = vec![[-1000., -1000.]];
    for offset in [0., 2000.] {
        for [x, y] in [
            [-0.14, -0.35],
            [-185.39, 184.91],
            [-184.92, 185.54],
            [0.497, 0.122],
        ] {
            nm.push([x + offset, y + offset]);
        }
    }
    nm.extend([[3000., 3000.], [-1000., 3000.]]);
    let mut raw = nm
        .into_iter()
        .map(|p| p.map(|x| x / 2.54))
        .collect::<Vec<_>>();
    for _ in 0..2 {
        for _ in 0..raw.len() {
            let (grid, changed) = pour_contour(cam, &raw).unwrap();
            assert!(changed && grid.len() == raw.len() && crate::board_shape::valid_outline(&grid));
            let nearest = raw.iter().map(|&[x, y]| cam.point(P { x, y }).unwrap());
            assert_eq!(nearest.zip(grid).filter(|(a, b)| a != b).count(), 2);
            raw.rotate_left(1);
        }
        raw.reverse();
    }
}

#[cfg(test)]
mod net_attr_unit_tests {
    use super::*;
    use crate::fixture;
    use eda_model::outputs::{Grid, Registration};

    #[test]
    fn net_field_escapes_reserved_and_non_ascii() {
        assert_eq!(net_field("GND"), "GND");
        assert_eq!(net_field("Net 1"), "Net 1");
        assert_eq!(net_field("A,B"), "A\\u002CB");
        assert_eq!(net_field("P%Q"), "P\\u0025Q");
        assert_eq!(net_field("R*S"), "R\\u002AS");
        assert_eq!(net_field("back\\slash"), "back\\u005Cslash");
        assert_eq!(net_field("µ"), "\\u00B5");
        assert_eq!(net_field("Ω"), "\\u03A9");
        assert_eq!(net_field("🔌"), "\\U0001F50C");
    }

    #[test]
    fn net_to_value_sorts_raw_names_and_joins_fields() {
        assert_eq!(net_to_value([",a", "Z"]), "\\u002Ca,Z");
        assert_eq!(net_to_value(["NetB", "NetA", "NetB", ""]), "NetA,NetB");
        assert_eq!(net_to_value(["", ""]), "");
        assert_eq!(net_to_value(std::iter::empty()), "");
    }

    #[test]
    fn gerber_writes_multinet_in_order_and_resets_on_clear() {
        let mut s = fixture::empty_project("TO-Net");
        let a = Id::new_v4();
        let b = Id::new_v4();
        s.pcb.nets = vec![
            eda_model::Net {
                id: a,
                color: Default::default(),
                member_pad_ids: vec![],
                preserve_loops: false,
                name: "NetA".into(),
            },
            eda_model::Net {
                id: b,
                color: Default::default(),
                member_pad_ids: vec![],
                preserve_loops: false,
                name: "NetB".into(),
            },
        ];
        let reg = Registration {
            x2: true,
            net_attributes: true,
            format: Grid::Mm46,
            ..Default::default()
        };
        let cam = Cam(Some(reg));
        let p = |x: f64, y: f64| P { x, y };
        let rows = vec![
            (
                Item::Draw {
                    exact: false,
                    width: 200000.,
                    from: p(1e6, 1e6),
                    to: p(2e6, 1e6),
                },
                vec![b, a],
            ),
            (Item::Clear(vec![p(0., 0.), p(1., 0.), p(1., 1.)]), vec![a]),
            (
                Item::Draw {
                    exact: false,
                    width: 200000.,
                    from: p(3e6, 3e6),
                    to: p(4e6, 3e6),
                },
                vec![a],
            ),
        ];
        let bytes = gerber(cam, &s, &rows, "bottom_copper").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let to_lines: Vec<_> = text.lines().filter(|l| l.starts_with("%TO.N,")).collect();
        assert_eq!(to_lines, ["%TO.N,NetA,NetB*%", "%TO.N,*%", "%TO.N,NetA*%"]);
    }

    #[test]
    fn gerber_never_emits_to_on_non_copper_or_classic() {
        let s = fixture::empty_project("No-TO");
        let reg = Registration {
            x2: true,
            net_attributes: true,
            format: Grid::Mm46,
            ..Default::default()
        };
        for title in [
            "top_mask",
            "top_silkscreen",
            "board_outline",
            "mechanical_1",
        ] {
            let bytes = gerber(Cam(Some(reg)), &s, &[], title).unwrap();
            assert!(!String::from_utf8(bytes).unwrap().contains("%TO."));
        }
        let classic = Registration {
            net_attributes: true,
            ..Registration::default()
        };
        let bytes = gerber(Cam(Some(classic)), &s, &[], "bottom_copper").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains("%TO.") && !text.contains("%TF."));
    }

    #[test]
    fn x2_default_net_attributes_is_false_and_serde_defaults_when_missing() {
        assert!(!Registration::default().net_attributes);
        let mut value = serde_json::to_value(Registration {
            x2: true,
            ..Registration::default()
        })
        .unwrap();
        assert_eq!(value["net_attributes"], false);
        value.as_object_mut().unwrap().remove("net_attributes");
        let decoded: Registration = serde_json::from_value(value).unwrap();
        assert!(!decoded.net_attributes && decoded.x2);
    }

    #[test]
    fn gerber_x2_opt_in_false_emits_no_to_on_copper() {
        let mut s = fixture::empty_project("OptInOff");
        let n = Id::new_v4();
        s.pcb.nets = vec![eda_model::Net {
            id: n,
            color: Default::default(),
            member_pad_ids: vec![],
            preserve_loops: false,
            name: "GND".into(),
        }];
        let reg = Registration {
            x2: true,
            net_attributes: false,
            format: Grid::Mm46,
            ..Default::default()
        };
        let p = |x: f64, y: f64| P { x, y };
        let rows = vec![(
            Item::Draw {
                exact: false,
                width: 200000.,
                from: p(1e6, 1e6),
                to: p(2e6, 1e6),
            },
            vec![n],
        )];
        let bytes = gerber(Cam(Some(reg)), &s, &rows, "bottom_copper").unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(
            !text.contains("%TO."),
            "default-off X2 must not emit TO: {text}"
        );
        assert!(text.contains("%TF.FileFunction,Copper"));
    }
}

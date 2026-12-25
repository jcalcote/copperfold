//! Footprint-local approximations. +Z is out of the board, Z=0 is the
//! mounting plane. One closed shell per solid, with the housing first.
use super::*;
use crate::library::authoring::mm;
use eda_model::{Point, physical::*, schematic::Body3d};

fn block(x: f64, y: f64, z: f64, w: f64, d: f64, h: f64, round: bool) -> Result<Vec<Tri>> {
    let b = Body3d {
        center: Point::new(mm(x), mm(y)),
        standoff: mm(z),
        width: mm(w),
        depth: mm(d),
        height: mm(h),
        cylindrical: round,
    };
    ensure!(b.valid(), "Check generated solid dimensions");
    Ok(mesh(&b))
}

// Sweep a round or flat lead from a side wall, down to a hole or
// through a second mitre onto a gull-wing foot. Build in the +X half
// and mirror and reverse the winding for the opposite row.
fn formed(
    start: V,
    bend: f64,
    bottom: f64,
    end: Option<f64>,
    width: f64,
    thick: f64,
    round: bool,
) -> Result<Vec<Tri>> {
    let [wall, y, z] = start;
    let sign = wall.signum();
    let r = thick / 2.;
    ensure!(
        bend > wall.abs() + r
            && z - bottom > if end.is_some() { thick } else { r }
            && end.is_none_or(|tip| tip > bend + r),
        "Insufficient space for a formed lead. Check span, case and standoff."
    );
    let n = if round { 16 } else { 4 };
    let mut rings = Vec::new();
    for i in 0..n {
        let (a, b) = if round {
            let (s, c) = (i as f64 * std::f64::consts::TAU / n as f64).sin_cos();
            (c, s)
        } else {
            [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)][i]
        };
        let v = b * r;
        let y = y + a * width / 2.;
        let mut path = vec![[wall, y, z + v], [sign * (bend + v), y, z + v]];
        if let Some(tip) = end {
            path.extend([
                [sign * (bend + v), y, bottom + v],
                [sign * tip, y, bottom + v],
            ]);
        } else {
            path.push([sign * (bend + v), y, bottom]);
        }
        rings.push(path);
    }
    let mut faces = vec![];
    let last = rings[0].len() - 1;
    for i in 0..n {
        let a = &rings[i];
        let b = &rings[(i + 1) % n];
        for j in 0..last {
            faces.extend([[a[j], b[j], b[j + 1]], [a[j], b[j + 1], a[j + 1]]]);
        }
        if i > 0 && i + 1 < n {
            faces.extend([
                [rings[0][0], b[0], a[0]],
                [rings[0][last], a[last], b[last]],
            ]);
        }
    }
    if sign < 0. {
        for f in &mut faces {
            f.swap(1, 2);
        }
    }
    Ok(faces)
}

pub fn package_model(p: &PhysicalPackage) -> Result<Model> {
    let options = p.recipe.body.context("Enable generated 3D body first")?;
    ensure!(
        p.envelope.valid() && !p.terminals.is_empty(),
        "Invalid package envelope or terminals"
    );
    let u = |v: u32| f64::from(v) / 1000.;
    let below = u(options.below_face_um);
    let kind = match &p.recipe.housing {
        Housing::Pattern(p) => Some(p.kind),
        Housing::RadialCan(_) => None,
    };
    let smd = matches!(kind, Some(Kind::Chip | Kind::Soic | Kind::Qfn));
    ensure!(
        if smd {
            below == 0.
        } else {
            (0.01..=100.).contains(&below)
        },
        "Use 0.01–100 mm below the mounting face for through-hole leads, zero for SMD"
    );
    let b = &p.envelope;
    let (w, d, h, z) = (
        length(b.width),
        length(b.depth),
        length(b.height),
        length(b.standoff),
    );
    let axial = matches!(kind, Some(Kind::Axial | Kind::AxialDiode));
    // Chip caps wrap the ends. Extend the outer edges to the maximum case
    // size while keeping the inner edges on the nominal terminations.
    let core = if kind == Some(Kind::Chip) {
        let t = &p.terminals[0];
        let TerminalShape::Contact { width_um, .. } = t.shape else {
            anyhow::bail!("Missing end contact")
        };
        let inner = length(t.center.x).abs() - u(width_um) / 2.;
        ensure!(inner > 0. && inner < w / 2., "Check chip contact length");
        Some(inner)
    } else {
        None
    };
    let metal = (h / 5.).min(0.10);
    let case = if axial {
        // Rotate a vertical cylinder about Y.
        block(0., 0., 0., d, d, w, true)?
            .into_iter()
            .map(|tri| tri.map(|[a, b, c]| [c - w / 2., b, z + d / 2. - a]))
            .collect()
    } else if let Some(inner) = core {
        block(0., 0., z, inner * 2., d, h, false)?
    } else if kind == Some(Kind::Qfn) {
        block(0., 0., z + metal, w, d, h - metal, false)?
    } else {
        mesh(b)
    };
    let mut solids = vec![case];
    for t in &p.terminals {
        let (x, y) = (length(t.center.x), length(t.center.y));
        let shoulder = [x.signum() * w / 2., y, z + h / 2.];
        let lead = match t.shape {
            TerminalShape::RoundLead { diameter_um } => {
                let dia = u(diameter_um);
                if axial {
                    ensure!(dia <= d, "Lead exceeds axial body diameter");
                    formed(shoulder, x.abs(), -below, None, dia, dia, true)?
                } else {
                    block(x, y, -below, dia, dia, z + below, true)?
                }
            }
            TerminalShape::FlatLead {
                width_um,
                thickness_um,
            } => {
                let (a, b) = (u(width_um), u(thickness_um));
                if kind == Some(Kind::Dip) {
                    ensure!(b <= h, "Lead thicker than body");
                    formed(shoulder, x.abs(), -below, None, a, b, false)?
                } else {
                    block(x, y, -below, a, b, z + below, false)?
                }
            }
            TerminalShape::Contact { width_um, depth_um } => {
                let (a, b) = (u(width_um), u(depth_um));
                if kind == Some(Kind::Soic) {
                    let heel = x.abs() - a / 2.;
                    formed(shoulder, heel, metal / 2., Some(heel + a), b, metal, false)?
                } else {
                    if let Some(inner) = core {
                        let width = w / 2. - inner;
                        block(
                            x.signum() * (inner + width / 2.),
                            y,
                            0.,
                            width,
                            b,
                            z + h,
                            false,
                        )?
                    } else {
                        block(x, y, 0., a, b, z + metal, false)?
                    }
                }
            }
        };
        solids.push(lead);
    }
    Ok(Model {
        solids,
        ..Default::default()
    })
}

impl Model {
    pub fn bounds(&self) -> Bounds {
        bounds(self.meshes().flatten().flatten().copied())
    }
}

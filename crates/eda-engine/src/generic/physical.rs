//! Dimension-driven packages. No IPC compliance is implied by the
//! editable diametral allowance and annular ring policy.
use super::*;
mod pattern;
mod sizing;
use eda_model::{Footprint, physical::*, schematic::Body3d, stack::native_um};
pub(super) use pattern::perimeter;
pub use sizing::{Sizing, calculate, calculation_example, supports_calculation};

fn check_source(s: &Source) -> Result<()> {
    ensure!(
        s.page != Some(0)
            && [&s.document, &s.revision, &s.drawing]
                .iter()
                .all(|v| v.len() <= 256 && !v.contains(char::is_control)),
        "Check drawing reference and page"
    );
    ensure!(
        !s.confirmed || !s.document.trim().is_empty(),
        "Identify the source before confirming dimensions"
    );
    Ok(())
}
pub fn generate(recipe: &Recipe) -> Result<Footprint> {
    let mut fp = generate_lands(recipe)?;
    if recipe.body.is_some() {
        crate::mechanical::package_model(
            fp.details
                .physical
                .as_ref()
                .context("Missing physical package")?,
        )?;
        fp.name.push_str(" · 3D");
    }
    Ok(fp)
}
fn generate_lands(recipe: &Recipe) -> Result<Footprint> {
    ensure!(
        recipe.generator == 1,
        "Unknown generator revision. Keep the stored footprint."
    );
    ensure!(
        !recipe.designation.trim().is_empty()
            && [&recipe.designation, &recipe.revision]
                .iter()
                .all(|v| v.len() <= 96 && !v.contains(char::is_control)),
        "Enter a short package designation and revision"
    );
    check_source(&recipe.source)?;
    for (name, d) in measurements(&recipe.housing) {
        ensure!(
            d.ordered()
                && [d.min_um, d.nominal_um, d.max_um]
                    .into_iter()
                    .flatten()
                    .all(|v| v <= 500000 && (v > 0 || name == "Standoff")),
            "Check {name} limits and units"
        );
        if let Some(s) = &d.source {
            check_source(s)?;
        }
    }
    let sizing = calculate(recipe)?;
    let c = match &recipe.housing {
        Housing::Pattern(p) => return pattern::generate_pattern(recipe, p, sizing),
        Housing::RadialCan(c) => c,
    };
    let diameter = c
        .diameter
        .upper()
        .context("Body diameter needs a nominal or maximum value")?;
    let height = c
        .height
        .upper()
        .context("Case height needs a nominal or maximum value")?;
    let stand = c
        .standoff
        .upper()
        .context("Specify standoff, including zero for flush mounting")?;
    let pitch = c
        .pitch
        .nominal_um
        .context("Specify nominal terminal pitch")?;
    let lead = c
        .lead
        .upper()
        .context("Specify nominal or maximum lead diameter")?;
    ensure!(
        c.pitch.min_um.unwrap_or(pitch) > lead
            && c.pitch.upper().unwrap_or(pitch) + lead
                <= c.diameter
                    .min_um
                    .or(c.diameter.nominal_um)
                    .unwrap_or(diameter),
        "Check lead spacing against case diameter"
    );
    let (hole, land) = through_lands(recipe, lead)?;
    let array = PadArray {
        columns: 2,
        pitch_x_um: pitch,
        mirror: c.positive_right,
        width_um: land,
        height_um: land,
        drill_um: hole,
        body: Some(PackageBody {
            width_um: diameter,
            height_um: diameter,
            round: true,
            courtyard_um: recipe.courtyard_um,
            clearance_um: recipe.silk_clearance_um,
            mark: PackageMark::Positive,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut fp = materialize(recipe, &[array])?;
    fp.name = format!(
        "{} D{:.3} H{:.3} P{:.3} mm · {}",
        recipe.designation,
        diameter as f64 / 1000.,
        (height + stand) as f64 / 1000.,
        pitch as f64 / 1000.,
        recipe.revision
    );
    let envelope = Body3d {
        center: Point::default(),
        width: native_um(diameter),
        depth: native_um(diameter),
        height: native_um(height),
        standoff: native_um(stand),
        cylindrical: true,
    };
    ensure!(envelope.valid(), "Invalid mounted envelope");
    let terminals = fp
        .pads
        .iter()
        .map(|pad| Terminal {
            pad_number: pad.number.clone(),
            center: pad.position,
            shape: TerminalShape::RoundLead { diameter_um: lead },
        })
        .collect();
    fp.details.physical = Some(Box::new(PhysicalPackage {
        terminals,
        recipe: recipe.clone(),
        envelope,
    }));
    Ok(fp)
}

fn materialize(recipe: &Recipe, arrays: &[PadArray]) -> Result<Footprint> {
    let key = format!(
        "physical-v1-{:x}",
        Sha256::digest(serde_json::to_vec(recipe)?)
    );
    arrays::materialize_keyed(arrays, None, Some(key))
}
fn through_lands(recipe: &Recipe, lead: u32) -> Result<(u32, u32)> {
    let (hole, land) = match recipe.lands {
        Lands::Surface { .. } => anyhow::bail!("Through-hole package requires drilled lands"),
        Lands::Calculated {
            diametral_allowance_um: a,
            annular_ring_um: r,
        } => {
            ensure!(a <= 50000 && r <= 50000, "Check allowance and ring");
            let hole = lead + a;
            (hole, hole + 2 * r)
        }
        Lands::Custom {
            finished_hole_um,
            land_um,
        } => (finished_hole_um, land_um),
        Lands::Manufacturer {
            finished_hole_um,
            land_um,
        } => {
            ensure!(
                !recipe.source.document.trim().is_empty(),
                "Identify the manufacturer's land drawing"
            );
            (finished_hole_um, land_um)
        }
    };
    ensure!(
        hole > lead,
        "Finished hole must clear the specified lead diameter"
    );
    Ok((hole, land))
}
pub fn measurements(h: &Housing) -> Vec<(&'static str, &Dimension)> {
    match h {
        Housing::Pattern(p) => p.dimensions.iter().map(|(k, d)| (k.label(), d)).collect(),
        Housing::RadialCan(c) => vec![
            ("Diameter", &c.diameter),
            ("Case height", &c.height),
            ("Standoff", &c.standoff),
            ("Lead pitch", &c.pitch),
            ("Lead diameter", &c.lead),
        ],
    }
}

#[derive(Default, Serialize)]
pub struct Review {
    pub sizing: Option<Sizing>,
    pub electrical: Vec<String>,
    pub mechanical: Vec<String>,
    pub changes: Vec<String>,
    pub unknown: Vec<String>,
}

pub fn review(state: &ProjectState, component: Option<Id>, spec: &Spec) -> Result<Review> {
    let fp = spec.footprint()?;
    let package = fp
        .details
        .physical
        .as_ref()
        .context("Choose a physical package")?;
    let housing = &package.recipe.housing;
    let mut out = Review {
        sizing: calculate(&package.recipe)?,
        ..Default::default()
    };
    if out.sizing.is_some_and(|s| s.overridden) {
        out.changes
            .push("Manual land override active · compare against calculated dimensions".into());
    }
    let mut no_limit = Vec::new();
    let mut unverified = Vec::new();
    for (name, d) in measurements(housing) {
        if d.max_um.is_none() {
            no_limit.push(name);
        }
        if !d
            .source
            .as_ref()
            .unwrap_or(&package.recipe.source)
            .confirmed
        {
            unverified.push(name);
        }
    }
    for (heading, fields) in [
        ("Maximum unspecified", no_limit),
        ("Source unverified", unverified),
    ] {
        if !fields.is_empty() {
            out.unknown
                .push(format!("{heading} · {}", fields.join(", ")));
        }
    }
    if let Some(lead) = package.terminals[0].shape.lead_diameter() {
        // Opposite endpoints see half the total span error. Compare the full
        // span error to the diametral clearance, including both axes for DIP.
        let deviation = |d: &Dimension| {
            let nominal = d.nominal_um.unwrap_or_default();
            [d.min_um, d.max_um]
                .into_iter()
                .flatten()
                .map(|v| v.abs_diff(nominal))
                .max()
                .unwrap_or(0)
        };
        let error = match housing {
            Housing::RadialCan(c) => deviation(&c.pitch),
            Housing::Pattern(p) => {
                let along = deviation(&p.dimensions[&Measure::Pitch]);
                if p.kind == Kind::Dip {
                    f64::from(along * u32::from(p.pins / 2 - 1))
                        .hypot(f64::from(deviation(&p.dimensions[&Measure::Span])))
                        .ceil() as u32
                } else {
                    along * u32::from(p.pins - 1)
                }
            }
        };
        if native_um(lead + error) > fp.pads[0].drill {
            out.mechanical.push(
                "Lead pitch tolerance exceeds available hole clearance · review lead forming"
                    .into(),
            );
        }
    }
    if spec.ratings.voltage_mv == 0 && matches!(spec.family.as_str(), "electro" | "c" | "film") {
        out.unknown.push("Rated voltage unknown".into());
    }
    let limit = crate::mechanical::rules(state)[1];
    if limit == 0. {
        out.unknown.push("No board height limit configured".into());
    }
    let bodies = crate::mechanical::footprint_bodies(state, &fp)?;
    if bodies.iter().any(|b| !b.solid()) {
        out.unknown
            .push("Incomplete STEP coverage · review hidden, missing or preview bodies".into());
    }
    let visible = || {
        bodies.iter().filter(|b| !b.hidden).filter_map(|b| {
            b.model
                .as_ref()
                .map(|m| (b.placement, m.meshes().flatten().flatten().copied()))
        })
    };
    let h = crate::mechanical::bounds(
        visible().flat_map(|(p, vertices)| vertices.map(move |v| p.apply(v))),
    )[1][2];
    if let Some(m) = crate::mechanical::linked(state, fp.id) {
        out.changes.push(format!(
            "Attached STEP {} takes precedence for board checks",
            m.name
        ));
    }
    if limit > 0. && h > limit + 0.00001 {
        out.mechanical
            .push(format!("Mounted height {h:.3} exceeds {limit:.3} mm"));
    }
    if let Some(id) = component {
        let part = state
            .schematic
            .components
            .iter()
            .find(|p| p.id == id)
            .context("Unknown component")?;
        let old = Spec::from_component(state, part).context("Choose a generic component")?;
        ensure!(old.family == spec.family, "Different component family");
        if matches!(spec.family.as_str(), "c" | "film" | "electro" | "r") {
            if crate::simulation::passive(&old.value)? != crate::simulation::passive(&spec.value)? {
                out.electrical.push(
                    if spec.family == "r" {
                        "Resistance differs"
                    } else {
                        "Capacitance differs"
                    }
                    .into(),
                );
            }
        } else if old.value != spec.value {
            out.electrical.push("Component value differs".into());
        }
        if spec.ratings.power_mw < old.ratings.power_mw {
            out.electrical
                .push("Power rating reduced or unspecified".into());
        }
        if spec.ratings.current_ma < old.ratings.current_ma {
            out.electrical
                .push("Current rating reduced or unspecified".into());
        }
        if spec.ratings.voltage_mv < old.ratings.voltage_mv {
            out.electrical
                .push("Voltage rating reduced or unspecified".into());
        }
        if old.ratings.tolerance_ppm > 0
            && (spec.ratings.tolerance_ppm == 0
                || spec.ratings.tolerance_ppm > old.ratings.tolerance_ppm)
        {
            out.electrical
                .push("Tolerance relaxed or unspecified".into());
        }
        if let Some(prior) = state
            .footprints
            .footprints
            .iter()
            .find(|f| Some(f.id) == part.footprint_id)
        {
            if prior.id != fp.id {
                out.changes
                    .push("New project footprint variant · review ECO".into());
            }
            if prior.pads.len() != fp.pads.len() {
                out.changes
                    .push("Pin count changed · replace component".into());
            } else if prior
                .pads
                .iter()
                .zip(&fp.pads)
                .any(|(a, b)| a.position != b.position || a.number != b.number)
            {
                out.changes.push(
                    "Pitch changed or pad positions differ · replace footprint and check routing"
                        .into(),
                );
            }
            if prior
                .pads
                .iter()
                .zip(&fp.pads)
                .any(|(a, b)| (a.drill == 0) != (b.drill == 0))
            {
                out.changes
                    .push("Mounting technology changed · review holes and routing".into());
            }
            if prior.pads.iter().zip(&package.terminals).any(|(pad, t)| {
                pad.drill > 0
                    && t.shape
                        .lead_diameter()
                        .is_some_and(|v| pad.drill <= native_um(v))
            }) {
                out.mechanical
                    .push("Lead does not clear existing hole".into());
            }
            if let Some(p) = &prior.details.physical {
                if let (Housing::RadialCan(c), Housing::RadialCan(prev)) =
                    (housing, &p.recipe.housing)
                    && c.positive_right != prev.positive_right
                {
                    out.electrical
                        .push("Polarity reversed · verify pad 1 (+) and pad 2 (−)".into());
                }
                if generate(&p.recipe).as_ref().ok() != Some(prior) {
                    out.changes.push("Stored artwork or model differs from generated geometry. Retain the original and review any replacement.".into());
                }
            }
        }
        if let Some(existing) = state
            .pcb
            .components
            .iter()
            .find(|b| b.source_component_id == id)
            && Some(existing.footprint_id) != part.footprint_id
        {
            out.changes.push(
                "PCB footprint differs from schematic · resolve pending ECO before substitution"
                    .into(),
            );
        }
        if let Some(board) = state
            .pcb
            .components
            .iter()
            .find(|b| b.source_component_id == id)
        {
            use crate::mechanical;
            let scene = mechanical::Scene::build(state, None)?;
            let [thickness, _, gap] = scene.rules;
            let proposed = visible()
                .map(|(p, vertices)| {
                    mechanical::bounds(vertices.map(|v| p.mounted(board, thickness, v)))
                })
                .collect::<Vec<_>>();
            let mut missing = 0;
            for other in scene.parts.iter().filter(|o| o.fitted && o.id != board.id) {
                if other.occurrences.iter().any(|&a| {
                    proposed
                        .iter()
                        .any(|&b| mechanical::possible_conflict(a, b, gap))
                }) {
                    out.mechanical.push(format!(
                        "{} / {} possible clearance conflict",
                        board.designator, other.name
                    ));
                }
                if other.missing() || other.hidden() > 0 || other.previews() > 0 {
                    missing += 1;
                }
            }
            if missing > 0 {
                out.unknown.push(format!(
                    "{missing} unmodeled board parts · clearance incomplete"
                ));
            }
        } else {
            out.unknown
                .push("Place on PCB to check neighboring bodies".into());
        }
    }
    Ok(out)
}

//! Dimension-driven radial packages. No IPC compliance is implied by the
//! editable diametral allowance and annular ring policy.
use super::*;
use eda_model::{Footprint, physical::*, schematic::Body3d, stack::native_um};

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
    let Housing::RadialCan(c) = &recipe.housing;
    for (name, d) in measurements(c) {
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
        pitch > lead && pitch + lead <= diameter,
        "Check lead spacing against case diameter"
    );
    let (hole, land) = match recipe.lands {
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
    let key = format!(
        "physical-v1-{:x}",
        Sha256::digest(serde_json::to_vec(recipe)?)
    );
    let mut fp = arrays::materialize_keyed(&[array], None, Some(key))?;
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

pub fn measurements(c: &RadialCan) -> [(&'static str, &Dimension); 5] {
    [
        ("Diameter", &c.diameter),
        ("Case height", &c.height),
        ("Standoff", &c.standoff),
        ("Lead pitch", &c.pitch),
        ("Lead diameter", &c.lead),
    ]
}

#[derive(Default, Serialize)]
pub struct Review {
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
    let Housing::RadialCan(c) = &package.recipe.housing;
    let mut out = Review::default();
    let mut no_limit = Vec::new();
    let mut unverified = Vec::new();
    for (name, d) in measurements(c) {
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
    let pitch = c.pitch.nominal_um.context("Missing nominal lead pitch")?;
    let lead = c.lead.upper().context("Missing lead diameter")?;
    if [c.pitch.min_um, c.pitch.max_um]
        .into_iter()
        .flatten()
        .any(|v| native_um(v.abs_diff(pitch) + lead) > fp.pads[0].drill)
    {
        out.mechanical.push(
            "Lead pitch tolerance exceeds available hole clearance · review lead forming".into(),
        );
    }
    if spec.ratings.voltage_mv == 0 {
        out.unknown.push("Rated voltage unknown".into());
    }
    let limit = crate::mechanical::rules(state)[1];
    if limit == 0. {
        out.unknown.push("No board height limit configured".into());
    }
    let h = crate::library::authoring::length(package.envelope.height + package.envelope.standoff);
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
        if crate::simulation::passive(&old.value)? != crate::simulation::passive(&spec.value)? {
            out.electrical.push("Capacitance differs".into());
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
            if prior
                .pads
                .first()
                .is_some_and(|p| p.drill <= native_um(lead))
            {
                out.mechanical
                    .push("Lead does not clear existing hole".into());
            }
            if let Some(p) = &prior.details.physical {
                let Housing::RadialCan(prev) = &p.recipe.housing;
                if c.pitch.nominal_um != prev.pitch.nominal_um {
                    out.changes
                        .push("Pitch changed · replace footprint and check routing".into());
                }
                if c.positive_right != prev.positive_right {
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
            use crate::mechanical::{self, Placement};
            let scene = mechanical::Scene::build(state, None)?;
            let [thickness, _, gap] = scene.rules;
            let proposed = mechanical::bounds(
                crate::library::authoring::mesh(&package.envelope)
                    .into_iter()
                    .flatten()
                    .map(|v| Placement::default().mounted(board, thickness, v)),
            );
            let mut missing = 0;
            for other in scene.parts.iter().filter(|o| o.fitted && o.id != board.id) {
                if let Some(bounds) = other.bounds {
                    if mechanical::possible_conflict(bounds, proposed, gap) {
                        out.mechanical.push(format!(
                            "{} / {} possible clearance conflict",
                            board.designator, other.name
                        ));
                    }
                } else {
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

//! Project-owned single-unit components. Editing is isolated until SaveCustomPart.
use super::LibraryPart;
use crate::simulation::spice;
use anyhow::{Context, Result, ensure};
use eda_model::{
    ElectricalType, FootprintPad, Id, PadShape, Pin, Point, ProjectState, Symbol,
    schematic::{Body3d, ImportOrigin, SymbolStroke},
};
use std::{collections::HashSet, fmt::Write};

pub(crate) const PROVIDER: &str = "copperfold.custom";
pub fn mm(v: f64) -> i64 {
    (v * 50_000_000. / 127.).round() as i64
}
pub fn length(v: i64) -> f64 {
    v as f64 * 127. / 50_000_000.
}
pub fn body() -> Body3d {
    Body3d {
        center: Point::default(),
        width: mm(4.),
        depth: mm(2.),
        height: mm(1.5),
        standoff: 0,
        cylindrical: false,
    }
}
pub fn blank() -> LibraryPart {
    let mut fp =
        crate::fixture::two_pad("Custom-2", "2.54", ("1.6", "1.6"), "0.8", PadShape::Circle);
    fp.pads[0].position.x = mm(-1.27);
    fp.pads[1].position.x = mm(1.27);
    let symbol = Symbol {
        display: Default::default(),
        view: None,
        id: Id::new_v4(),
        name: "Custom".into(),
        unit: None,
        pin_name_offset: None,
        annotations: vec![],
        artwork: vec![SymbolStroke {
            ink: eda_model::schematic::SymbolInk {
                background: true,
                ..Default::default()
            },
            id: Id::new_v4(),
            width: mm(0.25),
            filled: true,
            vertices: vec![(-1, -1), (1, -1), (1, 1), (-1, 1), (-1, -1)]
                .into_iter()
                .map(|(x, y)| Point::new(x * 1_000_000, y * 1_000_000))
                .collect(),
        }],
        import: Some(ImportOrigin {
            parameters: Default::default(),
            references: Default::default(),
            datasheet_pdf: vec![],
            provider: PROVIDER.into(),
            device_key: Id::new_v4().to_string(),
            revision: Id::new_v4().to_string(),
            prefix: "U".into(),
            footprint_id: fp.id,
            bodies: vec![],
            step_model: None,
            spice_models: vec![],
            source_notice: None,
            alternate_footprint_ids: vec![],
        }),
        pins: vec![
            Pin {
                lead: Some(Point::new(mm(2.54), 0)),
                ..pin("1", Point::new(-2_000_000, 0))
            },
            Pin {
                lead: Some(Point::new(mm(-2.54), 0)),
                ..pin("2", Point::new(2_000_000, 0))
            },
        ],
    };
    LibraryPart {
        symbol,
        footprint: fp,
        notices: vec![],
        other_units: vec![],
        alternates: vec![],
    }
}
pub fn pin(number: &str, position: Point) -> Pin {
    Pin {
        id: Id::new_v4(),
        number: number.into(),
        name: number.into(),
        position,
        required: true,
        hidden: false,
        shared: false,
        hidden_net: None,
        lead: None,
        additional_pad_numbers: vec![],
        inversion: None,
        electrical_type: ElectricalType::Passive,
    }
}
pub fn pad(template: &FootprintPad, number: &str, position: Point) -> FootprintPad {
    FootprintPad {
        id: Id::new_v4(),
        number: number.into(),
        position,
        ..template.clone()
    }
}
pub fn custom(sym: &Symbol) -> bool {
    sym.import.as_ref().is_some_and(|o| o.provider == PROVIDER)
}
pub fn open(state: &ProjectState, symbol: &Symbol) -> Option<LibraryPart> {
    if !custom(symbol) {
        return None;
    }
    let id = symbol.import.as_ref()?.footprint_id;
    let footprint = state
        .footprints
        .footprints
        .iter()
        .find(|fp| fp.id == id)?
        .clone();
    Some(LibraryPart {
        symbol: symbol.clone(),
        footprint,
        notices: vec![],
        other_units: vec![],
        alternates: vec![],
    })
}
/// Create an isolated editable definition from the actual paired owner.
/// Never infer an electrical model from a footprint or a designator.
pub fn placed_copy(state: &ProjectState, owner: Id) -> Result<LibraryPart> {
    let c = state
        .pcb
        .components
        .iter()
        .find(|c| c.id == owner)
        .context("Component no longer placed")?;
    let linked = state
        .schematic
        .components
        .iter()
        .find(|s| {
            s.physical_id() == c.source_component_id && s.footprint_id == Some(c.footprint_id)
        })
        .context("No paired symbol. Open the source library to edit this footprint")?;
    let mut symbol = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == linked.symbol_id)
        .context("Missing paired symbol")?
        .clone();
    let o = symbol
        .import
        .as_mut()
        .context("No paired library definition")?;
    ensure!(
        o.footprint_id == c.footprint_id,
        "Footprint changed. Review ECO before copying"
    );
    // Embedded KiCad symbols can carry an annotated Reference (e.g. U702).
    // Only the detached copy needs a reusable designator prefix.
    if o.provider == "kicad" {
        o.prefix.truncate(
            o.prefix
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .len(),
        );
    }
    o.provider = PROVIDER.into();
    let footprint = state
        .footprints
        .footprints
        .iter()
        .find(|fp| fp.id == c.footprint_id)
        .context("Missing placed footprint")?
        .clone();
    let mut part = LibraryPart {
        symbol,
        footprint,
        other_units: vec![],
        alternates: vec![],
        notices: vec![],
    };
    validate(&part)?;
    duplicate(&mut part);
    let base = part.symbol.name.clone();
    let mut name = format!("{base} Copy");
    let mut n = 2;
    while state
        .symbols
        .symbols
        .iter()
        .any(|s| s.name.eq_ignore_ascii_case(&name))
    {
        name = format!("{base} Copy {n}");
        n += 1;
    }
    part.symbol.name = name;
    part.footprint.name.push_str(" Copy");
    Ok(part)
}
pub fn duplicate(part: &mut LibraryPart) {
    let sym = &mut part.symbol;
    sym.id = Id::new_v4();
    part.footprint.id = Id::new_v4();
    part.footprint.details.step_before_override = None;
    sym.renew_geometry_ids();
    for pad in &mut part.footprint.pads {
        let old = pad.id;
        pad.id = Id::new_v4();
        if let Some(n) = part.footprint.details.jumpers.remove(&old) {
            part.footprint.details.jumpers.insert(pad.id, n);
        }
        for slot in &mut part.footprint.details.slots {
            if slot.pad == old {
                slot.pad = pad.id;
            }
        }
        for region in &mut part.footprint.details.copper {
            if region.pad == Some(old) {
                region.pad = Some(pad.id);
            }
        }
    }
    for stroke in part
        .footprint
        .mask_artwork
        .iter_mut()
        .chain(&mut part.footprint.paste_artwork)
        .chain(&mut part.footprint.details.top_legend)
        .chain(
            part.footprint
                .details
                .copper
                .iter_mut()
                .map(|r| &mut r.outline),
        )
    {
        stroke.id = Id::new_v4();
    }
    for line in &mut part.footprint.legend {
        line.id = Id::new_v4();
    }
    if let Some(o) = &mut sym.import {
        o.device_key = Id::new_v4().to_string();
        o.footprint_id = part.footprint.id;
    }
}
pub fn model(text: &str, pins: &[String]) -> Result<spice::SpiceAsset> {
    let mut assets = spice::discover("Custom.lib", text)?;
    ensure!(assets.len() == 1, "Define one top-level simulation model");
    let mut asset = assets.remove(0);
    let def = spice::definition(&asset)?;
    ensure!(
        def.valid_mapping(pins),
        "Map the model terminals to pin numbers in order"
    );
    asset.pin_hints = def
        .terminals
        .into_iter()
        .zip(pins.iter().cloned())
        .collect();
    Ok(asset)
}
pub fn validate(part: &LibraryPart) -> Result<()> {
    let sym = &part.symbol;
    let fp = &part.footprint;
    ensure!(
        custom(sym)
            && sym.unit.is_none()
            && part.other_units.is_empty()
            && part.alternates.is_empty(),
        "Expected a single Copperfold custom component"
    );
    let o = sym.import.as_ref().context("No component identity")?;
    ensure!(
        !o.prefix.is_empty() && o.prefix.chars().all(|c| c.is_ascii_alphabetic()),
        "Enter a letter prefix such as U or R"
    );
    ensure!(
        o.bodies.len() <= 256 && o.bodies.iter().all(Body3d::valid),
        "Check body dimensions"
    );
    ensure!(
        o.spice_models.len() <= 1 && o.step_model.is_none() && o.alternate_footprint_ids.is_empty(),
        "Unsupported model set"
    );
    if let Some(m) = &fp.details.step {
        crate::mechanical::validate_edit(m)?;
    }
    let valid = |p: Point| {
        [p.x, p.y]
            .iter()
            .all(|n| (-400_000_000..=400_000_000).contains(n))
    };
    let mut pins = HashSet::new();
    let mut pin_ids = HashSet::new();
    for p in &sym.pins {
        ensure!(
            pin_ids.insert(p.id),
            "Duplicate symbol pin identity at pin {}",
            p.number
        );
        ensure!(
            p.valid_lead(),
            "Check length and orientation of pin {}",
            p.number
        );
        ensure!(
            valid(p.position) && pins.insert(p.position),
            "Invalid or stacked pin {}",
            p.number
        );
        ensure!(
            !p.number.trim().is_empty() && !p.number.contains(char::is_whitespace),
            "Invalid pin number"
        );
    }
    ensure!(!sym.artwork.is_empty(), "Draw a symbol outline");
    // Native zero-width symbol strokes represent a hairline or a fill without
    // an outline. PCB overlay strokes always need an explicit width.
    for (layer, minimum, width, vertices) in sym
        .artwork
        .iter()
        .map(|l| ("Symbol artwork", 0, l.width, &l.vertices))
        .chain(
            fp.legend
                .iter()
                .map(|l| ("PCB overlay", 1, l.width, &l.vertices)),
        )
    {
        ensure!(
            (minimum..=mm(10.)).contains(&width)
                && vertices.len() >= 2
                && vertices.iter().all(|p| valid(*p))
                && vertices.windows(2).all(|w| w[0] != w[1]),
            "{layer} · Check line length, position and stroke width"
        );
    }
    for g in sym.artwork.iter().filter(|g| g.filled) {
        super::librepcb::validate_symbol_fill(&mut g.vertices.clone())?;
    }
    let mut pads = HashSet::new();
    for p in &fp.pads {
        ensure!(
            pads.insert(&p.number) && valid(p.position),
            "Duplicate or invalid pad {}",
            p.number
        );
        if p.drill > 0 {
            let slot = fp.details.slots.iter().find(|s| s.pad == p.id);
            let bore = crate::geometry::placed_bore(p, slot, p.position.into(), 0, false);
            ensure!(
                crate::geometry::placed_land(p, p.position.into(), 0, false).annulus(bore) > 1e-6,
                "Pad {} · Reduce hole diameter, slot length or copper offset to leave copper on every side",
                p.number
            );
        }
        ensure!(
            p.width <= mm(1000.)
                && p.height <= mm(1000.)
                && p.drill < p.width.min(p.height)
                && p.layer_mask == if p.drill > 0 { 3 } else { 1 },
            "Check pad {} size, drill and layer",
            p.number
        );
    }
    for asset in &o.spice_models {
        let def = spice::definition(asset)?;
        let mapped: Vec<_> = def
            .terminals
            .iter()
            .map(|t| asset.pin_hints.get(t).cloned().unwrap_or_default())
            .collect();
        ensure!(
            asset.pin_hints.len() == mapped.len()
                && def.valid_mapping(&mapped)
                && mapped
                    .iter()
                    .all(|n| sym.pins.iter().any(|p| p.number == *n)),
            "SPICE terminal references an unknown or repeated pin"
        );
    }
    part.validate()?;
    for m in &fp.mask_artwork {
        ensure!(
            m.vertices.iter().copied().all(valid)
                && (!m.filled || crate::board_shape::valid_outline(&m.vertices)),
            "Solder Mask · Check corners and nonzero opening size"
        );
    }
    let shapes: Vec<_> = fp
        .pads
        .iter()
        .map(|p| crate::geometry::placed_land(p, p.position.into(), 0, false))
        .collect();
    for (i, a) in shapes.iter().enumerate() {
        for (j, b) in shapes.iter().enumerate().skip(i + 1) {
            ensure!(
                crate::geometry::separation(*a, *b) > 0. && !crate::custom_land::overlap(fp, i, j),
                "Pads {} and {} touch or overlap",
                fp.pads[i].number,
                fp.pads[j].number
            );
        }
    }
    Ok(())
}
/// Called on the command transaction's private copy. The standard import path
/// then checks all project references and records both library documents.
/// A project edit needs an explicit, exclusive model link. Names are labels only.
pub fn owned(s: &ProjectState, id: Id) -> Result<LibraryPart> {
    let symbol = s
        .symbols
        .symbols
        .iter()
        .find(|x| x.id == id)
        .context("Symbol removed. Reopen the library")?;
    let part = open(s, symbol).context(
        "Locked or unpaired entry. Edit in its source library or add a custom component",
    )?;
    validate(&part)?;
    let fp = part.footprint.id;
    ensure!(
        !s.symbols.symbols.iter().any(|other| other.id != id
            && other
                .import
                .as_ref()
                .is_some_and(|o| o.footprint_id == fp || o.alternate_footprint_ids.contains(&fp)))
            && !s
                .symbols
                .catalog_parts
                .iter()
                .any(|c| c.symbol_id == id || c.footprint_id == fp)
            && !s.symbols.swap_groups.contains_key(&id),
        "Shared model or provider link. Resolve the link before editing"
    );
    ensure!(
        !s.schematic
            .components
            .iter()
            .any(|c| (c.symbol_id == id || c.footprint_id == Some(fp))
                && c.part_options.library_revision.is_some()),
        "Linked revision. Update from its library"
    );
    Ok(part)
}

fn in_use(s: &ProjectState, id: Id, fp: Id) -> bool {
    s.schematic
        .components
        .iter()
        .any(|c| c.symbol_id == id || c.footprint_id == Some(fp))
        || s.pcb.components.iter().any(|c| c.footprint_id == fp)
}

pub(crate) fn delete(s: &mut ProjectState, ids: &[Id]) -> Result<crate::commands::ApplyEffects> {
    ensure!(!ids.is_empty(), "Select a component");
    let mut models = HashSet::new();
    for &id in ids {
        let part = owned(s, id)?;
        ensure!(
            !in_use(s, id, part.footprint.id),
            "{} is placed. Remove its instances before deleting",
            part.symbol.name
        );
        ensure!(models.insert(part.footprint.id), "Duplicate selection");
    }
    s.symbols.symbols.retain(|x| !ids.contains(&x.id));
    s.footprints.footprints.retain(|x| !models.contains(&x.id));
    let mut objects = ids.to_vec();
    objects.extend(models);
    Ok((objects, vec![s.symbols.id, s.footprints.id], vec![]))
}

pub(crate) fn prepare_save(
    s: &mut ProjectState,
    part: &LibraryPart,
    previous: Option<&str>,
) -> Result<()> {
    check_save(s, part, previous)?;
    if previous.is_some() {
        s.symbols.symbols.retain(|x| x.id != part.symbol.id);
        s.footprints
            .footprints
            .retain(|x| x.id != part.footprint.id);
    }
    Ok(())
}

/// Check the draft in its project without changing library history.
pub fn check_save(s: &ProjectState, part: &LibraryPart, previous: Option<&str>) -> Result<()> {
    validate(part)?;
    let sym = &part.symbol;
    let fp = &part.footprint;
    ensure!(
        !s.symbols
            .symbols
            .iter()
            .any(|other| other.id != sym.id && other.name.eq_ignore_ascii_case(&sym.name)),
        "Choose a unique component name"
    );
    if let Some(rev) = previous {
        crate::pin_functions::check_update(s, sym).map_err(anyhow::Error::msg)?;
        let mut old = owned(s, sym.id)?;
        let prior = old.symbol.import.as_ref().unwrap();
        ensure!(
            prior.revision == rev
                && old.footprint.id == fp.id
                && prior.device_key == sym.import.as_ref().unwrap().device_key,
            "Component changed. Reopen before saving"
        );
        // A local view can change alongside metadata on a placed part.
        // Compare all other fields, including the footprint identity and pad map.
        // Electrical function and ERC participation do not change connectivity.
        for pin in &mut old.symbol.pins {
            if let Some(new) = sym.pins.iter().find(|p| p.id == pin.id) {
                pin.electrical_type = new.electrical_type;
                pin.required = new.required;
            }
        }
        old.footprint.details.view.clone_from(&fp.details.view);
        let placed = in_use(s, sym.id, fp.id);
        ensure!(
            !placed || (old.symbol.pins == sym.pins && old.footprint == *fp),
            "Component in use. Save a copy for pin or footprint changes"
        );
    } else {
        ensure!(
            !s.symbols.symbols.iter().any(|x| x.id == sym.id)
                && !s.footprints.footprints.iter().any(|x| x.id == fp.id),
            "Already in the library. Edit the component or save a copy"
        );
    }
    Ok(())
}

pub type Vertex = [f64; 3];
/// Closed independent solids in millimeters. The editor and STL share the mesh.
pub fn mesh(b: &Body3d) -> Vec<[Vertex; 3]> {
    if !b.valid() {
        return vec![];
    }
    let x = length(b.center.x);
    let y = length(b.center.y);
    let w = length(b.width) / 2.;
    let d = length(b.depth) / 2.;
    let lo = length(b.standoff);
    let hi = lo + length(b.height);
    let n = if b.cylindrical { 48 } else { 4 };
    let vertex = |i: usize, z| {
        let (a, c) = if b.cylindrical {
            let (s, c) = (i as f64 * std::f64::consts::TAU / n as f64).sin_cos();
            (c, s)
        } else {
            [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)][i]
        };
        [x + w * a, y + d * c, z]
    };
    let mut tris = vec![];
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b, c, d) = (vertex(i, lo), vertex(j, lo), vertex(j, hi), vertex(i, hi));
        tris.extend([[a, b, c], [a, c, d], [[x, y, lo], b, a], [[x, y, hi], d, c]]);
    }
    tris
}
pub fn stl(bodies: &[Body3d]) -> Result<String> {
    ensure!(
        !bodies.is_empty() && bodies.iter().all(Body3d::valid),
        "Add a valid body first"
    );
    let mut out = String::from("solid copperfold\n");
    for [a, b, c] in bodies.iter().flat_map(mesh) {
        let cross =
            |i: usize, j: usize| (b[i] - a[i]) * (c[j] - a[j]) - (b[j] - a[j]) * (c[i] - a[i]);
        let [x, y, z] = [cross(1, 2), cross(2, 0), cross(0, 1)];
        let len = x.hypot(y).hypot(z);
        writeln!(
            out,
            "facet normal {} {} {}\nouter loop",
            x / len,
            y / len,
            z / len
        )?;
        for [u, v, w] in [a, b, c] {
            writeln!(out, "vertex {u} {v} {w}")?;
        }
        out.push_str("endloop\nendfacet\n");
    }
    out.push_str("endsolid copperfold\n");
    Ok(out)
}

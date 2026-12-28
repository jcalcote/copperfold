use crate::variants::population as fitted_value;
use eda_model::outputs::{Generator as G, Report};
pub fn population(s: &ProjectState, g: G) -> Option<&AssemblyVariant> {
    s.output_job
        .population(g)
        .and_then(|id| s.manifest.variants.get(&id))
}

use eda_model::{
    Id, Point, ProjectState,
    project::{AssemblyOutput, AssemblyVariant},
};
use std::collections::HashMap;

pub struct Placement<'a> {
    pub hardware: Option<&'a eda_model::pcb::Hardware>,
    pub dnp: bool,
    pub footprint_id: Id,
    pub id: Id,
    pub designator: &'a str,
    pub value: &'a str,
    pub footprint: &'a str,
    pub position: Point,
    pub rotation: eda_model::Angle,
    pub bottom: bool,
    pub source_id: Id,
}
pub fn placements(state: &ProjectState) -> Vec<Placement<'_>> {
    let absent = crate::variants::absent(state, None);
    let parts: HashMap<_, _> = crate::channels::occurrences(&state.schematic)
        .map(|(c, id, _)| (id, c))
        .collect();
    let footprints: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, f.name.as_str()))
        .collect();
    let mut rows: Vec<_> = state
        .pcb
        .components
        .iter()
        .map(|c| Placement {
            id: c.id,
            footprint_id: c.footprint_id,
            source_id: c.source_component_id,
            designator: &c.designator,
            value: c.connections.comment.as_deref().unwrap_or_else(|| {
                parts
                    .get(&c.source_component_id)
                    .map_or("", |p| p.value.as_str())
            }),
            hardware: c.assembly_flags(),
            dnp: absent.contains(&c.source_component_id),
            footprint: footprints.get(&c.footprint_id).copied().unwrap_or(""),
            position: c.position,
            rotation: c.rotation,
            bottom: c.bottom,
        })
        .collect();
    rows.sort_by_key(|row| (row.designator, row.id));
    rows
}

pub(crate) fn csv_row(out: &mut String, fields: &[&str]) {
    separated(out, fields, ',')
}
pub(crate) fn formula(value: &str) -> bool {
    let trimmed = value.trim_start_matches(|c: char| c.is_whitespace() || c.is_control());
    let numeric = trimmed.strip_suffix('V').unwrap_or(trimmed);
    let numeric = numeric
        .strip_suffix("mil")
        .or_else(|| numeric.strip_suffix("mm"))
        .unwrap_or(numeric)
        .trim_end();
    trimmed.starts_with(['=', '+', '-', '@']) && numeric.parse::<f64>().is_err()
}
fn separated(out: &mut String, fields: &[&str], separator: char) {
    for (i, value) in fields.iter().enumerate() {
        if i != 0 {
            out.push(separator);
        }
        let protected;
        let value = if formula(value) {
            protected = format!("'{value}");
            protected.as_str()
        } else {
            *value
        };
        if value.contains([separator, '"', '\n', '\r']) {
            out.push('"');
            out.push_str(&value.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(value);
        }
    }
    out.push_str("\r\n");
}

pub struct PlacementTable {
    pub columns: Vec<String>,
    pub rows: Vec<(Id, Vec<String>)>,
}

pub fn placement_table(state: &ProjectState) -> PlacementTable {
    let effective = crate::channels::expanded(state);
    let state = effective.as_ref();
    let enabled = |key| state.output_job.assembly_enabled(key);
    let mils = enabled(AssemblyOutput::PlacementMils);
    let unit = if mils { "mil" } else { "mm" };
    let report = state.output_job.report(G::PickPlace);
    let [ox, oy] = report
        .and_then(|r| r.placement_origin_nm)
        .unwrap_or_default()
        .map(|n| n as f64 / 2.54);
    let suffix = if report.is_some_and(|r| r.show_units) {
        format!("{}{unit}", if report.unwrap().space { " " } else { "" })
    } else {
        String::new()
    };
    let format = |value: f64| {
        format!(
            "{:.6}{suffix}",
            value * if mils { 0.0001 } else { 0.00000254 }
        )
    };
    let centers = enabled(AssemblyOutput::PlacementCenters);
    let pad_one = enabled(AssemblyOutput::PlacementPadOne);
    let mut columns = vec![
        "Designator".into(),
        "Comment".into(),
        "Footprint".into(),
        format!("Ref X ({unit})"),
        format!("Ref Y ({unit})"),
        "Rotation (deg)".into(),
        "Side".into(),
    ];
    for (show, label) in [(centers, "Center"), (pad_one, "Pad")] {
        if show {
            columns.extend([format!("{label} X ({unit})"), format!("{label} Y ({unit})")]);
        }
    }
    let variant = population(state, G::PickPlace);
    let lines = bom_for(state, variant, false);
    let sources: HashMap<_, _> = crate::channels::occurrences(&state.schematic)
        .map(|(c, id, _)| (id, c))
        .collect();
    let variation = report.is_some() || lines.iter().any(|l| l.alternate.is_some());
    if variation {
        columns.push("Variation Component".into());
    }
    let ids = report.is_some() || duplicate_footprints(state);
    if ids {
        columns.push("Footprint ID".into());
    }
    let footprints: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, f))
        .collect();
    let mut rows = Vec::new();
    for p in placements(state) {
        let include_excluded = report.is_some_and(|r| r.no_bom);
        // A schematic-only role or active Board exclusion removes a linked
        // part from placement scope even while its removal ECO is pending.
        // A loose PCB has no source and retains its own assembly choices.
        let source = sources.get(&p.source_id);
        if source.is_some_and(|c| !c.part_options.on_board()) {
            continue;
        }
        let excluded = if let Some(h) = p.hardware {
            h.exclude_from_pos_files || (h.exclude_from_bom && !include_excluded)
        } else {
            source.is_none_or(|c| c.part_options.exclude_from_bom && !include_excluded)
        };
        if excluded
            || report.is_some_and(|r| {
                r.bottom.is_some_and(|b| b != p.bottom)
                    || (!r.designators.is_empty()
                        && !r.designators.iter().any(|d| d == p.designator))
            })
        {
            continue;
        }
        let (fitted, value) = fitted_value(variant, p.source_id, p.value, p.dnp);
        if !fitted
            || footprints.get(&p.footprint_id).is_none_or(|f| {
                (f.details.mounting_hole || f.pads.is_empty()) && p.hardware.is_none()
            })
        {
            continue;
        }
        let y_factor = if p.bottom && enabled(AssemblyOutput::FlipBottomY) {
            -1.
        } else {
            1.
        };
        let mut row = vec![
            p.designator.into(),
            value.into(),
            p.footprint.into(),
            format(p.position.x as f64 - ox),
            format((p.position.y as f64 - oy) * y_factor),
            p.rotation.to_string(),
            if p.bottom {
                "Bottom".into()
            } else {
                "Top".into()
            },
        ];
        if centers || pad_one {
            let mut extents: Option<(Point, Point)> = None;
            let mut first = None;
            let mut ones = 0;
            for pad in footprints
                .get(&p.footprint_id)
                .into_iter()
                .flat_map(|f| &f.pads)
            {
                let delta = crate::geometry::rotate(pad.position, p.rotation, p.bottom);
                let at = Point::new(p.position.x + delta.x, p.position.y + delta.y);
                let (lo, hi) = extents.get_or_insert((at, at));
                lo.x = lo.x.min(at.x);
                lo.y = lo.y.min(at.y);
                hi.x = hi.x.max(at.x);
                hi.y = hi.y.max(at.y);
                if pad.number == "1"
                    || (p.hardware.is_some()
                        && footprints[&p.footprint_id].details.mounting_hole
                        && footprints[&p.footprint_id].pads.len() == 1)
                {
                    first = Some(at);
                    ones += 1;
                }
            }
            if centers {
                let center = extents.map(|(lo, hi)| {
                    [
                        format(f64::midpoint(lo.x as f64, hi.x as f64) - ox),
                        format(f64::midpoint(lo.y as f64, hi.y as f64) - oy),
                    ]
                });
                row.extend(center.unwrap_or_default());
            }
            if pad_one {
                let pad = first.filter(|_| ones == 1).map(|at| {
                    [
                        format(at.x as f64 - ox),
                        format((at.y as f64 - oy) * y_factor),
                    ]
                });
                row.extend(pad.unwrap_or_default());
            }
        }
        if variation {
            let mpn = lines
                .iter()
                .find(|l| l.occurrences.contains(&p.source_id))
                .map_or("", |l| crate::active_bom::cells(state, l)[1]);
            row.push(format!(
                "{} · {value} · {mpn}",
                variant.map_or("Base design", |v| &v.name)
            ));
        }
        if ids {
            row.push(p.footprint_id.to_string())
        }
        rows.push((p.id, row));
    }
    project(PlacementTable { columns, rows }, report)
}

pub fn pick_place(state: &ProjectState) -> String {
    render(placement_table(state), ',')
}
pub fn placement_text(state: &ProjectState) -> String {
    render(placement_table(state), '\t')
}
pub fn render(table: PlacementTable, separator: char) -> String {
    let mut out = String::new();
    for row in std::iter::once(table.columns).chain(table.rows.into_iter().map(|(_, cells)| cells))
    {
        separated(
            &mut out,
            &row.iter().map(String::as_str).collect::<Vec<_>>(),
            separator,
        );
    }
    out
}

pub struct BomLine<'a> {
    pub occurrences: Vec<Id>,
    pub alternate: Option<&'a eda_model::project::Alternate>,
    pub generic: Option<&'a eda_model::schematic::GenericRatings>,
    pub catalog: Option<&'a eda_model::schematic::CatalogPart>,
    pub library_reference: &'a str,
    pub value: &'a str,
    pub footprint: &'a str,
    pub designators: Vec<String>,
    pub fitted: bool,
    pub symbol_id: Id,
    pub footprint_id: Option<Id>,
}

pub(crate) fn assembly_exclusions(state: &ProjectState) -> std::collections::HashSet<Id> {
    state
        .footprints
        .footprints
        .iter()
        .filter(|f| f.details.mounting_hole)
        .map(|f| f.id)
        .collect()
}

pub fn bill_of_materials(state: &ProjectState) -> Vec<BomLine<'_>> {
    grouped(
        state,
        population(state, G::Bom),
        state
            .output_job
            .assembly_enabled(AssemblyOutput::BomNotFitted),
        state.output_job.report(G::Bom),
    )
}

pub fn job_variant(s: &ProjectState) -> Option<&AssemblyVariant> {
    s.output_job
        .variant_id
        .and_then(|id| s.manifest.variants.get(&id))
}

pub fn bom_for<'a>(
    state: &'a ProjectState,
    variant: Option<&'a AssemblyVariant>,
    include_not_fitted: bool,
) -> Vec<BomLine<'a>> {
    grouped(state, variant, include_not_fitted, None)
}
fn grouped<'a>(
    state: &'a ProjectState,
    variant: Option<&'a AssemblyVariant>,
    include_not_fitted: bool,
    report: Option<&Report>,
) -> Vec<BomLine<'a>> {
    let symbols: HashMap<_, _> = state
        .symbols
        .symbols
        .iter()
        .map(|s| (s.id, s.name.as_str()))
        .collect();
    let footprints: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, f.name.as_str()))
        .collect();
    let effective = crate::channels::expanded(state);
    let footprints_by_id: HashMap<_, _> = effective
        .schematic
        .components
        .iter()
        .map(|c| (c.physical_id(), c.footprint_id))
        .collect();
    let flags_by_id: HashMap<_, _> = effective
        .schematic
        .components
        .iter()
        .map(|c| (c.physical_id(), &c.part_options))
        .collect();
    let mut excluded = assembly_exclusions(state);
    excluded.extend(
        state
            .footprints
            .footprints
            .iter()
            .filter(|f| f.details.exclude_from_bom)
            .map(|f| f.id),
    );
    let mut groups = std::collections::BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for (part, id, designator) in
        crate::channels::occurrences(&state.schematic).filter(|(_, id, _)| seen.insert(*id))
    {
        let footprint_id = footprints_by_id
            .get(&id)
            .copied()
            .unwrap_or(part.footprint_id);
        let flags = flags_by_id.get(&id).copied().unwrap_or(&part.part_options);
        let (fitted, comment) = fitted_value(
            variant,
            id,
            if part.part_options.jumper {
                part.part_options.comment.as_deref().unwrap_or(&part.value)
            } else {
                &part.value
            },
            flags.dnp,
        );
        if report.is_some_and(|r| !r.designators.is_empty() && !r.designators.contains(&designator))
            || state
                .symbols
                .symbols
                .iter()
                .any(|s| s.id == part.symbol_id && s.simulation_only())
            || flags.exclude_from_bom
            || (!flags.linked_hardware
                && flags.source_footprint.is_none()
                && footprint_id.is_some_and(|id| excluded.contains(&id)))
            || (!fitted && !include_not_fitted)
        {
            continue;
        }
        let alternate = variant
            .and_then(|v| v.parts.get(&id))
            .and_then(|p| p.alternate.as_ref())
            .filter(|_| fitted);
        groups
            .entry((
                state
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == part.symbol_id)
                    .and_then(|s| s.unit)
                    .map_or(part.symbol_id, |u| u.family),
                comment,
                footprint_id,
                if part.part_options.schematic_only {
                    part.part_options.source_footprint.as_deref()
                } else {
                    None
                },
                part.part_options.catalog_part,
                part.part_options.generic.as_ref(),
                fitted,
                alternate.map(|a| (a.design, &a.manufacturer, &a.mpn)),
                report.filter(|r| r.flat).map(|_| id),
            ))
            .or_insert_with(|| (alternate, Vec::new()))
            .1
            .push((designator, id));
    }
    let mut lines: Vec<_> = groups
        .into_iter()
        .map(
            |(
                (symbol, value, fp, hint, catalog, generic, fitted, _, _),
                (alternate, mut designators),
            )| {
                designators.sort_unstable();
                let (designators, mut occurrences): (Vec<_>, Vec<_>) =
                    designators.into_iter().unzip();
                occurrences.sort_unstable();
                BomLine {
                    occurrences,
                    alternate,
                    generic,
                    catalog: catalog
                        .and_then(|id| state.symbols.catalog_parts.iter().find(|p| p.id == id)),
                    symbol_id: symbol,
                    footprint_id: fp,
                    fitted,
                    library_reference: symbols.get(&symbol).copied().unwrap_or(""),
                    value,
                    footprint: fp
                        .and_then(|id| footprints.get(&id).copied())
                        .or(hint)
                        .unwrap_or(""),
                    designators,
                }
            },
        )
        .collect();
    // Explicit and inherited choices for the same approved part form one purchase line.
    if !report.is_some_and(|r| r.flat) && lines.iter().any(|l| l.alternate.is_some()) {
        let mut merged: Vec<BomLine<'a>> = vec![];
        for line in lines {
            if let Some(choice) = crate::active_bom::selected(state, &line)
                && let Some(same) = merged.iter_mut().find(|l| {
                    l.fitted == line.fitted
                        && l.generic == line.generic
                        && l.catalog == line.catalog
                        && crate::active_bom::selected(state, l)
                            .is_some_and(|other| std::ptr::eq(choice, other))
                })
            {
                same.occurrences.extend(line.occurrences);
                same.occurrences.sort_unstable();
                same.designators.extend(line.designators);
                same.designators.sort_unstable();
            } else {
                merged.push(line)
            }
        }
        lines = merged;
    }
    lines.sort_by(|a, b| a.designators.cmp(&b.designators));
    lines
}

pub(crate) const SOURCING_COLUMNS: [&str; 4] = [
    "Manufacturer",
    "Manufacturer Part Number",
    "Supplier",
    "Supplier Order Code",
];
pub(crate) const GENERIC_COLUMNS: [&str; 7] = [
    "Review",
    "Tolerance (ppm)",
    "Power (mW)",
    "Voltage (mV)",
    "Current (mA)",
    "Tempco (ppm/K)",
    "Construction",
];
#[derive(Clone, Copy, PartialOrd, Ord, PartialEq, Eq)]
pub(crate) struct ImportedRatings<'a> {
    manufacturer: &'a str,
    mpn: &'a str,
    tolerance: &'a str,
    power: &'a str,
}
pub(crate) fn imported_ratings<'a>(
    s: &'a ProjectState,
    line: &BomLine<'_>,
) -> Option<ImportedRatings<'a>> {
    if line.catalog.is_some()
        || line.generic.is_some()
        || line.alternate.is_some()
        || crate::active_bom::selected(s, line).is_some()
    {
        return None;
    }
    let source = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == line.symbol_id)?
        .import
        .as_ref()?;
    if source.provider != "datasheets" || Some(source.footprint_id) != line.footprint_id {
        return None;
    }
    let fields = &source.parameters;
    if crate::sourcing::resistance(line.value)?
        != fields.get("Resistance (mΩ)")?.parse::<u64>().ok()?
    {
        return None;
    }
    Some(ImportedRatings {
        manufacturer: fields.get("Manufacturer")?,
        mpn: fields.get("Manufacturer Part Number")?,
        tolerance: fields.get("Tolerance (ppm)")?,
        power: fields.get("Power (mW)")?,
    })
}
pub(crate) fn rating_cells(state: &ProjectState, line: &BomLine<'_>) -> [String; 7] {
    if let Some(part) = line.catalog
        && line.alternate.is_none()
        && crate::active_bom::selected(state, line).is_none()
    {
        let mut fields: [String; 7] = Default::default();
        fields[1] = part.resistor.tolerance_ppm.to_string();
        fields[2] = part.resistor.power_milliwatts.to_string();
        return fields;
    }
    if let Some(i) = imported_ratings(state, line) {
        let mut fields: [String; 7] = Default::default();
        fields[1] = i.tolerance.into();
        fields[2] = i.power.into();
        return fields;
    }
    let Some(r) = line.generic else {
        return Default::default();
    };
    let number = |n: u32| if n == 0 { String::new() } else { n.to_string() };
    [
        if r.reviewed {
            "Reviewed"
        } else {
            "Placeholder"
        }
        .into(),
        number(r.tolerance_ppm),
        number(r.power_mw),
        number(r.voltage_mv),
        number(r.current_ma),
        number(r.tempco_ppm),
        r.construction.clone(),
    ]
}
pub(crate) fn sourcing_cells<'a>(state: &'a ProjectState, line: &BomLine<'a>) -> [&'a str; 4] {
    let (part, generic) = (line.catalog, line.generic);
    if let Some(i) = imported_ratings(state, line) {
        return [i.manufacturer, i.mpn, "", ""];
    }
    if let Some(g) = generic {
        return [&g.manufacturer, &g.mpn, &g.supplier, &g.order_code];
    }
    part.map_or([""; 4], |p| {
        [
            &p.resistor.manufacturer,
            &p.resistor.mpn,
            &p.supplier,
            &p.order_code,
        ]
    })
}
pub fn bom_csv(state: &ProjectState) -> String {
    render(bom_table(state), ',')
}
pub fn bom_table(state: &ProjectState) -> PlacementTable {
    let report = state.output_job.report(G::Bom);
    let mut rows = Vec::new();
    let lines = bill_of_materials(state);
    let annotated = report.is_some()
        || lines.iter().any(|line| !line.fitted)
        || state
            .output_job
            .assembly_enabled(AssemblyOutput::BomNotFitted);
    let mut header = vec![
        "Quantity",
        "Designators",
        "Comment",
        "Library Reference",
        "Footprint",
    ];
    if annotated {
        header.push("Fitted");
    }
    let imported = lines.iter().any(|l| imported_ratings(state, l).is_some());
    let sourced = imported
        || report.is_some()
        || lines
            .iter()
            .any(|l| crate::active_bom::selected(state, l).is_some())
        || lines.iter().any(|l| {
            l.catalog.is_some()
                || l.generic
                    .is_some_and(|r| !r.mpn.is_empty() || !r.order_code.is_empty())
        });
    let generic = imported
        || report.is_some()
        || lines
            .iter()
            .any(|l| l.generic.is_some() || l.catalog.is_some());
    if generic {
        header.extend(GENERIC_COLUMNS);
    }
    if sourced {
        header.extend(SOURCING_COLUMNS);
    }
    let ids = report.is_some() || duplicate_footprints(state);
    if ids {
        header.extend(["Symbol ID", "Footprint ID"]);
    }
    let columns = header.iter().map(|x| x.to_string()).collect();
    for line in lines {
        let quantity = if line.fitted {
            line.designators.len()
        } else {
            0
        }
        .to_string();
        let refs = line.designators.join(", ");
        let mut row = vec![
            quantity.as_str(),
            &refs,
            line.value,
            line.library_reference,
            line.footprint,
        ];
        if annotated {
            row.push(if line.fitted { "Fitted" } else { "Not Fitted" });
        }
        let fields = rating_cells(state, &line);
        if generic {
            row.extend(fields.iter().map(String::as_str));
        }
        if sourced {
            row.extend(crate::active_bom::cells(state, &line));
        }
        let symbol = line.symbol_id.to_string();
        let fp = line
            .footprint_id
            .map(|id| id.to_string())
            .unwrap_or_default();
        if ids {
            row.extend([symbol.as_str(), fp.as_str()]);
        }
        rows.push((line.symbol_id, row.into_iter().map(str::to_owned).collect()));
    }
    project(PlacementTable { columns, rows }, report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quotes_csv_fields_with_delimiters_or_line_breaks() {
        let mut out = String::new();
        csv_row(&mut out, &["R1, R2", "half \"watt\"", "a\nb", "plain"]);
        assert_eq!(out, "\"R1, R2\",\"half \"\"watt\"\"\",\"a\nb\",plain\r\n");
    }
}

pub fn duplicate_footprints(s: &ProjectState) -> bool {
    let mut seen = std::collections::HashSet::new();
    s.footprints
        .footprints
        .iter()
        .any(|f| !seen.insert(&f.name))
}
pub fn key(column: &str) -> &str {
    column
        .strip_suffix(" (mm)")
        .or_else(|| column.strip_suffix(" (mil)"))
        .unwrap_or(column)
}
fn project(mut t: PlacementTable, report: Option<&Report>) -> PlacementTable {
    // Keep every cell in the live preview identical to parsed CSV and text.
    for (_, row) in &mut t.rows {
        for value in row {
            if formula(value) {
                value.insert(0, '\'')
            }
        }
    }
    let Some(r) = report else { return t };
    let mut order: Vec<_> = r
        .columns
        .iter()
        .filter_map(|c| t.columns.iter().position(|name| key(name) == c))
        .collect();
    if r.columns.is_empty() {
        order.extend(0..t.columns.len())
    }
    if r.exclude_filter && r.bottom.is_some() {
        order.retain(|&i| t.columns[i] != "Side")
    }
    let select = |row: &Vec<String>| order.iter().map(|&i| row[i].clone()).collect();
    t.columns = select(&t.columns);
    for (_, row) in &mut t.rows {
        *row = select(row)
    }
    t
}
pub fn flags(g: G) -> &'static [AssemblyOutput] {
    use AssemblyOutput::*;
    if matches!(g, G::FabTests | G::AssemblyTests) {
        &[]
    } else if g == G::Bom {
        &[BomNotFitted]
    } else {
        &[
            PlacementCenters,
            PlacementPadOne,
            PlacementMils,
            FlipBottomY,
        ]
    }
}
pub fn required(g: G) -> &'static [&'static str] {
    if g == G::Bom {
        &[
            "Designators",
            "Quantity",
            "Comment",
            "Library Reference",
            "Footprint",
            "Symbol ID",
            "Footprint ID",
            "Manufacturer",
            "Manufacturer Part Number",
            "Fitted",
        ]
    } else {
        &["Designator", "Footprint ID"]
    }
}
pub(crate) fn validate_coordinates(
    r: &Report,
    enabled: impl Fn(AssemblyOutput) -> bool,
) -> Result<(), String> {
    for (prefix, flag) in [
        ("Center ", AssemblyOutput::PlacementCenters),
        ("Pad ", AssemblyOutput::PlacementPadOne),
    ] {
        if !enabled(flag) && r.columns.iter().any(|c| c.starts_with(prefix)) {
            return Err(format!(
                "Enable {flag:?} before selecting {} coordinates",
                prefix.trim()
            ));
        }
    }
    Ok(())
}
pub fn configure(
    j: &mut eda_model::OutputJob,
    p: &mut eda_model::outputs::Profile,
    g: G,
    r: Report,
    enabled: &[AssemblyOutput],
) -> Result<(), String> {
    validate(g, &r)?;
    validate_coordinates(&r, |f| enabled.contains(&f))?;
    if enabled.iter().any(|f| !flags(g).contains(f)) {
        return Err("Invalid report flag".into());
    }
    for &f in flags(g) {
        j.set_assembly_enabled(f, enabled.contains(&f))
    }
    p.publication.reports.insert(g, r);
    Ok(())
}
pub fn validate(g: G, r: &Report) -> Result<(), String> {
    if (r.template.is_some() || r.pdf) && g != G::Bom {
        return Err("PDF report requires Bill of Materials".into());
    }
    if let Some(t) = &r.template {
        t.check(&r.columns)?;
        for c in &t.content.columns {
            if !required(g).contains(&c.field.as_str())
                && !GENERIC_COLUMNS.contains(&c.field.as_str())
                && !SOURCING_COLUMNS.contains(&c.field.as_str())
            {
                return Err(format!("Unknown BOM field {}", c.field));
            }
        }
    }
    if r.placement_origin_nm.is_some_and(|xy| {
        g != G::PickPlace || xy.iter().any(|n| n.unsigned_abs() > 1_000_000_000_000)
    }) {
        return Err("Invalid Pick and Place origin".into());
    }
    if matches!(g, G::FabTests | G::AssemblyTests) {
        let valid = Report {
            bottom: r.bottom,
            probe_origin: r.probe_origin,
            probe_mils: r.probe_mils,
            ..Default::default()
        };
        return if *r == valid {
            Ok(())
        } else {
            Err("Invalid testpoint report settings".into())
        };
    }
    if r.probe_origin.is_some() || r.probe_mils {
        return Err("Unexpected probe settings".into());
    }
    if g == G::Bom
        && (r.text || r.omit_csv || r.bottom.is_some() || r.no_bom || r.space || r.show_units)
        || g == G::PickPlace && r.flat
        || !matches!(g, G::Bom | G::PickPlace)
    {
        return Err("Invalid report settings".into());
    }
    if !r.text && r.omit_csv {
        return Err("Select CSV or text".into());
    }
    let mut seen = std::collections::HashSet::new();
    if r.designators
        .iter()
        .any(|d| d.is_empty() || d.trim() != d || !seen.insert(d))
    {
        return Err("Enter distinct designators".into());
    }
    if !r.columns.is_empty() {
        let mut allowed = required(g).to_vec();
        if g == G::Bom {
            allowed.extend(GENERIC_COLUMNS);
            allowed.extend(SOURCING_COLUMNS)
        } else {
            allowed.extend([
                "Comment",
                "Footprint",
                "Ref X",
                "Ref Y",
                "Rotation (deg)",
                "Side",
                "Center X",
                "Center Y",
                "Pad X",
                "Pad Y",
                "Variation Component",
            ])
        }
        seen.clear();
        if r.columns
            .iter()
            .any(|c| !allowed.contains(&c.as_str()) || !seen.insert(c))
            || required(g)
                .iter()
                .any(|&c| !r.columns.iter().any(|s| s == c))
        {
            return Err("Missing identity, duplicate or unknown column".into());
        }
    }
    Ok(())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Population {
    pub generator: G,
    pub requested: Option<Id>,
    pub applied: Option<Id>,
    pub name: String,
    pub warnings: Vec<String>,
}
pub fn review(s: &ProjectState, g: G) -> Result<Population, String> {
    use crate::active_bom::*;
    // Independent document saves can recombine older and newer annotations.
    // Review the actual publication snapshot even when no PCB transfer is requested.
    if matches!(
        g,
        G::Bom | G::Consolidated | G::PickPlace | G::Drawings | G::Variants | G::Draftsman
    ) {
        crate::channels::check_references(None, &s.schematic).map_err(|e| e.to_string())?;
    }
    let j = &s.output_job;
    let requested = j.population(g);
    let mut warnings = vec![];
    let mut check = |v: Option<&AssemblyVariant>| -> Result<(), String> {
        if let Some(v) = v {
            crate::variants::check_alternates(s, v)?
        }
        if matches!(g, G::Bom | G::Consolidated) {
            for line in bom_for(s, v, false) {
                if selected(s, &line).is_some_and(|c| c.offers.is_empty()) {
                    warnings.push(format!(
                        "{}: supplier offer unavailable",
                        line.designators.join(", ")
                    ))
                } else if selected(s, &line).is_none() {
                    let msg = format!("{}: No approved choice", line.designators.join(", "));
                    warnings.push(msg)
                }
            }
        }
        Ok(())
    };
    if g == G::Consolidated {
        for v in std::iter::once(None).chain(s.manifest.variants.values().map(Some)) {
            check(v)?
        }
        return Ok(Population {
            generator: g,
            requested: None,
            applied: None,
            name: "All populations".into(),
            warnings,
        });
    }
    let v = population(s, g);
    if requested.is_some() && v.is_none() {
        return Err("Selected variant missing".into());
    }
    let paste = g == G::Gerber && j.gerber_layers.iter().any(|l| l.ends_with("_paste"));
    let varied_paste = paste && v.is_some_and(|v| v.vary_paste);
    if matches!(g, G::PickPlace | G::Drawings) || varied_paste {
        crate::export::checked_footprints(s).map_err(|e| e.to_string())?;
        let problems = crate::variants::physical_problems(s, v, g != G::PickPlace);
        if !problems.is_empty() {
            return Err(format!(
                "Update PCB before generating assembly outputs: {}",
                problems.join(", ")
            ));
        }
    }
    if let Some(r) = j.report(g) {
        validate(g, r)?;
        validate_coordinates(r, |f| j.assembly_enabled(f))?;
        validate_designators(s, g, r)?;
    }
    if g != G::Gerber || varied_paste {
        check(v)?
    }
    if paste && v.is_some_and(|v| !v.vary_paste) {
        warnings.push("Paste variation disabled. Using base stencil".into());
    }
    let applied = if g == G::Gerber && !varied_paste {
        None
    } else {
        requested
    };
    Ok(Population {
        generator: g,
        requested,
        applied,
        name: applied
            .and_then(|id| s.manifest.variants.get(&id))
            .map_or_else(|| "Base design".into(), |v| v.name.clone()),
        warnings,
    })
}

pub(crate) fn validate_designators(
    s: &ProjectState,
    g: G,
    r: &eda_model::outputs::Report,
) -> Result<(), String> {
    for d in &r.designators {
        if !crate::channels::occurrences(&s.schematic).any(|(_, _, name)| &name == d)
            && !(g == G::PickPlace
                && s.pcb
                    .components
                    .iter()
                    .any(|c| &c.designator == d && c.standalone.is_some()))
        {
            return Err(format!("Unknown designator {d}"));
        }
    }
    Ok(())
}

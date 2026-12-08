use crate::variants::effective;
use eda_model::{
    Id, Point, ProjectState,
    project::{AssemblyOutput, AssemblyVariant},
};
use std::collections::HashMap;

pub struct Placement<'a> {
    pub footprint_id: Id,
    pub id: Id,
    pub designator: &'a str,
    pub value: &'a str,
    pub footprint: &'a str,
    pub position: Point,
    pub rotation: u16,
    pub bottom: bool,
    pub source_id: Id,
}
pub fn placements(state: &ProjectState) -> Vec<Placement<'_>> {
    let parts: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|c| (c.physical_id(), c.value.as_str()))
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
            value: parts.get(&c.source_component_id).copied().unwrap_or(""),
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
    for (i, value) in fields.iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        if value.contains([',', '"', '\n', '\r']) {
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
    let enabled = |key| state.output_job.assembly_enabled(key);
    let mils = enabled(AssemblyOutput::PlacementMils);
    let unit = if mils { "mil" } else { "mm" };
    let format = |value: f64| format!("{:.6}", value * if mils { 0.0001 } else { 0.00000254 });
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
    let variant = job_variant(state);
    let footprints: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|f| (f.id, f))
        .collect();
    let mut rows = Vec::new();
    for p in placements(state) {
        let (fitted, value) = effective(variant, p.source_id, p.value);
        if !fitted {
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
            format(p.position.x as f64),
            format(p.position.y as f64 * y_factor),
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
                if pad.number == "1" {
                    first = Some(at);
                    ones += 1;
                }
            }
            if centers {
                let center = extents.map(|(lo, hi)| {
                    [
                        format(f64::midpoint(lo.x as f64, hi.x as f64)),
                        format(f64::midpoint(lo.y as f64, hi.y as f64)),
                    ]
                });
                row.extend(center.unwrap_or_default());
            }
            if pad_one {
                let pad = first
                    .filter(|_| ones == 1)
                    .map(|at| [format(at.x as f64), format(at.y as f64 * y_factor)]);
                row.extend(pad.unwrap_or_default());
            }
        }
        rows.push((p.id, row));
    }
    PlacementTable { columns, rows }
}

pub fn pick_place(state: &ProjectState) -> String {
    let table = placement_table(state);
    let mut out = String::new();
    for row in std::iter::once(table.columns).chain(table.rows.into_iter().map(|(_, cells)| cells))
    {
        csv_row(
            &mut out,
            &row.iter().map(String::as_str).collect::<Vec<_>>(),
        );
    }
    out
}

pub struct BomLine<'a> {
    pub catalog: Option<&'a eda_model::schematic::CatalogPart>,
    pub library_reference: &'a str,
    pub value: &'a str,
    pub footprint: &'a str,
    pub designators: Vec<&'a str>,
    pub fitted: bool,
    pub symbol_id: Id,
    pub footprint_id: Option<Id>,
}

pub fn bill_of_materials(state: &ProjectState) -> Vec<BomLine<'_>> {
    bom_for(
        state,
        job_variant(state),
        state
            .output_job
            .assembly_enabled(AssemblyOutput::BomNotFitted),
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
    let mut groups = std::collections::BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    for part in state
        .schematic
        .components
        .iter()
        .filter(|p| seen.insert(p.physical_id()))
    {
        let (fitted, comment) = effective(variant, part.physical_id(), &part.value);
        if !fitted && !include_not_fitted {
            continue;
        }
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
                part.footprint_id,
                part.part_options.catalog_part,
                fitted,
            ))
            .or_insert_with(Vec::new)
            .push(part.designator.as_str());
    }
    let mut lines: Vec<_> = groups
        .into_iter()
        .map(|((symbol, value, fp, catalog, fitted), mut designators)| {
            designators.sort_unstable();
            BomLine {
                catalog: catalog
                    .and_then(|id| state.symbols.catalog_parts.iter().find(|p| p.id == id)),
                symbol_id: symbol,
                footprint_id: fp,
                fitted,
                library_reference: symbols.get(&symbol).copied().unwrap_or(""),
                value,
                footprint: fp.and_then(|id| footprints.get(&id).copied()).unwrap_or(""),
                designators,
            }
        })
        .collect();
    lines.sort_by(|a, b| a.designators.cmp(&b.designators));
    lines
}

pub(crate) const SOURCING_COLUMNS: [&str; 4] = [
    "Manufacturer",
    "Manufacturer Part Number",
    "Supplier",
    "Supplier Order Code",
];
pub(crate) fn sourcing_cells(part: Option<&eda_model::schematic::CatalogPart>) -> [&str; 4] {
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
    let mut out = String::new();
    let annotated = state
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
    let lines = bill_of_materials(state);
    let sourced = lines.iter().any(|l| l.catalog.is_some());
    if sourced {
        header.extend(SOURCING_COLUMNS);
    }
    csv_row(&mut out, &header);
    for line in lines {
        let quantity = line.designators.len().to_string();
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
        if sourced {
            row.extend(sourcing_cells(line.catalog));
        }
        csv_row(&mut out, &row);
    }
    out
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

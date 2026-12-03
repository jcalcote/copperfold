use eda_model::{Id, Point, ProjectState};
use std::collections::HashMap;

pub struct Placement<'a> {
    pub id: Id,
    pub designator: &'a str,
    pub value: &'a str,
    pub footprint: &'a str,
    pub position: Point,
    pub rotation: u16,
    pub bottom: bool,
}
pub fn placements(state: &ProjectState) -> Vec<Placement<'_>> {
    let parts: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|c| (c.id, c.value.as_str()))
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

pub fn pick_place(state: &ProjectState) -> String {
    let mut out = String::new();
    csv_row(
        &mut out,
        &[
            "Designator",
            "Comment",
            "Footprint",
            "Ref X (mm)",
            "Ref Y (mm)",
            "Rotation (deg)",
            "Side",
        ],
    );
    for row in placements(state) {
        let x = format!("{:.6}", row.position.x as f64 * 0.00000254);
        let y = format!("{:.6}", row.position.y as f64 * 0.00000254);
        csv_row(
            &mut out,
            &[
                row.designator,
                row.value,
                row.footprint,
                &x,
                &y,
                &row.rotation.to_string(),
                if row.bottom { "Bottom" } else { "Top" },
            ],
        );
    }
    out
}

pub struct BomLine<'a> {
    pub library_reference: &'a str,
    pub value: &'a str,
    pub footprint: &'a str,
    pub designators: Vec<&'a str>,
}

pub fn bill_of_materials(state: &ProjectState) -> Vec<BomLine<'_>> {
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
    for part in &state.schematic.components {
        groups
            .entry((part.symbol_id, part.value.as_str(), part.footprint_id))
            .or_insert_with(Vec::new)
            .push(part.designator.as_str());
    }
    let mut lines: Vec<_> = groups
        .into_iter()
        .map(|((symbol, value, fp), mut designators)| {
            designators.sort_unstable();
            BomLine {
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

pub fn bom_csv(state: &ProjectState) -> String {
    let mut out = String::new();
    csv_row(
        &mut out,
        &[
            "Quantity",
            "Designators",
            "Comment",
            "Library Reference",
            "Footprint",
        ],
    );
    for line in bill_of_materials(state) {
        csv_row(
            &mut out,
            &[
                &line.designators.len().to_string(),
                &line.designators.join(", "),
                line.value,
                line.library_reference,
                line.footprint,
            ],
        );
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

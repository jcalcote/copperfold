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

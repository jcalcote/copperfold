//! Board integrity is independent of DRC, its waivers and panel visibility.
//! Fills are derived, not stored. A changed host or relevant pour edit retires
//! any imported land hint synchronously in land_policy::reconcile. Neither an
//! untouched hint nor an empty render cache represents a pending repour.
use eda_model::{Id, Point, ProjectState, outputs::Generator as G};

#[derive(Clone, Debug, serde::Serialize)]
pub struct Issue {
    pub id: Id,
    pub label: String,
    pub position: Point,
    pub locked: bool,
}
pub fn inspect(s: &ProjectState) -> Vec<Issue> {
    let board = &s.pcb.board;
    let mut prefixes = std::collections::HashSet::new();
    let mut length = 8;
    // Extend colliding prefixes, including imported IDs with common high bits.
    while length < 32
        && !board
            .pours
            .polygons
            .iter()
            .filter(|z| z.shelved)
            .all(|z| prefixes.insert(z.id.as_u128() >> (128 - length * 4)))
    {
        length += 1;
        prefixes.clear();
    }
    board
        .pours
        .polygons
        .iter()
        .filter(|z| z.shelved)
        .map(|z| {
            let position = z.outline.first().copied().unwrap_or_default();
            let id = z.id.simple().to_string();
            Issue {
                id: z.id,
                position,
                label: format!(
                    "{} · {} · Shelved · #{} · ({:.6}, {:.6}) mm",
                    z.name,
                    board.title(z.layer),
                    &id[..length],
                    position.x as f64 * 0.00000254,
                    position.y as f64 * 0.00000254
                ),
                locked: z.locked,
            }
        })
        .collect()
}
pub fn affected(g: &G) -> bool {
    matches!(
        g,
        G::Gerber
            | G::Drill
            | G::Fabrication
            | G::FabTests
            | G::PcbPrints
            | G::AssemblyTests
            | G::Drawings
            | G::PickPlace
            | G::Draftsman
    )
}
pub fn blocker(s: &ProjectState) -> Option<String> {
    let issues = inspect(s);
    (!issues.is_empty()).then(||format!("PCB Health Check · {} shelved polygon(s) may omit copper. Review and restore before generating outputs.",issues.len()))
}
pub fn report(s: &ProjectState) -> serde_json::Value {
    let issues = inspect(s);
    serde_json::json!({"count":issues.len(),"issues":issues})
}

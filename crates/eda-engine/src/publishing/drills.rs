//! Keep drawing keys and counts in NC program/tool order. Slot lengths include the cutter.
use super::*;
use crate::{
    export::{drill_programs, slot_paths, to_um},
    geometry::P,
};
use std::collections::BTreeMap;
type Hit = (P, Option<(P, P)>);
pub(super) struct Group {
    pub program: String,
    pub layers: u64,
    pub width: f64,
    pub length: Option<f64>,
    pub hits: Vec<Hit>,
}
pub(super) fn groups(s: &ProjectState) -> Result<Vec<Group>> {
    let (files, spans) = drill_programs(s)?;
    let slots = slot_paths(s, &crate::artwork::placed(s))?;
    let mut groups = Vec::new();
    for (program, tools) in files {
        for (tool, points) in tools {
            let mut shapes = BTreeMap::<Option<i64>, Vec<Hit>>::new();
            for (ordinal, center) in points.into_iter().enumerate() {
                let slot = slots
                    .get(&(tool, ordinal))
                    .filter(|_| program == "plated")
                    .copied();
                let length = if let Some((a, b)) = slot {
                    let dx = (to_um(a.x)? - to_um(b.x)?) as f64;
                    let dy = (to_um(a.y)? - to_um(b.y)?) as f64;
                    Some(tool + dx.hypot(dy).round() as i64 * 1000)
                } else {
                    None
                };
                shapes.entry(length).or_default().push((center, slot));
            }
            for (length, hits) in shapes {
                groups.push(Group {
                    layers: spans[&program],
                    program: program.clone(),
                    width: tool as f64 / 1e6,
                    length: length.map(|l| l as f64 / 1e6),
                    hits,
                });
            }
        }
    }
    Ok(groups)
}

use crate::geometry::{Shape, copper};
use crate::{EngineError, checks, solder_mask};
use eda_model::{Id, Point, ProjectState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    #[default]
    Fabrication,
    Assembly,
}
impl Stage {
    pub fn index(self, bottom: bool) -> usize {
        2 * usize::from(self == Self::Assembly) + usize::from(bottom)
    }
}
pub struct Site {
    pub id: Id,
    pub net: Option<Id>,
    pub name: String,
    pub position: Option<Point>,
    pub assigned: [bool; 4],
    pub reason: [Option<&'static str>; 4],
    pub width: [i64; 2],
}

fn diameter(shape: Shape) -> f64 {
    match shape {
        Shape::Circle(_, r) | Shape::Capsule(_, _, r) => 2. * r,
        Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => (b.x - a.x).min(b.y - a.y),
    }
}
pub fn sites(s: &ProjectState) -> Vec<Site> {
    let shapes = copper(s);
    let rules = checks::constraints(s);
    let masks = [rules.top_mask_expansion, rules.bottom_mask_expansion]
        .into_iter()
        .enumerate()
        .map(|(side, expansion)| {
            solder_mask::openings(s, &shapes, 1 << side, expansion.unwrap_or_default())
                .into_iter()
                .map(|c| (c.object_id, diameter(c.shape)))
                .collect::<HashMap<_, _>>()
        })
        .collect::<Vec<_>>();
    let copper: HashMap<_, _> = shapes.iter().map(|c| (c.object_id, c)).collect();
    let components: HashMap<_, _> = s.pcb.components.iter().map(|c| (c.id, c)).collect();
    let mut rows = Vec::new();
    let mut add = |id, net: Option<Id>, name, assigned, owner_side: Option<bool>| {
        let geom = copper.get(&id);
        let width = std::array::from_fn(|i| {
            masks[i].get(&id).map_or(0, |w| {
                w.min(geom.map_or(0., |g| diameter(g.shape))).round() as i64
            })
        });
        let reason = std::array::from_fn(|i| {
            if net.is_none() {
                Some("No net")
            } else if width[i % 2] == 0 {
                Some("No exposed copper")
            } else if i >= 2 && owner_side == Some(i % 2 == 1) {
                Some("Component mounting face")
            } else {
                None
            }
        });
        rows.push(Site {
            id,
            net,
            name,
            position: geom.map(|c| c.shape.center()),
            assigned,
            reason,
            width,
        });
    };
    for p in &s.pcb.pads {
        let owner = components.get(&p.component_id);
        add(
            p.id,
            p.net_id,
            format!(
                "{}-{}",
                owner.map_or("?", |c| c.designator.as_str()),
                p.number
            ),
            p.testpoints,
            owner.filter(|_| !p.assembly_accessible).map(|c| c.bottom),
        );
    }
    for v in &s.pcb.vias {
        add(v.id, Some(v.net_id), "Via".to_owned(), v.testpoints, None);
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    rows
}
fn apply(s: &mut ProjectState, ids: &HashSet<Id>, index: usize, assign: bool) {
    for p in &mut s.pcb.pads {
        if ids.contains(&p.id) {
            p.testpoints[index] = assign;
        }
    }
    for v in &mut s.pcb.vias {
        if ids.contains(&v.id) {
            v.testpoints[index] = assign;
        }
    }
}
pub fn set(
    s: &mut ProjectState,
    id: Id,
    stage: Stage,
    bottom: bool,
    assigned: bool,
) -> Result<(), EngineError> {
    let site = sites(s)
        .into_iter()
        .find(|r| r.id == id)
        .ok_or(EngineError::UnknownId)?;
    let i = stage.index(bottom);
    if assigned && site.reason[i].is_some() {
        return Err(EngineError::InvalidGeometry);
    }
    apply(s, &HashSet::from([id]), i, assigned);
    Ok(())
}
pub fn manage(
    s: &mut ProjectState,
    nets: &[Id],
    stage: Stage,
    bottom: bool,
    assign: bool,
) -> Result<Vec<Id>, EngineError> {
    let scope: HashSet<_> = nets.iter().copied().collect();
    if scope.len() != nets.len() || scope.is_empty() {
        return Err(EngineError::InvalidGeometry);
    }
    if s.pcb.nets.iter().filter(|n| scope.contains(&n.id)).count() != scope.len() {
        return Err(EngineError::UnknownId);
    }
    let rows = sites(s);
    let i = stage.index(bottom);
    let mut changes = HashSet::new();
    let mut candidates = HashMap::<Id, &Site>::new();
    let mut covered = HashSet::new();
    for site in &rows {
        let Some(net) = site.net.filter(|n| scope.contains(n)) else {
            continue;
        };
        if !assign {
            if site.assigned[i] {
                changes.insert(site.id);
            }
        } else if site.reason[i].is_none() {
            if site.assigned[i] {
                covered.insert(net);
            }
            let best = candidates.entry(net).or_insert(site);
            if site.width[usize::from(bottom)] > best.width[usize::from(bottom)] {
                *best = site;
            }
        }
    }
    changes.extend(
        candidates
            .into_iter()
            .filter(|(n, _)| !covered.contains(n))
            .map(|(_, s)| s.id),
    );
    apply(s, &changes, i, assign);
    let mut ids: Vec<_> = changes.into_iter().collect();
    ids.sort();
    Ok(ids)
}

pub fn report(s: &ProjectState, stage: Stage) -> String {
    let nets: HashMap<_, _> = s.pcb.nets.iter().map(|n| (n.id, n.name.as_str())).collect();
    let mut out = String::new();
    crate::assembly::csv_row(
        &mut out,
        &[
            "Net",
            "Site",
            "Object ID",
            "Side",
            "X (mm)",
            "Y (mm)",
            "Access",
        ],
    );
    for site in sites(s) {
        for bottom in [false, true] {
            let i = stage.index(bottom);
            if site.assigned[i] {
                let position = |get: fn(Point) -> i64| {
                    site.position.map_or_else(String::new, |p| {
                        format!("{:.6}", get(p) as f64 * 0.00000254)
                    })
                };
                crate::assembly::csv_row(
                    &mut out,
                    &[
                        site.net.and_then(|n| nets.get(&n).copied()).unwrap_or(""),
                        &site.name,
                        &site.id.to_string(),
                        if bottom { "Bottom" } else { "Top" },
                        &position(|p| p.x),
                        &position(|p| p.y),
                        site.reason[i].unwrap_or("Exposed"),
                    ],
                );
            }
        }
    }
    out
}

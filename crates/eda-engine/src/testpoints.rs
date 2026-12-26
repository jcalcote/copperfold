use crate::geometry::{Shape, lands};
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
    pub via: bool,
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
        Shape::Rect(a, b) | Shape::Oriented(a, b, ..) | Shape::RoundedRect(a, b, _) => {
            (b.x - a.x).min(b.y - a.y)
        }
    }
}
pub fn sites(s: &ProjectState) -> Vec<Site> {
    let shapes = if s.pcb.board.land_policies.is_empty() {
        lands(s)
    } else {
        crate::geometry::copper(s)
    };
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
    let styles = [Stage::Fabrication, Stage::Assembly]
        .map(|stage| crate::probe_rules::style(&s.pcb.applied_constraints, stage, s.manifest.id));
    let mut occupied = std::array::from_fn::<_, 4, _>(|i| {
        crate::probe_rules::Occupied::new(styles[i / 2].spacing)
    });
    let edge = styles.iter().any(|s| s.edge > 0);
    let outline: Vec<_> = s
        .pcb
        .board
        .outline
        .iter()
        .copied()
        .map(crate::geometry::P::from)
        .collect();
    let prohibited: Vec<HashSet<Id>> = [Stage::Fabrication, Stage::Assembly]
        .into_iter()
        .map(|stage| {
            s.pcb
                .nets
                .iter()
                .filter(|n| crate::probe_rules::usage(s, stage, n.id) == Some(0))
                .map(|n| n.id)
                .collect()
        })
        .collect();
    let mut add =
        |id, net: Option<Id>, name, assigned: [bool; 4], owner_side: Option<bool>, via: bool| {
            let geom = copper.get(&id);
            let width = std::array::from_fn(|i| {
                masks[i].get(&id).map_or(0, |w| {
                    w.min(
                        geom.filter(|g| g.layers & (1 << i) != 0)
                            .map_or(0., |g| diameter(g.shape)),
                    )
                    .round() as i64
                })
            });
            let center = geom.map(|g| g.shape.center());
            let hole = geom
                .and_then(|g| g.drill)
                .map_or(0, |(_, r)| (2. * r).round() as i64);
            let edge_gap = if edge {
                center.map(|p| {
                    let (inside, gap) =
                        crate::geometry::board_distance(Shape::Circle(p.into(), 0.), &outline);
                    if inside { gap } else { 0. }
                })
            } else {
                None
            };
            let reason = std::array::from_fn(|i| {
                let style = styles[i / 2];
                if let Some(p) = center
                    && assigned[i]
                {
                    occupied[i].add(id, p);
                }
                if net.is_some_and(|n| prohibited[i / 2].contains(&n)) {
                    return Some("Testpoints prohibited on this net");
                }
                if net.is_none() {
                    Some("No net")
                } else if (i % 2 == 0 && style.exclude_top) || (i % 2 == 1 && style.exclude_bottom)
                {
                    Some("Board face excluded")
                } else if (via && style.exclude_vias)
                    || (!via && hole == 0 && style.exclude_smd)
                    || (!via && hole > 0 && style.exclude_through)
                {
                    Some("Site type excluded")
                } else if width[i % 2] <= hole {
                    Some("No exposed copper")
                } else if i >= 2 && owner_side == Some(i % 2 == 1) {
                    Some("Component mounting face")
                } else if width[i % 2] < style.min_land {
                    Some("Exposed land too small")
                } else if style.max_drill > 0 && hole > style.max_drill {
                    Some("Hole exceeds probe maximum")
                } else if edge_gap.is_some_and(|gap| gap < style.edge as f64) {
                    Some("Too close to board edge")
                } else if style.grid > 0
                    && center.is_some_and(|p| {
                        p.x.rem_euclid(style.grid) != 0 || p.y.rem_euclid(style.grid) != 0
                    })
                {
                    Some("Off fixture grid")
                } else {
                    None
                }
            });
            rows.push(Site {
                via,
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
            false,
        );
    }
    for v in &s.pcb.vias {
        add(
            v.id,
            Some(v.net_id),
            "Via".to_owned(),
            v.testpoints,
            None,
            true,
        );
    }
    for site in &mut rows {
        if let Some(pos) = site.position {
            for (i, occupied) in occupied.iter().enumerate() {
                if site.reason[i].is_none() && occupied.blocked(site.id, pos) {
                    site.reason[i] = Some("Probe spacing");
                }
            }
        }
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
    if assign {
        let style = crate::probe_rules::style(&s.pcb.applied_constraints, stage, s.manifest.id);
        let mut occupied = crate::probe_rules::Occupied::new(style.spacing);
        let mut by_net = HashMap::<Id, Vec<&Site>>::new();
        for r in &rows {
            if r.assigned[i]
                && let Some(pos) = r.position
            {
                occupied.add(r.id, pos);
            }
            if let Some(net) = r.net.filter(|n| scope.contains(n)) {
                by_net.entry(net).or_default().push(r);
            }
        }
        let mut ordered: Vec<_> = s
            .pcb
            .nets
            .iter()
            .filter(|n| scope.contains(&n.id))
            .collect();
        ordered.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        for net in ordered {
            let Some(sites) = by_net.get_mut(&net.id) else {
                continue;
            };
            let required = crate::probe_rules::usage(s, stage, net.id);
            // With an explicit requirement, a physical site counts once across both faces.
            let covered = |site: &Site| {
                site.assigned[i] && site.reason[i].is_none()
                    || required.is_some() && site.assigned[i ^ 1] && site.reason[i ^ 1].is_none()
            };
            let mut need = usize::from(required.unwrap_or(1))
                .saturating_sub(sites.iter().filter(|r| covered(r)).count());
            sites.sort_by_key(|r| {
                let penalty = match style.search_order {
                    crate::probe_rules::SearchOrder::Largest => false,
                    crate::probe_rules::SearchOrder::PadsFirst => r.via,
                    crate::probe_rules::SearchOrder::ViasFirst => !r.via,
                };
                (penalty, std::cmp::Reverse(r.width[usize::from(bottom)]))
            });
            for r in sites {
                if need == 0 {
                    break;
                }
                if covered(r) || r.reason[i].is_some() {
                    continue;
                }
                if let Some(pos) = r.position
                    && !occupied.blocked(r.id, pos)
                {
                    occupied.add(r.id, pos);
                    changes.insert(r.id);
                    need -= 1;
                }
            }
        }
    } else {
        changes.extend(
            rows.iter()
                .filter(|r| r.net.is_some_and(|n| scope.contains(&n)) && r.assigned[i])
                .map(|r| r.id),
        );
    }
    apply(s, &changes, i, assign);
    let mut ids: Vec<_> = changes.into_iter().collect();
    ids.sort();
    Ok(ids)
}

#[derive(Clone, Debug, Serialize)]
pub struct ReportRow {
    pub object_id: Id,
    pub net: String,
    pub site: String,
    pub bottom: bool,
    pub position: Option<Point>,
    pub access: &'static str,
}
pub fn report_rows(s: &ProjectState, stage: Stage) -> Vec<ReportRow> {
    let nets: HashMap<_, _> = s.pcb.nets.iter().map(|n| (n.id, n.name.as_str())).collect();
    let mut rows = Vec::new();
    for site in sites(s) {
        for bottom in [false, true] {
            let i = stage.index(bottom);
            if site.assigned[i] {
                rows.push(ReportRow {
                    object_id: site.id,
                    net: site
                        .net
                        .and_then(|n| nets.get(&n).copied())
                        .unwrap_or("")
                        .into(),
                    site: site.name.clone(),
                    bottom,
                    position: site.position,
                    access: site.reason[i].unwrap_or("Exposed"),
                });
            }
        }
    }
    rows
}
pub fn report_csv(rows: &[&ReportRow], mils: bool) -> String {
    report_csv_from(rows, mils, Point::default())
}
pub fn report_csv_from(rows: &[&ReportRow], mils: bool, origin: Point) -> String {
    let unit = if mils { "mil" } else { "mm" };
    let mut out = format!("Net,Site,Object ID,Side,X ({unit}),Y ({unit}),Access\r\n");
    for r in rows {
        let number = |f: fn(Point) -> i64| {
            r.position.map_or_else(String::new, |p| {
                format!(
                    "{:.6}",
                    (i128::from(f(p)) - i128::from(f(origin))) as f64
                        * if mils { 0.0001 } else { 0.00000254 }
                )
            })
        };
        crate::assembly::csv_row(
            &mut out,
            &[
                &r.net,
                &r.site,
                &r.object_id.to_string(),
                if r.bottom { "Bottom" } else { "Top" },
                &number(|p| p.x),
                &number(|p| p.y),
                r.access,
            ],
        );
    }
    out
}
/// Production rows exclude illegal flags. The inspection API retains every
/// assignment with its reason so a user can diagnose and remove it.
pub fn contacts(s: &ProjectState, stage: Stage) -> String {
    use eda_model::outputs::Generator;
    let g = match stage {
        Stage::Fabrication => Generator::FabTests,
        Stage::Assembly => Generator::AssemblyTests,
    };
    let options = s.output_job.report(g).cloned().unwrap_or_default();
    let rows = report_rows(s, stage);
    let shown: Vec<_> = rows
        .iter()
        .filter(|r| r.access == "Exposed" && options.bottom.is_none_or(|b| r.bottom == b))
        .collect();
    report_csv_from(
        &shown,
        options.probe_mils,
        options.probe_origin.unwrap_or_default(),
    )
}
pub fn report(s: &ProjectState, stage: Stage) -> String {
    report_csv(&report_rows(s, stage).iter().collect::<Vec<_>>(), false)
}

#[derive(Default)]
pub struct Coverage {
    pub valid: usize,
    pub illegal: usize,
    pub top: usize,
    pub bottom: usize,
    pub first: Option<(Id, Point)>,
}
impl Coverage {
    pub fn status(&self, required: Option<u16>) -> &'static str {
        if self.illegal > 0 {
            "Illegal"
        } else if required == Some(0) {
            "Prohibited"
        } else if self.valid < usize::from(required.unwrap_or(1)) {
            "Incomplete"
        } else {
            "Complete"
        }
    }
}
pub fn coverage(rows: &[Site], stage: Stage) -> HashMap<Id, Coverage> {
    let mut map = HashMap::<Id, Coverage>::new();
    let i = stage.index(false);
    for r in rows {
        let Some(net) = r.net else {
            continue;
        };
        let c = map.entry(net).or_default();
        if c.first.is_none() {
            c.first = r.position.map(|p| (r.id, p));
        }
        c.top += usize::from(r.assigned[i]);
        c.bottom += usize::from(r.assigned[i + 1]);
        c.valid += usize::from(
            (r.assigned[i] && r.reason[i].is_none())
                || (r.assigned[i + 1] && r.reason[i + 1].is_none()),
        );
        c.illegal += usize::from(
            (r.assigned[i] && r.reason[i].is_some())
                || (r.assigned[i + 1] && r.reason[i + 1].is_some()),
        );
    }
    map
}
pub fn coverage_report(s: &ProjectState) -> String {
    let mut out = String::from(
        "Stage,Net,Required sites,Valid sites,Illegal sites,Top assignments,Bottom assignments,Status\r\n",
    );
    let rows = sites(s);
    let mut nets: Vec<_> = s.pcb.nets.iter().collect();
    nets.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    for stage in [Stage::Fabrication, Stage::Assembly] {
        let counts = coverage(&rows, stage);
        let empty = Coverage::default();
        for net in &nets {
            let c = counts.get(&net.id).unwrap_or(&empty);
            let required = crate::probe_rules::usage(s, stage, net.id);
            crate::assembly::csv_row(
                &mut out,
                &[
                    &format!("{stage:?}"),
                    &net.name,
                    &required.map(|n| n.to_string()).unwrap_or_default(),
                    &c.valid.to_string(),
                    &c.illegal.to_string(),
                    &c.top.to_string(),
                    &c.bottom.to_string(),
                    c.status(required),
                ],
            );
        }
    }
    out
}

//! The physical tool, a potential route target and the installed copper
//! have different layer masks. Never derive the hole span from a flash.
use crate::{
    geometry::{self, Copper},
    pours,
};
use eda_model::{
    Id, ProjectState,
    pcb::{Board, LandMode, Zone},
};
use std::collections::HashMap;

fn ends(board: &Board, mask: u64) -> u64 {
    board.terminals(mask).map_or(0, |[a, b]| a.bit() | b.bit())
}

pub(crate) fn targets(b: &Board, shapes: &mut [Copper]) {
    if b.land_policies.is_empty() {
        return;
    }
    for c in shapes {
        if b.land_policies
            .get(&c.object_id)
            .is_some_and(|p| p.mode == LandMode::EndsOnly)
        {
            c.layers &= ends(b, c.layers);
        }
    }
}

/// KiCad 10 builds a non-zone contact graph before choosing conditional
/// flashes. On a removable foil the only guaranteed metal is the barrel.
/// A saved zone hint never enlarges this contact test. Once a pair is
/// connected, either can request flashes across the other's physical span.
#[derive(Clone, Copy)]
struct Contact {
    shape: geometry::Shape,
    layers: u64,
    barrel: bool,
}
impl Contact {
    fn overlaps(self, other: Self) -> bool {
        use geometry::Shape::*;
        if self.layers & other.layers == 0 {
            return false;
        }
        // Test penetration, without treating tangency at the drilled edge
        // as a positive contact. Use centerlines so separation isn't clamped.
        let axis = |shape| match shape {
            Circle(p, r) => (Circle(p, 0.), r),
            Capsule(p, q, r) => (Capsule(p, q, 0.), r),
            _ => (shape, 0.),
        };
        let (a, ar) = axis(self.shape);
        let (b, br) = axis(other.shape);
        let distance = geometry::separation(a, b);
        if self.barrel || other.barrel {
            ((ar + br - distance) * 2.54).round() > 0.
        } else {
            distance <= ar + br
        }
    }
}

struct Contacts {
    pads: HashMap<Id, Id>,
    spans: HashMap<Id, u64>,
    contacts: HashMap<Id, Vec<Contact>>,
    by_net: HashMap<Id, Vec<Id>>,
}

fn contact_graph(s: &ProjectState, shapes: &mut [Copper]) -> Contacts {
    use LandMode::*;
    let b = &s.pcb.board;
    let pads: HashMap<_, _> = s.pcb.pads.iter().map(|p| (p.id, p.component_id)).collect();
    let routes: std::collections::HashSet<_> = s
        .pcb
        .tracks
        .iter()
        .map(|t| t.id)
        .chain(
            b.primitives
                .iter()
                .filter(|p| p.arc() || p.land() || p.stroke())
                .map(|p| p.id),
        )
        .collect();
    let mut spans = HashMap::new();
    let mut contacts: HashMap<Id, Vec<Contact>> = HashMap::new();
    let mut by_net: HashMap<Id, Vec<Id>> = HashMap::new();
    let art = crate::artwork::placed(s);
    for c in shapes.iter() {
        if c.drill.is_some() {
            spans.insert(c.object_id, c.layers);
        }
    }
    for c in shapes.iter_mut() {
        let id = c.object_id;
        let span = spans.get(&id).copied().unwrap_or(c.layers);
        let mode = b.land_policies.get(&id).map_or(All, |p| p.mode);
        let unconditional = match mode {
            All => c.layers,
            Connected => 0,
            KeepEnds | EndsOnly => ends(b, span) & c.layers,
        };
        if mode == EndsOnly {
            c.layers = unconditional;
        }

        if !pads.contains_key(&id) && !spans.contains_key(&id) && !routes.contains(&id) {
            continue;
        }
        let pieces = contacts.entry(id).or_insert_with(|| {
            if let Some(net) = c.net_id {
                by_net.entry(net).or_default().push(id);
            }
            Vec::new()
        });
        if unconditional != 0 {
            pieces.push(Contact {
                shape: geometry::measured_copper(&s.pcb, c),
                layers: unconditional,
                barrel: false,
            });
        }
        if let Some((center, radius)) = c.drill
            && span & !unconditional != 0
        {
            let bore = Copper {
                shape: art.bore(id, center, radius),
                ..*c
            };
            pieces.push(Contact {
                shape: geometry::measured_copper(&s.pcb, &bore),
                layers: span & !unconditional,
                barrel: true,
            });
        }
    }
    Contacts {
        pads,
        spans,
        contacts,
        by_net,
    }
}

/// During KiCad import only, an unassigned non-free via can acquire a
/// unique net through its connected cluster. Do not rewrite authored nets
/// or guess a winner where different nets meet.
pub(crate) fn propagated(
    s: &ProjectState,
    mut pending: std::collections::BTreeSet<Id>,
) -> std::collections::BTreeMap<Id, std::collections::BTreeSet<Id>> {
    let mut result = std::collections::BTreeMap::new();
    if pending.is_empty() {
        return result;
    }
    let Contacts {
        contacts, by_net, ..
    } = contact_graph(s, &mut geometry::nominal_copper(s));
    let touches = |id: Id, other: Id| {
        contacts[&id]
            .iter()
            .any(|a| contacts[&other].iter().any(|b| a.overlaps(*b)))
    };
    while let Some(first) = pending.pop_first() {
        let mut cluster = vec![first];
        let mut nets = std::collections::BTreeSet::new();
        let mut i = 0;
        while i < cluster.len() {
            let id = cluster[i];
            pending.retain(|&other| {
                if touches(id, other) {
                    cluster.push(other);
                    false
                } else {
                    true
                }
            });
            for (&net, items) in &by_net {
                if items.iter().any(|&other| touches(id, other)) {
                    nets.insert(net);
                }
            }
            i += 1;
        }
        for id in cluster {
            result.insert(id, nets.clone());
        }
    }
    result
}

/// Only the fill builder asks for candidate annuli. A final pass includes
/// just the live zones that actually touched the land, after island removal.
pub(crate) fn apply(s: &ProjectState, shapes: &mut [Copper], pouring: bool) {
    use LandMode::*;
    let b = &s.pcb.board;
    if b.land_policies.is_empty() {
        return;
    }
    let Contacts {
        pads,
        spans,
        contacts,
        by_net,
    } = contact_graph(s, shapes);
    let mut zones = HashMap::<Id, u64>::new();
    if !pouring && b.land_policies.values().any(|p| p.repoured != 0) {
        for island in pours::fill(s).iter() {
            for &id in &island.contacts {
                *zones.entry(id).or_default() |= island.bit;
            }
        }
    }
    let mut masks = HashMap::<Id, u64>::new();
    for c in shapes.iter() {
        let Some(policy) = b.land_policies.get(&c.object_id) else {
            continue;
        };
        if matches!(policy.mode, All | EndsOnly) {
            continue;
        }
        let Some(&span) = spans.get(&c.object_id) else {
            continue;
        };
        let mut mask = if policy.mode == KeepEnds {
            ends(b, span)
        } else {
            0
        };
        mask |= policy.source_zones.unwrap_or(0) & !policy.repoured;
        mask |= if pouring {
            policy.repoured
        } else {
            policy.repoured & zones.get(&c.object_id).copied().unwrap_or(0)
        };
        if let Some(net) = c.net_id
            && let Some(candidates) = by_net.get(&net)
        {
            for id in candidates {
                if *id == c.object_id {
                    continue;
                }
                if let (Some(a), Some(b_owner)) = (pads.get(&c.object_id), pads.get(id))
                    && (a == b_owner
                        || b.land_policies
                            .get(id)
                            .is_some_and(|p| matches!(p.mode, Connected | KeepEnds)))
                {
                    continue;
                }
                let peer = &contacts[id];
                let common = span & peer.iter().fold(0, |bits, p| bits | p.layers);
                if common & !mask != 0
                    && contacts[&c.object_id]
                        .iter()
                        .any(|part| peer.iter().any(|p| part.overlaps(*p)))
                {
                    mask |= common;
                }
            }
        }
        *masks.entry(c.object_id).or_default() |= mask;
    }
    for c in shapes {
        if let Some(mask) = masks.get(&c.object_id) {
            c.layers &= mask;
        }
    }
}

fn hosts(s: &ProjectState) -> HashMap<Id, Copper> {
    geometry::physical_lands(s)
        .into_iter()
        .filter(|c| c.drill.is_some() && s.pcb.board.land_policies.contains_key(&c.object_id))
        .map(|c| (c.object_id, c))
        .collect()
}

fn covered(poly: &eda_model::pcb::Polygon, host: &Copper) -> bool {
    let Zone::Pour(net) = poly.zone else {
        return false;
    };
    host.net_id == Some(net)
        && host.layers & poly.layer.bit() != 0
        && pours::touches(
            host.shape,
            &[poly.outline.iter().copied().map(Into::into).collect()],
        )
}

pub(crate) fn repour(
    state: &mut ProjectState,
    selected: Option<Id>,
) -> Result<Vec<Id>, crate::EngineError> {
    let hosts = hosts(state);
    let b = &mut state.pcb.board;
    let zone = selected
        .map(|id| {
            b.pours
                .polygons
                .iter()
                .find(|p| p.id == id)
                .ok_or(crate::EngineError::UnknownId)
        })
        .transpose()?;
    let mut changed = vec![];
    for (id, p) in &mut b.land_policies {
        let Some(host) = hosts.get(id) else { continue };
        let bits = match zone {
            None => host.layers,
            Some(poly) if covered(poly, host) => poly.layer.bit(),
            _ => 0,
        };
        if bits & !p.repoured != 0 && matches!(p.mode, LandMode::Connected | LandMode::KeepEnds) {
            p.repoured |= bits;
            changed.push(*id);
        }
    }
    Ok(changed)
}

/// Route contacts are always live. Retire saved zone hints only when the
/// installed host changes or when copper influencing its pour changes.
pub(crate) fn reconcile(old: &ProjectState, new: &mut ProjectState) {
    let before = hosts(old);
    let after = hosts(new);
    let a = &old.pcb.board;
    let clearance = crate::checks::constraints(new).copper_clearance;
    let b = &new.pcb.board;
    let all = a.outline != b.outline
        || a.stack != b.stack
        || a.routing.rules != b.routing.rules
        || old.pcb.applied_constraints != new.pcb.applied_constraints;
    let mut changed = Vec::new();
    if old.pcb.tracks != new.pcb.tracks
        || old.pcb.vias != new.pcb.vias
        || old.pcb.components != new.pcb.components
        || old.pcb.pads != new.pcb.pads
        || old.footprints != new.footprints
        || a.primitives != b.primitives
    {
        let groups = |s: &ProjectState| {
            let mut by_id = HashMap::<Id, Vec<Copper>>::new();
            for c in geometry::nominal_copper(s) {
                by_id.entry(c.object_id).or_default().push(c);
            }
            by_id
        };
        let prev = groups(old);
        let next = groups(new);
        for (id, items) in prev.iter().chain(&next) {
            if prev.get(id) != next.get(id) {
                changed.extend(items.iter().copied());
            }
        }
    }
    // Restrict invalidation to intersecting copper. A second zone on
    // the same foil may still depend on KiCad's saved flash selection.
    let b = &mut new.pcb.board;
    let mut regions = Vec::new();
    if a.fixed_copper != b.fixed_copper {
        for f in a.fixed_copper.iter().chain(&b.fixed_copper) {
            let same = |g: &eda_model::pcb::FixedCopper| {
                g.id == f.id
                    && g.net_id == f.net_id
                    && g.layer == f.layer
                    && g.vertices == f.vertices
            };
            if !a.fixed_copper.iter().any(same) || !b.fixed_copper.iter().any(same) {
                regions.push((f.bit(), crate::fixed_copper::outline(f)));
            }
        }
    }
    if a.pours.polygons != b.pours.polygons {
        for z in a.pours.polygons.iter().chain(&b.pours.polygons) {
            let same = |p: &eda_model::pcb::Polygon| {
                if p.id != z.id {
                    return false;
                }
                let mut copy = p.clone();
                copy.locked = z.locked;
                copy.name.clone_from(&z.name);
                &copy == z
            };
            if !a.pours.polygons.iter().any(same) || !b.pours.polygons.iter().any(same) {
                regions.push((
                    z.layer.bit(),
                    z.outline.iter().copied().map(Into::into).collect(),
                ));
            }
        }
    }
    let affected: Vec<_> = a
        .pours
        .polygons
        .iter()
        .chain(&b.pours.polygons)
        .filter(|poly| {
            if all {
                return true;
            }
            if changed.is_empty() && regions.is_empty() {
                return false;
            }
            let ring = poly
                .outline
                .iter()
                .copied()
                .map(Into::into)
                .collect::<Vec<_>>();
            regions.iter().any(|(bit, shape)| {
                *bit == poly.layer.bit()
                    && !ring.is_empty()
                    && crate::fixed_copper::meets(shape, std::slice::from_ref(&ring))
            }) || changed.iter().any(|c| {
                c.layers & poly.layer.bit() != 0
                    && crate::fixed_copper::gap(&ring, c.shape)
                        <= clearance.max(poly.clearance).max(c.clearance) as f64
            })
        })
        .collect();
    let planes = b
        .stack
        .iter()
        .filter(|r| r.plane.is_some())
        .map(|r| r.layer.bit())
        .fold(0, |a, b| a | b);
    let policies = &mut b.land_policies;
    policies.retain(|id, p| {
        let Some(host) = after.get(id) else {
            return false;
        };
        let span = host.layers;
        if matches!(p.mode, LandMode::All | LandMode::EndsOnly) {
            p.repoured = 0;
        } else if before.get(id) != Some(host) {
            p.repoured = span;
        } else {
            for poly in &affected {
                if covered(poly, host) {
                    p.repoured |= poly.layer.bit();
                }
            }
            if all {
                p.repoured |= planes;
            } else {
                for c in &changed {
                    p.repoured |= planes & c.layers;
                }
                for (bit, _) in &regions {
                    p.repoured |= planes & bit;
                }
            }
        }
        p.repoured &= span;
        if let Some(mask) = &mut p.source_zones {
            *mask &= span;
        }
        true
    });
}

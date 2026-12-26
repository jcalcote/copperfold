//! Electrical contact for fixed copper. The authored boundary is independent
//! of derived pours, even if it overlaps them or violates a clearance.
use crate::{
    EngineError,
    geometry::{self, Copper, P, Shape},
    pours,
};
use eda_model::{Id, ProjectState, pcb::FixedCopper};
use std::collections::HashSet;

pub(crate) fn outline(item: &FixedCopper) -> Vec<P> {
    item.vertices.iter().copied().map(Into::into).collect()
}

pub(crate) fn meets(ring: &[P], contours: &[Vec<P>]) -> bool {
    // Check containment in both directions, including islands with holes.
    geometry::inside_polygon(contours[0][0], ring)
        || ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .any(|(&a, &b)| pours::touches(Shape::Capsule(a, b, 0.), contours))
}

pub(crate) fn adopted_net(s: &ProjectState, item: &FixedCopper) -> Result<Option<Id>, EngineError> {
    let ring = outline(item);
    let contours = std::slice::from_ref(&ring);
    let mut nets = HashSet::new();
    for c in geometry::copper(s) {
        if c.layers & item.bit() != 0
            && let Some(id) = c.net_id
            && pours::touches(c.shape, contours)
        {
            nets.insert(id);
        }
    }
    for r in crate::artwork::placed(s).regions {
        if !r.legend
            && r.bit == item.bit()
            && r.id != item.id
            && let Some(net) = r.net
            && !r.points.is_empty()
        {
            let other: Vec<P> = r.points.into_iter().map(Into::into).collect();
            if (r.filled && geometry::inside_polygon(ring[0], &other))
                || other
                    .iter()
                    .zip(other.iter().cycle().skip(1))
                    .take(if r.filled {
                        other.len()
                    } else {
                        other.len() - 1
                    })
                    .any(|(&a, &b)| {
                        pours::touches(Shape::Capsule(a, b, r.width as f64 / 2.), contours)
                    })
            {
                nets.insert(net);
            }
        }
    }
    for island in pours::fill(s).iter().filter(|i| i.bit == item.bit()) {
        if meets(&ring, &island.outline()) {
            nets.insert(island.net);
        }
    }
    if nets.len() > 1 {
        return Err(EngineError::SlideBlocked(
            "Copper touches multiple nets. Choose a net or No Net in Properties.",
        ));
    }
    Ok(nets.into_iter().next())
}

/// Return groups of mutually connected objects. Include the fixed IDs, so
/// a chain of shapes can connect two pads without any intermediate tracks.
pub(crate) fn contacts(s: &ProjectState, members: &[&Copper], net: Option<Id>) -> Vec<HashSet<Id>> {
    contacts_for(s, members, net, &pours::fill(s))
}
pub(crate) fn contacts_for(
    s: &ProjectState,
    members: &[&Copper],
    net: Option<Id>,
    islands: &[pours::Island],
) -> Vec<HashSet<Id>> {
    let mut sets: Vec<_> = islands
        .iter()
        .filter(|a| net.is_none_or(|n| n == a.net))
        .map(|a| a.contacts.clone())
        .collect();
    let fixed: Vec<_> = s
        .pcb
        .board
        .fixed_copper
        .iter()
        .filter(|f| net.is_none_or(|n| f.net_id == Some(n)))
        .map(|f| (f, outline(f)))
        .collect();
    for (i, (item, ring)) in fixed.iter().enumerate() {
        let contours = std::slice::from_ref(ring);
        let mut joined = HashSet::from([item.id]);
        for c in members {
            if c.layers & item.bit() != 0 && pours::touches(c.shape, contours) {
                joined.insert(c.object_id);
            }
        }
        for (other, path) in &fixed[..i] {
            if item.layer == other.layer && meets(path, contours) {
                joined.insert(other.id);
            }
        }
        sets.push(joined);
    }
    let regions = crate::artwork::extensions(s, members);
    for (index, r) in regions.iter().enumerate() {
        let contours = std::slice::from_ref(&r.ring);
        let mut joined = HashSet::from([r.pad]);
        for c in members {
            if c.layers & r.bit != 0 && pours::touches(c.shape, contours) {
                joined.insert(c.object_id);
            }
        }
        for (f, ring) in &fixed {
            if f.bit() == r.bit && meets(ring, contours) {
                joined.insert(f.id);
            }
        }
        for prev in &regions[..index] {
            if prev.bit == r.bit && meets(&prev.ring, contours) {
                joined.insert(prev.pad);
            }
        }
        sets.push(joined);
    }
    // Coalesce transitively. The physical-selection path may include shorts,
    // whereas net connectivity is evaluated with only members of that net.
    let mut groups: Vec<HashSet<Id>> = vec![];
    for mut ids in sets {
        for i in (0..groups.len()).rev() {
            if !ids.is_disjoint(&groups[i]) {
                ids.extend(groups.swap_remove(i));
            }
        }
        if !ids.is_empty() {
            groups.push(ids);
        }
    }
    groups
}

/// Both the interior and the boundary obstruct routes. Checking edges alone
/// misses a via or a short segment entirely inside the copper.
pub(crate) fn gap(ring: &[P], shape: Shape) -> f64 {
    if geometry::inside_polygon(shape.center().into(), ring) {
        return 0.;
    }
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(&a, &b)| geometry::separation(Shape::Capsule(a, b, 0.), shape))
        .fold(f64::INFINITY, f64::min)
}
pub(crate) fn obstructs(s: &ProjectState, c: Copper, rules: &eda_model::RuleSettings) -> bool {
    obstructs_with(s, c, rules, geometry::Gap::Native)
}
pub(crate) fn obstructs_with(
    s: &ProjectState,
    c: Copper,
    rules: &eda_model::RuleSettings,
    precision: geometry::Gap,
) -> bool {
    s.pcb.board.fixed_copper.iter().any(|item| {
        if item.bit() & c.physical_layers(s) == 0
            || (item.net_id.is_some() && item.net_id == c.net_id && !c.forbids(s, item.bit()))
        {
            return false;
        }
        let ring = outline(item);
        if item.bit() & c.layers == 0 {
            return c.bore(s).is_some_and(|tool| {
                precision.violates(gap(&ring, tool), rules.drill_copper_clearance)
            });
        }
        use crate::checks::physical;
        let limit = physical::exact_gap(
            &s.pcb,
            c.net_id,
            item.net_id,
            item.bit(),
            rules.copper_clearance.max(c.clearance),
            || {
                [
                    crate::checks::physical::kind(&s.pcb, &c),
                    crate::checks::physical::REGION,
                ]
            },
        );
        let distance = gap(&ring, geometry::measured_copper(&s.pcb, &c));
        let blocked = match precision {
            geometry::Gap::Native => physical::violates_limit(&s.pcb, distance, limit),
            geometry::Gap::Exact => distance <= 0. || distance < physical::gap_ticks(&s.pcb, limit),
        };
        blocked
            || c.bore(s)
                .is_some_and(|tool| gap(&ring, tool) < rules.drill_copper_clearance as f64)
    })
}
pub(crate) fn attached(s: &ProjectState, shapes: &[Copper]) -> HashSet<(Id, Id)> {
    let mut contacts = HashSet::new();
    for item in s
        .pcb
        .board
        .fixed_copper
        .iter()
        .filter(|f| f.net_id.is_some() && !s.pcb.board.drops.owns(f))
    {
        let ring = outline(item);
        for c in shapes
            .iter()
            .filter(|c| c.net_id == item.net_id && c.layers & item.bit() != 0)
        {
            if pours::touches(c.shape, std::slice::from_ref(&ring)) {
                contacts.insert((item.id, c.object_id));
            }
        }
    }
    contacts
}

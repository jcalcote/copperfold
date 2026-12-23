//! A room unroutes complete pad-to-pad walks. Never infer the scope from
//! component membership, net membership or the bounding box of a track.
use super::*;
use crate::EngineError;
use crate::geometry::{board_distance, inside_polygon};

pub fn room(
    state: &ProjectState,
    name: &str,
    crossing: bool,
    include_locked: bool,
) -> Result<Connection, EngineError> {
    let pcb = &state.pcb;
    let mut rooms = pcb.board.placement.rooms.iter().filter(|r| r.name == name);
    let room = rooms.next().ok_or(EngineError::UnknownId)?;
    let ambiguous = || {
        EngineError::RouteEdit("Ambiguous room routing · choose a connection or net instead".into())
    };
    if rooms.next().is_some() || room.outline.len() < 3 {
        return Err(ambiguous());
    }
    let outline: Vec<_> = room.outline.iter().copied().map(Into::into).collect();
    let all = lands(state);
    let contacts = std::cell::LazyCell::new(|| Contacts::new(state));
    let land_ids: HashSet<_> = all.iter().map(|p| p.object_id).collect();
    let pads: HashSet<_> = pcb.terminal_pad_ids().collect();
    let inside = |p: &crate::geometry::Copper| {
        pads.contains(&p.object_id) && inside_polygon(p.shape.center().into(), &outline)
    };
    let nets: BTreeSet<_> = all
        .iter()
        .filter(|p| inside(p))
        .filter_map(|p| p.net_id)
        .collect();
    let mut plan = Connection {
        intervals: vec![],
        vias: vec![],
        remaining: HashMap::new(),
    };
    let arcs: Vec<_> = routed_arcs(pcb).collect();
    for net in nets {
        let tracks: Vec<_> = pcb
            .tracks
            .iter()
            .chain(&arcs)
            .filter(|t| t.net_id == net)
            .collect();
        let routes: HashMap<_, _> = tracks.iter().map(|t| (t.id, *t)).collect();
        let vias: Vec<_> = pcb.vias.iter().filter(|v| v.net_id == net).collect();
        let graph = Network::build(
            &tracks,
            all.iter(),
            vias.iter()
                .map(|v| (v.position, pcb.board.expand(v.layer_mask)))
                .collect(),
            None,
        );
        let pieces = &graph.pieces;
        let mut starts = Vec::new();
        let mut stops = HashMap::new();
        for (&site, arms) in &graph.neighbors {
            for pad in all
                .iter()
                .filter(|p| pads.contains(&p.object_id) && p.layers & site.1 != 0)
            {
                // Stop at the center if reached, or at a real terminal
                // lying in the land. Bends within a land aren't extra pads.
                if site.0 != pad.shape.center() {
                    if separation(point_shape(site.0), pad.shape) > 0. {
                        continue;
                    }
                    // Imported or rounded tracks may meet one native unit
                    // off center. Require a real record end on every arm.
                    if !arms.iter().all(|&i| {
                        let vertices = &routes[&pieces[i].track].vertices;
                        vertices.first() == Some(&site.0) || vertices.last() == Some(&site.0)
                    }) {
                        continue;
                    }
                }
                if stops
                    .insert(site, pad)
                    .is_some_and(|p| p.object_id != pad.object_id)
                {
                    return Err(ambiguous());
                }
                if pad.net_id == Some(net) && inside(pad) {
                    starts.extend(arms.iter().map(|&i| (site, i)));
                }
            }
        }
        // A short elbow already inside the pad/via can touch the same
        // neighbors as the center. Require an actual route to that center.
        let joins = |q: Point, l: Layer, p: &crate::geometry::Copper| {
            let center = p.shape.center();
            q == center
                || (separation(point_shape(q), p.shape) == 0.
                    && graph.neighbors[&graph.site(q, l)].iter().any(|&i| {
                        pieces[i].ends.iter().any(|&pt| {
                            pt == center
                                || stops
                                    .get(&graph.site(pt, pieces[i].layer))
                                    .is_some_and(|stop| stop.object_id == p.object_id)
                        })
                    }))
        };
        let mut removed = HashSet::new();
        for (origin, first) in starts {
            if removed.contains(&first) {
                continue;
            }
            let (mut site, mut index) = (origin, first);
            let mut path = HashSet::new();
            let mut transitions = Vec::new();
            let mut contained = true;
            let mut locked = false;
            loop {
                if !path.insert(index) {
                    return Err(ambiguous());
                }
                let piece = pieces[index];
                let t = routes[&piece.track];
                if arcs.iter().any(|a| a.id == t.id) {
                    return Err(ambiguous());
                }
                locked |= t.locked;
                let [a, b] = piece.ends;
                let shape = piece.shape(t.width);
                contained &= board_distance(shape, &outline).0;
                // Reject off-center intermediate lands and hidden T contacts
                // that cannot be assigned to a graph site without guessing.
                if contacts
                    .outside_graph(shape, t.layer.bit(), &routes, |id| land_ids.contains(&id))
                    || all.iter().any(|p| {
                        p.layers & t.layer.bit() != 0
                            && separation(shape, p.shape) == 0.
                            && !piece.ends.iter().any(|&q| {
                                joins(q, t.layer, p)
                                    || stops
                                        .get(&graph.site(q, t.layer))
                                        .is_some_and(|pad| pad.object_id == p.object_id)
                            })
                    })
                    || pieces.iter().any(|other| {
                        other.layer == piece.layer
                            && !other.ends.iter().any(|p| piece.ends.contains(p))
                            && separation(shape, other.shape(routes[&other.track].width)) == 0.
                            && !all.iter().any(|p| {
                                p.layers & t.layer.bit() != 0
                                    && piece.ends.iter().any(|&q| joins(q, t.layer, p))
                                    && other.ends.iter().any(|&q| joins(q, t.layer, p))
                            })
                    })
                {
                    return Err(ambiguous());
                }
                site = graph.site(if site.0 == a { b } else { a }, piece.layer);
                if let Some(pad) = stops.get(&site) {
                    if pad.net_id != Some(net) || pad.object_id == stops[&origin].object_id {
                        return Err(ambiguous());
                    }
                    if (crossing || (contained && inside(pad))) && (include_locked || !locked) {
                        if !transitions.is_empty()
                            && contacts.shared_via(&graph, &transitions, &path, &routes)
                        {
                            return Err(ambiguous());
                        }
                        removed.extend(path);
                        plan.vias.extend(transitions);
                    }
                    break;
                }
                let arms = &graph.neighbors[&site];
                if arms.len() == 1 {
                    break;
                }
                if arms.len() != 2 {
                    return Err(ambiguous());
                }
                for v in vias.iter().filter(|v| {
                    v.position == site.0 && pcb.board.expand(v.layer_mask) & site.1 != 0
                }) {
                    if v.testpoints.contains(&true)
                        || transitions.contains(&v.id)
                        || vias
                            .iter()
                            .any(|w| w.position == v.position && w.id != v.id)
                    {
                        return Err(ambiguous());
                    }
                    locked |= v.locked;
                    contained &= all
                        .iter()
                        .filter(|land| land.object_id == v.id)
                        .all(|land| board_distance(land.shape, &outline).0);
                    transitions.push(v.id);
                }
                index = if arms[0] == index { arms[1] } else { arms[0] };
            }
        }
        let mut touched = HashSet::new();
        for (i, piece) in pieces.iter().enumerate() {
            if removed.contains(&i) {
                touched.insert(piece.track);
                plan.intervals.push(*piece);
            }
        }
        plan.remaining
            .extend(surviving_runs(pieces, &removed, touched));
    }
    Ok(plan)
}

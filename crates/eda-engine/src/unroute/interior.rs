//! Resolve new mid-run contacts after routing, necking and gloss. A proposed
//! corner that the router later moved must never authorize a deletion.
use super::*;

// Only an exact, representable centerline intersection creates a graph node.
// A half-unit crossing or overlapping parallel pair is ambiguous.
fn crossing(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let delta = |p: Point, q: Point| ((p.x as f64 - q.x as f64), (p.y as f64 - q.y as f64));
    let (dx, dy) = delta(b, a);
    let (u, v) = delta(d, c);
    let (x, y) = delta(c, a);
    let denom = dx * v - dy * u;
    if denom == 0. {
        return None;
    }
    let t = (x * v - y * u) / denom;
    let p = Point::new(
        (a.x as f64 + t * dx).round() as i64,
        (a.y as f64 + t * dy).round() as i64,
    );
    (on_segment(p, a, b) && on_segment(p, c, d)).then_some(p)
}

pub(crate) fn trim_interior(
    s: &mut ProjectState,
    net: Id,
    created: &[Id],
    prior: &[Id],
) -> Vec<Id> {
    let pcb = &s.pcb;
    if pcb.nets.iter().any(|n| n.id == net && n.preserve_loops) {
        return vec![];
    }
    let arcs: Vec<_> = routed_arcs(pcb).filter(|a| a.net_id == net).collect();
    let tracks: Vec<_> = pcb
        .tracks
        .iter()
        .chain(&arcs)
        .filter(|t| t.net_id == net)
        .collect();
    let lookup: HashMap<_, _> = tracks.iter().map(|t| (t.id, *t)).collect();
    let active = |id| created.contains(&id) || prior.contains(&id);
    let Some(width) = tracks
        .iter()
        .filter(|t| active(t.id))
        .map(|t| t.width)
        .min()
    else {
        return vec![];
    };
    let mut cuts = Vec::new();
    for new in tracks.iter().filter(|t| created.contains(&t.id)) {
        for old in tracks
            .iter()
            .filter(|t| !active(t.id) && t.layer == new.layer)
        {
            for edge in new.vertices.windows(2) {
                for other in old.vertices.windows(2) {
                    if let Some(p) = crossing(edge[0], edge[1], other[0], other[1]) {
                        cuts.push((p, new.layer));
                    }
                }
            }
        }
    }
    if cuts.is_empty() {
        return vec![];
    }
    let lands = lands(s);
    let graph = Network::build_at(
        &tracks,
        lands.iter(),
        pcb.vias
            .iter()
            .filter(|v| v.net_id == net)
            .map(|v| (v.position, pcb.board.expand(v.layer_mask)))
            .collect(),
        cuts.iter().copied(),
    );
    let pieces = &graph.pieces;
    let contacts: Vec<_> = cuts
        .into_iter()
        .map(|(p, l)| graph.site(p, l))
        .filter(|site| {
            let arms = &graph.neighbors[site];
            arms.iter()
                .filter(|&&i| created.contains(&pieces[i].track))
                .count()
                == 2
                && arms.iter().any(|&i| !active(pieces[i].track))
        })
        .collect();
    if contacts.is_empty() {
        return vec![];
    }
    let protected_layers = pcb
        .board
        .pours
        .polygons
        .iter()
        .filter(|p| !p.shelved && p.zone == eda_model::pcb::Zone::Pour(net))
        .fold(0, |m, p| m | p.layer.bit())
        | pcb
            .board
            .fixed_copper
            .iter()
            .filter(|f| !pcb.board.drops.owns(f) && f.net_id == Some(net))
            .fold(0, |m, f| m | f.bit())
        | arcs.iter().fold(0, |m, a| m | a.layer.bit());
    let copper = Contacts::new(s);
    let removed = antennas(
        &contacts,
        pieces,
        &graph.neighbors,
        |p, l| graph.site(p, l),
        |_| false,
        |piece| {
            let t = lookup[&piece.track];
            if active(t.id) || t.locked || t.width > width || protected_layers & t.layer.bit() != 0
            {
                return true;
            }
            let segment = piece.shape(t.width);
            // Do not cut through a grazing land, concealed junction, stacked
            // segment or short elbow with unresolved overlapping caps.
            copper.outside_graph(segment, t.layer.bit(), &lookup, |_| false)
                || pieces.iter().any(|other| {
                    if std::ptr::eq(piece, other)
                        || piece.layer != other.layer
                        || separation(segment, other.shape(lookup[&other.track].width)) > 0.
                    {
                        return false;
                    }
                    let Some(&joint) = piece.ends.iter().find(|p| other.ends.contains(p)) else {
                        return true;
                    };
                    let opposite = |e: &Interval| {
                        if e.ends[0] == joint {
                            e.ends[1]
                        } else {
                            e.ends[0]
                        }
                    };
                    on_segment(opposite(piece), other.ends[0], other.ends[1])
                        || on_segment(opposite(other), piece.ends[0], piece.ends[1])
                })
        },
    );
    if removed.is_empty() {
        return vec![];
    }
    let touched = removed.iter().map(|&i| pieces[i].track).collect();
    Connection {
        intervals: vec![],
        vias: vec![],
        remaining: surviving_runs(pieces, &removed, touched),
    }
    .apply(s)
}

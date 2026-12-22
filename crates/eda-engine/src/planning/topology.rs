//! Candidate airwires only. The graph contracts these over actual copper.
use super::Terminal;
use eda_model::{
    Id,
    planning::{Intent, Role, Topology},
};

fn span(a: Terminal, b: Terminal) -> f64 {
    (a.position.x.abs_diff(b.position.x) as f64).hypot(a.position.y.abs_diff(b.position.y) as f64)
}

fn connect(nodes: &[Terminal], top: Topology, sources: usize, ends: usize) -> Vec<[Terminal; 2]> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut chain = |v: &[Terminal]| out.extend(v.windows(2).map(|w| [w[0], w[1]]));
    if top == Topology::Daisy {
        chain(nodes);
        return out;
    }
    chain(&nodes[..sources]);
    let loads = &nodes[sources..nodes.len() - ends];
    let terms = &nodes[nodes.len() - ends..];
    if top == Topology::Star {
        for &load in loads {
            out.push([nodes[0], load]);
        }
        for &term in terms {
            out.push([loads.last().copied().unwrap_or(nodes[0]), term]);
        }
    } else {
        for (k, &end) in terms.iter().enumerate() {
            let mut prev = nodes[k % sources];
            for &node in loads.iter().skip(k).step_by(ends).chain([&end]) {
                out.push([prev, node]);
                prev = node;
            }
        }
    }
    out
}

pub(super) fn edges(ordered: &[Terminal], intent: &Intent) -> Vec<[Id; 2]> {
    use Topology::*;
    let mut top = intent.topology;
    if ordered.len() < 2 || matches!(top, Shortest | Horizontal | Vertical) {
        return vec![];
    }
    // Explicit sequences in older projects already encode the branch assignment.
    if !intent.order.is_empty() && intent.roles.is_empty() {
        let step = match top {
            Star => ordered.len(),
            MidDriven => 2,
            Balanced => intent.branches.max(2) as usize,
            _ => 1,
        };
        return (1..ordered.len())
            .map(|j| [ordered[j.saturating_sub(step)].id, ordered[j].id])
            .collect();
    }
    let role = |t: &Terminal| match intent.roles.get(&t.id).copied().unwrap_or_default() {
        Role::Source => 0,
        Role::Load => 1,
        Role::Terminator => 2,
    };
    let mut nodes = ordered.to_vec();
    nodes.sort_by_key(role);
    let mut sources = nodes.iter().filter(|t| role(t) == 0).count();
    let mut ends = nodes.iter().filter(|t| role(t) == 2).count();
    if (top == MidDriven && ends != 2) || (top == Balanced && ends == 0) {
        top = Daisy
    }
    if matches!(top, Star | Balanced | MidDriven) && sources == 0 {
        sources = 1;
        ends = ends.min(nodes.len() - 1);
        if top != Star && ends == 0 {
            top = Daisy
        }
    }
    // Exact search within each role for up to eight nodes. Larger nets use
    // nearest-neighbour order within each role to bound interactive latency.
    if nodes.len() > 8 && intent.order.is_empty() {
        for j in 1..nodes.len() {
            let k = (j..nodes.len())
                .take_while(|&k| role(&nodes[k]) == role(&nodes[j]))
                .min_by(|&a, &b| {
                    span(nodes[j - 1], nodes[a]).total_cmp(&span(nodes[j - 1], nodes[b]))
                })
                .unwrap();
            nodes.swap(j, k);
        }
    }
    let mut best = f64::INFINITY;
    let mut result = vec![];
    let mut visit = |v: &[Terminal]| {
        let edges = connect(v, top, sources, ends);
        let cost = edges.iter().map(|&[a, b]| span(a, b)).sum::<f64>();
        if cost < best {
            best = cost;
            result = edges.into_iter().map(|[a, b]| [a.id, b.id]).collect();
        }
    };
    fn search(
        v: &mut [Terminal],
        k: usize,
        role: &impl Fn(&Terminal) -> usize,
        visit: &mut impl FnMut(&[Terminal]),
    ) {
        if k == v.len() {
            visit(v);
            return;
        }
        for i in k..v.len() {
            if role(&v[i]) != role(&v[k]) {
                break;
            }
            v.swap(k, i);
            search(v, k + 1, role, visit);
            v.swap(k, i);
        }
    }
    if nodes.len() <= 8 && intent.order.is_empty() {
        search(&mut nodes, 0, &role, &mut visit)
    } else {
        visit(&nodes)
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_model::Point;

    #[test]
    fn shuffled_chain_reorders_and_roles_partition_branches() {
        let mut nodes: Vec<_> = [2, 0, 3, 1]
            .into_iter()
            .map(|j| Terminal {
                id: Id::new_v4(),
                position: Point::new(j * 10, j % 2),
                layers: 1,
                group: j as usize,
                pad: true,
            })
            .collect();
        let pairs = |nodes: &[Terminal], intent: &Intent| {
            let mut result: Vec<_> = edges(nodes, intent)
                .into_iter()
                .map(|edge| {
                    let mut groups =
                        edge.map(|id| nodes.iter().find(|t| t.id == id).unwrap().group);
                    groups.sort();
                    groups
                })
                .collect();
            result.sort();
            result
        };
        let mut i = Intent {
            topology: Topology::Daisy,
            ..Default::default()
        };
        assert_eq!(pairs(&nodes, &i), [[0, 1], [1, 2], [2, 3]]);
        nodes[3].position.x = 50;
        assert_eq!(pairs(&nodes, &i), [[0, 2], [1, 3], [2, 3]]);
        nodes[3].position.x = 10;
        i.roles.insert(nodes[0].id, Role::Source);
        i.roles.insert(nodes[1].id, Role::Terminator);
        i.topology = Topology::MidDriven;
        let fallback = pairs(&nodes, &i);
        i.topology = Topology::Daisy;
        assert_eq!(pairs(&nodes, &i), fallback);
        i.roles.insert(nodes[2].id, Role::Terminator);
        for t in [Topology::MidDriven, Topology::Balanced] {
            i.topology = t;
            assert_eq!(pairs(&nodes, &i), [[0, 1], [1, 2], [2, 3]]);
        }
        i.topology = Topology::Star;
        assert_eq!(pairs(&nodes, &i), [[0, 1], [1, 2], [1, 3]]);
    }
}

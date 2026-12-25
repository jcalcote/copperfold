//! Electrical paths through ordinary track vertices and physical layer transitions.
use super::*;
use crate::geometry::{self, Shape};
use eda_model::{
    Point,
    stack::native_um,
    timing::{Leg, Path, Plan, Profile},
};
use std::collections::{BTreeMap, HashMap, VecDeque};
const MM: f64 = 0.00000254;
#[derive(Default, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ParallelStatus {
    #[default]
    Disabled,
    Unavailable,
    PairExcluded,
    Measured,
}
#[derive(Default, Serialize, Debug)]
pub struct Measurement {
    pub name: String,
    pub group: String,
    pub objects: Vec<Id>,
    pub nets: Vec<Id>,
    pub routed_mm: f64,
    pub path_mm: f64,
    pub via_mm: f64,
    pub package_mm: f64,
    pub vias: usize,
    pub signal_mm: Option<f64>,
    pub delay_ps: Option<f64>,
    pub mismatch_mm: Option<f64>,
    pub mismatch_ps: Option<f64>,
    pub parallel_mm: f64,
    pub parallel_status: ParallelStatus,
    pub parallel_measured_net: Option<Id>,
    pub parallel_opposing_net: Option<Id>,
    pub parallel_excluded_nets: Vec<Id>,
    pub branches: usize,
    pub issues: Vec<String>,
    #[serde(skip)]
    pub(crate) length_problem: Option<(String, [i64; 2])>,
    pub notes: Vec<String>,
}
fn issue(out: &mut Measurement, msg: &str) {
    if !out.issues.iter().any(|x| x == msg) {
        out.issues.push(msg.into())
    }
}
pub(super) fn validate(s: &ProjectState, plan: &Plan) -> Result<()> {
    let mut names = HashSet::new();
    let b = &s.pcb.board;
    for r in &plan.profiles {
        if !text(&r.name)
            || !names.insert((r.name.to_lowercase(), r.layer.bit()))
            || !b.signal(r.layer)
            || r.reference
                .is_some_and(|l| l == r.layer || l.bit() & b.mask() == 0)
            || r.reference.is_some() != r.reference_net.is_some()
            || r.reference_net
                .is_some_and(|id| !s.pcb.nets.iter().any(|n| n.id == id))
            || [r.width_um, r.ohms, r.fs_mm, r.gap_um].contains(&Some(0))
            || r.ohms.is_some() && r.width_um.is_none()
        {
            return Err(invalid(
                "Use unique profile/layer rows, positive parameters, a width for impedance and a separate reference layer with net",
            ));
        }
    }
    if plan
        .pins
        .keys()
        .any(|id| !s.pcb.pads.iter().any(|p| p.id == *id))
        || [plan.package_fs_mm, plan.barrel_fs_mm].contains(&Some(0))
    {
        return Err(invalid("Check package pins and propagation rates"));
    }
    let mut names = HashSet::new();
    for p in &plan.paths {
        if p.parallel_um.is_some() != p.proximity_um.is_some() {
            return Err(invalid("Enable Max parallel and Within together"));
        }
        if !text(&p.name)
            || !names.insert(p.name.to_lowercase())
            || p.legs.is_empty()
            || p.min_um.zip(p.max_um).is_some_and(|(a, b)| a > b)
            || p.min_ps.zip(p.max_ps).is_some_and(|(a, b)| a > b)
            || p.group.is_empty() && (p.skew_um.is_some() || p.skew_ps.is_some())
            || !p.profile.is_empty() && !plan.profiles.iter().any(|r| r.name == p.profile)
        {
            return Err(invalid(
                "Check path name, endpoints, limits, profile and matched group",
            ));
        }
        endpoints(s, p)?;
    }
    Ok(())
}
fn endpoints(s: &ProjectState, p: &Path) -> Result<Vec<Id>> {
    let pad = |id| {
        s.pcb
            .pads
            .iter()
            .find(|a| a.id == id)
            .ok_or(invalid("Missing xSignal pad"))
    };
    let mut prev = None;
    let mut nets = vec![];
    for l in &p.legs {
        let a = pad(l.start)?;
        let b = pad(l.end)?;
        let net = a.net_id.ok_or(invalid("Unassigned xSignal endpoint"))?;
        if [a.id, b.id].iter().any(|id| {
            let mut assignments = s.pcb.nets.iter().flat_map(|n| {
                n.member_pad_ids
                    .iter()
                    .filter(|pad| *pad == id)
                    .map(move |_| n.id)
            });
            assignments.next() != Some(net) || assignments.next().is_some()
        }) {
            return Err(invalid("Missing or stale xSignal endpoint assignment"));
        }
        if a.id == b.id
            || a.net_id != b.net_id
            || nets.contains(&net)
            || prev.is_some_and(|c| c != a.component_id)
        {
            return Err(invalid(
                "Each leg must join distinct pads on one net. Cross nets only through the same series component",
            ));
        }
        prev = Some(b.component_id);
        nets.push(net);
    }
    if nets.is_empty() {
        return Err(invalid("No path endpoints"));
    }
    Ok(nets)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Node(Point, u64);
#[derive(Clone, Copy)]
struct Edge {
    a: Node,
    b: Node,
    id: Id,
    layer: Option<Layer>,
    mm: f64,
    width: i64,
}
fn dist(a: Point, b: Point) -> f64 {
    (a.x.abs_diff(b.x) as f64).hypot(a.y.abs_diff(b.y) as f64)
}
fn between(a: Point, q: Point, b: Point) -> bool {
    let d = |x: i64, y: i64| i128::from(x) - i128::from(y);
    d(q.x, a.x) * d(b.y, a.y) == d(q.y, a.y) * d(b.x, a.x)
        && q.x >= a.x.min(b.x)
        && q.x <= a.x.max(b.x)
        && q.y >= a.y.min(b.y)
        && q.y <= a.y.max(b.y)
}
fn walk(
    s: &ProjectState,
    lands: &[geometry::Copper],
    l: &Leg,
    net: Id,
    out: &mut Measurement,
) -> Result<Vec<Edge>> {
    let p = &s.pcb;
    let b = &p.board;
    let tracks: Vec<_> = p.tracks.iter().filter(|t| t.net_id == net).collect();
    if b.primitives
        .iter()
        .any(|o| o.net_id == Some(net) && o.routed)
    {
        return Err(invalid("Arc on measured net requires manual review"));
    }
    let length = |id, w: &[Point]| {
        let a = geometry::metric_point(p, id, w[0], 0);
        let b = geometry::metric_point(p, id, w[1], 1);
        (a.x - b.x).hypot(a.y - b.y) * MM
    };
    let mut cuts = HashSet::new();
    for t in &tracks {
        for q in &t.vertices {
            cuts.insert(Node(*q, t.layer.bit()));
        }
        out.routed_mm += t.vertices.windows(2).map(|w| length(t.id, w)).sum::<f64>();
    }
    let mut edges = vec![];
    for v in p.vias.iter().filter(|v| v.net_id == net) {
        let mut z = 0.;
        let mut last = None;
        for row in b.stackup() {
            let axis = z + row.copper_um as f64 / 2.;
            z += row.copper_um as f64 + row.dielectric_um as f64;
            if row.layer.bit() & b.expand(v.layer_mask) == 0 {
                continue;
            }
            let node = Node(v.position, row.layer.bit());
            cuts.insert(node);
            if let Some((a, prior)) = last {
                edges.push(Edge {
                    a,
                    b: node,
                    id: v.id,
                    layer: None,
                    mm: (axis - prior) / 1000.,
                    width: 0,
                });
            }
            last = Some((node, axis));
        }
    }
    let land = |id| {
        lands
            .iter()
            .find(|x| x.object_id == id)
            .ok_or(invalid("Missing endpoint geometry"))
    };
    for id in [l.start, l.end] {
        let x = land(id)?;
        for layer in b.layers() {
            if layer.bit() & x.layers != 0 {
                cuts.insert(Node(x.shape.center(), layer.bit()));
            }
        }
    }
    for t in tracks {
        for w in t.vertices.windows(2) {
            let mut points: Vec<_> = cuts
                .iter()
                .filter(|q| q.1 == t.layer.bit() && between(w[0], q.0, w[1]))
                .copied()
                .collect();
            points.sort_by(|a, c| dist(w[0], a.0).total_cmp(&dist(w[0], c.0)));
            for pair in points.windows(2) {
                edges.push(Edge {
                    a: pair[0],
                    b: pair[1],
                    id: t.id,
                    layer: Some(t.layer),
                    width: t.width,
                    mm: dist(pair[0].0, pair[1].0) / dist(w[0], w[1]) * length(t.id, w),
                })
            }
        }
    }
    let mut adj: HashMap<Node, Vec<(Node, usize)>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        adj.entry(e.a).or_default().push((e.b, i));
        adj.entry(e.b).or_default().push((e.a, i));
    }
    let terminal = |id| -> Result<Node> {
        let x = land(id)?;
        let mut it = adj
            .keys()
            .filter(|q| q.0 == x.shape.center() && q.1 & x.layers != 0);
        let pt = *it
            .next()
            .ok_or(invalid("No centerline route at endpoint"))?;
        if it.next().is_some() {
            return Err(invalid("Ambiguous pad entry on multiple layers"));
        }
        Ok(pt)
    };
    let start = terminal(l.start)?;
    let mut node = terminal(l.end)?;
    let mut prev = HashMap::from([(start, (start, usize::MAX))]);
    let mut queue = VecDeque::from([start]);
    while let Some(n) = queue.pop_front() {
        for &(next, index) in &adj[&n] {
            if prev[&n].1 == index {
                continue;
            }
            if prev.insert(next, (n, index)).is_some() {
                return Err(invalid("Loop or overlapping centerlines on xSignal"));
            }
            queue.push_back(next);
        }
    }
    let mut path = vec![];
    while node != start {
        let &(from, i) = prev
            .get(&node)
            .ok_or(invalid("Disconnected xSignal path"))?;
        path.push(edges[i]);
        node = from;
    }
    let used: HashSet<_> = path.iter().map(|e| e.id).collect();
    out.branches += adj
        .iter()
        .filter(|(node, links)| {
            prev.contains_key(node)
                && links.len() > 2
                && links.iter().any(|(_, i)| {
                    !used.contains(&edges[*i].id)
                        || edges[*i].layer.is_some()
                            && !path
                                .iter()
                                .any(|e| e.a == edges[*i].a && e.b == edges[*i].b)
                })
        })
        .count();
    Ok(path)
}
// Each path edge is visited once. Merge same-opponent projections here
// (even on opposite sides), then add across edges of the same net only.
fn parallel(
    e: Edge,
    s: &ProjectState,
    net: Id,
    gap: u32,
    excluded: &HashSet<Id>,
    totals: &mut BTreeMap<(Id, Id), f64>,
) {
    let vector = |p: Point| {
        (
            i128::from(p.x) - i128::from(e.a.0.x),
            i128::from(p.y) - i128::from(e.a.0.y),
        )
    };
    let (x, y) = vector(e.b.0);
    let len = (x as f64).hypot(y as f64);
    let mut runs = HashMap::<Id, Vec<(f64, f64)>>::new();
    for t in
        s.pcb.tracks.iter().filter(|t| {
            Some(t.layer) == e.layer && t.net_id != net && !excluded.contains(&t.net_id)
        })
    {
        let radii = (e.width as f64 + t.width as f64) / 2.;
        for w in t.vertices.windows(2) {
            let [(u, v), (a, b)] = [vector(w[0]), vector(w[1])];
            let cross = u * y - v * x;
            if cross != a * y - b * x
                || ((cross.abs() as f64 / len) - radii).round() > native_um(gap) as f64
            {
                continue;
            }
            let start = (u * x + v * y) as f64 / len;
            let end = (a * x + b * y) as f64 / len;
            let bounds = (start.min(end).max(0.), start.max(end).min(len));
            if bounds.1 > bounds.0 {
                runs.entry(t.net_id).or_default().push(bounds);
            }
        }
    }
    for (opponent, ranges) in runs {
        *totals.entry((net, opponent)).or_default() += super::measure::coverage(ranges) * MM;
    }
}
fn reference(s: &ProjectState, e: Edge, r: &Profile) -> bool {
    let (Some(l), Some(net)) = (r.reference, r.reference_net) else {
        return true;
    };
    let shape = Shape::Capsule(e.a.0.into(), e.b.0.into(), e.width as f64 / 2.);
    crate::pours::covers(s, l.bit(), net, shape)
}
fn measure(
    s: &ProjectState,
    lands: &[geometry::Copper],
    p: &Path,
    out: &mut Measurement,
) -> Result<()> {
    let plan = &s.pcb.board.timing;
    let nets = endpoints(s, p)?;
    out.nets = nets.clone();
    let mut totals = BTreeMap::new();
    let paired: HashSet<_> = s
        .pcb
        .board
        .signals
        .pairs
        .iter()
        .flat_map(|pair| pair.nets())
        .collect();
    let mut delay = Some(0.);
    let mut holes = HashSet::new();
    for (l, net) in p.legs.iter().zip(nets) {
        for id in [l.start, l.end] {
            out.objects.push(id);
            out.package_mm += plan.pins.get(&id).copied().unwrap_or_default() as f64 / 1000.;
        }
        let edges = walk(s, lands, l, net, out)?;
        if p.point_to_point && s.pcb.pads.iter().filter(|a| a.net_id == Some(net)).count() != 2 {
            issue(out, "More than two pads on point-to-point net")
        }
        for e in edges {
            if !out.objects.contains(&e.id) {
                out.objects.push(e.id)
            }
            if let Some(layer) = e.layer {
                out.path_mm += e.mm;
                if let Some(gap) = p.proximity_um
                    && !paired.contains(&net)
                {
                    parallel(e, s, net, gap, &paired, &mut totals);
                }
                let r = plan
                    .profiles
                    .iter()
                    .find(|r| r.name == p.profile && r.layer == layer);
                if let Some(r) = r {
                    if r.width_um
                        .is_some_and(|w| native_um(w).abs_diff(e.width) > 1)
                    {
                        issue(out, "Width differs from impedance profile")
                    }
                    if let Some(gap) = r.gap_um {
                        let pair = s
                            .pcb
                            .board
                            .signals
                            .pairs
                            .iter()
                            .find(|d| d.nets().contains(&net));
                        if pair.is_none_or(|d| {
                            super::effective(&s.pcb, &s.pcb.board.signals, d, layer).gap_um
                                != Some(eda_model::Microns::whole(gap))
                        }) {
                            issue(out, "Preferred pair gap differs from profile")
                        }
                    }
                    if r.reference_net == Some(net) || !reference(s, e, r) {
                        issue(out, "Missing or interrupted reference copper")
                    }
                } else if !p.profile.is_empty() {
                    issue(out, "No profile for a routed layer")
                }
                delay = delay
                    .zip(r.and_then(|r| r.fs_mm))
                    .map(|(a, v)| a + v as f64 * e.mm / 1000.);
            } else {
                out.via_mm += e.mm;
                if holes.insert(e.id)
                    && let Some(limit) = p.return_um
                {
                    let v = s.pcb.vias.iter().find(|v| v.id == e.id).unwrap();
                    let refs: Vec<_> = plan
                        .profiles
                        .iter()
                        .filter(|r| {
                            r.name == p.profile
                                && s.pcb.tracks.iter().any(|t| {
                                    t.net_id == net
                                        && t.layer == r.layer
                                        && t.vertices.contains(&v.position)
                                })
                        })
                        .filter_map(|r| r.reference.zip(r.reference_net))
                        .collect();
                    if refs.len() < 2
                        || !s.pcb.vias.iter().any(|other| {
                            other.id != v.id
                                && dist(v.position, other.position) <= native_um(limit) as f64
                                && refs.iter().all(|(l, n)| {
                                    other.net_id == *n
                                        && crate::pours::fill(s).iter().any(|i| {
                                            i.bit == l.bit()
                                                && i.net == *n
                                                && i.contacts.contains(&other.id)
                                        })
                                })
                        })
                    {
                        issue(
                            out,
                            "No nearby return via contacting the selected references",
                        )
                    }
                }
                delay = delay
                    .zip(plan.barrel_fs_mm)
                    .map(|(a, v)| a + v as f64 * e.mm / 1000.);
            }
        }
    }
    if p.point_to_point && out.branches > 0 {
        issue(out, "Branch on point-to-point signal")
    }
    out.vias = holes.len();
    if out.package_mm > 0. {
        delay = delay
            .zip(plan.package_fs_mm)
            .map(|(a, v)| a + v as f64 * out.package_mm / 1000.);
    }
    out.delay_ps = delay;
    let mm = out.package_mm + out.path_mm + out.via_mm;
    out.signal_mm = Some(mm);
    if p.max_vias.is_some_and(|n| out.vias > n as usize) {
        issue(out, "Via budget exceeded")
    }
    if let Some(max) = p.parallel_um {
        out.parallel_excluded_nets = out
            .nets
            .iter()
            .copied()
            .filter(|n| paired.contains(n))
            .collect();
        out.parallel_status = if out.parallel_excluded_nets.len() == out.nets.len() {
            ParallelStatus::PairExcluded
        } else {
            ParallelStatus::Measured
        };
        // Stable net ID order resolves ties, including floating point noise
        // introduced by splitting a diagonal into multiple edges.
        for ((measured, opposing), mm) in totals {
            if mm > out.parallel_mm + 1e-10 {
                out.parallel_mm = mm;
                out.parallel_measured_net = Some(measured);
                out.parallel_opposing_net = Some(opposing);
            }
        }
        if out.parallel_mm * 1000. > max as f64 + 0.01 {
            let name = |id| {
                s.pcb
                    .nets
                    .iter()
                    .find(|n| Some(n.id) == id)
                    .map_or("?", |n| n.name.as_str())
            };
            issue(
                out,
                &format!(
                    "Parallel exposure exceeds limit · {} vs {} · {:.6} mm > {max} µm",
                    name(out.parallel_measured_net),
                    name(out.parallel_opposing_net),
                    out.parallel_mm
                ),
            )
        }
    }
    if let Some(limit) = p
        .min_um
        .filter(|n| (mm * 1e6).round() < n.nm() as f64)
        .or_else(|| p.max_um.filter(|n| (mm * 1e6).round() > n.nm() as f64))
    {
        let owner = p.length_rule.as_deref().unwrap_or(&p.name);
        let msg = format!(
            "Signal length outside limits · {owner} · {mm:.6} mm {} {:.6} mm",
            if mm < limit.mm() { "<" } else { ">" },
            limit.mm()
        );
        issue(out, &msg);
        out.length_problem = Some((msg, [(mm * 1e9).round() as i64, limit.nm() as i64 * 1000]));
    }
    if let Some(ps) = delay {
        if p.min_ps.is_some_and(|n| ps < n as f64) || p.max_ps.is_some_and(|n| ps > n as f64) {
            issue(out, "Propagation delay outside limits")
        }
    } else if p.min_ps.is_some() || p.max_ps.is_some() || p.skew_ps.is_some() {
        issue(out, "Missing propagation data")
    }
    Ok(())
}
pub fn reports(s: &ProjectState) -> Vec<Measurement> {
    let plan = &s.pcb.board.timing;
    if plan.paths.is_empty() {
        return vec![];
    }
    let lands = geometry::lands(s);
    let mut rows:Vec<_>=plan.paths.iter().map(|p|{
 let mut out=Measurement{name:p.name.clone(),group:p.group.clone(),notes:vec!["Planar track total excludes via travel. Signal length includes traversed foil distances. Missing pin lengths count as zero. Series device delay excluded. Impedance uses supplied geometry.".into()],..Default::default()};
 if p.parallel_um.is_some() {
     out.parallel_status = ParallelStatus::Unavailable;
     out.notes.push("Parallel exposure sums distinct same-layer portions per measured and opposing net, excluding differential pair nets. Earlier longest-run results may change.".into());
 }
 if let Err(err)=measure(s,&lands,p,&mut out){issue(&mut out,&err.to_string())}
 out
 }).collect();
    for i in 0..rows.len() {
        let group = &rows[i].group;
        if group.is_empty() {
            continue;
        }
        let members: Vec<_> = (0..rows.len())
            .filter(|&j| rows[j].group == *group)
            .collect();
        let skew = members.iter().filter_map(|&j| plan.paths[j].skew_um).min();
        let time = members.iter().filter_map(|&j| plan.paths[j].skew_ps).min();
        let diff = |values: Vec<Option<f64>>| -> Option<f64> {
            let v = values[0]?;
            Some(
                values.iter().try_fold(v, |a, b| Some(a.max((*b)?)))?
                    - values.iter().try_fold(v, |a, b| Some(a.min((*b)?)))?,
            )
        };
        let mm = diff(members.iter().map(|&j| rows[j].signal_mm).collect());
        let ps = diff(members.iter().map(|&j| rows[j].delay_ps).collect());
        let r = &mut rows[i];
        r.mismatch_mm = mm;
        r.mismatch_ps = ps;
        if members.len() < 2 {
            issue(r, "Matched group needs two paths")
        }
        if skew.is_some_and(|n| mm.is_none_or(|v| v * 1000. > n as f64 + 0.01)) {
            issue(r, "Group length mismatch or incomplete path")
        }
        if time.is_some_and(|n| ps.is_none_or(|v| v > n as f64)) {
            issue(r, "Group delay mismatch or missing rate")
        }
    }
    rows
}

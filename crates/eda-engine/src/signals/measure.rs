use super::*;
use crate::geometry::{Shape, separation};
use eda_model::{Point, Track};
#[derive(Debug, Serialize)]
pub struct Report {
    pub name: String,
    pub positive: Id,
    pub negative: Id,
    pub length_mm: [f64; 2],
    pub skew_mm: f64,
    pub vias: [usize; 2],
    pub coupled_mm: [f64; 2],
    pub uncoupled_mm: [f64; 2],
    pub minimum_gap_mm: Option<f64>,
    pub tracks: Vec<Id>,
    pub problems: Vec<String>,
    #[serde(skip)]
    pub(super) details: std::collections::BTreeMap<String, (Vec<Id>, [i64; 2])>,
}
pub(super) const VIA_SPAN: &str = "Pair vias use different layer spans";
pub(super) const VIA_COUNT: &str = "Unequal via counts";
const MM: f64 = 0.00000254;
fn vector(a: Point, b: Point) -> (f64, f64) {
    ((b.x - a.x) as f64, (b.y - a.y) as f64)
}
fn capsule(pcb: &Pcb, v: &[Point], t: &Track) -> Shape {
    Shape::Capsule(
        crate::geometry::metric_point(pcb, t.id, v[0], 0),
        crate::geometry::metric_point(pcb, t.id, v[1], 1),
        eda_model::dimension::physical_ticks(t.width, t.width_nm) / 2.,
    )
}
pub(super) fn coverage(mut ranges: Vec<(f64, f64)>) -> f64 {
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut end, mut sum) = (0_f64, 0.);
    for (a, b) in ranges {
        sum += (b - end.max(a)).max(0.);
        end = end.max(b)
    }
    sum
}
fn report(s: &ProjectState, pair: &Pair) -> Report {
    let pcb = &s.pcb;
    let nets = pair.nets();
    let lanes = nets.map(|n| {
        pcb.tracks
            .iter()
            .filter(|t| t.net_id == n)
            .collect::<Vec<_>>()
    });
    let mut out = Report {
        name: pair.name.clone(),
        positive: pair.positive,
        negative: pair.negative,
        length_mm: [0.; 2],
        skew_mm: 0.,
        vias: nets.map(|n| pcb.vias.iter().filter(|v| v.net_id == n).count()),
        coupled_mm: [0.; 2],
        uncoupled_mm: [0.; 2],
        minimum_gap_mm: None,
        tracks: vec![],
        problems: vec![],
        details: Default::default(),
    };
    let mut skew = u32::MAX;
    // Aggregate only tracks governed by the same winning length rule.
    let mut free = vec![[0.0; 2]; pcb.board.signals.rules.len()];
    let mut problems = std::collections::BTreeSet::new();
    let mut over = Vec::new();
    let mut free_tracks = vec![[Vec::new(), Vec::new()]; free.len()];
    let mut record =
        |label: &str, owner: usize, actual: f64, limit: eda_model::Microns, objects: Vec<Id>| {
            let row = &pcb.board.signals.rules[owner];
            let msg = format!(
                "{label} · {} · {actual:.6} mm {} {:.6} mm",
                row.name,
                if actual < limit.mm() { "<" } else { ">" },
                limit.mm()
            );
            let (ids, _) = out.details.entry(msg).or_insert_with(|| {
                (
                    vec![],
                    [(actual * 1e9).round() as i64, limit.nm() as i64 * 1000],
                )
            });
            for id in objects {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        };
    let mut strict_over = false;
    for i in 0..2 {
        for &t in &lanes[i] {
            out.tracks.push(t.id);
            let (r, owner) = applicable(pcb, &pcb.board.signals, pair, t.layer);
            skew = skew.min(r.skew_um.unwrap_or(u32::MAX));

            let width = eda_model::dimension::scalar(t.width, t.width_nm);
            if let Some((limit, index)) = r
                .min_width_um
                .filter(|&n| width < n)
                .zip(owner.width[0])
                .or_else(|| r.max_width_um.filter(|&n| width > n).zip(owner.width[1]))
            {
                record(
                    "Track width outside pair limits",
                    index,
                    width.mm(),
                    limit,
                    vec![t.id],
                );
            }
            for edge in t.vertices.windows(2) {
                let at = crate::geometry::metric_point(pcb, t.id, edge[0], 0);
                let end = crate::geometry::metric_point(pcb, t.id, edge[1], 1);
                let (x, y) = (end.x - at.x, end.y - at.y);
                let len = x.hypot(y);
                if len == 0. {
                    continue;
                }
                out.length_mm[i] += len * MM;
                let mut ranges = vec![];
                let mut projected = vec![];
                let mut excess = None;
                for other in lanes[1 - i].iter().filter(|o| o.layer == t.layer) {
                    for v in other.vertices.windows(2) {
                        let gap = separation(capsule(pcb, edge, t), capsule(pcb, v, other)) * MM;
                        out.minimum_gap_mm = Some(out.minimum_gap_mm.map_or(gap, |g| g.min(gap)));
                        let under = r
                            .min_gap_um
                            .is_some_and(|m| (gap * 1e6).round() < m.nm() as f64);
                        if under && let Some((limit, index)) = r.min_gap_um.zip(owner.gap[0]) {
                            record(
                                "Spacing below minimum pair gap",
                                index,
                                gap,
                                limit,
                                vec![t.id, other.id],
                            );
                        }
                        let (dx, dy) = vector(v[0], v[1]);
                        if (dx * y - dy * x).abs() > len * 1.5 {
                            continue;
                        }
                        let project = |i: usize| {
                            let point = crate::geometry::metric_point(pcb, other.id, v[i], i);
                            let (a, b) = (point.x - at.x, point.y - at.y);
                            (a * x + b * y) / len
                        };
                        let (a, b) = (project(0), project(1));
                        let (lo, hi) = (a.min(b).max(0.), a.max(b).min(len));
                        if hi <= lo {
                            continue;
                        }
                        let limit = if r.kicad_window && r.max_gap_um.is_none() {
                            f64::INFINITY
                        } else {
                            r.max_gap_um.or(r.gap_um).map_or_else(
                                || crate::checks::constraints(s).copper_clearance as f64 * MM,
                                |m| m.mm(),
                            )
                        };
                        if r.max_gap_um.is_some() && !under {
                            projected.push((lo, hi));
                        }
                        if !under && (gap * 1e6).round() <= (limit * 1e6).round() {
                            ranges.push((lo, hi))
                        } else if !under && excess.is_none_or(|(g, _)| gap < g) {
                            excess = Some((gap, other.id));
                        }
                    }
                }
                let coupled = coverage(ranges);
                // A nearby valid lane takes precedence over a more distant
                // parallel segment of that same lane (e.g. a tuning loop).
                if coverage(projected) > coupled + 1.
                    && let Some((gap, other)) = excess
                    && let Some((max, index)) = r.max_gap_um.zip(owner.gap[1])
                {
                    over.push((index, gap, max, t.id, other, r.kicad_window));
                    // Imported gap windows check every parallel run. Existing
                    // native routes permit short parallel pad escapes before
                    // converging to pitch. They still consume uncoupled length.
                    strict_over |= r.kicad_window;
                }
                out.coupled_mm[i] += coupled * MM;
                if let Some(j) = owner.uncoupled {
                    if len > coupled && free_tracks[j][i].last() != Some(&t.id) {
                        free_tracks[j][i].push(t.id);
                    }
                    free[j][i] += (len - coupled).max(0.) * MM;
                }
            }
        }
        // Generator witness lengths include true original arcs and any
        // covered sub-grid links. Keep their uncertain coupling explicit.
        if pcb.board.patterns.iter().any(|g| {
            g.lanes
                .iter()
                .any(|l| l.net_id == nets[i] && !l.original.is_empty())
        }) {
            out.length_mm[i] = pattern::net_mm(s, nets[i]).unwrap_or(out.length_mm[i]);
        }
        out.uncoupled_mm[i] = (out.length_mm[i] - out.coupled_mm[i]).max(0.);
    }
    if pcb
        .board
        .primitives
        .iter()
        .any(|o| o.routed && o.net_id.is_some_and(|n| nets.contains(&n)))
    {
        problems.insert("Routed arcs require manual review of skew and coupling".into());
    }
    if lanes[0].is_empty() != lanes[1].is_empty() {
        problems.insert("One lane has no routed tracks".into());
    }
    let spans = nets.map(|net| {
        let mut spans = pcb
            .vias
            .iter()
            .filter(|v| v.net_id == net)
            .map(|v| pcb.board.expand(v.layer_mask))
            .collect::<Vec<_>>();
        spans.sort_unstable();
        spans
    });
    if out.vias[0] == out.vias[1] && spans[0] != spans[1] {
        problems.insert(VIA_SPAN.into());
    }
    if out.vias[0] != out.vias[1] {
        problems.insert(VIA_COUNT.into());
    }
    out.skew_mm = (out.length_mm[0] - out.length_mm[1]).abs();
    if out.skew_mm * 1000. > skew as f64 + 0.01 {
        problems.insert("Length mismatch exceeds skew limit".into());
    }
    for (index, gap, max, first, second, strict) in over {
        if out.coupled_mm[0] == 0. || (strict_over && strict) {
            record(
                if out.coupled_mm[0] == 0. {
                    "No parallel run within maximum pair gap"
                } else {
                    "Parallel spacing exceeds maximum pair gap"
                },
                index,
                gap,
                max,
                vec![first, second],
            );
        }
    }
    for (j, (row, lanes)) in pcb.board.signals.rules.iter().zip(free).enumerate() {
        if let Some(limit) = row.uncoupled_um {
            let longest = lanes[0].max(lanes[1]);
            let allowance = if !row.kicad_window && limit.nm().is_multiple_of(1000) {
                10.
            } else {
                0.
            };
            if (longest * 1e6).round() > limit.nm() as f64 + allowance {
                let lane = usize::from(lanes[1] > lanes[0]);
                record(
                    "Uncoupled length exceeds limit",
                    j,
                    longest,
                    limit,
                    std::mem::take(&mut free_tracks[j][lane]),
                );
            }
        }
    }
    problems.extend(out.details.keys().cloned());
    out.problems = problems.into_iter().collect();
    out
}
pub fn reports(s: &ProjectState) -> Vec<Report> {
    s.pcb
        .board
        .signals
        .pairs
        .iter()
        .map(|pair| report(s, pair))
        .collect()
}

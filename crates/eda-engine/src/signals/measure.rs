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
}
pub(super) const VIA_SPAN: &str = "Pair vias use different layer spans";
pub(super) const VIA_COUNT: &str = "Unequal via counts";
const MM: f64 = 0.00000254;
fn vector(a: Point, b: Point) -> (f64, f64) {
    ((b.x - a.x) as f64, (b.y - a.y) as f64)
}
fn capsule(v: &[Point], t: &Track) -> Shape {
    Shape::Capsule(v[0].into(), v[1].into(), t.width as f64 / 2.)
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
    };
    let mut skew = u32::MAX;
    // Aggregate only tracks governed by the same winning length rule.
    let mut free = vec![[0.0; 2]; pcb.board.signals.rules.len()];
    let mut problems = std::collections::BTreeSet::new();
    let mut over = false;
    let mut strict_over = false;
    for i in 0..2 {
        for &t in &lanes[i] {
            out.tracks.push(t.id);
            let (r, owner) = applicable(pcb, &pcb.board.signals, pair, t.layer);
            skew = skew.min(r.skew_um.unwrap_or(u32::MAX));

            if r.min_width_um
                .is_some_and(|w| eda_model::stack::native_um(w) > t.width)
                || r.max_width_um
                    .is_some_and(|w| eda_model::stack::native_um(w) < t.width)
            {
                problems.insert("Track width outside pair limits".into());
            }
            for edge in t.vertices.windows(2) {
                let (x, y) = vector(edge[0], edge[1]);
                let len = x.hypot(y);
                if len == 0. {
                    continue;
                }
                out.length_mm[i] += len * MM;
                let mut ranges = vec![];
                let mut projected = vec![];
                for other in lanes[1 - i].iter().filter(|o| o.layer == t.layer) {
                    for v in other.vertices.windows(2) {
                        let gap = separation(capsule(edge, t), capsule(v, other)) * MM;
                        out.minimum_gap_mm = Some(out.minimum_gap_mm.map_or(gap, |g| g.min(gap)));
                        let under = r.min_gap_um.is_some_and(|m| gap * 1000. + 0.01 < m as f64);
                        if under {
                            problems.insert("Spacing below minimum pair gap".into());
                        }
                        let (dx, dy) = vector(v[0], v[1]);
                        if (dx * y - dy * x).abs() > len * 1.5 {
                            continue;
                        }
                        let project = |p| {
                            let (a, b) = vector(edge[0], p);
                            (a * x + b * y) / len
                        };
                        let (a, b) = (project(v[0]), project(v[1]));
                        let (lo, hi) = (a.min(b).max(0.), a.max(b).min(len));
                        if hi <= lo {
                            continue;
                        }
                        let limit = if r.kicad_window && r.max_gap_um.is_none() {
                            f64::INFINITY
                        } else {
                            r.max_gap_um.or(r.gap_um).map_or_else(
                                || crate::checks::constraints(s).copper_clearance as f64 * MM,
                                |m| m as f64 / 1000.,
                            )
                        };
                        if r.max_gap_um.is_some() && !under {
                            projected.push((lo, hi));
                        }
                        if !under && gap <= limit + 0.00001 {
                            ranges.push((lo, hi))
                        }
                    }
                }
                let coupled = coverage(ranges);
                // A nearby valid lane takes precedence over a more distant
                // parallel segment of that same lane (e.g. a tuning loop).
                if coverage(projected) > coupled + 1. {
                    over = true;
                    // Imported gap windows check every parallel run. Existing
                    // native routes permit short parallel pad escapes before
                    // converging to pitch. They still consume uncoupled length.
                    strict_over |= r.kicad_window;
                }
                out.coupled_mm[i] += coupled * MM;
                if let Some(j) = owner {
                    free[j][i] += (len - coupled).max(0.) * MM;
                }
            }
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
    if strict_over || (over && out.coupled_mm[0] == 0.) {
        problems.insert(
            if out.coupled_mm[0] == 0. {
                "No parallel run within maximum pair gap"
            } else {
                "Parallel spacing exceeds maximum pair gap"
            }
            .into(),
        );
    }
    for (row, lanes) in pcb.board.signals.rules.iter().zip(free) {
        if let Some(limit) = row.uncoupled_um {
            let longest = lanes[0].max(lanes[1]);
            if longest * 1000. > limit as f64 + 0.01 {
                problems.insert(format!(
                    "Uncoupled length exceeds limit · {} · {longest:.4} mm > {:.4} mm",
                    row.name,
                    limit as f64 / 1000.
                ));
            }
        }
    }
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

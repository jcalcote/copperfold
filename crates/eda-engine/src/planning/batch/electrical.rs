//! Constrained groups are staged before general routing and then protected.
//! All dimensions come from the board or explicit designer inputs.
use super::*;
use crate::{Coordinate, RouteLeg, planning::guided, signals};
use eda_model::{Point, Unit, signals::Pair, timing::Path};

pub(super) fn includes(s: &ProjectState, path: &Path, net: Id) -> bool {
    path.legs.iter().any(|leg| {
        s.pcb
            .pads
            .iter()
            .any(|p| p.id == leg.start && p.net_id == Some(net))
    })
}
fn vertices(v: &[Point]) -> Vec<Coordinate> {
    v.iter()
        .map(|q| Coordinate {
            x: q.x.to_string(),
            y: q.y.to_string(),
            unit: Unit::Native,
        })
        .collect()
}
fn lane(t: &Track) -> Proposal {
    Proposal {
        net_id: t.net_id,
        width: t.width.to_string(),
        width_unit: Unit::Native,
        replace: vec![],
        guided: true,
        legs: vec![RouteLeg {
            layer: t.layer,
            width: Some(t.width.to_string()),
            vertices: vertices(&t.vertices),
            via: None,
        }],
    }
}
fn coupled(
    s: &ProjectState,
    pair: &Pair,
    layer: Layer,
    live: &mut impl FnMut() -> bool,
) -> Result<(ProjectState, Vec<Proposal>), String> {
    if pair.nets().iter().any(|n| {
        s.pcb
            .board
            .routing
            .planning
            .nets
            .get(n)
            .is_some_and(|p| p.protect || !p.allowed.is_empty() && !p.allowed.contains(&layer))
    }) {
        return Err("Protected pair or disabled layer".into());
    }
    let req = guided::Request {
        connections: vec![],
        layers: vec![layer],
        seed_tracks: vec![],
        guide: vec![],
        width_um: 0,
    };
    let next = guided::pair(s, &req, layer, pair, &mut |_| live(), 0)?;
    let paths = next.pcb.tracks[s.pcb.tracks.len()..]
        .iter()
        .map(lane)
        .collect();
    Ok((next, paths))
}
/// Reconstruct the deterministic two-lane candidate and require byte-for-byte
/// equivalent proposals. No single-lane bypass of trial::install is allowed.
pub(super) fn replay(
    s: &mut ProjectState,
    proposals: Vec<Proposal>,
) -> Result<Vec<Id>, EngineError> {
    let mut ids = vec![];
    let mut it = proposals.into_iter();
    while let Some(p) = it.next() {
        if let Some(pair) = s
            .pcb
            .board
            .signals
            .pairs
            .iter()
            .find(|q| q.nets().contains(&p.net_id))
        {
            let invalid = || EngineError::Signal("Incomplete or altered paired route".into());
            let mate = it.next().ok_or_else(invalid)?;
            let layer = p.legs.first().ok_or_else(invalid)?.layer;
            let (next, paths) =
                coupled(s, pair, layer, &mut || true).map_err(EngineError::Signal)?;
            if paths != [p, mate] {
                return Err(invalid());
            }
            ids.extend(next.pcb.tracks[s.pcb.tracks.len()..].iter().map(|t| t.id));
            *s = next;
        } else {
            ids.extend(trial::install(s, p)?);
        }
    }
    Ok(ids)
}

fn tune(s: &mut ProjectState, first: usize, live: &mut impl FnMut() -> bool) {
    // Establish the longest minimum first so a shorter lane visited
    // earlier in the schematic can match it in the same tuning round.
    let mut order: Vec<_> = (first..s.pcb.tracks.len()).collect();
    order.sort_by_cached_key(|&i| {
        Reverse(
            signals::staged_target(s, s.pcb.tracks[i].id)
                .map(|t| (t.target_mm * 1000.).round() as u64),
        )
    });
    for i in order {
        let track = &s.pcb.tracks[i];
        let Some(added_um) = signals::staged_target(s, track.id).map(|t| t.added_um) else {
            continue;
        };
        let mut runs: Vec<_> = track.vertices.windows(2).enumerate().collect();
        runs.sort_by_key(|(_, w)| Reverse(w[0].x.abs_diff(w[1].x) + w[0].y.abs_diff(w[1].y)));
        'segments: for (segment, _) in runs.into_iter().take(8) {
            for lobes in [1, 2, 4] {
                for reverse in [false, true] {
                    if !live() {
                        return;
                    }
                    let action = signals::Action::Tune {
                        tune: signals::Tune {
                            track: track.id,
                            segment,
                            added_um,
                            lobes,
                            reverse,
                            paired: false,
                            flat_um: 1000,
                            offset_um: 0,
                        },
                    };
                    if let Ok(next) = signals::preview(s, &action) {
                        *s = next;
                        break 'segments;
                    }
                }
            }
        }
    }
}

fn orthogonal(tracks: &[Track]) -> bool {
    tracks.iter().all(|t| {
        t.vertices
            .windows(2)
            .all(|w| w[0].x == w[1].x || w[0].y == w[1].y)
    })
}
fn matched(
    s: &ProjectState,
    group: &[&Item],
    mut active: impl FnMut(&Item),
    req: &Request,
    live: &mut impl FnMut() -> bool,
) -> Result<Vec<Proposal>, String> {
    let mut stage = s.clone();
    let mut paths = vec![];
    for t in group {
        let Some((_, ends)) = endpoints(&stage, t)? else {
            continue;
        };
        active(t);
        let p = maze::Map::new(&stage, t.net, &t.layers, req).search(ends, 0, req, live)?;
        let first = stage.pcb.tracks.len();
        trial::install(&mut stage, p.clone()).map_err(|e| e.to_string())?;
        if stage.pcb.tracks.len() != first + p.legs.len() {
            return Err("Timing route changed leg count".into());
        }
        paths.push((first, p));
    }
    tune(&mut stage, s.pcb.tracks.len(), live);
    if req.orthogonal() && !orthogonal(&stage.pcb.tracks[s.pcb.tracks.len()..]) {
        return Err("Tuning needs diagonals".into());
    }
    // A temporary skew is safe only inside the private staging copy. Even
    // pre-existing mismatches must be resolved for a completed timing group.
    for (row, path) in signals::timing::reports(&stage)
        .iter()
        .zip(&stage.pcb.board.timing.paths)
    {
        if group.iter().any(|t| includes(&stage, path, t.net))
            && let Some(reason) = row.issues.first()
        {
            return Err(format!("{} · {reason}", path.name));
        }
    }
    Ok(paths
        .into_iter()
        .map(|(first, mut p)| {
            for (j, l) in p.legs.iter_mut().enumerate() {
                l.vertices = vertices(&stage.pcb.tracks[first + j].vertices)
            }
            p
        })
        .collect())
}

#[derive(Default)]
pub(super) struct Prefix {
    pub joined: HashSet<usize>,
    pub paths: Vec<Proposal>,
    pub pairs: usize,
    pub timed: usize,
}
pub(super) fn prepare(
    s: &mut ProjectState,
    tasks: &mut [Item],
    req: &Request,
    live: &mut impl FnMut() -> bool,
    publish: &mut impl FnMut(Update),
) -> Prefix {
    let mut out = Prefix::default();
    let total = tasks.len();
    let mut progress = |net: String, completed| {
        publish(Update {
            requested: total,
            pass: 1,
            total,
            done: completed,
            completed,
            net,
        })
    };
    for pair in s.pcb.board.signals.pairs.clone() {
        if !live() {
            return out;
        }
        let selected: Vec<_> = tasks
            .iter()
            .filter(|t| {
                pair.nets().contains(&t.net) && t.reason.as_deref() == Some("Needs pair routing")
            })
            .collect();
        if selected.len() != 2 || selected[0].net == selected[1].net {
            continue;
        }
        progress(
            format!("Pair · {} / {}", selected[0].name, selected[1].name),
            out.joined.len(),
        );
        let mut reason = "Pair requires a common enabled layer".to_string();
        for &layer in &selected[0].layers {
            if !selected[1].layers.contains(&layer) {
                continue;
            }
            match coupled(s, &pair, layer, live) {
                Ok((next, _))
                    if req.orthogonal() && !orthogonal(&next.pcb.tracks[s.pcb.tracks.len()..]) =>
                {
                    reason = "Coupled route needs diagonals".into();
                }
                Ok((next, paths)) => {
                    *s = next;
                    out.paths.extend(paths);
                    out.pairs += 1;
                    out.record(s, tasks);
                    reason = "Paired".into();
                    break;
                }
                Err(e) => reason = e,
            }
        }
        for t in tasks.iter_mut().filter(|t| pair.nets().contains(&t.net)) {
            t.reason = Some(reason.clone())
        }
    }
    let mut seen = HashSet::new();
    for path in s.pcb.board.timing.paths.clone() {
        if !live() {
            break;
        }
        if !path.group.is_empty() && !seen.insert(path.group.clone()) {
            continue;
        }
        let group: Vec<_> = tasks
            .iter()
            .filter(|t| {
                t.reason.is_none()
                    && s.pcb.board.timing.paths.iter().any(|p| {
                        (p.name == path.name || !path.group.is_empty() && p.group == path.group)
                            && includes(s, p, t.net)
                    })
            })
            .collect();
        if group.is_empty() {
            continue;
        }
        let mut next = s.clone();
        let result = matched(
            s,
            &group,
            |t| progress(format!("Timing · {}", t.name), out.joined.len()),
            req,
            live,
        )
        .and_then(|paths| {
            if !live() {
                return Err("Stopped".into());
            }
            apply(&mut next, paths.clone()).map_err(|e| e.to_string())?;
            Ok(paths)
        });
        if let Ok(paths) = result {
            out.timed += paths.len();
            out.paths.extend(paths);
            *s = next;
            out.record(s, tasks);
        }
    }
    out
}
impl Prefix {
    fn record(&mut self, s: &ProjectState, tasks: &[Item]) {
        self.joined = global::connectivity(s, tasks)
            .into_iter()
            .enumerate()
            .filter_map(|(i, joined)| joined.then_some(i))
            .collect();
    }
    pub fn finish(self, original: &ProjectState, stage: &ProjectState, r: &mut Review) {
        r.pairs = self.pairs;
        r.timed = self.timed;
        if self.paths.is_empty() {
            return;
        }
        r.proposals.splice(..0, self.paths);
        let tracks = &stage.pcb.tracks[original.pcb.tracks.len()..];
        for t in tracks {
            r.bends += t.vertices.len().saturating_sub(2);
            for w in t.vertices.windows(2) {
                r.length_mm +=
                    ((w[1].x - w[0].x) as f64).hypot((w[1].y - w[0].y) as f64) * 0.00000254
            }
        }
        r.tracks.splice(..0, tracks.iter().cloned());
        r.vias.splice(
            ..0,
            stage.pcb.vias[original.pcb.vias.len()..].iter().cloned(),
        );
    }
}

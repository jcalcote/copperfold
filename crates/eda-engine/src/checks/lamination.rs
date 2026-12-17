//! Physical subassemblies for a drill, plate, then press process.
//! Layer numbers here are one-based build positions, never stable slot numbers.
use eda_model::{Finding, Id, Pcb, Severity, stack::StackLayer};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Pair(usize, usize);
impl fmt::Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "L{}–L{}", self.0, self.1)
    }
}

#[derive(Default)]
pub struct Review {
    pub warnings: Vec<Finding>,
    pub stages: Vec<Vec<String>>,
    pub micro: Vec<String>,
    pub alignment: Option<&'static str>,
    pub invalid: bool,
}

/// The manager includes proposed via types. Batch DRC checks only real holes.
pub fn review(pcb: &Pcb, rows: &[StackLayer], include_types: bool) -> Review {
    let mut result = Review::default();
    let n = rows.len();
    if n < 2 {
        return result;
    }
    let mut pairs: BTreeMap<Pair, Vec<Id>> = BTreeMap::new();
    let mut types = BTreeMap::new();
    let mut masks = 0;
    for (i, row) in rows.iter().enumerate() {
        let bit = row.layer.bit();
        if bit == 0 || bit & masks != 0 {
            result.invalid = true;
            return result;
        }
        masks |= bit;
        for via in &row.via_types {
            let Some(j) = rows.iter().position(|l| l.layer == via.end) else {
                result.invalid = true;
                continue;
            };
            let p = Pair(i + 1, j + 1);
            if i >= j || via.micro && j != i + 1 || types.insert(p, via.micro).is_some() {
                result.invalid = true;
                continue;
            }
            if include_types {
                pairs.entry(p).or_default();
            }
        }
    }
    // Resolve each distinct mask once even on a board with thousands of vias.
    let mut used = BTreeMap::new();
    for via in &pcb.vias {
        if via.layer_mask != 3 || via.micro.is_some() || types.get(&Pair(1, n)) == Some(&true) {
            used.entry((via.layer_mask, via.micro))
                .or_insert_with(Vec::new)
                .push(via.id);
        }
    }
    let mut lasers = std::collections::BTreeSet::new();
    if include_types {
        for (&pair, &laser) in &types {
            if laser {
                lasers.insert(pair);
                pairs.remove(&pair);
            }
        }
    }
    for ((mask, process), ids) in used {
        let mut hits = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.layer.bit() & mask != 0)
            .map(|(i, _)| i + 1);
        let Some((start, end)) = hits.next().zip(hits.next_back()) else {
            result.invalid = true;
            continue;
        };
        let pair = Pair(start, end);
        if process.unwrap_or_else(|| types.get(&pair) == Some(&true)) {
            if end != start + 1 {
                result.invalid = true;
            }
            lasers.insert(pair);
            continue;
        }
        if mask != 3 && end - start + 1 != mask.count_ones() as usize {
            result.invalid = true;
            continue;
        }
        pairs.entry(Pair(start, end)).or_default().extend(ids);
    }
    let mut warn = |spans: &[Pair], message: String| {
        let ids: Vec<_> = spans
            .iter()
            .flat_map(|p| pairs[p].iter().copied())
            .collect();
        let mut f = super::finding("DRC_VIA_LAMINATION", pcb.id, ids, message);
        f.severity = Severity::Warning;
        f.position = f
            .object_ids
            .first()
            .and_then(|id| pcb.vias.iter().find(|v| v.id == *id))
            .map(|v| v.position);
        result.warnings.push(f);
    };
    result.micro = lasers.iter().map(ToString::to_string).collect();
    let mut mechanical = Vec::new();
    for &p in pairs.keys() {
        if p != Pair(1, n) {
            mechanical.push(p);
        }
    }
    if mechanical.is_empty() {
        return result;
    }
    // A subassembly must be complete before any encompassing span can be drilled.
    // Inspect shorter spans first. Equal spans have already been coalesced.
    mechanical.sort_by_key(|p| p.1 - p.0);
    let mut stages = Vec::<(Pair, usize)>::new();
    let mut alignment: Option<Pair> = None;
    for p in mechanical {
        let mut depth = 0;
        let mut conflict = None;
        for &(q, stage) in &stages {
            if q.1 < p.0 || q.0 > p.1 {
                continue;
            }
            if p.0 <= q.0 && q.1 <= p.1 {
                depth = depth.max(stage + 1);
            } else {
                conflict = Some(q);
            }
        }
        if let Some(q) = conflict {
            warn(
                &[q, p],
                format!(
                    "{q} and {p} share copper without nesting. Use disjoint or nested spans, or confirm a different drilling process with the fabricator."
                ),
            );
        }
        if n.is_multiple_of(2) {
            if (p.1 - p.0).is_multiple_of(2) {
                warn(
                    &[p],
                    format!(
                        "{p} spans an odd number of foils. End on a complete two-sided core or confirm a custom build."
                    ),
                );
            } else if let Some(q) = alignment {
                if p.0 % 2 != q.0 % 2 {
                    warn(
                        &[q, p],
                        format!(
                            "{q} and {p} require different core positions. Align both drill pairs to the same core build or consult the fabricator."
                        ),
                    );
                }
            } else {
                alignment = Some(p);
            }
        }
        stages.push((p, depth));
    }
    if result.warnings.is_empty() && !result.invalid {
        result.alignment = alignment.map(|p| {
            if p.0 % 2 == 0 {
                "Standard · first core L2–L3"
            } else {
                "Reversed · first core L1–L2"
            }
        });
        for (pair, stage) in stages {
            if stage == result.stages.len() {
                result.stages.push(vec![]);
            }
            result.stages[stage].push(pair.to_string());
        }
    }
    result
}

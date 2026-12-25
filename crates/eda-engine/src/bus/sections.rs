use super::*;

impl Range {
    pub(super) fn includes(&self, other: &Self) -> bool {
        self.harness.is_none()
            && other.harness.is_none()
            && self.base.eq_ignore_ascii_case(&other.base)
            && self.first.min(self.last) <= other.first.min(other.last)
            && self.first.max(self.last) >= other.first.max(other.last)
    }
}

/// Follow bends and split segments along a run. At a T only the straight
/// continuation inherits the same declaration, never the side branch.
pub(super) fn runs(lines: &[&Bus]) -> Vec<usize> {
    let mut graph = DisjointSet::new(lines.len());
    let mut endpoints = HashMap::<_, Vec<_>>::new();
    for (i, b) in lines.iter().enumerate() {
        let v = &b.vertices;
        for (at, other) in [(v[0], v[1]), (v[v.len() - 1], v[v.len() - 2])] {
            endpoints
                .entry((b.sheet_id, at))
                .or_default()
                .push((i, other));
        }
    }
    for ((sheet, point), ends) in endpoints {
        if let [(a, _), (b, _)] = ends.as_slice()
            && !lines
                .iter()
                .enumerate()
                .any(|(j, l)| j != *a && j != *b && l.sheet_id == sheet && hit(l, point))
        {
            graph.join(*a, *b);
        } else {
            for (n, &(i, a)) in ends.iter().enumerate() {
                for &(j, b) in &ends[..n] {
                    if on_segment(point, a, b) {
                        graph.join(i, j)
                    }
                }
            }
        }
    }
    (0..lines.len()).map(|i| graph.root(i)).collect()
}

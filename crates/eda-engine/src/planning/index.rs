//! Broad phase only. Exact collision predicates remain in geometry and DRC.
use crate::geometry::{Copper, Shape};
use std::collections::{BTreeSet, HashMap};
fn cells(s: Shape, gap: f64) -> Option<Vec<(i64, i64)>> {
    let (a, b, r) = match s {
        Shape::Circle(c, r) => (c, c, r),
        Shape::Capsule(a, b, r) => (a, b, r),
        Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => (a, b, 0.),
    };
    let bin = |v: f64| (v / 2_000_000.).floor() as i64;
    let d = r + gap;
    let (x, y, u, v) = (
        bin(a.x.min(b.x) - d),
        bin(a.y.min(b.y) - d),
        bin(a.x.max(b.x) + d),
        bin(a.y.max(b.y) + d),
    );
    if (u - x + 1).saturating_mul(v - y + 1) > 256 {
        return None;
    }
    Some((x..=u).flat_map(|i| (y..=v).map(move |j| (i, j))).collect())
}
pub struct Index {
    pub copper: Vec<Copper>,
    bins: HashMap<(i64, i64), Vec<usize>>,
    large: Vec<usize>,
}
impl Index {
    pub fn new(copper: Vec<Copper>) -> Self {
        let mut index = Self {
            copper,
            bins: HashMap::new(),
            large: vec![],
        };
        for (i, c) in index.copper.iter().enumerate() {
            if let Some(keys) = cells(c.shape, 0.) {
                for k in keys {
                    index.bins.entry(k).or_default().push(i)
                }
            } else {
                index.large.push(i)
            }
        }
        index
    }
    pub fn query(&self, c: &Copper, gap: i64) -> Vec<usize> {
        let mut ids = BTreeSet::new();
        if let Some(keys) = cells(c.shape, gap.max(0) as f64) {
            ids.extend(self.large.iter().copied());
            for key in keys {
                if let Some(bucket) = self.bins.get(&key) {
                    ids.extend(bucket)
                }
            }
        } else {
            ids.extend(0..self.copper.len())
        }
        ids.into_iter()
            .filter(|&j| {
                self.copper[j].layers & c.layers != 0 && self.copper[j].object_id != c.object_id
            })
            .collect()
    }
}

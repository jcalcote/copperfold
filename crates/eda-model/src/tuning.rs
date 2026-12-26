//! Board-owned length tuning unions. The ordinary routed objects remain the
//! sole source for connectivity and manufacturing. The witness lets edits
//! reject stale ownership rather than finding replacement copper by proximity.
use crate::{Id, Layer, Pcb, Point, Track, primitive::Primitive};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Accordion,
    Trombone,
    Sawtooth,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    MiteredLines,
    MiteredArcs,
    Rounded,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    #[default]
    Increment,
    Manual,
    FromNet,
    FromRules,
    Height,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    pub shape: Shape,
    pub style: Style,
    pub single_side: bool,
    pub reverse: bool,
    pub lobes: u32,
    pub flat_um: u32,
    pub height_um: u32,
    pub miter: u32,
    pub radius_percent: u32,
    pub min_joint_um: u32,
    pub tooth_width_um: u32,
    pub min_height_um: u32,
    pub angle: u32,
    pub rounding: u32,
    pub fixed_size: bool,
    pub offset_um: i32,
    pub shift_um: i32,
    pub rotation_deg: i32,
    pub pivot: i32,
    /// Primary baseline leg chosen when sliding past a bend.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<usize>,
    pub goal: Goal,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    pub target_um: u32,
    pub reference: Option<Id>,
    pub clip: bool,
    pub space_step: u32,
    pub height_step: u32,
    pub miter_step: u32,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            shape: Shape::Accordion,
            style: Style::MiteredLines,
            single_side: true,
            reverse: false,
            lobes: 2,
            flat_um: 1500,
            height_um: 1207,
            miter: 100,
            radius_percent: 100,
            min_joint_um: 250,
            tooth_width_um: 2000,
            min_height_um: 300,
            angle: 45,
            rounding: 0,
            fixed_size: false,
            offset_um: 0,
            shift_um: 0,
            rotation_deg: 0,
            pivot: 0,
            run: None,
            goal: Goal::Increment,
            rule: None,
            target_um: 2000,
            reference: None,
            clip: true,
            space_step: 100,
            height_step: 100,
            miter_step: 5,
        }
    }
}
impl Profile {
    pub fn valid(&self) -> bool {
        (1..=64).contains(&self.lobes)
            && self.miter <= 100
            && self.radius_percent <= 100
            && self.rounding <= 100
            && (1..=89).contains(&self.angle)
            && self.rotation_deg.unsigned_abs() <= 360
            && self.pivot.unsigned_abs() <= 1
            && [self.offset_um, self.shift_um]
                .into_iter()
                .all(|d| d.unsigned_abs() <= 1_000_000)
            && [
                self.flat_um,
                self.height_um,
                self.min_joint_um,
                self.tooth_width_um,
                self.min_height_um,
                self.space_step,
                self.height_step,
                self.miter_step,
            ]
            .into_iter()
            .all(|v| (1..=1_000_000).contains(&v))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceMember {
    pub uuid: Id,
    pub points_nm: Vec<[i64; 2]>,
    pub width_nm: i64,
    pub native: Option<Id>,
    pub junction: Option<Point>,
    pub witnesses: Vec<Id>,
    pub locked: bool,
}
impl SourceMember {
    pub fn length_nm(&self) -> f64 {
        let pt = |i: usize| self.points_nm[i].map(|v| v as f64);
        let [a, b] = pt(0);
        let [x, y] = pt(self.points_nm.len() - 1);
        let chord = (x - a).hypot(y - b);
        if self.points_nm.len() != 3 {
            return chord;
        }
        let [u, v] = pt(1);
        let t = ((a - u) * (y - v) - (b - v) * (x - u))
            .abs()
            .atan2((a - u) * (x - u) + (b - v) * (y - v));
        chord * (std::f64::consts::PI - t) / t.sin()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Native position of KiCad's (0,0). Needed to verify both anchors after reopening.
    pub translation: Point,
    /// Explicit user unlock does not rewrite historical generator properties.
    #[serde(default)]
    pub released: bool,
    /// Original KiCad generator values, including literal sentinel bounds.
    pub fields: BTreeMap<String, String>,
    pub baseline_nm: Vec<[i64; 2]>,
    pub coupled_nm: Vec<[i64; 2]>,
    pub reconciled: bool,
    pub unsupported: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lane {
    pub net_id: Id,
    pub baseline: Vec<Point>,
    pub segment: usize,
    pub width: i64,
    pub width_nm: Option<i64>,
    pub members: Vec<Id>,
    pub original: Vec<SourceMember>,
    pub tracks: Vec<Track>,
    pub arcs: Vec<Primitive>,
}
pub fn chain(legs: &[SourceMember]) -> Result<[[i64; 2]; 2], &'static str> {
    let mut adjacent = BTreeMap::<_, Vec<usize>>::new();
    for (i, m) in legs.iter().enumerate() {
        if !matches!(m.points_nm.len(), 2 | 3)
            || m.points_nm
                .iter()
                .flatten()
                .any(|x| x.unsigned_abs() >= 100_000_000_000)
        {
            return Err("Invalid tuning member");
        }
        for p in [m.points_nm[0], *m.points_nm.last().unwrap()] {
            adjacent.entry(p).or_default().push(i);
        }
    }
    let ends: Vec<_> = adjacent
        .iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(&p, _)| p)
        .collect();
    if ends.len() != 2 || adjacent.values().any(|v| v.len() > 2) {
        return Err("Tuning members must form one open chain");
    }
    let mut at = ends[0];
    let mut visited = BTreeSet::new();
    while let Some(&i) = adjacent[&at].iter().find(|i| !visited.contains(*i)) {
        visited.insert(i);
        let p = &legs[i].points_nm;
        let next = if p[0] == at { *p.last().unwrap() } else { p[0] };
        at = next;
    }
    if visited.len() != legs.len() || at != ends[1] {
        return Err("Disconnected tuning members");
    }
    Ok([ends[0], ends[1]])
}

pub fn reconcile(raw: &[[i64; 2]], mut ends: [[i64; 2]; 2]) -> Option<Vec<[i64; 2]>> {
    if raw.len() < 2
        || raw
            .iter()
            .chain(&ends)
            .flatten()
            .any(|x| x.unsigned_abs() >= 100_000_000_000)
    {
        return None;
    }
    if ends[1] == raw[0] || ends[0] == *raw.last()? {
        ends.reverse();
    }
    if raw[0] == ends[0] && *raw.last()? == ends[1] {
        return Some(raw.to_vec());
    }
    // An obsolete drag endpoint on a straight guide can be moved along that
    // same ray. Neither lateral displacements nor reversals have a unique fix.
    if raw.len() != 2 || raw[0] != ends[0] && raw[1] != ends[1] {
        return None;
    }
    let delta = |p: &[[i64; 2]]| [i128::from(p[1][0] - p[0][0]), i128::from(p[1][1] - p[0][1])];
    let [x, y] = delta(raw);
    let [a, b] = delta(&ends);
    (x * b == a * y && x * a + y * b > 0).then(|| ends.to_vec())
}
impl Source {
    pub fn native_guide(&self, guide: &[[i64; 2]]) -> Option<Vec<Point>> {
        let native = |x: i64| (x as f64 / 2.54).round() as i64;
        guide
            .iter()
            .map(|&[x, y]| {
                Some(Point::new(
                    self.translation.x.checked_add(native(x))?,
                    self.translation.y.checked_sub(native(y))?,
                ))
            })
            .collect()
    }
    fn owns_guide(&self, index: usize, lane: &Lane) -> bool {
        let Ok(ends) = chain(&lane.original) else {
            return false;
        };
        if !self.unsupported.is_empty() {
            return true;
        }
        let raw = if index == 0 {
            &self.baseline_nm
        } else {
            &self.coupled_nm
        };
        reconcile(raw, ends)
            .and_then(|guide| self.native_guide(&guide))
            .as_ref()
            == Some(&lane.baseline)
    }
}
impl Lane {
    fn consistent_members(&self) -> bool {
        let source_ids = self
            .original
            .iter()
            .filter_map(|m| m.native)
            .collect::<HashSet<_>>();
        if self.original.iter().filter(|m| m.native.is_some()).count() != source_ids.len() {
            return false;
        }
        if !source_ids.is_empty() && self.members.iter().any(|id| source_ids.contains(id)) {
            return self.members.len() == source_ids.len()
                && self.members.iter().all(|id| source_ids.contains(id));
        }
        // Regenerated geometry must retain both ends of its entire host.
        if let [t] = &self.tracks[..] {
            return self.arcs.is_empty()
                && t.vertices.first() == self.baseline.first()
                && t.vertices.last() == self.baseline.last();
        }
        false
    }
    pub fn length_mm(&self) -> f64 {
        if !self.original.is_empty()
            && self
                .original
                .iter()
                .any(|m| m.native.is_some_and(|i| self.members.contains(&i)))
        {
            return self
                .original
                .iter()
                .map(SourceMember::length_nm)
                .sum::<f64>()
                / 1e6;
        }
        self.tracks
            .iter()
            .flat_map(|t| t.vertices.windows(2))
            .map(|e| (e[0].x as f64 - e[1].x as f64).hypot(e[0].y as f64 - e[1].y as f64))
            .sum::<f64>()
            * 0.00000254
    }
    pub fn leg(&self) -> [Point; 2] {
        [self.baseline[self.segment], self.baseline[self.segment + 1]]
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pattern {
    pub id: Id,
    pub source: Option<Source>,
    pub layer: Layer,
    pub lanes: Vec<Lane>,
    pub profile: Profile,
}
impl Pattern {
    pub fn members(&self) -> impl Iterator<Item = Id> + '_ {
        self.lanes.iter().flat_map(|l| l.members.iter().copied())
    }
    pub fn generator_locked(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|s| !s.released && s.fields.get("locked").is_some_and(|v| v == "yes"))
    }
    pub fn editable(&self) -> bool {
        self.source
            .as_ref()
            .is_none_or(|s| s.unsupported.is_empty())
    }
}
impl Pcb {
    pub fn pattern(&self, id: Id) -> Option<&Pattern> {
        self.board
            .patterns
            .iter()
            .find(|p| p.id == id || p.members().any(|i| i == id))
    }
    pub fn valid_patterns(&self) -> bool {
        let mut active = HashSet::new();
        let mut originals = HashSet::new();
        self.board.patterns.iter().all(|p| {
            let mut nets = HashSet::new();
            !p.id.is_nil()
                && active.insert(p.id)
                && originals.insert(p.id)
                && p.profile.valid()
                && p.profile
                    .run
                    .is_none_or(|i| p.lanes.first().is_some_and(|l| l.segment == i))
                && self.board.layers().contains(&p.layer)
                && (1..=2).contains(&p.lanes.len())
                && p.lanes.iter().enumerate().all(|(index, l)| {
                    let mut owned = HashSet::new();
                    self.nets.iter().any(|n| n.id == l.net_id)
                        && nets.insert(l.net_id)
                        && l.width > 0
                        && (!p.editable()
                            || (l.segment < l.baseline.len().saturating_sub(1)
                                && l.baseline.windows(2).all(|w| w[0] != w[1])))
                        && l.baseline.iter().all(|v| {
                            v.x.unsigned_abs() <= 40_000_000_000
                                && v.y.unsigned_abs() <= 40_000_000_000
                        })
                        && !l.members.is_empty()
                        && l.consistent_members()
                        && l.members
                            .iter()
                            .all(|&i| !i.is_nil() && active.insert(i) && owned.insert(i))
                        && l.tracks.iter().all(|t| {
                            owned.remove(&t.id)
                                && t.net_id == l.net_id
                                && t.layer == p.layer
                                && t.width == l.width
                                && t.width_nm == l.width_nm
                                && self
                                    .tracks
                                    .iter()
                                    .find(|a| a.id == t.id)
                                    .is_some_and(|a| a.same_copper(t))
                        })
                        && l.arcs.iter().all(|a| {
                            owned.remove(&a.id)
                                && a.routed
                                && a.arc()
                                && a.net_id == Some(l.net_id)
                                && a.layers() == p.layer.bit()
                                && a.width == l.width
                                && a.width_nm == l.width_nm
                                && self
                                    .board
                                    .primitives
                                    .iter()
                                    .find(|o| o.id == a.id)
                                    .is_some_and(|o| {
                                        let mut copy = a.clone();
                                        copy.locked = o.locked;
                                        copy == *o
                                    })
                        })
                        && owned.is_empty()
                        && p.source.is_some() != l.original.is_empty()
                        && p.source.as_ref().is_none_or(|src| src.owns_guide(index, l))
                        && l.original.iter().all(|m| {
                            !m.uuid.is_nil()
                                && originals.insert(m.uuid)
                                && Some(m.width_nm) == l.width_nm
                                && matches!(m.points_nm.len(), 2 | 3)
                                && m.length_nm().is_finite()
                                && m.length_nm() > 0.
                                && match m.native {
                                    Some(_) => m.junction.is_none() && m.witnesses.is_empty(),
                                    None => {
                                        m.junction.is_some()
                                            && m.witnesses.len() == 2
                                            && m.witnesses[0] != m.witnesses[1]
                                            && m.witnesses.iter().all(|id| !id.is_nil())
                                    }
                                }
                        })
                })
        })
    }
}

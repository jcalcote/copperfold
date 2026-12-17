//! Individually authored PCB objects. Free pads never acquire component identities.
use crate::{Id, Point};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Pad,
    Via,
    Line,
    Arc,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    #[default]
    Top,
    Bottom,
    Multi,
    TopOverlay,
    BottomOverlay,
    Mechanical,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Primitive {
    pub id: Id,
    pub kind: Kind,
    pub face: Face,
    pub points: Vec<Point>,
    pub net_id: Option<Id>,
    pub locked: bool,
    pub width: i64,
    pub height: i64,
    pub drill: i64,
    pub clockwise: bool,
    pub rectangular: bool,
    pub mask_expansion: Option<i64>,
    pub paste_expansion: Option<i64>,
    pub tented: [bool; 2],
}
impl Primitive {
    pub fn layers(&self) -> u64 {
        match self.face {
            Face::Top => 1,
            Face::Bottom => 2,
            Face::Multi => 3,
            _ => 0,
        }
    }
    pub fn valid(&self) -> bool {
        let size = 1..=400_000_000;
        if !size.contains(&self.width)
            || self
                .points
                .iter()
                .any(|p| p.x.unsigned_abs() > 40_000_000_000 || p.y.unsigned_abs() > 40_000_000_000)
        {
            return false;
        }
        match self.kind {
            Kind::Via => {
                self.points.len() == 1
                    && self.net_id.is_some()
                    && self.face == Face::Multi
                    && (1..self.width).contains(&self.drill)
            }
            Kind::Line | Kind::Arc => {
                self.face != Face::Multi
                    && (self.layers() != 0 || self.net_id.is_none())
                    && self.drill == 0
                    && self.valid_path()
            }
            Kind::Pad => {
                self.points.len() == 1
                    && self.layers() != 0
                    && size.contains(&self.height)
                    && [self.mask_expansion, self.paste_expansion]
                        .into_iter()
                        .flatten()
                        .all(|n| n.unsigned_abs() <= 400_000_000)
                    && if self.face == Face::Multi {
                        (1..self.width.min(self.height)).contains(&self.drill)
                    } else {
                        self.drill == 0
                    }
            }
        }
    }
}
impl crate::Pcb {
    pub fn valid_primitives(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.board.primitives.iter().all(|p| {
            p.kind != Kind::Via
                && !p.id.is_nil()
                && ids.insert(p.id)
                && p.valid()
                && p.net_id
                    .is_none_or(|id| self.nets.iter().any(|n| n.id == id))
        })
    }
}

impl Primitive {
    pub fn stroke(&self) -> bool {
        matches!(self.kind, Kind::Line | Kind::Arc)
    }
    pub fn anchors(&self) -> usize {
        match self.kind {
            Kind::Line => 2,
            Kind::Arc => 4,
            _ => 1,
        }
    }
    fn valid_path(&self) -> bool {
        if self.points.len() != self.anchors() {
            return false;
        }
        let c = self.points[0];
        self.points[1..].iter().all(|p| *p != c) && self.path().len() >= 2
    }
    /// Center, radius handle, start ray, end ray. Coincident rays describe a circle.
    pub fn path(&self) -> Vec<Point> {
        use std::f64::consts::TAU;
        if self.kind != Kind::Arc || self.points.len() < 2 {
            return self.points.clone();
        }
        let c = self.points[0];
        let offset = |q: Point| (q.x as f64 - c.x as f64, q.y as f64 - c.y as f64);
        let (x, y) = offset(self.points[1]);
        let radius = x.hypot(y);
        if radius < 1. {
            return vec![];
        }
        let angle = |q| {
            let (x, y) = offset(q);
            y.atan2(x)
        };
        let start = angle(*self.points.get(2).unwrap_or(&self.points[1]));
        let end = self.points.get(3).copied().map(angle).unwrap_or(start);
        let sign = if self.clockwise { -1. } else { 1. };
        let sweep = ((end - start) * sign).rem_euclid(TAU);
        let sweep = sign * if sweep < 1e-12 { TAU } else { sweep };
        // Chord sagitta <= 0.001 mm for ordinary board radii.
        let step = (2. * (1. - 393. / radius).clamp(-1., 1.).acos()).min(TAU / 48.);
        let n = (sweep.abs() / step).ceil().clamp(1., 4096.) as usize;
        let mut out: Vec<_> = (0..=n)
            .map(|i| {
                let (y, x) = (start + sweep * i as f64 / n as f64).sin_cos();
                Point::new(
                    c.x + (radius * x).round() as i64,
                    c.y + (radius * y).round() as i64,
                )
            })
            .collect();
        out.dedup();
        out
    }
}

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
    KeepoutTrack,
    KeepoutArc,
    KeepoutFill,
    KeepoutRegion,
    Cutout,
    Slot,
    Mask,
    Paste,
    Text,
    Dimension,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Inner(u8),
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
    /// Immediate predecessor of an interactively routed No Net line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joined_from: Option<Id>,
    /// An electrical route corner participates in net-wide unroute.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub routed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lands_um: Vec<(crate::Layer, u32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<[crate::Layer; 2]>,
    pub id: Id,
    pub kind: Kind,
    pub face: Face,
    pub points: Vec<Point>,
    pub net_id: Option<Id>,
    pub locked: bool,
    pub width: i64,
    pub height: i64,
    pub drill: i64,
    /// Tracks, vias, SMD pads, plated pads, copper areas.
    pub restrictions: [bool; 5],
    pub text: String,
    pub rotation: u16,
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub clockwise: bool,
    pub rectangular: bool,
    pub mask_expansion: Option<i64>,
    pub paste_expansion: Option<i64>,
    pub tented: [bool; 2],
}
impl Primitive {
    pub fn annotation(&self) -> bool {
        matches!(self.kind, Kind::Text | Kind::Dimension)
    }
    pub fn aperture(&self) -> bool {
        matches!(self.kind, Kind::Mask | Kind::Paste)
    }
    pub fn layers(&self) -> u64 {
        match self.face {
            Face::Top => 1,
            Face::Bottom => 2,
            Face::Multi => 3,
            Face::Inner(n) => crate::Layer::Inner(n).bit(),
            _ => 0,
        }
    }
    pub fn joined_to(&self, previous: &Self) -> bool {
        self.joined_from == Some(previous.id)
            && self.id != previous.id
            && self.face == previous.face
            && self.layers() != 0
            && [self, previous]
                .iter()
                .all(|p| p.stroke() && p.net_id.is_none() && p.points.len() == p.anchors())
            && {
                let before = previous.path();
                let after = self.path();
                before.len() >= 2
                    && after.len() >= 2
                    && before.last() == after.first()
                    && !retraces(before[before.len() - 2], after[0], after[1])
            }
    }
    pub fn valid(&self) -> bool {
        if self.joined_from.is_some_and(|id| {
            id == self.id
                || id.is_nil()
                || !self.stroke()
                || self.layers() == 0
                || self.net_id.is_some()
        }) {
            return false;
        }
        if self.routed
            && (self.kind != Kind::Arc
                || self.net_id.is_none()
                || self.layers() == 0
                || self.points.len() != 4)
        {
            return false;
        }
        if !self.lands_um.is_empty() {
            if self.kind != Kind::Pad
                || self.face != Face::Multi
                || self.rectangular
                || self.width != self.height
            {
                return false;
            }
            let mut seen = 0;
            for &(l, d) in &self.lands_um {
                if l.bit() == 0
                    || l.bit() & seen != 0
                    || !(1..=50000).contains(&d)
                    || crate::stack::native_um(d) <= self.drill
                {
                    return false;
                }
                seen |= l.bit();
            }
        }
        if self.span.is_some() && self.kind != Kind::Via {
            return false;
        }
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
            Kind::Mask | Kind::Paste => {
                self.points.len() == 1
                    && matches!(self.face, Face::Top | Face::Bottom)
                    && self.net_id.is_none()
                    && self.drill == 0
                    && size.contains(&self.height)
            }
            Kind::Text | Kind::Dimension => {
                self.layers() == 0
                    && self.net_id.is_none()
                    && self.points.len() == self.anchors()
                    && size.contains(&self.height)
                    && self.height > self.width
                    && matches!(self.rotation, 0 | 90 | 180 | 270)
                    && if self.kind == Kind::Text {
                        !self.text.trim().is_empty()
                            && self.text.len() <= 256
                            && self
                                .text
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || " +-*/._?".contains(c))
                    } else {
                        self.face == Face::Mechanical && self.points[0] != self.points[1]
                    }
            }
            Kind::KeepoutTrack | Kind::KeepoutArc | Kind::KeepoutFill | Kind::KeepoutRegion => {
                (self.kind != Kind::KeepoutFill || matches!(self.points.len(), 2 | 4))
                    && self.layers() != 0
                    && self.net_id.is_none()
                    && self.restrictions.contains(&true)
                    && if self.region() {
                        self.simple_region()
                    } else {
                        self.valid_path()
                    }
            }
            Kind::Cutout | Kind::Slot => {
                self.face == Face::Mechanical
                    && self.net_id.is_none()
                    && (self.kind == Kind::Cutout
                        || (self.points.len() == 2
                            && self.points[0] != self.points[1]
                            && self.width >= 787))
                    && self.simple_region()
            }
            Kind::Via => {
                self.points.len() == 1
                    && !self.rectangular
                    && self.mask_expansion.is_none()
                    && self.paste_expansion.is_none()
                    && (self.net_id.is_some() || self.span.is_none())
                    && self.face == Face::Multi
                    && (1..self.width).contains(&self.drill)
            }
            Kind::Line | Kind::Arc => {
                self.face != Face::Multi
                    && self
                        .mask_expansion
                        .is_none_or(|v| v.unsigned_abs() <= 400_000_000)
                    && (self.layers() != 0 || self.net_id.is_none())
                    && self.drill == 0
                    && self.valid_path()
            }
            Kind::Pad => {
                self.points.len() == 1
                    && self.layers() != 0
                    && matches!(self.rotation, 0 | 90 | 180 | 270)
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
    /// Includes unassigned through vias stored with board primitives.
    pub fn via_ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.vias.iter().map(|v| v.id).chain(
            self.board
                .primitives
                .iter()
                .filter(|o| o.kind == Kind::Via)
                .map(|o| o.id),
        )
    }
    /// Terminal identities include free pads without adding logical component pins.
    pub fn terminal_pad_ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.pads.iter().map(|p| p.id).chain(
            self.board
                .primitives
                .iter()
                .filter(|o| o.kind == Kind::Pad)
                .map(|p| p.id),
        )
    }
    pub fn valid_primitives(&self) -> bool {
        let mut ids: std::collections::HashSet<_> = self.vias.iter().map(|v| v.id).collect();
        self.board.primitives.iter().all(|p| {
            (p.kind != Kind::Via || p.net_id.is_none())
                && !p.id.is_nil()
                && ids.insert(p.id)
                && p.valid()
                && p.net_id
                    .is_none_or(|id| self.nets.iter().any(|n| n.id == id))
        })
    }
}

impl Primitive {
    pub fn land(&self) -> bool {
        matches!(self.kind, Kind::Pad | Kind::Via)
    }
    pub fn dimensions(&self) -> (i64, i64) {
        if self.kind == Kind::Via {
            (self.width, self.width)
        } else if self.kind == Kind::Pad && matches!(self.rotation, 90 | 270) {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
    pub fn keepout(&self) -> bool {
        matches!(
            self.kind,
            Kind::KeepoutTrack | Kind::KeepoutArc | Kind::KeepoutFill | Kind::KeepoutRegion
        )
    }
    pub fn cut(&self) -> bool {
        matches!(self.kind, Kind::Cutout | Kind::Slot)
    }
    pub fn region(&self) -> bool {
        self.cut() || matches!(self.kind, Kind::KeepoutRegion | Kind::KeepoutFill)
    }
    pub fn polygon(&self) -> bool {
        matches!(self.kind, Kind::KeepoutRegion | Kind::Cutout)
    }
    fn simple_region(&self) -> bool {
        let vertices = self.path();
        crate::pcb::FixedCopper {
            id: self.id,
            layer: crate::Layer::TopCopper,
            vertices,
            locked: false,
            kind: if self.kind == Kind::KeepoutFill {
                crate::pcb::CopperKind::Fill
            } else {
                crate::pcb::CopperKind::Region
            },
            net_id: None,
        }
        .valid_geometry()
    }
    pub fn arc(&self) -> bool {
        matches!(self.kind, Kind::Arc | Kind::KeepoutArc)
    }
    pub fn stroke(&self) -> bool {
        matches!(self.kind, Kind::Line | Kind::Arc)
    }
    pub fn anchors(&self) -> usize {
        match self.kind {
            Kind::Dimension => 3,
            Kind::Slot | Kind::KeepoutFill | Kind::KeepoutTrack | Kind::Line => 2,
            Kind::Cutout | Kind::KeepoutRegion => usize::MAX,
            Kind::Arc | Kind::KeepoutArc => 4,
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
    /// Center, radius, start angle and signed sweep in radians, before tessellation.
    pub fn arc_geometry(&self) -> Option<(Point, f64, f64, f64)> {
        use std::f64::consts::TAU;
        if !self.arc() || self.points.len() < 2 {
            return None;
        }
        let c = self.points[0];
        let offset = |q: Point| (q.x as f64 - c.x as f64, q.y as f64 - c.y as f64);
        let (x, y) = offset(self.points[1]);
        let radius = x.hypot(y);
        if radius < 1. {
            return None;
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
        Some((c, radius, start, sweep))
    }
    /// Center, radius handle, start ray, end ray. Coincident rays describe a circle.
    pub fn path(&self) -> Vec<Point> {
        use std::f64::consts::TAU;
        if self.kind == Kind::Slot && self.points.len() == 2 {
            let (a, b) = (self.points[0], self.points[1]);
            let angle = (b.y as f64 - a.y as f64).atan2(b.x as f64 - a.x as f64);
            let r = self.width as f64 / 2.;
            let n = (std::f64::consts::PI / (2. * (1. - (393. / r).min(1.)).acos()))
                .ceil()
                .clamp(16., 1024.) as usize;
            let mut out = Vec::new();
            for (c, start) in [(b, angle - TAU / 4.), (a, angle + TAU / 4.)] {
                for i in 0..=n {
                    let (y, x) = (start + TAU / 2. * i as f64 / n as f64).sin_cos();
                    out.push(Point::new(
                        c.x + (r * x).round() as i64,
                        c.y + (r * y).round() as i64,
                    ));
                }
            }
            return out;
        }
        if self.kind == Kind::KeepoutFill && self.points.len() == 2 {
            return crate::pcb::FixedCopper::rectangle(self.points[0], self.points[1]);
        }
        if !self.arc() || self.points.len() < 2 {
            return self.points.clone();
        }
        let Some((c, radius, start, sweep)) = self.arc_geometry() else {
            return vec![];
        };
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
        // A three-point import rounds its centre to the native grid. Keep
        // coincident route anchors exact when projection differs by rounding.
        for (i, anchor) in [(0, 2), (n, 3)] {
            if let Some(q) = self.points.get(anchor)
                && out[i].x.abs_diff(q.x) <= 2
                && out[i].y.abs_diff(q.y) <= 2
            {
                out[i] = *q;
            }
        }
        out.dedup();
        out
    }
}

/// True for a turn back along the incoming segment.
pub fn retraces(a: Point, b: Point, c: Point) -> bool {
    let (x, y) = (
        i128::from(b.x) - i128::from(a.x),
        i128::from(b.y) - i128::from(a.y),
    );
    let (u, v) = (
        i128::from(c.x) - i128::from(b.x),
        i128::from(c.y) - i128::from(b.y),
    );
    x.checked_mul(v) == y.checked_mul(u) && (x.signum() == -u.signum() && y.signum() == -v.signum())
}

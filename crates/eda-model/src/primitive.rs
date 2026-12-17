//! Individually authored PCB objects. Free pads never acquire component identities.
use crate::{Id, Point};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Pad,
    Via,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    #[default]
    Top,
    Bottom,
    Multi,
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
            Kind::Pad => {
                self.points.len() == 1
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

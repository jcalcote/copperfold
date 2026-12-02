use crate::project::Constraint;
use crate::{Id, Point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    TopCopper,
    BottomCopper,
    TopSilkscreen,
    BottomSilkscreen,
    Outline,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub id: Id,
    pub outline: Vec<Point>,
    pub copper_layers: u8,
    #[serde(default)]
    pub mounting_holes: Vec<MountingHole>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountingHole {
    pub id: Id,
    pub position: Point,
    pub diameter: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardComponent {
    pub id: Id,
    pub source_component_id: Id,
    pub footprint_id: Id,
    pub position: Point,
    pub rotation: u16,
    pub bottom: bool,
    pub designator: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcbPad {
    pub id: Id,
    pub component_id: Id,
    pub footprint_pad_id: Id,
    pub number: String,
    pub net_id: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Net {
    pub id: Id,
    pub name: String,
    pub member_pad_ids: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    pub id: Id,
    pub net_id: Id,
    pub layer: Layer,
    pub width: i64,
    pub vertices: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Via {
    pub id: Id,
    pub net_id: Id,
    pub position: Point,
    pub diameter: i64,
    pub drill: i64,
    pub layer_mask: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pcb {
    pub id: Id,
    pub revision: u64,
    pub board: Board,
    pub components: Vec<BoardComponent>,
    pub pads: Vec<PcbPad>,
    pub nets: Vec<Net>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub applied_constraints: Vec<Constraint>,
}

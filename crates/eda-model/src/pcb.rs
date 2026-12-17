use crate::project::Constraint;
use crate::{Id, Point};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicMaterial {
    #[default]
    Overlay,
    Copper,
    SolderMask,
}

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
pub struct BoardGraphic {
    #[serde(default)]
    pub material: GraphicMaterial,
    pub id: Id,
    pub bottom: bool,
    /// Positive geometry. Mask graphics open the solder mask. Cutouts are spaces between triangles.
    pub triangles: Vec<[Point; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    #[serde(default, alias = "legend_fills", skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<BoardGraphic>,
    #[serde(default)]
    pub legend: Vec<crate::schematic::LegendLine>,
    pub id: Id,
    pub outline: Vec<Point>,
    pub copper_layers: u8,
    #[serde(default)]
    pub pours: PourPlan,
    /// Top and bottom defaults for new through vias.
    #[serde(default)]
    pub via_tenting: [bool; 2],
    #[serde(default)]
    pub mounting_holes: Vec<MountingHole>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountingHole {
    /// Positive solder mask apertures, top then bottom.
    #[serde(default)]
    pub mask_open: [bool; 2],
    pub id: Id,
    pub position: Point,
    pub diameter: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardComponent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_gate_swap: Option<GateSwap>,
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<DesignatorStyle>,
    pub source_component_id: Id,
    pub footprint_id: Id,
    pub position: Point,
    pub rotation: u16,
    pub bottom: bool,
    pub designator: String,
}

/// Occurrences and their reviewed pre-swap definitions, saved with the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateSwap {
    pub first: Id,
    pub second: Id,
    pub first_symbol: Id,
    pub second_symbol: Id,
}

/// Manual text geometry in footprint-local coordinates and native lengths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignatorStyle {
    pub offset: Point,
    pub rotation: u16,
    pub height: i64,
    pub stroke: i64,
    pub visible: bool,
}
impl Default for DesignatorStyle {
    fn default() -> Self {
        Self {
            offset: Point::new(787402, 787402),
            rotation: 0,
            height: 708661,
            stroke: 47244,
            visible: true,
        }
    }
}
impl DesignatorStyle {
    pub fn valid(self) -> bool {
        self.height > self.stroke && self.stroke > 0 && matches!(self.rotation, 0 | 90 | 180 | 270)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcbPad {
    #[serde(default)]
    pub assembly_accessible: bool,
    #[serde(default)]
    pub testpoints: [bool; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_expansion: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_expansion: Option<i64>,
    pub id: Id,
    pub component_id: Id,
    pub footprint_pad_id: Id,
    pub number: String,
    pub net_id: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Net {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preserve_loops: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    pub id: Id,
    pub name: String,
    pub member_pad_ids: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    pub id: Id,
    pub net_id: Id,
    pub layer: Layer,
    pub width: i64,
    pub vertices: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Via {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default)]
    pub testpoints: [bool; 4],
    #[serde(default)]
    pub tented: [bool; 2],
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PourPlan {
    pub polygons: Vec<Polygon>,
    pub imported_rules: Option<BoardRules>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardRules {
    pub internal: std::collections::BTreeMap<Id, i64>,
    pub clearance: i64,
    pub edge: i64,
    pub hole: i64,
    pub min_track: i64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Connect {
    Direct,
    Thermal,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zone {
    Pour(Id),
    Cutout,
    Keepout,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Polygon {
    pub id: Id,
    pub name: String,
    pub zone: Zone,
    pub layer: Layer,
    pub outline: Vec<Point>,
    pub priority: i32,
    pub shelved: bool,
    pub clearance: i64,
    pub gap: i64,
    pub width: i64,
    pub spokes: u8,
    pub pads: Connect,
    pub vias: Connect,
    pub neck: i64,
    pub remove_dead: bool,
    pub min_area: i64,
}
impl Polygon {
    pub fn new(layer: Layer, zone: Zone, outline: Vec<Point>) -> Self {
        Self {
            id: Id::new_v4(),
            name: "Polygon".into(),
            zone,
            layer,
            outline,
            priority: 0,
            shelved: false,
            clearance: 0,
            gap: 98425,
            width: 118110,
            spokes: 4,
            pads: Connect::Thermal,
            vias: Connect::Direct,
            neck: 39370,
            remove_dead: true,
            min_area: 0,
        }
    }
    pub fn bit(&self) -> u64 {
        if self.layer == Layer::TopCopper { 1 } else { 2 }
    }
}
impl PourPlan {
    pub fn valid(&self, nets: &[Net]) -> bool {
        let mut ids = std::collections::HashSet::new();
        let length = |n: i64| (0..=400_000_000).contains(&n);
        self.imported_rules.as_ref().is_none_or(|r| {
            r.internal.values().copied().all(length)
                && [r.clearance, r.edge, r.hole, r.min_track]
                    .into_iter()
                    .all(length)
        }) && self.polygons.iter().all(|z| {
            ids.insert(z.id)
                && !z.id.is_nil()
                && matches!(z.layer, Layer::TopCopper | Layer::BottomCopper)
                && !matches!(z.zone,Zone::Pour(id) if !nets.iter().any(|n|n.id==id))
                && matches!(z.spokes, 2 | 4)
                && z.width > 0
                && z.gap > 0
                && z.min_area >= 0
                && [z.width, z.gap, z.neck, z.clearance]
                    .into_iter()
                    .all(length)
                && z.outline.len() >= 3
                && z.outline.iter().all(|p| {
                    p.x.unsigned_abs() < 10_000_000_000 && p.y.unsigned_abs() < 10_000_000_000
                })
        })
    }
}

use crate::{Id, Point};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schematic {
    pub id: Id,
    pub revision: u64,
    pub sheets: Vec<Sheet>,
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    pub junctions: Vec<Junction>,
    pub labels: Vec<NetLabel>,
    pub bindings: Vec<PinBinding>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sheet {
    pub id: Id,
    pub name: String,
    pub width: i64,
    pub height: i64,
    #[serde(default = "default_snap_grid_native")]
    pub snap_grid_native: i64,
    #[serde(default = "default_visible_grid")]
    pub visible_grid: bool,
    #[serde(default)]
    pub page: PageStyle,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneOrigin {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageStyle {
    pub columns: u16,
    pub rows: u16,
    pub origin: ZoneOrigin,
    /// Native lengths in left, top, right, bottom order.
    pub margins: [i64; 4],
    pub show_zones: bool,
    pub title_block: bool,
    pub title: String,
    pub document_number: String,
    pub revision: String,
    pub drawn_by: String,
}

impl Default for PageStyle {
    fn default() -> Self {
        Self {
            columns: 8,
            rows: 4,
            origin: ZoneOrigin::TopLeft,
            margins: [1_968_504; 4],
            show_zones: true,
            title_block: true,
            title: String::new(),
            document_number: String::new(),
            revision: String::new(),
            drawn_by: String::new(),
        }
    }
}

impl PageStyle {
    pub fn fits(&self, width: i64, height: i64) -> bool {
        let [l, t, r, b] = self.margins;
        width > 0
            && height > 0
            && (1..=99).contains(&self.columns)
            && (1..=26).contains(&self.rows)
            && self.margins.iter().all(|m| *m >= 0)
            && l.saturating_add(r) < width
            && t.saturating_add(b) < height
    }
}

pub const fn default_snap_grid_native() -> i64 {
    196_850
}

pub const fn default_visible_grid() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub id: Id,
    pub sheet_id: Id,
    pub symbol_id: Id,
    pub position: Point,
    pub rotation: u16,
    #[serde(default)]
    pub mirrored: bool,
    pub designator: String,
    pub value: String,
    pub footprint_id: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire {
    pub id: Id,
    pub sheet_id: Id,
    pub vertices: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Junction {
    pub id: Id,
    pub sheet_id: Id,
    pub position: Point,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetLabel {
    pub id: Id,
    pub sheet_id: Id,
    pub position: Point,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinBinding {
    pub id: Id,
    pub component_id: Id,
    pub symbol_pin_id: Id,
    pub footprint_pad_id: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElectricalType {
    Input,
    Output,
    Passive,
    PowerInput,
    PowerOutput,
    NoConnect,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOrigin {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternate_footprint_ids: Vec<Id>,
    pub provider: String,
    pub device_key: String,
    pub revision: String,
    pub prefix: String,
    pub footprint_id: Id,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolStroke {
    pub id: Id,
    pub vertices: Vec<Point>,
    pub width: i64,
    pub filled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artwork: Vec<SymbolStroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<ImportOrigin>,
    pub id: Id,
    pub name: String,
    pub pins: Vec<Pin>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub id: Id,
    pub number: String,
    pub name: String,
    pub electrical_type: ElectricalType,
    pub position: Point,
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendLine {
    pub id: Id,
    pub width: i64,
    pub vertices: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footprint {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legend: Vec<LegendLine>,
    pub id: Id,
    pub name: String,
    pub pads: Vec<FootprintPad>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadShape {
    Rectangle,
    /// Four equal corner radii, each one quarter of the shorter side.
    RoundedRectangle,
    Obround,
    Circle,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintPad {
    pub id: Id,
    pub number: String,
    pub position: Point,
    pub width: i64,
    pub height: i64,
    pub drill: i64,
    pub layer_mask: u64,
    pub shape: PadShape,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolLibrary {
    pub id: Id,
    pub revision: u64,
    pub symbols: Vec<Symbol>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintLibrary {
    pub id: Id,
    pub revision: u64,
    pub footprints: Vec<Footprint>,
}

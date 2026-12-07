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
    /// Secondary native document identity and revision. The original document owns legacy sheets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<(Id, u64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<SheetSymbol>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<SheetTerminal>,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetSymbol {
    pub id: Id,
    pub child: Id,
    pub position: Point,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Point>,
    pub entries: Vec<SheetTerminal>,
}

impl SheetSymbol {
    pub fn dimensions(&self) -> Point {
        self.size
            .unwrap_or_else(|| Point::new(8_000_000, (self.entries.len() as i64 + 2) * 2_000_000))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetTerminal {
    pub id: Id,
    pub position: Point,
    pub name: String,
    pub io: PortDirection,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortDirection {
    #[default]
    Unspecified,
    Input,
    Output,
    Bidirectional,
}

impl Schematic {
    pub fn file_id(&self, sheet: &Sheet) -> Id {
        sheet.file.map_or(self.id, |(id, _)| id)
    }

    pub fn document(&self, id: Id) -> Option<Self> {
        let sheets: Vec<_> = self
            .sheets
            .iter()
            .filter(|s| self.file_id(s) == id)
            .cloned()
            .collect();
        if sheets.is_empty() && id != self.id {
            return None;
        }
        let belongs = |sheet| sheets.iter().any(|s| s.id == sheet);
        let components: Vec<_> = self
            .components
            .iter()
            .filter(|c| belongs(c.sheet_id))
            .cloned()
            .collect();
        let ids: std::collections::HashSet<_> = components.iter().map(|c| c.id).collect();
        Some(Self {
            id,
            revision: sheets
                .first()
                .and_then(|s| s.file)
                .map_or(self.revision, |(_, rev)| rev),
            wires: self
                .wires
                .iter()
                .filter(|o| belongs(o.sheet_id))
                .cloned()
                .collect(),
            labels: self
                .labels
                .iter()
                .filter(|o| belongs(o.sheet_id))
                .cloned()
                .collect(),
            junctions: self
                .junctions
                .iter()
                .filter(|o| belongs(o.sheet_id))
                .cloned()
                .collect(),
            bindings: self
                .bindings
                .iter()
                .filter(|o| ids.contains(&o.component_id))
                .cloned()
                .collect(),
            components,
            sheets,
        })
    }

    pub fn replace_document(&mut self, id: Id, replacement: Option<Self>) {
        let retained: std::collections::HashSet<_> = self
            .sheets
            .iter()
            .filter(|s| self.file_id(s) != id)
            .map(|s| s.id)
            .collect();
        self.sheets.retain(|s| retained.contains(&s.id));
        self.components.retain(|c| retained.contains(&c.sheet_id));
        let parts: std::collections::HashSet<_> = self.components.iter().map(|c| c.id).collect();
        self.bindings.retain(|b| parts.contains(&b.component_id));
        self.wires.retain(|w| retained.contains(&w.sheet_id));
        self.labels.retain(|l| retained.contains(&l.sheet_id));
        self.junctions.retain(|j| retained.contains(&j.sheet_id));
        if let Some(doc) = replacement {
            if id == self.id {
                self.revision = doc.revision;
            }
            self.sheets.extend(doc.sheets);
            self.components.extend(doc.components);
            self.bindings.extend(doc.bindings);
            self.wires.extend(doc.wires);
            self.labels.extend(doc.labels);
            self.junctions.extend(doc.junctions);
        }
        self.sheets.sort_by_key(|s| s.file.map(|f| f.0));
    }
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
    Bidirectional,
    Input,
    Output,
    Passive,
    PowerInput,
    PowerOutput,
    NoConnect,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOrigin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_model: Option<StepModel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternate_footprint_ids: Vec<Id>,
    pub provider: String,
    pub device_key: String,
    pub revision: String,
    pub prefix: String,
    pub footprint_id: Id,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepModel {
    pub name: String,
    pub contents: String,
    pub placement: String,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_name_offset: Option<i64>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inversion: Option<InversionBubble>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    pub id: Id,
    pub number: String,
    pub name: String,
    pub electrical_type: ElectricalType,
    pub position: Point,
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InversionBubble {
    pub center: Point,
    pub radius: i64,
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
    /// Four equal corner radii. The default is one quarter of the shorter side.
    RoundedRectangle,
    Obround,
    Circle,
}

/// Front-side apertures at the land center, before placement transforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aperture {
    Land,
    Closed,
    Window {
        width: i64,
        height: i64,
        radius: i64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadProcess {
    pub mask: Aperture,
    pub paste: Aperture,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintPad {
    /// The source package contains this land but the source symbol gives it no pin.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub footprint_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<PadProcess>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_expansion: Option<i64>,
    pub id: Id,
    pub number: String,
    pub position: Point,
    pub width: i64,
    pub height: i64,
    pub drill: i64,
    pub layer_mask: u64,
    pub shape: PadShape,
}

impl FootprintPad {
    pub fn valid_apertures(&self) -> bool {
        self.corner_radius.is_none_or(|r| {
            self.shape == PadShape::RoundedRectangle
                && (0..=self.width.min(self.height) / 2).contains(&r)
        }) && self.process.is_none_or(|process| {
            self.drill == 0
                && matches!(self.layer_mask, 1 | 2)
                && [process.mask, process.paste]
                    .iter()
                    .all(|opening| match *opening {
                        Aperture::Window {
                            width,
                            height,
                            radius,
                        } => {
                            width > 0 && height > 0 && (0..=width.min(height) / 2).contains(&radius)
                        }
                        _ => true,
                    })
        })
    }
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

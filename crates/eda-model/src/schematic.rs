mod text;
pub use text::*;
mod functions;
use crate::{Id, Point};
pub use functions::*;
use serde::{Deserialize, Serialize};

// Exact tenths of a millimeter, rounded once to native drawing units.
const fn paper(label: &'static str, w: i64, h: i64) -> (&'static str, i64, i64) {
    (
        label,
        (w * 5_000_000 + 63) / 127,
        (h * 5_000_000 + 63) / 127,
    )
}

pub const A4_PAPER: (&str, i64, i64) = paper("A4", 2970, 2100);

/// Landscape dimensions shared by schematic Page Options and document import.
pub const STANDARD_PAPER: &[(&str, i64, i64)] = &[
    paper("A5", 2100, 1480),
    A4_PAPER,
    paper("A3", 4200, 2970),
    paper("A2", 5940, 4200),
    paper("A1", 8410, 5940),
    paper("A0", 11890, 8410),
    paper("Letter", 2794, 2159),
    paper("Legal", 3556, 2159),
    paper("Tabloid", 4318, 2794),
    paper("ANSI C", 5588, 4318),
    paper("ANSI D", 8636, 5588),
    paper("ANSI E", 11176, 8636),
];

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub text_variables: std::collections::BTreeMap<Id, TextVariables>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<SheetGraphic>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<SymbolText>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buses: Vec<Bus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directives: Vec<crate::directives::Directive>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<CompileMask>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<crate::signals::Directive>,
    /// Physical wire IDs on the root sheet, including scoped channel IDs.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub net_colors: std::collections::BTreeMap<Id, Rgb>,
    /// Compile unnamed pin groups with a pin-derived net name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_net_names: bool,
    /// KiCad hierarchical labels also connect to like-named labels locally.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub port_label_links: bool,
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
    /// Board-level annotation keyed by logical package identity. Nested
    /// physical overrides use the fully scoped package ID and take precedence.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub annotations: std::collections::BTreeMap<Id, String>,
    /// Additional instance designator. The owning symbol inherits the source name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off_sheet: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden_reference: bool,
    /// Overall port length in native units. Absent means fit the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<i64>,
    #[serde(default)]
    pub facing: PortFacing,
    pub id: Id,
    pub position: Point,
    pub name: String,
    pub io: PortDirection,
}

/// Inline declarations travel with ordinary clipboard and native records.
/// Link identity is independent from the reusable connector type.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Harness {
    pub link: String,
    pub kind: String,
    pub members: Vec<String>,
}
impl Harness {
    pub fn declaration(&self) -> String {
        format!("@{}:{}{{{}}}", self.link, self.kind, self.members.join(","))
    }
    pub fn valid(&self) -> bool {
        let word = |s: &str| {
            !s.is_empty()
                && s.len() <= 128
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-+./#".contains(c))
        };
        let mut seen = std::collections::HashSet::new();
        word(&self.link)
            && word(&self.kind)
            && !self.kind.contains('.')
            && (1..=1024).contains(&self.members.len())
            && self
                .members
                .iter()
                .all(|m| word(m) && seen.insert(m.to_ascii_lowercase()))
    }
    pub fn read(text: &str) -> Option<Self> {
        Self::fields(text).filter(Self::valid)
    }
    /// Also permit inspection and repair of invalid legacy declarations.
    pub fn fields(text: &str) -> Option<Self> {
        let (head, body) = text.strip_prefix('@')?.strip_suffix('}')?.split_once('{')?;
        let (link, kind) = head.split_once(':')?;
        let h = Self {
            link: link.into(),
            kind: kind.into(),
            members: body.split(',').map(String::from).collect(),
        };
        Some(h)
    }
    pub fn caption(&self) -> String {
        format!("{} · {}", self.link, self.kind)
    }
    pub fn matches(&self, other: &Self) -> bool {
        self.link.eq_ignore_ascii_case(&other.link)
            && self.kind.eq_ignore_ascii_case(&other.kind)
            && self.signature() == other.signature()
    }
    pub fn signature(&self) -> Vec<String> {
        let mut members: Vec<_> = self
            .members
            .iter()
            .map(|m| m.to_ascii_lowercase())
            .collect();
        members.sort();
        members
    }
}
impl SheetTerminal {
    pub fn caption(&self) -> String {
        Harness::fields(&self.name).map_or_else(|| self.name.clone(), |h| h.caption())
    }

    /// Match the key used by native interface name validation.
    pub fn matches_name(&self, name: &str, exact: bool) -> bool {
        if exact {
            self.name == name
        } else {
            self.named(name)
        }
    }
    pub fn named(&self, name: &str) -> bool {
        self.name.to_lowercase() == name.to_lowercase()
            || (self.name.starts_with('@')
                && name.starts_with('@')
                && Harness::read(&self.name)
                    .zip(Harness::read(name))
                    .is_some_and(|(a, b)| a.matches(&b)))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortFacing {
    #[default]
    Auto,
    Right,
    Down,
    Left,
    Up,
}
impl PortFacing {
    pub fn rotated(self, degrees: u16) -> Self {
        use PortFacing::*;
        let i = match self {
            Auto => return Auto,
            Right => 0,
            Down => 1,
            Left => 2,
            Up => 3,
        };
        [Right, Down, Left, Up][(i + usize::from(degrees / 90)) % 4]
    }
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
    pub fn channel_designator_error(&self, name: &str) -> Option<&'static str> {
        let name = name.trim();
        if name.is_empty()
            || name.len() > 72
            || !name.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ' | ',' | '(' | ')')
            })
        {
            return Some(
                "Use 1–72 letters, digits, spaces, commas, parentheses, underscores or hyphens",
            );
        }
        if self.sheets.iter().any(|p| {
            p.name.eq_ignore_ascii_case(name)
                || p.symbols.iter().any(|sym| {
                    sym.channel
                        .as_ref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
        }) {
            return Some("This sheet designator is already in use");
        }
        None
    }

    /// Count compiled paths before materializing them. A small source tree can
    /// otherwise expand exponentially when every level repeats its children.
    pub fn channel_budget_ok(&self) -> bool {
        use std::collections::{HashMap, HashSet};
        let pages: HashMap<_, _> = self.sheets.iter().map(|p| (p.id, p)).collect();
        let children: HashSet<_> = self
            .sheets
            .iter()
            .flat_map(|p| p.symbols.iter().map(|s| s.child))
            .collect();
        let mut pending: Vec<_> = self
            .sheets
            .iter()
            .filter(|p| !children.contains(&p.id))
            .collect();
        let mut visited = HashSet::new();
        let mut remaining = self.sheets.len() + 4096;
        while let Some(page) = pending.pop() {
            if remaining == 0 {
                return false;
            }
            visited.insert(page.id);
            remaining -= 1;
            pending.extend(
                page.symbols
                    .iter()
                    .filter_map(|s| pages.get(&s.child).copied()),
            );
            if pending.len() > remaining {
                return false;
            }
        }
        visited.len() == pages.len()
    }
    fn repeated_sheets(&self) -> std::collections::HashSet<Id> {
        let mut ids = std::collections::HashSet::new();
        let mut pending: Vec<_> = self
            .sheets
            .iter()
            .flat_map(|s| &s.symbols)
            .filter(|s| s.channel.is_some())
            .map(|s| s.child)
            .collect();
        while let Some(id) = pending.pop() {
            if ids.insert(id)
                && let Some(p) = self.sheets.iter().find(|p| p.id == id)
            {
                pending.extend(p.symbols.iter().map(|sym| sym.child));
            }
        }
        ids
    }

    /// A package split across a channel boundary has no unambiguous number of copies.
    pub fn package_crosses_channel(&self) -> bool {
        let repeated = self.repeated_sheets();
        if repeated.is_empty() {
            return false;
        }
        let mut owners = std::collections::HashMap::new();
        self.components.iter().any(|part| {
            let Some(id) = part.package_id else {
                return false;
            };
            let scope = repeated.get(&part.sheet_id).copied();
            owners
                .insert(id, scope)
                .is_some_and(|previous| previous != scope)
        })
    }

    pub fn instances(&self, child: Id) -> impl Iterator<Item = &SheetSymbol> {
        self.sheets
            .iter()
            .flat_map(|s| &s.symbols)
            .filter(move |s| s.child == child)
    }
    pub fn repeated(&self, child: Id) -> bool {
        self.repeated_sheets().contains(&child)
    }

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
    #[serde(default, skip_serializing_if = "PageAppearance::plain")]
    pub appearance: PageAppearance,
    pub columns: u16,
    pub rows: u16,
    pub origin: ZoneOrigin,
    /// Native lengths in left, top, right, bottom order.
    pub margins: [i64; 4],
    pub show_zones: bool,
    pub title_block: bool,
    pub title: String,
    /// Distinguish an intentional blank from legacy file-name fallback.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub document_blank: bool,
    pub document_number: String,
    pub revision: String,
    pub drawn_by: String,
}

impl Default for PageStyle {
    fn default() -> Self {
        Self {
            appearance: Default::default(),
            columns: 8,
            rows: 4,
            origin: ZoneOrigin::TopLeft,
            margins: [1_968_504; 4],
            show_zones: true,
            title_block: true,
            title: String::new(),
            document_blank: false,
            document_number: String::new(),
            revision: String::new(),
            drawn_by: String::new(),
        }
    }
}

/// Destination-owned decoration for a newly created sheet. This deliberately
/// cannot carry source identity, hierarchy, electrical objects or a file path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetDefaults {
    pub width: i64,
    pub height: i64,
    pub style: PageStyle,
    pub notes: Vec<SymbolText>,
    pub graphics: Vec<SheetGraphic>,
}

impl SheetDefaults {
    pub fn valid(&self) -> bool {
        // Publishing emits XML. Reject characters which would otherwise
        // be substituted before they reach the PDF renderer.
        let printable = |text: &str| {
            text.chars().all(|c|matches!(c,'\t'|'\r'|'\n'|' '..='\u{d7ff}'|'\u{e000}'..='\u{fffd}'|'\u{10000}'..='\u{10ffff}'))
        };
        self.style.fits(self.width, self.height)
            && [
                &self.style.title,
                &self.style.revision,
                &self.style.drawn_by,
                &self.style.document_number,
            ]
            .iter()
            .all(|field| printable(field))
            && self
                .notes
                .iter()
                .all(|n| n.valid_note() && printable(&n.value))
            && self.graphics.iter().all(|g| g.valid())
            && validate_images(&self.graphics).is_ok()
    }

    pub fn install(self, sheet: &mut Sheet) -> Result<(), &'static str> {
        if !self.valid() {
            return Err("Invalid schematic format, note or graphic");
        }
        sheet.width = self.width;
        sheet.height = self.height;
        sheet.page = self.style;
        sheet.notes = self.notes;
        sheet.graphics = self.graphics;
        for i in sheet.graphics.iter_mut().filter_map(|g| g.image.as_mut()) {
            i.id = Id::new_v4();
        }
        Ok(())
    }
}

impl PageStyle {
    pub fn fits(&self, width: i64, height: i64) -> bool {
        let [l, t, r, b] = self.margins;
        self.appearance.valid()
            && width > 0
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
    #[serde(default, skip_serializing_if = "PartOptions::is_default")]
    pub part_options: PartOptions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_id: Option<Id>,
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

/// Graphical choice for native generic components, independent of sourcing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolMode {
    #[default]
    Inherit,
    Ansi,
    Iec,
}
impl SymbolMode {
    pub fn is_default(&self) -> bool {
        *self == Self::Inherit
    }
    pub fn iec(self, default: bool) -> bool {
        match self {
            Self::Inherit => default,
            Self::Ansi => false,
            Self::Iec => true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartOptions {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub jumper: bool,
    #[serde(
        default,
        skip_serializing_if = "crate::connections::Connections::absent"
    )]
    pub pin_connections: crate::connections::Connections,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class_name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_classes: Vec<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pin_assignments: std::collections::BTreeMap<String, PinAssignment>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lock_value: bool,
    /// Manual appearance and instance-only fields. Missing entries inherit live library defaults.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<SymbolField>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub field_values: std::collections::BTreeMap<Id, String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_designator: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_value: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_comment: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_revision: Option<Box<crate::sourcing::RevisionRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_groups: Option<Box<crate::signals::SwapGroups>>,
    #[serde(default, skip_serializing_if = "SymbolMode::is_default")]
    pub symbol_mode: SymbolMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generic: Option<GenericRatings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_colors: Option<LocalColors>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub designator_offset: Option<Point>,
    /// Clockwise baseline angle in owner axes. Absent on legacy upright captions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub designator_rotation: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_offset: Option<Point>,
    /// Clockwise baseline angle in owner axes. Absent on legacy upright captions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_rotation: Option<u16>,

    /// Electrical symbols can be omitted from board transfer without losing pins.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub schematic_only: bool,
    /// Unit-local, including within a shared physical package.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_sim: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_footprint: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub source_parameters: std::collections::BTreeMap<String, String>,
    /// Synchronized pinless source. Independent manual hardware uses mechanical.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub linked_hardware: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_pos_files: bool,
    /// Original KiCad symbol choice. Absence remains distinguishable from yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_in_pos_files: Option<bool>,
    /// Toggling this requests explicit reconciliation even when flags did not change.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reconcile_assembly: bool,
    /// Pinless mechanical hardware carries parameters without a PCB library link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanical: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_bom: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dnp: bool,

    /// Intentional open pins local to this unit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_connect: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_part: Option<Id>,
    pub lock_part: bool,
    pub lock_designator: bool,
    pub matching_id: String,
}
/// Per-instance requirements. Zero numeric fields mean unspecified.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(default)]
pub struct GenericRatings {
    pub reviewed: bool,
    pub tolerance_ppm: u32,
    pub power_mw: u32,
    pub voltage_mv: u32,
    pub current_ma: u32,
    pub tempco_ppm: u32,
    pub construction: String,
    pub manufacturer: String,
    pub mpn: String,
    pub supplier: String,
    pub order_code: String,
}
impl GenericRatings {
    pub fn invalidate(&mut self) {
        self.reviewed = false;
        self.manufacturer.clear();
        self.mpn.clear();
        self.supplier.clear();
        self.order_code.clear();
    }
}
impl PartOptions {
    pub fn on_board(&self) -> bool {
        !self.schematic_only && self.mechanical.is_none()
    }
    pub fn simulated(&self) -> bool {
        !self.exclude_from_sim && self.mechanical.is_none() && !self.linked_hardware
    }
    pub fn hardware(&self) -> Option<crate::pcb::Hardware> {
        self.linked_hardware.then(|| self.assembly_flags())
    }
    pub fn assembly_flags(&self) -> crate::pcb::Hardware {
        crate::pcb::Hardware {
            exclude_from_bom: self.exclude_from_bom,
            exclude_from_pos_files: self.exclude_from_pos_files,
            dnp: self.dnp,
        }
    }
    pub fn component_type(&self) -> &'static str {
        if self.linked_hardware {
            return if self.exclude_from_bom {
                "Graphical (linked)"
            } else {
                "Mechanical (linked)"
            };
        }
        if self.jumper {
            return "Jumper";
        }
        match (
            self.mechanical.is_some(),
            self.schematic_only,
            self.exclude_from_bom,
        ) {
            (true, _, true) => "Graphical",
            (true, _, false) => "Mechanical",
            (_, true, _) => "Schematic Only",
            (_, _, true) => "Standard (No BOM)",
            _ => "Standard",
        }
    }
    pub fn visible_comment(&self) -> Option<&str> {
        self.comment.as_deref().filter(|_| !self.hide_comment)
    }
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_um: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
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
    #[serde(default, skip_serializing_if = "LabelStyle::plain")]
    pub style: LabelStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<PowerPort>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub global: bool,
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
    OpenCollector,
    OpenEmitter,
    TriState,
    Free,
    Unspecified,
}

#[derive(
    schemars::JsonSchema, Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize,
)]
pub enum SpiceEncoding {
    #[default]
    #[serde(rename = "UTF-8")]
    Utf8,
    #[serde(rename = "Windows-1252")]
    Windows1252,
}
impl SpiceEncoding {
    pub fn is_utf8(&self) -> bool {
        *self == Self::Utf8
    }
    pub fn label(&self) -> &'static str {
        if self.is_utf8() {
            "UTF-8"
        } else {
            "Windows-1252"
        }
    }
}

#[derive(schemars::JsonSchema, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpiceAsset {
    #[serde(default, skip_serializing_if = "SpiceEncoding::is_utf8")]
    pub encoding: SpiceEncoding,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pin_hints: std::collections::BTreeMap<String, String>,
    pub source: String,
    pub definition: String,
    pub contents: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body3d {
    /// Center of the base in the footprint frame. Z is measured from the mounting face.
    pub center: Point,
    pub standoff: i64,
    pub width: i64,
    pub depth: i64,
    pub height: i64,
    pub cylindrical: bool,
}
impl Body3d {
    pub fn valid(&self) -> bool {
        let limit = 400_000_000;
        [self.width, self.height, self.depth]
            .iter()
            .all(|n| (1..=limit).contains(n))
            && [self.center.x, self.center.y, self.standoff]
                .iter()
                .all(|n| (-limit..=limit).contains(n))
            && (!self.cylindrical || self.width == self.depth)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceLink {
    pub name: String,
    pub locator: String,
    pub status: String,
    /// Inert original source. Never fed to model discovery or the simulator.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source: Vec<u8>,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceReferences {
    pub links: Vec<SourceLink>,
    pub exclude_from_sim: bool,
}
impl SourceReferences {
    pub fn is_empty(&self) -> bool {
        !self.exclude_from_sim && self.links.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOrigin {
    #[serde(default, skip_serializing_if = "SourceReferences::is_empty")]
    pub references: SourceReferences,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub parameters: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub datasheet_pdf: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<Body3d>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spice_models: Vec<SpiceAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_notice: Option<String>,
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
pub struct StepAsset {
    pub name: String,
    /// None records an unavailable declaration without inventing geometry.
    pub contents: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepBinding {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub denied: bool,
    pub asset: usize,
    pub hidden: bool,
    /// Decimal text keeps exact equality in native history.
    pub opacity: String,
}

impl Default for StepBinding {
    fn default() -> Self {
        Self {
            asset: 0,
            denied: false,
            hidden: false,
            opacity: "1".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepModel {
    pub name: String,
    pub contents: String,
    pub placement: String,
    /// Further transforms in source order. Legacy models implicitly bind every
    /// occurrence to asset zero (name and contents above), visible and opaque.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_placements: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<StepBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assets: Vec<StepAsset>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
}

impl StepModel {
    pub fn count(&self) -> usize {
        1 + self.additional_placements.len()
    }
    pub fn binding(&self, index: usize) -> StepBinding {
        self.bindings.get(index).cloned().unwrap_or_default()
    }
    pub fn binding_mut(&mut self, index: usize) -> &mut StepBinding {
        if self.bindings.is_empty() {
            self.bindings.resize(self.count(), StepBinding::default());
        }
        &mut self.bindings[index]
    }
    pub fn asset(&self, id: usize) -> Option<(&str, Option<&str>)> {
        if id == 0 {
            Some((&self.name, (!self.missing).then_some(&self.contents)))
        } else {
            self.assets
                .get(id - 1)
                .map(|a| (a.name.as_str(), a.contents.as_deref()))
        }
    }
    pub fn transform(&self, index: usize) -> Option<&str> {
        if index == 0 {
            Some(&self.placement)
        } else {
            self.additional_placements
                .get(index - 1)
                .map(String::as_str)
        }
    }
    /// Editing a shared attachment splits only the chosen occurrence.
    pub fn replace_asset(&mut self, index: usize, replacement: Self) {
        let id = self.binding(index).asset;
        if !self.bindings.is_empty() {
            self.bindings[index].denied = false;
        }
        let shared = (0..self.count()).any(|i| i != index && self.binding(i).asset == id);
        if !shared && id == 0 {
            self.name = replacement.name;
            self.contents = replacement.contents;
            self.missing = false;
        } else {
            let asset = StepAsset {
                name: replacement.name,
                contents: Some(replacement.contents),
            };
            if shared {
                self.assets.push(asset);
                self.binding_mut(index).asset = self.assets.len();
            } else {
                self.assets[id - 1] = asset;
            }
        }
    }
}

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalColors {
    pub fill: Rgb,
    pub lines: Rgb,
    pub pins: Rgb,
}

/// Schematic graphic overrides. PCB artwork continues to use its layer color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SymbolInk {
    /// Separate outline strokes share a single interior.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub frame_fill: bool,
    /// A project decision, including an explicit return to outline only.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
    /// A known hollow source contour needs explicit review before filling.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub source_hollow: bool,
    pub background: bool,
    pub line: Option<Rgb>,
    pub fill: Option<Rgb>,
}
impl SymbolInk {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolStroke {
    #[serde(default, skip_serializing_if = "SymbolInk::is_default")]
    pub ink: SymbolInk,
    pub id: Id,
    pub vertices: Vec<Point>,
    pub width: i64,
    pub filled: bool,
}

/// Whether the contour contains turns in both directions. Either winding is valid.
pub fn has_reflex_vertex(points: &[Point]) -> bool {
    let mut first_turn = 0.0_f64;
    for i in 0..points.len() {
        let [a, b, c] = [i, i + 1, i + 2].map(|i| points[i % points.len()]);
        let cross = (b.x as f64 - a.x as f64) * (c.y as f64 - b.y as f64)
            - (b.y as f64 - a.y as f64) * (c.x as f64 - b.x as f64);
        if cross != 0.0 {
            if first_turn != 0.0 && cross.signum() != first_turn {
                return true;
            }
            first_turn = cross.signum();
        }
    }
    false
}

/// Non-electrical text anchored in symbol-local coordinates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Box<SheetText>>,
    pub value: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<SymbolTextSpan>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    pub position: Point,
    pub height: i64,
    /// Clockwise quarter-turn rotation in native (downward Y) coordinates.
    pub rotation: u16,
    pub horizontal: TextAnchor,
    pub vertical: TextAnchor,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolTextSpan {
    /// Non-overlapping UTF-8 byte range in the annotation's display string.
    pub range: std::ops::Range<usize>,
    pub script: ScriptPosition,
    pub overbar: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptPosition {
    #[default]
    Baseline,
    Subscript,
    Superscript,
}

impl SymbolText {
    pub fn styled(&self) -> bool {
        self.bold || self.italic || !self.spans.is_empty()
    }

    pub fn valid(&self) -> bool {
        let mut end = 0;
        self.sheet.as_ref().is_none_or(|d| self.valid_sheet_text(d))
            && self.height > 0
            && matches!(self.rotation, 0 | 90 | 180 | 270)
            && self.spans.iter().all(|span| {
                let valid = end <= span.range.start
                    && !span.range.is_empty()
                    && self.value.get(span.range.clone()).is_some();
                end = span.range.end;
                valid
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextAnchor {
    Start,
    Center,
    End,
}

/// Caption metrics in native ticks. Alignment is in unrotated glyph axes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lettering {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
    pub height: i64,
    pub width: i64,
    pub color: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
}
impl Default for Lettering {
    fn default() -> Self {
        Self {
            alpha: None,
            height: 500_000,
            width: 500_000,
            color: None,
            bold: false,
            italic: false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolField {
    pub id: Id,
    /// Immutable source key, independent of the displayed parameter name.
    pub key: String,
    pub name: String,
    pub value: String,
    pub font: Lettering,
    pub hidden: bool,
    pub show_name: bool,
    pub locked: bool,
    pub offset: Point,
    pub rotation: u16,
    pub horizontal: TextAnchor,
    pub vertical: TextAnchor,
    pub automatic: bool,
    pub auto_orientation: Option<(u16, bool)>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinLabel {
    pub hidden: bool,
    pub font: Lettering,
    pub custom_font: Option<Lettering>,
    pub custom_position: Option<PinLabelPosition>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinLabelPosition {
    pub margin: i64,
    pub distance: i64,
    pub perpendicular: bool,
    pub to_shoulder: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinText {
    /// Imported lead geometry lives in the symbol artwork.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_stroke: Option<Id>,
    pub name: PinLabel,
    pub number: PinLabel,
    /// Full lead including inversion, also preserving the axis of zero-length pins.
    pub direction: Point,
    pub length: i64,
    pub inset: i64,
}

impl Lettering {
    fn valid(&self) -> bool {
        [self.width, self.height]
            .iter()
            .all(|v| (1..=i32::MAX as i64).contains(v))
    }
}

impl SymbolField {
    pub fn valid(&self) -> bool {
        self.font.valid()
            && !self.id.is_nil()
            && matches!(self.rotation, 0 | 90 | 180 | 270)
            && self
                .auto_orientation
                .is_none_or(|(a, _)| self.automatic && matches!(a, 0 | 90 | 180 | 270))
            && self.offset.x.unsigned_abs() <= i32::MAX as u64
            && self.offset.y.unsigned_abs() <= i32::MAX as u64
    }
}

impl PinText {
    pub fn valid(&self) -> bool {
        matches!(
            (self.direction.x, self.direction.y),
            (-1 | 1, 0) | (0, -1 | 1)
        ) && (0..=i32::MAX as i64).contains(&self.length)
            && self.inset.unsigned_abs() <= i32::MAX as u64
            && [&self.name, &self.number].into_iter().all(|l| {
                l.font.valid()
                    && l.custom_font.as_ref().is_none_or(Lettering::valid)
                    && l.custom_position.is_none_or(|p| {
                        p.margin.unsigned_abs() <= i32::MAX as u64
                            && p.distance.unsigned_abs() <= i32::MAX as u64
                    })
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct SymbolDisplay {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hardware: Option<HardwareDefaults>,
    #[serde(
        default,
        skip_serializing_if = "crate::connections::Connections::absent"
    )]
    pub pin_connections: crate::connections::Connections,
    /// KiCad power definition placed with a physical reference. Its single
    /// supply input joins Value at the pin, in global or local scope.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub physical_supply_global: Option<bool>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pin_functions: std::collections::BTreeMap<Id, PinFunctions>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<SymbolField>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub pin_text: std::collections::BTreeMap<Id, PinText>,
    pub name: Option<String>,
    /// Stored once, on the family root. None means Normal.
    pub placement_style: Option<u16>,
    /// KiCad library value or project-local device value at import.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement_value: Option<String>,
    /// Library-editor-only primitives are never passed to public drawing code.
    pub private_artwork: Vec<SymbolStroke>,
    pub private_text: Vec<SymbolText>,
    pub private_source: Vec<String>,
}
/// Library intent survives placement independently of each installed board owner.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareDefaults {
    pub in_bom: Option<bool>,
    pub in_pos_files: Option<bool>,
    pub on_board: Option<bool>,
    pub dnp: Option<bool>,
    pub exclude_from_sim: Option<bool>,
}
impl HardwareDefaults {
    pub fn apply(&self, opts: &mut PartOptions) {
        opts.linked_hardware = true;
        opts.exclude_from_bom = self.in_bom == Some(false);
        opts.exclude_from_pos_files = self.in_pos_files == Some(false);
        opts.schematic_only = self.on_board == Some(false);
        opts.dnp = self.dnp == Some(true);
        opts.exclude_from_sim = self.exclude_from_sim == Some(true);
    }
}
impl SymbolDisplay {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Symbol {
    #[serde(default, skip_serializing_if = "SymbolDisplay::is_default")]
    pub display: SymbolDisplay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<crate::symbol_view::Options>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<SymbolUnit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_name_offset: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artwork: Vec<SymbolStroke>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<SymbolText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import: Option<ImportOrigin>,
    pub id: Id,
    pub name: String,
    pub pins: Vec<Pin>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolUnit {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked_by_default: bool,
    pub style: u16,
    pub family: Id,
    pub number: u16,
}

impl SymbolUnit {
    pub fn label(self) -> String {
        if self.style == 1 {
            self.suffix()
        } else {
            format!("{} · Alternate {}", self.suffix(), self.style - 1)
        }
    }

    pub fn same_slot(self, other: Self) -> bool {
        self.family == other.family && self.number == other.number
    }

    pub fn suffix(self) -> String {
        let mut n = self.number;
        let mut letters = Vec::new();
        while n > 0 {
            n -= 1;
            letters.push((b'A' + (n % 26) as u8) as char);
            n /= 26;
        }
        letters.into_iter().rev().collect()
    }
}
impl Component {
    pub fn physical_id(&self) -> Id {
        self.package_id.unwrap_or(self.id)
    }
}
impl SymbolLibrary {
    pub fn displayed_reference(&self, sym: &Symbol, base: &str, numeric: bool) -> String {
        if let Some(unit) = sym.unit
            && self.symbols.iter().all(|s| {
                s.pins.is_empty()
                    || s.unit.is_none_or(|u| {
                        u.family != unit.family || u.style != 1 || sym.overlaps_unit(s)
                    })
            })
        {
            base.to_owned()
        } else {
            sym.shown_designator(base, numeric)
        }
    }
}
impl Symbol {
    pub fn simulation_excluded_by_default(&self) -> bool {
        self.import
            .as_ref()
            .is_some_and(|o| o.references.exclude_from_sim)
    }

    /// Duplicate a definition without retaining references to the original objects.
    pub fn renew_geometry_ids(&mut self) {
        let mut functions = std::mem::take(&mut self.display.pin_functions);
        let mut text = std::mem::take(&mut self.display.pin_text);
        let strokes: std::collections::HashMap<_, _> = self
            .artwork
            .iter_mut()
            .map(|stroke| (std::mem::replace(&mut stroke.id, Id::new_v4()), stroke.id))
            .collect();
        for pin in &mut self.pins {
            let old = std::mem::replace(&mut pin.id, Id::new_v4());
            if let Some(mut d) = functions.remove(&old) {
                d.decorations = d
                    .decorations
                    .iter()
                    .filter_map(|i| strokes.get(i).copied())
                    .collect();
                self.display.pin_functions.insert(pin.id, d);
            }
            if let Some(mut style) = text.remove(&old) {
                style.lead_stroke = style.lead_stroke.and_then(|id| strokes.get(&id).copied());
                self.display.pin_text.insert(pin.id, style);
            }
        }
    }

    pub fn mode_label(&self) -> String {
        let style = self.unit.map_or(1, |u| u.style);
        match (style, self.display.name.as_deref()) {
            (1, None | Some("Normal")) => "Normal".into(),
            (1, Some(name)) => format!("Normal · {name}"),
            (_, Some(name)) => name.into(),
            (_, None) => format!("Alternate {}", style - 1),
        }
    }
    pub const SIMULATION: &'static str = "copperfold.simulation";
    pub fn simulation_only(&self) -> bool {
        self.import
            .as_ref()
            .is_some_and(|o| o.provider == Self::SIMULATION)
    }

    /// A whole-chip representation occupies each unit whose dedicated pads it draws.
    pub fn overlaps_unit(&self, other: &Self) -> bool {
        self.unit.zip(other.unit).is_some_and(|(a, b)| {
            a.family == b.family
                && (a.same_slot(b)
                    || self.pins.iter().any(|p| {
                        other.pins.iter().any(|q| {
                            !(p.shared && q.shared)
                                && p.pad_numbers().any(|n| q.pad_numbers().any(|m| m == n))
                        })
                    }))
        })
    }

    pub fn shown_designator(&self, base: &str, numeric: bool) -> String {
        if numeric && let Some(u) = self.unit {
            return format!("{base}:{}", u.number);
        }
        self.part_designator(base)
    }
    pub fn part_designator(&self, base: &str) -> String {
        self.unit
            .map_or_else(|| base.to_owned(), |u| format!("{base}{}", u.suffix()))
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    /// Authored lead vector from the electrical hotspot toward the symbol body.
    /// Older symbols and imported artwork retain their existing rendering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<Point>,
    /// Additional numbered footprint lands belonging to this schematic terminal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_pad_numbers: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden_net: Option<String>,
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

impl Pin {
    pub fn valid_lead(&self) -> bool {
        self.lead.is_none_or(|v| {
            let in_range = |p: Point| {
                [p.x, p.y]
                    .iter()
                    .all(|n| (-400_000_000..=400_000_000).contains(n))
            };
            (v.x == 0) != (v.y == 0)
                && in_range(v)
                && in_range(self.position)
                && self.shoulder().is_some_and(in_range)
        })
    }

    pub fn shoulder(&self) -> Option<Point> {
        let v = self.lead?;
        Some(Point::new(
            self.position.x.checked_add(v.x)?,
            self.position.y.checked_add(v.y)?,
        ))
    }

    pub fn pad_numbers(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.number).chain(&self.additional_pad_numbers)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InversionBubble {
    pub center: Point,
    pub radius: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendLine {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bottom: bool,
    pub id: Id,
    pub width: i64,
    pub vertices: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessWindow {
    #[serde(default, skip_serializing_if = "crate::Angle::zero")]
    pub rotation: crate::Angle,
    pub mask: bool,
    pub paste: bool,
    pub position: Point,
    pub width: i64,
    pub height: i64,
    pub radius: i64,
}
impl ProcessWindow {
    pub fn valid(&self) -> bool {
        if !self.mask && !self.paste {
            return false;
        }
        self.width > 0
            && self.height > 0
            && (0..=self.width.min(self.height) / 2).contains(&self.radius)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoleFilms {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_tenting: Option<[Option<bool>; 2]>,
    /// Footprint-local front and rear. Legacy round holes opened both masks.
    pub mask: [bool; 2],
    pub paste: [bool; 2],
    pub paste_expansion: Option<i64>,
}
impl Default for HoleFilms {
    fn default() -> Self {
        Self {
            source_tenting: None,
            mask: [true; 2],
            paste: [false; 2],
            paste_expansion: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintHole {
    #[serde(default)]
    pub films: HoleFilms,
    /// Local minimum distance from bore edge to copper, in native units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<i64>,
    pub position: Point,
    pub diameter: i64,
    pub mask_expansion: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintKeepout {
    pub polygon: Vec<Point>,
    pub layers: u64,
    pub tracks: bool,
    pub vias: bool,
    pub pads: bool,
    pub pours: bool,
    pub footprints: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatedSlot {
    pub pad: Id,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopperRegion {
    /// None for electrically unassigned footprint artwork.
    pub pad: Option<Id>,
    pub outline: SymbolStroke,
}

/// Mechanical dimensions in footprint coordinates, independent of bank transforms.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PackageBody {
    pub width_um: u32,
    pub height_um: u32,
    pub x_um: i32,
    pub y_um: i32,
    pub round: bool,
    pub courtyard_um: u32,
    pub clearance_um: u32,
    pub mark: PackageMark,
}
impl Default for PackageBody {
    fn default() -> Self {
        Self {
            width_um: 6000,
            height_um: 3500,
            x_um: 0,
            y_um: 0,
            round: false,
            courtyard_um: 250,
            clearance_um: 200,
            mark: PackageMark::PinOne,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageMark {
    None,
    PinOne,
    Positive,
    Negative,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageGuide {
    Header,
    Socket,
    Terminal,
    Axial,
    Radial,
    Dip,
    Sip,
    Soic,
    Sop,
    Tssop,
}

/// One grid or circular array. All lengths and offsets are integer micrometers.
/// Dimensions and pitch refer to the unrotated top view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PadArray {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide: Option<PackageGuide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<PackageBody>,
    pub columns: u16,
    pub rows: u16,
    pub pitch_x_um: u32,
    pub pitch_y_um: u32,
    pub x_um: i32,
    pub y_um: i32,
    pub rotation: u16,
    pub mirror: bool,
    pub mount: ArrayMount,
    pub shape: PadShape,
    pub width_um: u32,
    pub height_um: u32,
    pub radius_um: u32,
    pub drill_um: u32,
    pub slot_um: u32,
    pub horizontal_slot: bool,
    pub square_first: bool,
    pub first: String,
    pub step: u16,
    pub numbering: ArrayOrder,
    #[serde(skip_serializing_if = "is_default")]
    pub ring_um: u32,
    #[serde(skip_serializing_if = "is_default")]
    pub start_mdeg: i32,
    #[serde(skip_serializing_if = "is_default")]
    pub spacing_mdeg: i32,
    #[serde(skip_serializing_if = "is_default")]
    pub rotate_items: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub stagger_x_um: i32,
    #[serde(skip_serializing_if = "is_default")]
    pub stagger_y_um: i32,
    #[serde(skip_serializing_if = "is_default")]
    pub omit: String,
    #[serde(skip_serializing_if = "is_default")]
    pub names: String,
    #[serde(skip_serializing_if = "is_default")]
    pub bga: bool,
}
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}
impl Default for PadArray {
    fn default() -> Self {
        Self {
            guide: None,
            body: None,
            columns: 1,
            rows: 1,
            pitch_x_um: 2540,
            pitch_y_um: 2540,
            x_um: 0,
            y_um: 0,
            rotation: 0,
            mirror: false,
            mount: ArrayMount::ThroughHole,
            shape: PadShape::Circle,
            width_um: 1750,
            height_um: 1750,
            radius_um: 0,
            drill_um: 1000,
            slot_um: 0,
            horizontal_slot: false,
            square_first: true,
            first: "1".into(),
            step: 1,
            numbering: ArrayOrder::Rows,
            ring_um: Default::default(),
            start_mdeg: Default::default(),
            spacing_mdeg: Default::default(),
            rotate_items: Default::default(),
            stagger_x_um: Default::default(),
            stagger_y_um: Default::default(),
            omit: Default::default(),
            names: Default::default(),
            bga: Default::default(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrayMount {
    ThroughHole,
    Smd,
    NonPlated,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrayOrder {
    Rows,
    Columns,
    SnakeRows,
    SnakeColumns,
    Counterclockwise,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawingPath {
    /// Local source field values for text variables, even if the source
    /// property is hidden or appears on another layer.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub variables: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "crate::drawings::Ink::empty")]
    pub ink: crate::drawings::Ink,
    pub layer: String,
    pub points: Vec<Point>,
    pub width: i64,
    pub filled: bool,
    pub text: Option<String>,
    pub rotation: u16,
    pub height: i64,
}
impl DrawingPath {
    pub fn path(&self) -> Vec<Point> {
        self.ink
            .curve
            .map_or_else(|| self.points.clone(), |curve| curve.path(&self.points))
    }
}
/// Footprint-local source of fixed overlay strokes. Hidden labels have no strokes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FixedLegendText {
    pub text: String,
    pub position: Point,
    pub rotation: u16,
    pub bottom: bool,
    pub mirrored: bool,
    pub hidden: bool,
    pub horizontal: TextAnchor,
    /// Start at the top, end at the bottom.
    pub vertical: TextAnchor,
    pub width: i64,
    pub height: i64,
    pub thickness: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintUnit {
    pub name: String,
    pub pins: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintDetails {
    /// Imported symbol terminals absent from both the local package and board.
    /// No electrical binding. Live diagnostics must be recomputed from the map.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unplaced_terminals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<crate::primitive::Primitive>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_soldermask_bridges: bool,
    /// Board footprint attribute, distinct from the schematic part option.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_bom: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone_connect: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jumper_pad_groups: Option<Vec<Vec<String>>>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub jumpers: std::collections::BTreeMap<Id, u16>,
    /// Imported identity, independent of the editable project library name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kicad_id: Option<String>,
    /// Ordered source metadata only. Never create electrical contacts from these sets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub units: Option<Vec<FootprintUnit>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_pad_numbers_are_jumpers: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<crate::primitive::Primitive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<crate::footprint_view::Profile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legend_text: Vec<FixedLegendText>,
    /// Linked, non-electrical drill feature excluded from assembly in every variant.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mounting_hole: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub physical: Option<Box<crate::physical::PhysicalPackage>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawings: Vec<DrawingPath>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assembly: Vec<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub courtyard: Vec<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pad_arrays: Vec<PadArray>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<StepModel>,
    /// Original embedded library asset while a PCB replacement is active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_before_override: Option<OriginalBody>,
    pub slots: Vec<PlatedSlot>,
    pub copper: Vec<CopperRegion>,
    pub top_legend: Vec<SymbolStroke>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OriginalBody {
    Inherited,
    Embedded(Box<StepModel>),
}

impl FootprintDetails {
    pub fn connections(&self) -> crate::connections::Connections {
        crate::connections::Connections {
            duplicates: self.duplicate_pad_numbers_are_jumpers,
            groups: self.jumper_pad_groups.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.unplaced_terminals.is_empty()
            && !self.allow_soldermask_bridges
            && !self.exclude_from_bom
            && self.zone_connect.is_none()
            && self.units.is_none()
            && self.kicad_id.is_none()
            && self.duplicate_pad_numbers_are_jumpers.is_none()
            && self.jumper_pad_groups.is_none()
            && self.jumpers.is_empty()
            && self.view.is_none()
            && !self.mounting_hole
            && self.captions.is_empty()
            && self.legend_text.is_empty()
            && self.physical.is_none()
            && self.drawings.is_empty()
            && self.dimensions.is_empty()
            && self.assembly.is_empty()
            && self.courtyard.is_empty()
            && self.pad_arrays.is_empty()
            && self.step.is_none()
            && self.step_before_override.is_none()
            && self.slots.is_empty()
            && self.copper.is_empty()
            && self.top_legend.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footprint {
    #[serde(default, skip_serializing_if = "FootprintDetails::is_empty")]
    pub details: FootprintDetails,
    /// Positive paste regions and strokes, in footprint-local coordinates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paste_artwork: Vec<SymbolStroke>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mask_artwork: Vec<SymbolStroke>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<FootprintKeepout>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<FootprintHole>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub process_windows: Vec<ProcessWindow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub legend: Vec<LegendLine>,
    pub id: Id,
    pub name: String,
    pub pads: Vec<FootprintPad>,
}

impl Footprint {
    pub fn unit_issues(&self) -> Vec<String> {
        use std::collections::HashSet;
        let mut issues = vec![];
        let Some(units) = &self.details.units else {
            return issues;
        };
        let mut names = HashSet::new();
        let pads: HashSet<_> = self.pads.iter().map(|p| &p.number).collect();
        if units.is_empty() {
            issues.push("Empty footprint units list".into());
        }
        for (index, u) in units.iter().enumerate() {
            if u.name.trim().is_empty() {
                issues.push(format!("Footprint unit {} has no name", index + 1));
            }
            if !names.insert(&u.name) {
                issues.push(format!("Duplicate footprint unit name {:?}", u.name));
            }
            if u.pins.is_empty() {
                issues.push(format!("Footprint unit {:?} has no pins", u.name));
            }
            let mut seen = HashSet::new();
            for n in &u.pins {
                if !seen.insert(n) {
                    issues.push(format!("Footprint unit {:?} repeats pin {n:?}", u.name));
                }
                if n.trim().is_empty() || !pads.contains(n) {
                    issues.push(format!(
                        "Footprint unit {:?} pin {n:?} has no physical pad",
                        u.name
                    ));
                }
            }
        }
        issues
    }

    /// Only this linked non-electrical type may have an empty imported pin map.
    pub fn valid_mounting_hole(&self, symbol: &Symbol) -> bool {
        self.details.mounting_hole
            && symbol.unit.is_none()
            && symbol.pins.is_empty()
            && !symbol.artwork.is_empty()
            && ((!self.holes.is_empty() && self.pads.is_empty())
                || (self.holes.is_empty()
                    && self.details.slots.is_empty()
                    && matches!(self.pads.as_slice(), [p] if p.footprint_only && !p.number.is_empty()
                    && p.layer_mask == 3 && p.drill > 0 && p.drill < p.width
                    && p.shape == PadShape::Circle && p.width==p.height && p.frame.offset==Point::default())))
            && self.details.copper.is_empty()
            && self.paste_artwork.is_empty()
            && self.mask_artwork.is_empty()
            && self.process_windows.is_empty()
    }

    pub fn valid_process_geometry(&self) -> bool {
        self.pads.iter().all(|p| {
            (p.custom.is_none()
                || (p.layer_mask == 1
                    && p.drill == 0
                    && matches!(p.shape, PadShape::Rectangle | PadShape::Circle)
                    && self
                        .details
                        .copper
                        .iter()
                        .any(|r| r.pad == Some(p.id) && r.outline.filled)))
                && p.frame.rotation < 360_000_000
                && p.frame.hole_rotation < 360_000_000
                && (p.frame.hole_rotation == 0 || self.details.slots.iter().any(|s| s.pad == p.id))
                && (p.frame.offset == Point::default()
                    || (p.drill > 0
                        && p.frame.offset.x.unsigned_abs() < p.width as u64
                        && p.frame.offset.y.unsigned_abs() < p.height as u64))
        }) && self.details.slots.iter().all(|s| {
            self.pads.iter().any(|p| {
                p.id == s.pad
                    && p.drill > 0
                    && p.drill == s.width.min(s.height)
                    && (p.frame.hole_rotation != 0 || (s.width <= p.width && s.height <= p.height))
                    && p.layer_mask == 3
            })
        }) && self
            .details
            .copper
            .iter()
            .all(|r| r.pad.is_none_or(|id| self.pads.iter().any(|p| p.id == id)))
            && self.process_windows.iter().all(ProcessWindow::valid)
            && self.holes.iter().all(|h| {
                h.diameter > 0
                    && h.clearance
                        .is_none_or(|v| (0..=i64::from(i32::MAX)).contains(&v))
            })
            && self
                .paste_artwork
                .iter()
                .chain(&self.mask_artwork)
                .chain(&self.details.top_legend)
                .chain(self.details.copper.iter().map(|r| &r.outline))
                .all(|path| {
                    path.width >= 0
                        && (path.width > 0 || path.filled)
                        && path.vertices.len() >= if path.filled { 3 } else { 2 }
                })
            && self
                .keepouts
                .iter()
                .all(|k| matches!(k.layers, 1..=3) && (3..=2048).contains(&k.polygon.len()))
    }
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
#[serde(rename_all = "lowercase")]
pub enum CustomClearance {
    Outline,
    ConvexHull,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandRules {
    pub gap: Option<i64>,
    pub width: Option<i64>,
    pub teardrops: std::collections::BTreeMap<String, String>,
}
impl LandRules {
    pub fn empty(&self) -> bool {
        self.gap.is_none() && self.width.is_none() && self.teardrops.is_empty()
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintPad {
    #[serde(default, skip_serializing_if = "LandRules::empty")]
    pub zone_rules: LandRules,
    /// Anchor dimensions and shape remain physical. The associated filled
    /// copper paths live in footprint coordinates, linked by pad UUID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<CustomClearance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_tenting: Option<[Option<bool>; 2]>,
    /// Single-sided mask on a plated land, true for the local back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_side: Option<bool>,
    #[serde(default, skip_serializing_if = "PadFrame::is_default")]
    pub frame: PadFrame,
    /// Package travel from pad to die, used to initialize placed timing pins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_um: Option<u32>,
    /// Local minimum copper clearance in native units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_expansion: Option<i64>,
    /// KiCad zone connection and thermal-spoke angle, retained for copper fills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zone_connect: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_angle: Option<String>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadFunction {
    Bga,
    Heatsink,
}

/// Pad axes relative to the footprint. CCW angles are millionths of a
/// degree. Copper offset is measured in pad axes from the plated hole.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadFrame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<PadFunction>,
    /// Handedness of fixed-angle chord joins in the imported pad frame.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse_joins: bool,
    /// Maximum chord error for a custom polygon source, in nm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_error_nm: Option<u32>,
    pub rotation: u32,
    pub offset: Point,
    /// Extra CCW rotation of a slot relative to its width and height axes.
    pub hole_rotation: u32,
}
impl PadFrame {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn angle(self, parent: impl Into<crate::Angle>, bottom: bool) -> f64 {
        (parent.into() + crate::Angle::from_micro(self.rotation as i32).reflected(bottom)).degrees()
    }
}
impl FootprintPad {
    pub fn zone_style(&self, footprint: Option<u16>) -> Option<crate::pcb::Connect> {
        use crate::pcb::Connect;
        match self.zone_connect.or(footprint) {
            Some(0) => Some(Connect::None),
            Some(1) => Some(Connect::Thermal),
            Some(2) => Some(Connect::Direct),
            Some(3) => Some(if self.drill > 0 {
                Connect::Thermal
            } else {
                Connect::Direct
            }),
            _ => None,
        }
    }

    pub fn valid_apertures(&self) -> bool {
        self.zone_connect.is_none_or(|n| n <= 3)
            && [self.zone_rules.gap, self.zone_rules.width]
                .into_iter()
                .flatten()
                .all(|n| (1..=400_000_000).contains(&n))
            && (self.frame.function != Some(PadFunction::Bga) || self.drill == 0)
            && (self.mask_side.is_none()
                || self.drill > 0 && self.layer_mask == 3 && self.process.is_none())
            && self.corner_radius.is_none_or(|r| {
                self.shape == PadShape::RoundedRectangle
                    && (0..=self.width.min(self.height) / 2).contains(&r)
            })
            && self.process.is_none_or(|process| {
                (self.drill == 0 && matches!(self.layer_mask, 1 | 2)
                    || self.layer_mask == 3
                        && ((process.mask == Aperture::Closed
                            && process.paste == Aperture::Closed)
                            || (self.drill > 0
                                && process.mask == Aperture::Land
                                && process.paste == Aperture::Land)))
                    && [process.mask, process.paste]
                        .iter()
                        .all(|opening| match *opening {
                            Aperture::Window {
                                width,
                                height,
                                radius,
                            } => {
                                width > 0
                                    && height > 0
                                    && (0..=width.min(height) / 2).contains(&radius)
                            }
                            _ => true,
                        })
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResistorMount {
    Surface,
    Axial,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixedResistor {
    pub manufacturer: String,
    pub mpn: String,
    pub resistance_milliohms: u64,
    pub tolerance_ppm: u32,
    pub power_milliwatts: u32,
    pub mount: ResistorMount,
    pub package: String,
}

impl FixedResistor {
    pub fn value_label(&self) -> String {
        let ohms = self.resistance_milliohms as f64 / 1000.;
        if ohms >= 1e6 {
            format!("{} MΩ", ohms / 1e6)
        } else if ohms >= 1e3 {
            format!("{} kΩ", ohms / 1e3)
        } else {
            format!("{ohms} Ω")
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPart {
    pub id: Id,
    pub resistor: FixedResistor,
    pub supplier: String,
    pub order_code: String,
    pub packing: String,
    pub source: String,
    pub symbol_id: Id,
    pub footprint_id: Id,
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolLibrary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<crate::symbol_view::Options>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub solutions: Vec<crate::sourcing::Solutions>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub swap_groups: std::collections::BTreeMap<Id, crate::signals::SwapGroups>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub catalog_parts: Vec<CatalogPart>,
    pub id: Id,
    pub revision: u64,
    pub symbols: Vec<Symbol>,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintLibrary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::footprint_view::Profile>,
    pub id: Id,
    pub revision: u64,
    pub footprints: Vec<Footprint>,
}

/// Owned decoration. Pin geometry here has no component or package identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerFigure {
    pub shape: SheetGraphic,
    pub line_override: bool,
    pub fill_override: bool,
    pub background: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerArt {
    pub locked: bool,
    pub symbol: Symbol,
    pub reference: String,
    pub value: String,
    pub local: bool,
    pub driver: bool,
    pub figures: Vec<PowerFigure>,
    pub annotation_colors: Vec<Option<Rgb>>,
    /// Opacity is independent of the palette. Absent entries are opaque.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotation_alpha: Vec<u8>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub field_alpha: std::collections::BTreeMap<Id, u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_alpha: Option<[u8; 2]>,
}

/// Schematic identifier glyph. Rotation is counterclockwise from the stock orientation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerPort {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<Box<PowerArt>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_name: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_offset: Option<Point>,
    /// Clockwise baseline angle in owner axes. Absent on legacy upright captions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_rotation: Option<u16>,

    pub style: PowerStyle,
    #[serde(default)]
    pub rotation: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerStyle {
    Custom,
    Ground,
    AnalogGround,
    Chassis,
    Earth,
    Positive,
    Negative,
    Bar,
    Flag,
}

impl PowerStyle {
    pub fn default_name(self) -> &'static str {
        match self {
            Self::Custom => "",
            Self::Ground => "GND",
            Self::AnalogGround => "AGND",
            Self::Chassis => "CHASSIS",
            Self::Earth => "EARTH",
            Self::Positive => "+5V",
            Self::Negative => "-5V",
            Self::Bar => "VCC",
            Self::Flag => "PWR_FLAG",
        }
    }
}
/// Exact identifiers preserve whitespace. A tab is data, not a field separator.
pub fn valid_signal(name: &str, exact: bool) -> bool {
    if exact {
        !name.is_empty() && !name.chars().any(|c| c.is_control() && c != '\t')
    } else {
        !name.trim().is_empty() && !name.contains(char::is_control)
    }
}
impl NetLabel {
    /// Retain KiCad negation syntax in the electrical identifier.
    pub fn caption(&self) -> &str {
        self.name
            .strip_prefix("~{")
            .and_then(|n| n.strip_suffix('}'))
            .filter(|n| !n.contains(['{', '}']))
            .unwrap_or(&self.name)
    }

    pub fn kind(&self) -> &'static str {
        if self.is_power_flag() {
            "Power Flag"
        } else if self.power.is_some() {
            "Power Port"
        } else {
            "Net Label"
        }
    }
    pub fn power_locked(&self) -> bool {
        self.power
            .as_ref()
            .and_then(|p| p.custom.as_ref())
            .is_some_and(|a| a.locked)
    }
    pub fn is_power_flag(&self) -> bool {
        self.power.as_ref().is_some_and(|p| {
            p.custom
                .as_ref()
                .map_or(p.style == PowerStyle::Flag, |a| a.driver)
        })
    }
    pub fn valid_power(&self, exact: bool) -> bool {
        self.power.as_ref().is_none_or(|p| {
            matches!(p.rotation, 0 | 90 | 180 | 270)
                && p.custom.as_ref().map_or_else(
                    || p.style != PowerStyle::Custom && self.global != self.is_power_flag(),
                    |a| {
                        self.global == (!a.local && !a.driver)
                            && (p.style == PowerStyle::Custom
                                || (p.style == PowerStyle::Flag) == a.driver)
                            && a.figures
                                .iter()
                                .all(|f| f.shape.image.is_none() && f.shape.valid())
                            && a.symbol.display.pin_text.values().all(PinText::valid)
                            && a.symbol.pins.len() == 1
                            && a.symbol.display.pin_text.contains_key(&a.symbol.pins[0].id)
                            && a.symbol.pins[0].position.x.unsigned_abs() <= i32::MAX as u64
                            && a.symbol.pins[0].position.y.unsigned_abs() <= i32::MAX as u64
                            && a.symbol.pins[0].electrical_type
                                == if a.driver {
                                    ElectricalType::PowerOutput
                                } else {
                                    ElectricalType::PowerInput
                                }
                            && a.symbol.display.fields.iter().all(SymbolField::valid)
                            && a.symbol
                                .display
                                .fields
                                .iter()
                                .filter(|f| f.key == "Value")
                                .count()
                                == 1
                            && a.symbol
                                .artwork
                                .iter()
                                .all(|s| s.vertices.len() >= 2 && s.width >= 0)
                            && a.symbol.annotations.iter().all(SymbolText::valid)
                            && a.annotation_colors.len() == a.symbol.annotations.len()
                            && (a.annotation_alpha.is_empty()
                                || a.annotation_alpha.len() == a.symbol.annotations.len())
                    },
                )
                && valid_signal(&self.name, exact)
                && (exact || self.name.trim() == self.name)
                && (!self.is_power_flag() || self.name == PowerStyle::Flag.default_name())
        })
    }
}

/// Entries are directed from the bus to the isolated scalar end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bus {
    pub id: Id,
    pub sheet_id: Id,
    pub vertices: Vec<Point>,
    pub entry: bool,
    pub width_um: u32,
    pub color: Option<Rgb>,
}
/// A non-conductive schematic directive. Coordinates are normalized,
/// including when collapsed (the disabled state retains its full extent).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileMask {
    pub id: Id,
    pub sheet_id: Id,
    pub start: Point,
    pub end: Point,
    pub width_um: u32,
    pub border: Rgb,
    pub fill: Rgb,
    pub collapsed: bool,
    pub locked: bool,
}
impl CompileMask {
    pub fn valid(&self) -> bool {
        self.start.x < self.end.x
            && self.start.y < self.end.y
            && (10..=5000).contains(&self.width_um)
            && [self.start, self.end]
                .iter()
                .all(|p| p.x.unsigned_abs() < 1 << 45 && p.y.unsigned_abs() < 1 << 45)
    }
    pub fn corners(&mut self, a: Point, b: Point) {
        self.start = Point::new(a.x.min(b.x), a.y.min(b.y));
        self.end = Point::new(a.x.max(b.x), a.y.max(b.y));
    }
    pub fn contains(&self, point: Point) -> bool {
        !self.collapsed
            && (self.start.x..=self.end.x).contains(&point.x)
            && (self.start.y..=self.end.y).contains(&point.y)
    }
}
impl Bus {
    pub fn valid(&self) -> bool {
        let p = &self.vertices;
        (10..=5000).contains(&self.width_um)
            && p.len() >= 2
            && p.windows(2).all(|w| w[0] != w[1])
            && p.iter()
                .all(|v| v.x.unsigned_abs() < 1 << 45 && v.y.unsigned_abs() < 1 << 45)
            && (!self.entry
                || (p.len() == 2
                    && p[0].x != p[1].x
                    && p[0].y != p[1].y
                    && p[0].x.abs_diff(p[1].x).abs_diff(p[0].y.abs_diff(p[1].y)) <= 1))
    }
}

mod graphic;
pub use graphic::*;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PageAppearance {
    pub hide_border: bool,
    pub paper: Option<Rgb>,
    pub ink: Option<Rgb>,
    pub font_percent: Option<u16>,
}
impl PageAppearance {
    pub fn plain(&self) -> bool {
        *self == Self::default()
    }
    pub fn valid(&self) -> bool {
        (50..=150).contains(&self.font_percent.unwrap_or(100))
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LabelStyle {
    /// Local column and row, each 0 (left/top), 1 (middle), or 2 (right/bottom).
    /// An explicit selection overrides the source preference until Auto is restored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub justification: Option<[u8; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preference: Option<[u8; 2]>,
    pub rotation: u16,
    pub right: Option<bool>,
    pub below: bool,
    pub height_um: Option<u16>,
    pub overline: bool,
}
impl LabelStyle {
    pub fn fixed(&self) -> Option<[u8; 2]> {
        self.justification.or_else(|| {
            self.right
                .map(|r| [2 * u8::from(r), 2 * u8::from(!self.below)])
        })
    }
    pub fn preferred(&self) -> [u8; 2] {
        self.preference.unwrap_or([0, 2 * u8::from(!self.below)])
    }
    pub fn justify(&mut self, anchor: Option<[u8; 2]>) {
        self.right = None;
        self.below = false;
        self.justification = anchor;
    }
    /// Reflect the attachment in sheet coordinates, keeping the text readable.
    pub fn reflect(&mut self, horizontal: bool) {
        let axis = usize::from(horizontal != self.rotation.is_multiple_of(180));
        let flip = |mut a: [u8; 2]| {
            a[axis] = 2 - a[axis];
            a
        };
        if let Some(anchor) = self.fixed() {
            self.justify(Some(flip(anchor)));
        } else {
            self.preference = Some(flip(self.preferred()));
            self.below = false;
        }
    }

    pub fn plain(&self) -> bool {
        *self == Self::default()
    }
    pub fn valid(&self) -> bool {
        matches!(self.rotation, 0 | 90 | 180 | 270)
            && (500..=10000).contains(&self.height_um.unwrap_or(2000))
            && ((self.justification.is_none() && self.preference.is_none())
                || (self.right.is_none() && !self.below))
            && [self.justification, self.preference]
                .into_iter()
                .flatten()
                .flatten()
                .all(|n| n <= 2)
    }
}

impl Sheet {
    /// A migrated KiCad group port can be drawn at several trunk sites.
    /// Its exact spelling and direction still describe one interface.
    pub fn repeated_bus_port(&self, t: &SheetTerminal) -> bool {
        self.port_label_links
            && t.name.contains('{')
            && t.name.ends_with('}')
            && self.ports.iter().any(|p| p.id == t.id)
            && self.ports.iter().filter(|p| p.name == t.name).all(|p| {
                p.io == t.io
                    && self.buses.iter().any(|b| {
                        !b.entry
                            && b.vertices.windows(2).any(|edge| {
                                let (a, b, q) = (edge[0], edge[1], p.position);
                                (a.x.min(b.x)..=a.x.max(b.x)).contains(&q.x)
                                    && (a.y.min(b.y)..=a.y.max(b.y)).contains(&q.y)
                                    && (q.x as i128 - a.x as i128) * (b.y as i128 - a.y as i128)
                                        == (q.y as i128 - a.y as i128) * (b.x as i128 - a.x as i128)
                            })
                    })
            })
    }
}

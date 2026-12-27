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
#[serde(try_from = "String", into = "String")]
pub enum Layer {
    Inner(u8),
    TopCopper,
    BottomCopper,
    TopSilkscreen,
    BottomSilkscreen,
    Outline,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardGraphic {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default)]
    pub material: GraphicMaterial,
    pub id: Id,
    pub bottom: bool,
    /// Positive geometry. Mask graphics open the solder mask. Cutouts are spaces between triangles.
    pub triangles: Vec<[Point; 3]>,
}

impl BoardGraphic {
    /// All sources, including grouped artwork, must remain editable in board coordinates.
    pub fn valid_geometry(&self) -> bool {
        !(self.triangles.is_empty()
            || self.triangles.len() > 32768
            || self.triangles.iter().any(|t| {
                let [a, b, c] = *t;
                t.iter().any(|p| {
                    p.x.unsigned_abs() > 40_000_000_000 || p.y.unsigned_abs() > 40_000_000_000
                }) || i128::from(b.x - a.x) * i128::from(c.y - a.y)
                    == i128::from(b.y - a.y) * i128::from(c.x - a.x)
            }))
    }
}

/// Per-occurrence annulus selection. The drill span remains on the via or pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandMode {
    All,
    Connected,
    KeepEnds,
    EndsOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandPolicy {
    pub mode: LandMode,
    /// Distinguish omitted and explicitly empty saved zone connections.
    pub source_zones: Option<u64>,
    /// Foils on which a native edit or repour superseded the source choices.
    pub repoured: u64,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    #[serde(default, skip_serializing_if = "crate::mechanical::Assembly::empty")]
    pub assembly: crate::mechanical::Assembly,
    /// Editor bookmarks in native world coordinates, independent of the user origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location_marks: Option<[Option<Point>; 10]>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub land_policies: std::collections::BTreeMap<Id, LandPolicy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<crate::tuning::Pattern>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_soldermask_bridges_in_footprints: bool,
    #[serde(default, skip_serializing_if = "crate::captions::Parameters::empty")]
    pub parameters: crate::captions::Parameters,
    #[serde(default, skip_serializing_if = "crate::drawings::Drawings::empty")]
    pub drawings: crate::drawings::Drawings,
    #[serde(default, skip_serializing_if = "Drops::empty")]
    pub drops: Drops,
    #[serde(default, skip_serializing_if = "crate::timing::Plan::empty")]
    pub timing: crate::timing::Plan,
    #[serde(default, skip_serializing_if = "crate::signals::Plan::empty")]
    pub signals: crate::signals::Plan,
    #[serde(default, skip_serializing_if = "crate::placement::Plan::empty")]
    pub placement: crate::placement::Plan,
    #[serde(default, skip_serializing_if = "crate::routing::Policy::empty")]
    pub routing: crate::routing::Policy,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub primitives: Vec<crate::primitive::Primitive>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixed_copper: Vec<FixedCopper>,
    #[serde(default, alias = "legend_fills", skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<BoardGraphic>,
    #[serde(default)]
    pub legend: Vec<crate::schematic::LegendLine>,
    pub id: Id,
    pub outline: Vec<Point>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stack: Vec<crate::stack::StackLayer>,
    #[serde(default, skip_serializing_if = "crate::stack::StackDetails::empty")]
    pub stack_details: crate::stack::StackDetails,
    pub copper_layers: u8,
    #[serde(default)]
    pub pours: PourPlan,
    /// Top and bottom defaults for new through vias.
    #[serde(default)]
    pub via_tenting: [bool; 2],
    #[serde(default)]
    pub via_process: ViaProcess<bool>,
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
pub struct Hardware {
    pub exclude_from_bom: bool,
    pub exclude_from_pos_files: bool,
    pub dnp: bool,
}
/// Per-occurrence transfer baseline. An unrelated ECO must preserve any
/// independent board choices, including the absence of KiCad exclusion flags.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementPolicy {
    pub schematic: Hardware,
    pub reconcile: bool,
    /// Electrical components only. Linked hardware uses its existing PCB flags.
    pub electrical: Option<Hardware>,
    pub source_uuid: Option<Id>,
}
impl BoardComponent {
    pub fn assembly_flags(&self) -> Option<&Hardware> {
        self.hardware
            .as_ref()
            .or(self.standalone.as_ref())
            .or_else(|| self.placement.as_ref()?.electrical.as_ref())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardComponent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<PlacementPolicy>,
    /// Board-owned assembly choices of an imported standalone electrical placement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standalone: Option<Hardware>,
    /// Independent assembly choices of an installed pinless footprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<Hardware>,
    #[serde(
        default,
        skip_serializing_if = "crate::connections::BoardConnections::is_default"
    )]
    pub connections: crate::connections::BoardConnections,
    /// Snapshot of the installed model for offline PCB text resolution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kicad_id: Option<String>,
    /// None inherits library artwork. Some(empty) explicitly has no reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fab_references: Option<Vec<FabReference>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub condensed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swap_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_gate_swap: Option<GateSwap>,
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legend: Option<DesignatorStyle>,
    pub source_component_id: Id,
    pub footprint_id: Id,
    pub position: Point,
    pub rotation: crate::Angle,
    pub bottom: bool,
    pub designator: String,
}

/// Footprint-local assembly annotation. The text follows the placement designator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FabReference {
    pub offset: Point,
    pub rotation: crate::Angle,
    pub height: i64,
    pub width: i64,
    pub opposite: bool,
    pub visible: bool,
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
    pub rotation: crate::Angle,
    pub height: i64,
    pub stroke: i64,
    pub visible: bool,
}
impl Default for DesignatorStyle {
    fn default() -> Self {
        Self {
            offset: Point::new(787402, 787402),
            rotation: 0.into(),
            height: 708661,
            stroke: 47244,
            visible: true,
        }
    }
}
impl DesignatorStyle {
    pub fn valid(self) -> bool {
        self.height > self.stroke && self.stroke > 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadFaces {
    /// Local front and back. None inherits the rule even when the other face has a value.
    pub solder: [Option<i64>; 2],
    pub tented: [bool; 2],
    pub no_paste: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcbPad {
    /// Independently assigned, explicit no-connect occurrence of a repeated number.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub source_nc: bool,
    /// Source intent in footprint coordinates. Does not generate mask openings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_tenting: Option<[Option<bool>; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faces: Option<PadFaces>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_nm: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    pub id: Id,
    pub net_id: Id,
    pub layer: Layer,
    pub width: i64,
    pub vertices: Vec<Point>,
}
impl Track {
    pub fn same_copper(&self, t: &Self) -> bool {
        self.id == t.id
            && self.net_id == t.net_id
            && self.width == t.width
            && self.width_nm == t.width_nm
            && self.layer == t.layer
            && self.vertices == t.vertices
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Via {
    #[serde(default)]
    pub protection: ViaProtection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter_nm: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_nm: Option<i64>,
    /// Explicit process for mixed drill spans. None follows the stack definition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub micro: Option<bool>,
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

/// Through-span and physical face processes. An absent via choice uses the board value.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViaProcess<T> {
    pub covering: [T; 2],
    pub plugging: [T; 2],
    pub filling: T,
    pub capping: T,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViaProtection {
    /// Old native values are explicit. New routes follow board defaults.
    pub inherit_tenting: [bool; 2],
    pub process: ViaProcess<Option<bool>>,
}

impl ViaProtection {
    pub fn inherited() -> Self {
        Self {
            inherit_tenting: [true; 2],
            ..Self::default()
        }
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minima: Option<Minima>,
    pub internal: std::collections::BTreeMap<Id, i64>,
    pub clearance: i64,
    pub edge: i64,
    pub hole: i64,
    pub min_track: i64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Minima {
    /// Coordinate residuals (1/50 nm) for measuring the original copper.
    /// All native editing and topology continue to use the 2.54 nm grid.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub residuals: std::collections::BTreeMap<Id, [Point; 2]>,
    pub width: Option<crate::Microns>,
    pub clearance: Option<crate::Microns>,
    pub edge: Option<crate::Microns>,
    pub hole: Option<crate::Microns>,
    pub internal: std::collections::BTreeMap<Id, crate::Microns>,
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
pub struct Relief {
    pub style: Connect,
    pub angle: u16,
    pub spokes: u8,
    pub width: i64,
    pub gap: i64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SameNet {
    None,
    All,
    PolygonsOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Polygon {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Source island policy applies only to migrated boards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kicad: Option<ZoneSource>,
    /// Missing on legacy boards with contact-only dead copper filtering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_net: Option<SameNet>,
    /// Rebuild orthogonal KiCad SMT thermals using the current land edge span.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kicad_thermals: bool,
    /// Local exclusions belong only to this pour.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voids: Vec<Vec<Point>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_angle: Option<u16>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub relief: std::collections::BTreeMap<Id, Relief>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Connect>,
    #[serde(default, skip_serializing_if = "PourPattern::is_default")]
    pub pattern: PourPattern,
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
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uuid: Option<Id>,
    /// Sagitta budget for neck-opening joins. Loose boards use 5 µm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_error_nm: Option<u32>,
    pub origin: Point,
    pub controls: std::collections::BTreeMap<String, String>,
}
impl Polygon {
    // Stable sort preserves native document order within a priority.
    // KiCad disambiguates imported polygons by descending source UUID.
    pub fn pour_order(&self) -> std::cmp::Reverse<(i32, Option<Id>)> {
        std::cmp::Reverse((self.priority, self.kicad.as_ref().and_then(|s| s.uuid)))
    }

    pub fn new(layer: Layer, zone: Zone, outline: Vec<Point>) -> Self {
        Self {
            id: Id::new_v4(),
            same_net: matches!(zone, Zone::Pour(_)).then_some(SameNet::PolygonsOnly),
            voids: vec![],
            thermal_angle: None,
            kicad_thermals: false,
            locked: false,
            kicad: None,
            relief: Default::default(),
            surface: None,
            pattern: PourPattern::default(),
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
        self.layer.bit()
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PourMode {
    #[default]
    Solid,
    Hatched,
    Outline,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hatch {
    /// Source page orientation in microdegrees.
    Angled(i32),
    Grid90,
    #[default]
    Grid45,
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PourPattern {
    /// Omitted by legacy patterned plans, which must retain their artwork.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub automatic_links: bool,
    pub mode: PourMode,
    pub hatch: Hatch,
    pub track_width: i64,
    pub grid_size: i64,
    pub min_length: i64,
}
impl Default for PourPattern {
    fn default() -> Self {
        Self {
            automatic_links: true,
            mode: PourMode::Solid,
            hatch: Hatch::Grid45,
            track_width: 118110,
            grid_size: 393701,
            min_length: 0,
        }
    }
}
impl PourPattern {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
    /// A default solid pattern is omitted altogether.
    pub fn requires_links_field(&self) -> bool {
        self.automatic_links && !self.is_default()
    }
    /// Two-axis source hatches cut openings inside the neck-filtered fill.
    pub fn hatch_windows(&self, source: bool) -> bool {
        source
            && self.mode == PourMode::Hatched
            && !matches!(self.hatch, Hatch::Horizontal | Hatch::Vertical)
    }
}

impl Polygon {
    pub fn links_enabled(&self) -> bool {
        self.kicad.is_none()
            && matches!(self.zone, Zone::Pour(net) if !net.is_nil())
            && self.pattern.mode == PourMode::Hatched
            && self.pattern.automatic_links
    }
    pub fn pattern_error(&self) -> Option<&'static str> {
        let p = self.pattern;
        if !(1..=400_000_000).contains(&p.track_width)
            || !(1..=400_000_000).contains(&p.grid_size)
            || !(0..=400_000_000).contains(&p.min_length)
        {
            return Some(
                "Track width and grid size must be positive and minimum length nonnegative",
            );
        }
        if matches!(p.hatch, Hatch::Angled(_)) && self.kicad.is_none() {
            return Some("Source hatch orientation requires a page origin");
        }
        if p.mode == PourMode::Solid {
            return None;
        }
        if !matches!(self.zone, Zone::Pour(_)) {
            return Some("Only copper pours can have a pattern");
        }
        if p.mode == PourMode::Hatched
            && (p.grid_size > p.track_width || p.min_length > 0)
            && !self.outline.is_empty()
        {
            // Limit the number of generated grid cells before allocation and triangulation.
            let span = |axis: fn(&Point) -> i64| {
                let lo = self.outline.iter().map(axis).min().unwrap();
                let hi = self.outline.iter().map(axis).max().unwrap();
                hi.abs_diff(lo) / p.grid_size as u64 + 1
            };
            let x = span(|p| p.x);
            let y = span(|p| p.y);
            let count = match p.hatch {
                Hatch::Horizontal => y,
                Hatch::Vertical => x,
                _ => x.saturating_mul(y).saturating_add(x).saturating_add(y),
            };
            if count > 65536 {
                return Some("Hatch grid too dense. Increase Grid Size or reduce the polygon area");
            }
        }
        None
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
                && z.bit() != 0
                && !matches!(z.zone,Zone::Pour(id) if !(id.is_nil() && z.kicad.is_some()) && !nets.iter().any(|n|n.id==id))
                && z.pattern_error().is_none()
                && matches!(z.spokes, 2 | 4)
                && z.thermal_angle.is_none_or(|a| a < 360)
                && z.relief.values().all(|v| {
                    matches!(v.spokes, 2 | 4)
                        && v.angle < 360
                        && v.width > 0
                        && v.gap > 0
                        && length(v.width)
                        && length(v.gap)
                })
                && z.voids.iter().all(|r| {
                    r.len() >= 3
                        && r.iter().all(|p| {
                            p.x.unsigned_abs() < 10_000_000_000
                                && p.y.unsigned_abs() < 10_000_000_000
                        })
                })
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopperKind {
    Teardrop,
    Fill,
    Region,
}

/// An authored copper boundary. It is never clipped, shelved or repoured.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixedCopper {
    pub id: Id,
    pub kind: CopperKind,
    pub layer: Layer,
    pub net_id: Option<Id>,
    pub vertices: Vec<Point>,
    pub locked: bool,
}
impl FixedCopper {
    pub fn bit(&self) -> u64 {
        self.layer.bit()
    }

    pub fn rectangle(a: Point, b: Point) -> Vec<Point> {
        vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)]
    }

    pub fn valid_geometry(&self) -> bool {
        let v = &self.vertices;
        if self.bit() == 0
            || !(3..=4096).contains(&v.len())
            || v.iter()
                .any(|p| p.x.unsigned_abs() > 40_000_000_000 || p.y.unsigned_abs() > 40_000_000_000)
        {
            return false;
        }
        if self.kind == CopperKind::Fill {
            if v.len() != 4 {
                return false;
            }
            // Opposite corners share a center. Rounding each coordinate to
            // native units can move each diagonal sum by one unit.
            if (v[0].x + v[2].x - v[1].x - v[3].x).abs() > 2
                || (v[0].y + v[2].y - v[1].y - v[3].y).abs() > 2
            {
                return false;
            }
            // Bound the dot product error by the effect of one native unit
            // of rounding per edge component. Require strict convexity too.
            let mut winding = 0;
            for i in 0..4 {
                let (a, b, c) = (v[i], v[(i + 1) % 4], v[(i + 2) % 4]);
                let (x, y, u, w) = (
                    i128::from(b.x - a.x),
                    i128::from(b.y - a.y),
                    i128::from(c.x - b.x),
                    i128::from(c.y - b.y),
                );
                let turn = (x * w - y * u).signum();
                if turn == 0
                    || (i > 0 && turn != winding)
                    || (x * u + y * w).abs() > x.abs() + y.abs() + u.abs() + w.abs() + 2
                {
                    return false;
                }
                winding = turn;
            }
            return true;
        }
        // Native coordinates can exceed exact f64 products. Validate the simple
        // boundary in integer space, including folds and nonadjacent touches.
        for (i, (a, b)) in edges(v).enumerate() {
            let c = v[(i + 2) % v.len()];
            if a == b
                || (turn(a, b, c) == 0
                    && (i128::from(b.x - a.x) * i128::from(c.x - b.x)
                        + i128::from(b.y - a.y) * i128::from(c.y - b.y))
                        <= 0)
            {
                return false;
            }
            for (j, (c, d)) in edges(v).enumerate().skip(i + 2) {
                if i == 0 && j + 1 == v.len() {
                    continue;
                }
                if touching(a, b, c, d) {
                    return false;
                }
            }
        }
        true
    }
}
impl Pcb {
    // Per pass, each eligible land on a foil can generate at most four
    // links, one band and four arms. Include suppressed annuli and count
    // component pads conservatively (library geometry is external to Pcb).
    pub fn validate_hatch_work(&self) -> Result<(), &'static str> {
        let mut work = 0usize;
        let mut grid_work = 0u64;
        for z in self
            .board
            .pours
            .polygons
            .iter()
            .filter(|z| !z.shelved && z.links_enabled())
        {
            let Zone::Pour(net) = z.zone else { continue };
            let bounds = |axis: fn(&Point) -> i64| {
                let lo = z.outline.iter().map(axis).min().unwrap_or(0);
                let hi = z.outline.iter().map(axis).max().unwrap_or(0);
                lo..=hi
            };
            let x = bounds(|p| p.x);
            let y = bounds(|p| p.y);
            let inside = |p: Point| x.contains(&p.x) && y.contains(&p.y);
            let pads = self.pads.iter().filter(|p| p.net_id == Some(net)).count();
            let free = self
                .board
                .primitives
                .iter()
                .filter(|p| {
                    p.net_id == Some(net)
                        && matches!(
                            p.kind,
                            crate::primitive::Kind::Pad | crate::primitive::Kind::Via
                        )
                })
                .count();
            let vias = self
                .vias
                .iter()
                .filter(|v| {
                    v.net_id == net
                        && self.board.expand(v.layer_mask) & z.bit() != 0
                        && inside(v.position)
                })
                .count();
            let count = pads + free + vias;
            work = work.saturating_add(count);
            // Bound repeated scans of the retained pattern for witnesses.
            let span = |r: std::ops::RangeInclusive<i64>| {
                r.end().abs_diff(*r.start()) / (z.pattern.grid_size.max(1) as u64) + 1
            };
            let cells = match z.pattern.hatch {
                _ if z.pattern.track_width >= z.pattern.grid_size && z.pattern.min_length == 0 => 1,
                Hatch::Horizontal => span(y),
                Hatch::Vertical => span(x),
                _ => span(x).saturating_mul(span(y)),
            };
            grid_work = grid_work.saturating_add(cells.saturating_mul(count as u64));
            if work > 4096 {
                return Err(
                    "Automatic hatch links exceed 4096 same-net land/polygon pairs. Reduce the area or disable links",
                );
            }
            if grid_work > 4_194_304 {
                return Err(
                    "Automatic hatch links exceed the grid budget. Increase Grid Size or disable links",
                );
            }
        }
        Ok(())
    }

    pub fn valid_fixed_copper(&self) -> bool {
        let settings = self.board.drops.settings;
        if settings
            .round_percent
            .into_iter()
            .chain(settings.smd_percent)
            .any(|n| !(1..=1000).contains(&n))
            || !self.board.drops.owners.iter().all(|(id, o)| {
                let f = &o.shape;
                if *id != f.id
                    || (o.imported.is_none() && f.vertices.len() != 5)
                    || f.vertices.is_empty()
                    || !self.board.fixed_copper.contains(f)
                    || !self.board.drops.owns(f)
                {
                    return false;
                }
                let a = o
                    .imported
                    .as_ref()
                    .map_or(f.vertices[0], |attachment| attachment.anchor);
                let matches = |t: &Track| Some(t.net_id) == f.net_id && t.layer == f.layer;
                if let Some(v) = &o.imported
                    && (v.routes.len() != 1 + usize::from(v.continuation.is_some())
                        || v.routes[0].id != o.track
                        || v.routes.get(1).map(|r| r.id) != v.continuation
                        || !v
                            .routes
                            .iter()
                            .all(|snapshot| self.tracks.iter().any(|t| snapshot.same_copper(t))))
                {
                    return false;
                }
                if let Some(id) = o.imported.as_ref().and_then(|v| v.continuation)
                    && (id == o.track || !self.tracks.iter().any(|t| t.id == id && matches(t)))
                {
                    return false;
                }
                self.tracks.iter().any(|t| {
                    t.id == o.track
                        && Some(t.net_id) == f.net_id
                        && t.layer == f.layer
                        && (o.imported.is_some()
                            || t.vertices.first() == Some(&a)
                            || t.vertices.last() == Some(&a))
                }) && if let Some(pad) = &o.pad {
                    self.pads.iter().any(|p| {
                        p.id == o.land
                            && p.net_id == f.net_id
                            && p.component_id == pad.component
                            && p.footprint_pad_id == pad.source
                    }) && pad.center == a
                        && pad.layers & f.bit() != 0
                } else {
                    self.vias.iter().any(|v| {
                        v.id == o.land
                            && Some(v.net_id) == f.net_id
                            && v.position == a
                            && self.board.expand(v.layer_mask) & f.bit() != 0
                    }) || self.board.primitives.iter().any(|p| {
                        p.land()
                            && p.id == o.land
                            && p.net_id == f.net_id
                            && p.points.first() == Some(&a)
                            && self.board.expand(p.layers()) & f.bit() != 0
                    })
                }
            })
        {
            return false;
        }
        if self.board.fixed_copper.is_empty() {
            return true;
        }
        let mut ids = std::collections::HashSet::new();
        self.board.fixed_copper.iter().all(|c| {
            !c.id.is_nil()
                && ids.insert(c.id)
                && c.net_id
                    .is_none_or(|id| self.nets.iter().any(|n| n.id == id))
                && c.valid_geometry()
        })
    }
}

fn turn(a: Point, b: Point, c: Point) -> i128 {
    i128::from(b.x - a.x) * i128::from(c.y - a.y) - i128::from(b.y - a.y) * i128::from(c.x - a.x)
}

fn touching(a: Point, b: Point, c: Point, d: Point) -> bool {
    let overlaps = |x: i64, y: i64, u: i64, v: i64| x.min(y) <= u.max(v) && u.min(v) <= x.max(y);
    overlaps(a.x, b.x, c.x, d.x)
        && overlaps(a.y, b.y, c.y, d.y)
        && turn(a, b, c).signum() * turn(a, b, d).signum() <= 0
        && turn(c, d, a).signum() * turn(c, d, b).signum() <= 0
}

fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

// Called only for disjoint boundaries. A half-open ray counts vertices once.
fn surrounds(ring: &[Point], q: Point) -> bool {
    edges(ring)
        .filter(|&(a, b)| (a.y > q.y) != (b.y > q.y) && (turn(a, b, q) > 0) == (b.y > a.y))
        .count()
        % 2
        == 1
}
impl Board {
    /// A single exterior, strictly containing non-touching through profiles.
    /// Validate at native precision before accepting either a file or an edit.
    pub fn valid_profiles(&self) -> bool {
        if !crate::marks::valid_spans(&self.outline, &self.drawings.outline) {
            return false;
        }
        let mut rings: Vec<Vec<Point>> = Vec::new();
        for item in self.primitives.iter().filter(|o| o.cut()) {
            if self.outline.len() < 3
                || self.outline.iter().any(|p| {
                    p.x.unsigned_abs() > 40_000_000_000 || p.y.unsigned_abs() > 40_000_000_000
                })
                || !item.valid()
            {
                return false;
            }
            let ring = item.path();
            let meets = |other: &[Point]| {
                edges(&ring).any(|(a, b)| edges(other).any(|(c, d)| touching(a, b, c, d)))
            };
            if meets(&self.outline)
                || !surrounds(&self.outline, ring[0])
                || rings
                    .iter()
                    .any(|r| meets(r) || surrounds(r, ring[0]) || surrounds(&ring, r[0]))
            {
                return false;
            }
            rings.push(ring)
        }
        true
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drops {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub unresolved: std::collections::BTreeMap<Id, String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub via_settings: std::collections::BTreeMap<Id, std::collections::BTreeMap<String, String>>,
    pub settings: DropSettings,
    pub owners: std::collections::BTreeMap<Id, DropOwner>,
}
impl Drops {
    pub fn empty(&self) -> bool {
        self.unresolved.is_empty()
            && self.via_settings.is_empty()
            && self.owners.is_empty()
            && self.settings == DropSettings::default()
    }
    pub fn owns(&self, f: &FixedCopper) -> bool {
        f.kind == CopperKind::Teardrop && self.owners.get(&f.id).is_some_and(|o| o.shape == *f)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropAttachment {
    pub anchor: Point,
    pub continuation: Option<Id>,
    /// Clipped contours cannot be checked against a single endpoint.
    /// Keep the exact routes, independent of their lock state.
    pub routes: Vec<Track>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropOwner {
    /// KiCad keeps the clipped contour, which need not contain the pad center.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported: Option<DropAttachment>,
    pub track: Id,
    pub land: Id,
    pub pad: Option<DropPad>,
    pub shape: FixedCopper,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropSettings {
    pub vias: bool,
    pub through: bool,
    pub smd: bool,
    pub adjust: bool,
    pub round_percent: [u16; 2],
    pub smd_percent: [u16; 2],
}
impl Default for DropSettings {
    fn default() -> Self {
        Self {
            vias: true,
            through: true,
            smd: true,
            adjust: true,
            round_percent: [30, 70],
            smd_percent: [100, 200],
        }
    }
}

/// A component land references external footprint geometry. Keep the placed
/// geometry used at generation so PCB-only reads can check the host binding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropPad {
    #[serde(
        default,
        skip_serializing_if = "crate::schematic::PadFrame::is_default"
    )]
    pub frame: crate::schematic::PadFrame,
    pub component: Id,
    pub source: Id,
    pub center: Point,
    pub layers: u64,
    pub size: [i64; 2],
    pub drill: i64,
    pub shape: crate::PadShape,
    pub corner_radius: Option<i64>,
}
impl DropPad {
    pub fn capture(state: &crate::ProjectState, id: Id) -> Option<Self> {
        let p = state.pcb.pads.iter().find(|p| p.id == id)?;
        let c = state
            .pcb
            .components
            .iter()
            .find(|c| c.id == p.component_id)?;
        let pad = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)?
            .pads
            .iter()
            .find(|pad| pad.id == p.footprint_pad_id)?;
        let Point { x: dx, y: dy } = c.rotation.rotate(pad.position, c.bottom);
        let center = Point::new(c.position.x.checked_add(dx)?, c.position.y.checked_add(dy)?);
        let mask = pad.layer_mask & 3;
        let layers = state.pcb.board.expand(if c.bottom {
            (mask & 1) << 1 | (mask & 2) >> 1
        } else {
            mask
        });
        let size = if matches!(c.rotation.micro(), 90_000_000 | 270_000_000) {
            [pad.height, pad.width]
        } else {
            [pad.width, pad.height]
        };
        Some(Self {
            component: c.id,
            frame: pad.frame,
            source: pad.id,
            center,
            layers,
            size,
            drill: pad.drill,
            shape: pad.shape,
            corner_radius: pad.corner_radius,
        })
    }
}
impl crate::ProjectState {
    pub fn valid_drop_hosts(&self) -> bool {
        self.pcb.board.drops.owners.is_empty()
            || self.pcb.valid_fixed_copper()
                && self
                    .pcb
                    .board
                    .drops
                    .owners
                    .values()
                    .all(|o| o.pad == DropPad::capture(self, o.land))
    }
}

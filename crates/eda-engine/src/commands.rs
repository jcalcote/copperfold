pub mod attachments;
pub mod cells;
mod history;
mod membership;
pub mod rename;
use crate::undo::{HistoryAction, Origin};
use eda_model::units::parse_length;
use eda_model::{
    Component, Constraint, Id, Junction, Layer, NetLabel, Point, ProjectRevision, ProjectState,
    Track, Unit, Via, Wire,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchematicWiring {
    Move,
    Drag,
    AlternateBend,
    FreeDrag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionField {
    Parameter(Id),
    Designator,
    Value,
    Comment,
    Power,
}

/// Baseline directions reflect with the owner, while glyphs stay legible.
pub fn caption_rotation(local: Option<u16>, rotation: u16, mirrored: bool) -> u16 {
    local.map_or(0, |a| {
        (rotation % 360 + if mirrored { 540 - a % 360 } else { a % 360 }) % 360
    })
}

/// Store the text center in its owner's axes so moves and orientation changes
/// carry the caption without moving electrical hotspots.
pub fn set_text_position(
    state: &mut ProjectState,
    id: Id,
    field: CaptionField,
    position: Option<Point>,
) -> Result<bool, EngineError> {
    set_caption(state, id, field, position, None)
}

pub fn set_caption(
    state: &mut ProjectState,
    id: Id,
    field: CaptionField,
    position: Option<Point>,
    angle: Option<u16>,
) -> Result<bool, EngineError> {
    use crate::geometry::rotate;
    if angle.is_some_and(|a| !matches!(a, 0 | 90 | 180 | 270)) {
        return Err(EngineError::InvalidGeometry);
    }
    let (origin, inverse, mirrored, slot, baseline) = match field {
        CaptionField::Comment => {
            return Err(EngineError::InvalidParameters(
                "Comments follow their component automatically".into(),
            ));
        }
        CaptionField::Power => {
            let l = state
                .schematic
                .labels
                .iter_mut()
                .find(|l| l.id == id)
                .ok_or(EngineError::UnknownId)?;
            let port = l.power.as_mut().ok_or(EngineError::InvalidGeometry)?;
            (
                l.position,
                port.rotation,
                port.mirrored,
                &mut port.caption_offset,
                &mut port.caption_rotation,
            )
        }
        CaptionField::Designator | CaptionField::Value | CaptionField::Parameter(_) => {
            let c = state
                .schematic
                .components
                .iter_mut()
                .find(|c| c.id == id)
                .ok_or(EngineError::UnknownId)?;
            if c.part_options.locked {
                return Err(EngineError::LibraryImport(
                    "Unlock component before editing captions".into(),
                ));
            }
            let opts = &mut c.part_options;
            let sym = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            let styled = crate::parameters::fields(sym, opts)
                .find(|f| crate::parameters::role(f) == field)
                .cloned();
            if let Some(mut f) = styled {
                let before = f.clone();
                if let Some(p) = position {
                    let x =
                        p.x.checked_sub(c.position.x)
                            .ok_or(EngineError::InvalidGeometry)?;
                    let y =
                        p.y.checked_sub(c.position.y)
                            .ok_or(EngineError::InvalidGeometry)?;
                    if x.unsigned_abs() > i32::MAX as u64 || y.unsigned_abs() > i32::MAX as u64 {
                        return Err(EngineError::InvalidGeometry);
                    }
                    f.offset = crate::parameters::inverse(Point::new(x, y), c.rotation, c.mirrored);
                    if let Some(a) = angle {
                        f.rotation = caption_rotation(
                            Some((360 + a - c.rotation % 360) % 360),
                            0,
                            c.mirrored,
                        );
                    }
                    f.automatic = false;
                    f.auto_orientation = None;
                } else {
                    f.automatic = true;
                    f.auto_orientation = Some((c.rotation, c.mirrored));
                }
                if before == f {
                    return Ok(false);
                }
                crate::parameters::project_position(opts, &f, position.is_some());
                opts.fields.retain(|v| v.id != f.id);
                opts.fields.push(f);
                return Ok(true);
            }
            if matches!(field, CaptionField::Parameter(_)) {
                return Err(EngineError::UnknownId);
            }
            let (slot, baseline) = if field == CaptionField::Designator {
                (&mut opts.designator_offset, &mut opts.designator_rotation)
            } else {
                (&mut opts.value_offset, &mut opts.value_rotation)
            };
            (
                c.position,
                (360 - c.rotation % 360) % 360,
                c.mirrored,
                slot,
                baseline,
            )
        }
    };
    let offset = if let Some(p) = position {
        let delta = |a: i64, b: i64| {
            a.checked_sub(b)
                .filter(|v| *v != i64::MIN)
                .ok_or(EngineError::InvalidGeometry)
        };
        let point = Point::new(delta(p.x, origin.x)?, delta(p.y, origin.y)?);
        Some(rotate(rotate(point, inverse, false), 0, mirrored))
    } else {
        None
    };
    let local = position.map(|_| match (angle, *baseline) {
        (None, Some(a)) => a,
        _ => caption_rotation(Some((angle.unwrap_or(0) + inverse) % 360), 0, mirrored),
    });
    let changed = *slot != offset || *baseline != local;
    *baseline = local;
    *slot = offset;
    Ok(changed)
}

fn nested_option_id<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<Id>>, D::Error> {
    Option::<Id>::deserialize(deserializer).map(Some)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coordinate {
    pub x: String,
    pub y: String,
    pub unit: Unit,
}

impl Coordinate {
    pub fn to_native(&self) -> Result<Point, EngineError> {
        Ok(Point {
            x: parse_length(&self.x, self.unit).map_err(|_| EngineError::InvalidGeometry)?,
            y: parse_length(&self.y, self.unit).map_err(|_| EngineError::InvalidGeometry)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteVia {
    pub diameter: String,
    pub drill: String,
    pub unit: Unit,
}
impl RouteVia {
    fn nanometres(&self) -> (Option<i64>, Option<i64>) {
        use eda_model::dimension::entered_nm;
        (
            entered_nm(&self.diameter, self.unit),
            entered_nm(&self.drill, self.unit),
        )
    }
    pub fn dimensions(&self) -> Result<(i64, i64), EngineError> {
        let parse = |v| {
            eda_model::dimension::parse_size(v, self.unit).map_err(|_| EngineError::InvalidGeometry)
        };
        Ok((parse(&self.diameter)?, parse(&self.drill)?))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteLeg {
    /// Optional override in the route's width_unit, starting at the first vertex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    /// Via leaving this layer. Old callers inherit the applied preferred rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<RouteVia>,
    pub layer: Layer,
    pub vertices: Vec<Coordinate>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopRemoval {
    #[default]
    Off,
    Tracks,
    WithVias,
}

pub mod interactive;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operation", content = "args", rename_all = "snake_case")]
pub enum Command {
    Connections {
        edit: crate::connections::Edit,
    },
    InteractiveDrag {
        edit: Box<Command>,
        options: interactive::Drag,
    },
    Teardrops {
        ids: Option<Vec<Id>>,
        remove: bool,
        settings: eda_model::pcb::DropSettings,
    },
    ReviseRouting {
        ids: Vec<Id>,
        vias: bool,
        effort: Option<u8>,
    },
    RouteStep {
        step: Box<interactive::Step>,
    },
    Hierarchy {
        edit: Box<crate::hierarchy::Edit>,
    },
    PlaceSheetInstance {
        parent: Id,
        child: Id,
        name: String,
        position: Coordinate,
    },
    AddFormattedChildSheet {
        parent: Id,
        name: String,
        position: Coordinate,
        page: Box<eda_model::schematic::SheetDefaults>,
    },
    AddChildSheet {
        parent: Id,
        name: String,
        position: Coordinate,
    },
    SetSheetGeometry {
        object: Id,
        position: Coordinate,
        size: Option<Coordinate>,
    },
    RefactorToSheet {
        source: Id,
        target: Id,
        objects: Vec<Id>,
        position: Coordinate,
    },
    TransferToSheet {
        child: Id,
        objects: Vec<Id>,
    },
    PlaceSheetTerminal {
        #[serde(default)]
        facing: Option<eda_model::schematic::PortFacing>,
        owner: Id,
        position: Coordinate,
        name: String,
        io: eda_model::schematic::PortDirection,
    },
    EditSheetTerminal {
        #[serde(default)]
        facing: Option<eda_model::schematic::PortFacing>,
        terminal: Id,
        name: String,
        io: eda_model::schematic::PortDirection,
    },
    SynchronizeChannelEntries {
        source: Id,
        target: Id,
    },
    SynchronizeSheetTerminals {
        source: Id,
        target: Id,
    },
    #[serde(skip)]
    RestoreOutputJob {
        job: Box<eda_model::OutputJob>,
    },
    RestoreBoard {
        board: Box<eda_model::Pcb>,
    },
    RestoreSchematic {
        schematic: Box<eda_model::Schematic>,
    },
    SetPadProbeAccess {
        pad_id: Id,
        enabled: bool,
    },
    SetTestpoint {
        object_id: Id,
        stage: crate::testpoints::Stage,
        bottom: bool,
        assigned: bool,
    },
    ManageTestpoints {
        net_ids: Vec<Id>,
        stage: crate::testpoints::Stage,
        bottom: bool,
        assign: bool,
    },
    ArrangeComponents {
        arrangement: crate::alignment::Arrangement,
    },
    SetProbeStyle {
        stage: crate::testpoints::Stage,
        style: crate::probe_rules::Style,
    },
    SetProbeUsage {
        stage: crate::testpoints::Stage,
        net_id: Option<Id>,
        count: Option<u16>,
    },
    ResetViaTenting {
        via_ids: Vec<Id>,
        bottom: bool,
    },
    SetViaTenting {
        via_ids: Vec<Id>,
        top: Option<bool>,
        bottom: Option<bool>,
    },
    SetPadFaces {
        pad_id: Id,
        faces: eda_model::pcb::PadFaces,
        paste_expansion: Option<i64>,
    },
    SetPadExpansions {
        pad_id: Id,
        mask_expansion: Option<i64>,
        paste_expansion: Option<i64>,
    },
    SetDesignatorStroke {
        component_ids: Vec<Id>,
        width: String,
        unit: Unit,
    },
    SetDesignatorStyle {
        component_id: Id,
        style: Option<eda_model::pcb::DesignatorStyle>,
    },
    SetViaDimensions {
        via_id: Id,
        diameter: String,
        drill: String,
        unit: Unit,
    },
    DragFreePad {
        id: Id,
        position: Point,
    },
    MoveCopperText {
        ids: Vec<Id>,
        delta: Point,
    },
    ReviewCopperText {
        object_id: Id,
        disposition: eda_model::captions::Disposition,
    },
    TextParameters {
        previous: eda_model::captions::Parameters,
        parameters: eda_model::captions::Parameters,
    },
    DrawingVisibility {
        layers: Vec<(Id, bool)>,
    },
    DrawingLayer {
        id: Option<Id>,
        value: Option<eda_model::footprint_view::Mechanical>,
        confirm: bool,
    },
    DrawStroke {
        items: Vec<eda_model::primitive::Primitive>,
        previous: Option<Id>,
    },
    ResolveDimensions {
        command: Box<Command>,
        delete: bool,
    },
    PlaceViaWithTenting {
        item: eda_model::primitive::Primitive,
    },
    EditPrimitive {
        object_id: Option<Id>,
        item: Option<eda_model::primitive::Primitive>,
    },
    SetFixedCopper {
        object_id: Option<Id>,
        kind: eda_model::pcb::CopperKind,
        layer: eda_model::Layer,
        vertices: Vec<Point>,
        net_id: Option<Id>,
        #[serde(default)]
        auto_net: bool,
        #[serde(default)]
        locked: bool,
    },
    RemoveFixedCopper {
        object_id: Id,
    },
    SetBoardGraphic {
        previous: Option<eda_model::pcb::BoardGraphic>,
        graphic: Option<eda_model::pcb::BoardGraphic>,
    },
    SetMountingHole {
        #[serde(default)]
        mask_open: Option<[bool; 2]>,
        hole_id: Option<Id>,
        position: Coordinate,
        diameter: String,
        unit: Unit,
    },
    RemoveMountingHole {
        hole_id: Id,
    },
    CreateVariant {
        name: String,
        description: String,
        copy_from: Option<Id>,
    },
    EditVariant {
        variant_id: Id,
        name: String,
        description: String,
    },
    DeleteVariant {
        variant_id: Id,
    },
    EditVariantGroup {
        edit: Box<crate::variants::GroupEdit>,
    },
    VaryComponents {
        variant_id: Id,
        component_ids: Vec<Id>,
        change: crate::variants::VariationEdit,
    },
    SetVariantPaste {
        variant_id: Id,
        enabled: bool,
    },
    SetOutputVariant {
        variant_id: Option<Id>,
    },
    SetFabricationOutput {
        output: eda_model::project::FabricationOutput,
        enabled: bool,
    },
    AddJobOutput {
        output: eda_model::project::AssemblyOutput,
    },
    SetAssemblyOutput {
        output: eda_model::project::AssemblyOutput,
        enabled: bool,
    },
    MoveJunction {
        junction_id: Id,
        position: Coordinate,
    },
    DeleteJunction {
        junction_id: Id,
    },
    SetDrcWaiver {
        #[serde(default)]
        author: String,
        key: String,
        reason: String,
        enabled: bool,
    },
    NumberSheets {
        edit: Box<crate::numbering::Edit>,
    },
    SetProjectOptions {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        references: Option<crate::cross_references::Settings>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        automatic: Option<bool>,
        #[serde(default)]
        buses: Option<eda_model::project::BusOptions>,
        #[serde(default)]
        net_colors: Option<crate::appearance::NetColorOptions>,
        parameters: Option<Vec<eda_model::parameters::Parameter>>,
        modes: std::collections::BTreeMap<String, crate::reporting::ReportMode>,
    },
    SetProjectParameters {
        parameters: Vec<eda_model::parameters::Parameter>,
    },
    SetErcMode {
        rule_id: String,
        mode: crate::reporting::ReportMode,
    },
    PlaceWithCaptions {
        #[serde(default)]
        jumper: bool,
        #[serde(default)]
        pin_assignments: std::collections::BTreeMap<String, eda_model::schematic::PinAssignment>,
        placement: Box<Command>,
        #[serde(default)]
        schematic_only: bool,
        #[serde(default)]
        exclude_from_sim: bool,
        #[serde(default)]
        exclude_from_bom: bool,
        #[serde(default)]
        exclude_from_pos_files: bool,
        #[serde(default)]
        dnp: bool,
        #[serde(default)]
        symbol_mode: crate::generic::SymbolMode,
        #[serde(default)]
        parameters: Vec<eda_model::schematic::SymbolField>,
        hide_designator: bool,
        hide_value: bool,
        #[serde(default)]
        hide_comment: bool,
        comment: Option<String>,
    },
    ReviewAnnotation {
        review: Box<crate::annotation::Review>,
    },
    AnnotateSchematic {
        #[serde(default)]
        numbering: crate::annotation::Numbering,
        #[serde(default)]
        sheet_id: Option<Id>,
        reset_duplicates: bool,
    },
    SetWireWidth {
        wire_id: Id,
        width_um: Option<u16>,
    },
    SetLabelStyle {
        label_id: Id,
        style: eda_model::schematic::LabelStyle,
    },
    MoveStyledLabel {
        label_id: Id,
        position: Coordinate,
        style: eda_model::schematic::LabelStyle,
    },
    PlaceStyledLabel {
        sheet_id: Id,
        position: Coordinate,
        name: String,
        style: eda_model::schematic::LabelStyle,
    },
    CutWire {
        span: crate::wire_edit::Span,
        center: Point,
        length: Option<i64>,
    },
    BreakWire {
        wire_id: Id,
        segment_index: usize,
        position: Coordinate,
        half_gap_native: i64,
    },
    MoveBoardEdge {
        edge_index: usize,
        position: Coordinate,
    },
    CopperTools {
        spec: crate::pours::Action,
    },
    SignalTools {
        spec: crate::signals::Action,
    },
    BoardTools {
        spec: crate::placement::Action,
    },
    ApplyLayoutBatch {
        review: Option<Box<crate::planning::batch::Reviewed>>,
    },
    ApplyRouteBatch {
        review: Option<Box<crate::planning::batch::Reviewed>>,
    },
    ApplyGuidedRoutes {
        spec: crate::planning::guided::Request,
    },
    ApplyRouteTrial {
        spec: crate::planning::Proposal,
    },
    SetRoutingPlan {
        spec: eda_model::planning::Plan,
    },
    SetRoutingPolicy {
        policy: eda_model::routing::Policy,
    },
    PublishStack {
        stack: Vec<eda_model::stack::StackLayer>,
        details: eda_model::stack::StackDetails,
    },
    SetStack {
        stack: Vec<eda_model::stack::StackLayer>,
    },
    RepourPolygons {
        selected: Option<Id>,
    },
    SetPolygons {
        polygons: Vec<eda_model::pcb::Polygon>,
    },
    SetLocationMark {
        slot: u8,
        position: Point,
    },
    SetBoardOutline {
        vertices: Vec<Coordinate>,
    },
    MoveBoard {
        offset: Coordinate,
    },
    SetViaDrills {
        via_ids: Vec<Id>,
        drill: String,
        unit: Unit,
    },
    UnrouteRoom {
        room_name: String,
        include_crossing: bool,
        #[serde(default)]
        include_locked: bool,
    },
    UnrouteComponent {
        component_id: Id,
        #[serde(default)]
        include_locked: bool,
    },
    UnrouteConnection {
        #[serde(default)]
        include_locked: Option<bool>,
        object_id: Id,
        position: Coordinate,
        layer: Layer,
    },
    SetCopperLocked {
        object_ids: Vec<Id>,
        enabled: bool,
    },
    SetPreserveLoops {
        net_id: Id,
        enabled: bool,
    },
    CleanNets {
        #[serde(default)]
        net_id: Option<Id>,
    },
    UnrouteAll {
        #[serde(default)]
        include_locked: bool,
    },
    UnrouteNet {
        net_id: Id,
        #[serde(default)]
        include_locked: Option<bool>,
    },
    DeleteRoutedCopper {
        object_ids: Vec<Id>,
    },
    EditCells {
        document_id: Id,
        edits: Vec<cells::Edit>,
    },
    SetTrackWidths {
        track_ids: Vec<Id>,
        width: String,
        unit: Unit,
    },
    SetComponentValues {
        component_ids: Vec<Id>,
        value: String,
    },
    AcquireResistor {
        part: Box<eda_model::schematic::CatalogPart>,
    },
    SetStepModel {
        footprint: Id,
        model: Option<eda_model::schematic::StepModel>,
    },
    FreeBody {
        id: Id,
        value: Option<Box<eda_model::mechanical::FreeBody>>,
    },
    ComponentClearance {
        rules: Vec<eda_model::mechanical::Clearance>,
    },
    MechanicalRules {
        thickness_um: u32,
        height_um: u32,
        clearance_um: u32,
    },
    DeleteCustomParts {
        symbols: Vec<Id>,
    },
    SaveCustomPart {
        part: Box<crate::library::LibraryPart>,
        previous: Option<String>,
    },
    UpdateFromLibraries {
        #[serde(default)]
        function_approvals: std::collections::BTreeMap<Id, String>,
        plan: Box<crate::component_library::updates::Plan>,
    },
    UseRevision {
        entry: Box<crate::component_library::Entry>,
        target: crate::generic::Target,
    },
    SetActiveBom {
        settings: Box<eda_model::bom::Settings>,
    },
    EditSolutions {
        design_id: Id,
        edit: Box<crate::active_bom::Edit>,
    },
    GenerateFootprints {
        tables: Vec<String>,
    },
    PutGeneric {
        spec: Box<crate::generic::Spec>,
        target: crate::generic::Target,
    },
    ImportLibraryPart {
        part: Box<crate::library::LibraryPart>,
    },
    PutSimulationSymbol {
        symbol: Box<eda_model::Symbol>,
        placement: Option<Box<Command>>,
    },
    ReplaceVirtual {
        component_id: Id,
        footprint_id: Id,
        pads: Vec<String>,
    },
    PlaceLibrarySnapshot {
        definition: Box<crate::free_symbols::Definition>,
        placement: Box<Command>,
    },
    AddComponent {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_part: Option<Id>,
        #[serde(default)]
        package_id: Option<Id>,
        #[serde(default)]
        mirrored: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cut_wire: Option<Id>,
        #[serde(default)]
        footprint_id: Option<Id>,
        sheet_id: Id,
        symbol_id: Id,
        position: Coordinate,
        rotation: u16,
        designator: String,
        value: String,
    },
    UpdateLibraryUnits {
        family_id: Id,
        units: Vec<eda_model::Symbol>,
    },
    SetSchematicAppearance {
        edits: Vec<crate::appearance::Edit>,
    },
    EditParameter {
        component_id: Id,
        field: Box<eda_model::schematic::SymbolField>,
        reset: bool,
    },
    SetSchematicCaptions {
        placements: Vec<(Id, CaptionField, Coordinate, u16)>,
    },
    SetSchematicTextPositions {
        positions: Vec<(Id, CaptionField, Coordinate)>,
    },
    SetSchematicTextPosition {
        object_id: Id,
        field: CaptionField,
        position: Option<Coordinate>,
    },
    SetSymbolMode {
        component_id: Id,
        mode: crate::generic::SymbolMode,
    },
    SetPartOptions {
        component_id: Id,
        options: eda_model::schematic::PartOptions,
    },
    PackComponents {
        sheet_id: Option<Id>,
        strict_matching: bool,
    },
    InteractiveGateSwap {
        first: Id,
        second: Id,
    },
    StageBoardGateSwap {
        first: Id,
        second: Id,
    },
    ResolveBoardGateSwap {
        board_component_id: Id,
        back_annotate: bool,
    },
    SwapPackageUnits {
        first: Id,
        second: Id,
    },
    SetGraphicalMode {
        component_ids: Vec<Id>,
        style: u16,
    },
    SetPlacementMode {
        symbol_id: Id,
    },
    SetComponentUnit {
        component_id: Id,
        symbol_id: Id,
    },
    SetComponent {
        component_id: Id,
        designator: Option<String>,
        value: Option<String>,
        #[serde(
            default,
            deserialize_with = "nested_option_id",
            skip_serializing_if = "Option::is_none"
        )]
        footprint_id: Option<Option<Id>>,
    },
    OrientSchematicSelection {
        object_ids: Vec<Id>,
        transform: crate::schematic_selection::OrientedTransform,
        keep_connections: bool,
    },
    RepositionSchematicSelection {
        object_ids: Vec<Id>,
        transform: crate::schematic_selection::Transform,
        keep_connections: bool,
    },
    SmartPaste {
        set: Box<crate::schematic_selection::PasteSet>,
        sheet_id: Id,
        transform: crate::schematic_selection::Transform,
    },
    PasteSchematicSelection {
        block: Box<crate::schematic_selection::Block>,
        sheet_id: Id,
        transform: crate::schematic_selection::Transform,
        reset_designators: bool,
    },
    TransformSchematicComponent {
        component_id: Id,
        position: Coordinate,
        rotation: u16,
        mirrored: bool,
        wiring: SchematicWiring,
        snap_grid_native: i64,
    },
    MoveSchematicComponent {
        component_id: Id,
        position: Coordinate,
        rotation: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        snap_grid_native: Option<i64>,
    },
    SetSheetDrawing {
        sheet_id: Id,
        notes: Vec<eda_model::schematic::SymbolText>,
        graphics: Vec<eda_model::schematic::SheetGraphic>,
    },
    SetSchematicPage {
        sheet_id: Id,
        width_native: i64,
        height_native: i64,
        page: eda_model::schematic::PageStyle,
    },
    SetSchematicGrid {
        sheet_id: Id,
        snap_grid_native: i64,
        visible_grid: bool,
    },
    DeleteSchematicSelection {
        object_ids: Vec<Id>,
    },
    DeleteSchematicComponent {
        component_id: Id,
    },
    PlaceSignalHarness {
        sheet_id: Id,
        vertices: Vec<Coordinate>,
        harness: crate::bus::Harness,
        width_um: u32,
        color: Option<[u8; 3]>,
    },
    SetDirective {
        directive: eda_model::directives::Directive,
    },
    SetCompileMasks {
        masks: Vec<eda_model::schematic::CompileMask>,
    },
    SetSchematicBus {
        #[serde(default)]
        split: bool,
        sheet_id: Id,
        bus_id: Option<Id>,
        entry: bool,
        width_um: u32,
        color: Option<[u8; 3]>,
        vertices: Vec<Coordinate>,
    },
    PlaceInterfaceWire {
        sheet_id: Id,
        vertices: Vec<Coordinate>,
        split: bool,
    },
    PlaceBranchedWire {
        sheet_id: Id,
        vertices: Vec<Coordinate>,
    },
    PlaceWire {
        sheet_id: Id,
        vertices: Vec<Coordinate>,
    },
    SetWireVertices {
        wire_id: Id,
        vertices: Vec<Coordinate>,
    },
    MoveSchematicWireSegment {
        wire_id: Id,
        segment_index: usize,
        target: Coordinate,
    },
    DeleteWireSegments {
        segments: Vec<crate::wire_edit::Span>,
    },
    DeleteSchematicWire {
        wire_id: Id,
    },
    PlaceJunction {
        sheet_id: Id,
        position: Coordinate,
    },
    PlacePowerPort {
        #[serde(default)]
        mirrored: bool,
        #[serde(default)]
        hide_name: bool,
        sheet_id: Id,
        position: Coordinate,
        style: eda_model::schematic::PowerStyle,
        name: Option<String>,
        #[serde(default)]
        rotation: u16,
    },
    SetPowerPort {
        locked: Option<bool>,
        color: Option<[u8; 3]>,
        fields: Option<Vec<eda_model::schematic::SymbolField>>,
        mirrored: Option<bool>,
        hide_name: Option<bool>,
        label_id: Id,
        position: Option<Coordinate>,
        style: Option<eda_model::schematic::PowerStyle>,
        name: Option<String>,
        rotation: Option<u16>,
    },
    PlaceNetLabel {
        sheet_id: Id,
        position: Coordinate,
        name: String,
    },
    SetNetLabel {
        label_id: Id,
        name: Option<String>,
        position: Option<Coordinate>,
    },
    DeleteNetLabel {
        label_id: Id,
    },
    ReplaceRequirements {
        rows: Vec<Constraint>,
    },
    RemoveConstraint {
        constraint_id: Id,
    },
    SetConstraint {
        scope_kind: String,
        scope_id: Id,
        rule_id: String,
        value: String,
        unit: Unit,
    },
    SetDocumentation {
        book: serde_json::Value,
    },
    ForOutputJob {
        job_id: Id,
        operation: Box<Command>,
    },
    EditOutputs {
        edit: crate::outputs::Edit,
    },
    SetOutputJob {
        gerber_layers: Vec<String>,
        drill_enabled: bool,
        drc_enabled: bool,
    },
    DragPcbComponent {
        component_id: Id,
        position: Coordinate,
    },
    MovePcbComponent {
        component_id: Id,
        position: Coordinate,
        rotation: eda_model::Angle,
        bottom: bool,
    },
    GlossTracks,
    UnwindRoutes {
        picks: Vec<crate::unwind::Pick>,
        both_directions: bool,
    },
    EditRoutes {
        track_ids: Vec<Id>,
        action: crate::RouteAction,
        #[serde(default)]
        segment_index: Option<usize>,
        #[serde(default)]
        radius_um: Option<u32>,
    },
    DeformRouteCorner {
        track_id: Id,
        vertex_index: usize,
        offset: Coordinate,
    },
    DragRouteJunction {
        #[serde(default)]
        push_obstacles: bool,
        #[serde(default)]
        push_vias: bool,
        track_id: Id,
        origin: Coordinate,
        position: Coordinate,
    },
    DragVia {
        #[serde(default)]
        push_obstacles: bool,
        #[serde(default)]
        push_vias: bool,
        via_id: Id,
        position: Coordinate,
    },
    SlideTrackSegment {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hug_at: Option<Coordinate>,
        #[serde(default)]
        push_first: bool,
        #[serde(default)]
        zero_miter: bool,
        #[serde(default)]
        push_obstacles: bool,
        #[serde(default)]
        push_vias: bool,
        track_id: Id,
        segment_index: usize,
        offset: Coordinate,
    },
    CommitRoute {
        #[serde(default)]
        walkaround: bool,
        #[serde(default)]
        loop_removal: LoopRemoval,
        #[serde(default)]
        radius_um: Option<u32>,
        #[serde(default)]
        auto_neck: bool,
        #[serde(default)]
        remove_antennas: bool,
        #[serde(default)]
        push_obstacles: bool,
        #[serde(default)]
        push_vias: bool,
        net_id: Id,
        layer: eda_model::Layer,
        width: String,
        width_unit: Unit,
        vertices: Vec<Coordinate>,
    },
    CommitRouteWithVias {
        #[serde(default)]
        walkaround: bool,
        #[serde(default)]
        loop_removal: LoopRemoval,
        #[serde(default)]
        radius_um: Option<u32>,
        #[serde(default)]
        auto_neck: bool,
        #[serde(default)]
        remove_antennas: bool,
        #[serde(default)]
        push_obstacles: bool,
        #[serde(default)]
        push_vias: bool,
        net_id: Id,
        width: String,
        width_unit: Unit,
        legs: Vec<RouteLeg>,
    },
    SetComponentLinks {
        changes: Vec<(Id, Option<Id>)>,
    },
    ApplyEco {
        proposal: crate::eco::EcoProposal,
        enabled_row_ids: Vec<Id>,
    },
    Undo {
        transaction_id: Id,
    },
    Redo {
        transaction_id: Id,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandResult {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teardrop_report: Vec<String>,
    pub transaction_id: Option<Id>,
    pub previous_revision: ProjectRevision,
    pub new_revision: ProjectRevision,
    pub changed_object_ids: Vec<Id>,
    pub changed_document_ids: Vec<Id>,
    pub pending_eco_row_ids: Vec<Id>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum EngineError {
    #[error("Reassign or remove polygons and fixed copper on the deleted net first")]
    PolygonNet,
    #[error("{0}")]
    Hierarchy(String),
    #[error("Select only tracks and vias to remove routed copper")]
    InvalidCopperSelection,
    #[error("{0}")]
    InvalidVariant(String),
    #[error("{0}")]
    InvalidParameters(String),
    #[error("library import: {0}")]
    LibraryImport(String),
    #[error("{0}")]
    Output(String),
    #[error("{0}")]
    Signal(String),
    #[error("{0}")]
    RouteEdit(String),
    #[error("stale project revision")]
    StaleRevision { actual: ProjectRevision },
    #[error("unknown object or document ID")]
    UnknownId,
    #[error("Archived document is incompatible with the current project: {0}")]
    IncompatibleHistory(String),
    #[error("invalid geometry or unit")]
    InvalidGeometry,
    #[error("{0}")]
    WireEdit(&'static str),
    #[error("Cannot insert component: {0}")]
    WireInsertion(&'static str),
    #[error("schematic drag would change net connectivity")]
    ConnectivityChanged,
    #[error("Schematic drag would connect to {pin}")]
    SchematicPinConflict { pin: String, position: Point },
    #[error("Slide blocked: {0}")]
    SlideBlocked(&'static str),
    #[error("Slide blocked: {reason}")]
    SlideObstruction {
        reason: &'static str,
        object_id: Id,
        position: Point,
    },
    #[error("Component drag blocked: {0}")]
    ComponentDragBlocked(&'static str),
    #[error("invalid rotation")]
    InvalidRotation,
    #[error("Snippet: {0}")]
    Snippet(String),
    #[error("missing required library object")]
    MissingLibraryObject,
    #[error("undo requires the current tip transaction")]
    WrongUndoTip,
    #[error("redo requires the current redo-tip transaction")]
    WrongRedoTip,
    #[error("ECO proposal inputs changed")]
    StaleEco,
    #[error(
        "Review the pending board gate swap in Design → Update Schematics before executing a forward ECO"
    )]
    PendingGateSwap,
}

impl EngineError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Snippet(_) => "Snippet",
            Self::Hierarchy(_) => "Hierarchy",
            Self::InvalidVariant(_) => "InvalidVariant",
            Self::InvalidParameters(_) => "InvalidParameters",
            Self::RouteEdit(_) => "RouteEdit",
            Self::Output(_) => "OutputJob",
            Self::Signal(_) => "Signal",
            Self::LibraryImport(_) => "LibraryImport",
            Self::StaleRevision { .. } => "StaleRevision",
            Self::InvalidCopperSelection => "InvalidCopperSelection",
            Self::UnknownId => "UnknownId",
            Self::IncompatibleHistory(_) => "IncompatibleHistory",
            Self::InvalidGeometry => "InvalidGeometry",
            Self::WireEdit(_) => "WireEdit",
            Self::WireInsertion(_) => "WireInsertion",
            Self::ConnectivityChanged | Self::SchematicPinConflict { .. } => "ConnectivityChanged",
            Self::InvalidRotation => "InvalidRotation",
            Self::MissingLibraryObject => "MissingLibraryObject",
            Self::ComponentDragBlocked(_) => "ComponentDragBlocked",
            Self::SlideBlocked(_) | Self::SlideObstruction { .. } => "SlideBlocked",
            Self::WrongUndoTip => "WrongUndoTip",
            Self::WrongRedoTip => "WrongRedoTip",
            Self::StaleEco => "StaleEco",
            Self::PendingGateSwap => "PendingGateSwap",
            Self::PolygonNet => "PolygonNet",
        }
    }
}

struct HistoryItem {
    pending_plots: Option<membership::DraftPlots>,
    drag: Option<(crate::schematic_selection::Translation, Vec<Id>)>,
    action: HistoryAction,
    state: history::Snapshot,
    changed_document_ids: Vec<Id>,
}

pub struct PreparedDiscard {
    state: ProjectState,
    revision: ProjectRevision,
    ids: Vec<Id>,
}

pub struct Engine {
    saves: eda_format::project_io::SessionSaves,
    drafts: [bool; 2],
    pending: std::collections::BTreeMap<Id, bool>,
    pending_plots: membership::DraftPlots,
    saved: ProjectState,
    dirty: std::collections::BTreeSet<Id>,
    state: ProjectState,
    revision: ProjectRevision,
    undo: Vec<HistoryItem>,
    redo: Vec<HistoryItem>,
}

impl Engine {
    pub fn new(state: ProjectState) -> Self {
        Self {
            saves: Default::default(),
            drafts: [false; 2],
            pending: Default::default(),
            pending_plots: Default::default(),
            saved: state.clone(),
            dirty: Default::default(),
            state,
            revision: ProjectRevision::new_session(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// Run exactly the owner's ECO transaction on an isolated snapshot, including
    /// lock, pair, stack and rule checks that run after applying the selected rows.
    pub fn check_eco(
        &self,
        proposal: &crate::eco::EcoProposal,
        enabled: &[Id],
    ) -> Result<(), EngineError> {
        let mut trial = Self::new(self.state.clone());
        trial.revision = self.revision;
        trial.drafts = self.drafts;
        trial.execute(
            self.revision,
            Command::ApplyEco {
                proposal: proposal.clone(),
                enabled_row_ids: enabled.to_vec(),
            },
        )?;
        Ok(())
    }

    pub fn guard_requirements(&mut self, drafts: [bool; 2]) {
        if self.drafts != drafts {
            self.drafts = drafts;
            self.revision = self.revision.next();
        }
    }
    pub fn eco_warning(&self) -> Option<&'static str> {
        match self.drafts {
            [true, true] => {
                Some("Unsaved source and PCB constraints. Save or discard both, then review again.")
            }
            [true, false] => {
                Some("Unsaved source constraints. Save or discard, then review again.")
            }
            [false, true] => Some("Unsaved PCB rules. Apply or discard, then review again."),
            _ => None,
        }
    }
    pub fn migrate_requirements(
        &mut self,
        path: &std::path::Path,
        expected: ProjectRevision,
    ) -> Result<(), String> {
        if self.revision != expected
            || !self.dirty.is_empty()
            || self.eco_warning().is_some()
            || self.state.manifest.managed() != Some(false)
        {
            return Err("Start with a clean, current Rules project".into());
        }
        let saved = eda_format::project_io::load_project(path).map_err(|e| e.to_string())?;
        // Manifest sections are written in key order, while the session
        // keeps insertion order for newly authored rows and documents.
        let mut expected_saved = self.saved.clone();
        expected_saved.manifest = eda_format::manifest::parse_project(
            &eda_format::manifest::write_project(&self.saved.manifest)
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if saved != expected_saved {
            return Err("Project files changed. Reload before migration.".into());
        }
        crate::requirements::compatible(&self.state)?;
        let mut next = self.state.clone();
        next.manifest.set_workflow(true);
        next.manifest.revision = next
            .manifest
            .revision
            .checked_add(1)
            .ok_or("Project revision exhausted")?;
        eda_format::project_io::save_one(path, &next, next.manifest.id)
            .map_err(|e| e.to_string())?;
        self.reload_checkout(next);
        Ok(())
    }
    pub fn revision(&self) -> ProjectRevision {
        self.revision
    }
    pub fn saved_snapshot(&self) -> &ProjectState {
        &self.saved
    }
    pub fn snapshot(&self) -> &ProjectState {
        &self.state
    }

    pub fn dirty_documents(&self) -> &std::collections::BTreeSet<Id> {
        &self.dirty
    }

    /// A sheet creation or identity-preserving transfer couples the affected
    /// native files until saved. Ordinary edits still save independently.
    pub fn related_documents(&self, ids: &[Id]) -> Vec<Id> {
        let mut group = crate::hierarchy::save_group(&self.saved, &self.state, ids);
        if self.pending_job()
            && group.iter().any(|id| {
                *id == self.state.output_job.id
                    || *id == self.state.manifest.id
                    || self.pending.contains_key(id)
            })
        {
            group.extend([
                self.state.output_job.id,
                self.state.manifest.id,
                self.state.pcb.id,
            ]);
            group.sort();
            group.dedup();
        }
        let mut membership = vec![self.state.manifest.id];
        for (a, b) in [(&self.state, &self.saved), (&self.saved, &self.state)] {
            membership.extend(
                a.drawings
                    .keys()
                    .filter(|k| !b.drawings.contains_key(k))
                    .copied(),
            );
        }
        if membership.len() > 1 {
            if self.state.output_job != self.saved.output_job {
                membership.push(self.state.output_job.id);
            }
            if group.iter().any(|id| membership.contains(id)) {
                group.extend(membership.into_iter().filter(|id| {
                    self.state.drawings.contains_key(id)
                        || *id == self.state.manifest.id
                        || *id == self.state.output_job.id
                }));
                group.sort();
                group.dedup();
            }
        }
        group
    }

    /// Expand a review to every dirty file required for publication or
    /// restoration. Only pull in placements that cannot survive the library
    /// boundary independently.
    pub fn save_dependencies(&self, ids: &[Id]) -> Vec<Id> {
        let mut selected = ids.to_vec();
        let pair = [self.state.symbols.id, self.state.footprints.id];
        let root = self.state.manifest.id;
        loop {
            let before = selected.clone();
            let mut group = self.related_documents(&selected);
            // Acquired multipart symbols depend on the manifest's recorded
            // library source, even when no new footprint was needed.
            if self.state.manifest.extensions.get("extension.free_source")
                != self.saved.manifest.extensions.get("extension.free_source")
                && (group.contains(&root) || group.contains(&self.state.symbols.id))
            {
                group.extend([root, self.state.symbols.id]);
            }
            if !self.pending.is_empty()
                && group
                    .iter()
                    .any(|id| *id == root || self.pending.contains_key(id))
            {
                group.push(root);
                group.extend(self.pending.keys().copied());
            }
            if pair
                .iter()
                .any(|id| self.dirty.contains(id) && !self.pending.contains_key(id))
            {
                if group.iter().any(|id| pair.contains(id)) {
                    group.extend(pair);
                    for &id in &self.dirty {
                        if !group.contains(&id)
                            && !self.pending.contains_key(&id)
                            && self.library_dependency(id)
                        {
                            group.push(id);
                        }
                    }
                } else if group.iter().any(|&id| self.library_dependency(id)) {
                    group.extend(pair);
                }
            }
            group.retain(|id| self.dirty.contains(id));
            group.sort();
            group.dedup();
            if before == group {
                return group;
            }
            selected = group;
        }
    }

    fn library_dependency(&self, id: Id) -> bool {
        if id != self.state.pcb.id && !is_schematic_file(&self.state, id) {
            return false;
        }
        for (source, base) in [(&self.state, &self.saved), (&self.saved, &self.state)] {
            let mut next = base.clone();
            copy_documents(source, &mut next, &[id]);
            if self.check_terminals(&next, &[id], false).is_err()
                || next.schematic.components.iter().any(|c| {
                    !next.symbols.symbols.iter().any(|s| s.id == c.symbol_id)
                        || c.footprint_id.is_some_and(|id| {
                            !next.footprints.footprints.iter().any(|f| f.id == id)
                        })
                })
                || next.pcb.components.iter().any(|c| {
                    !next
                        .footprints
                        .footprints
                        .iter()
                        .any(|f| f.id == c.footprint_id)
                })
            {
                return true;
            }
        }
        false
    }

    fn published_ids(&self, ids: &[Id]) -> Vec<Id> {
        let mut saved_ids = ids.to_vec();
        if ids.contains(&self.state.manifest.id) {
            saved_ids.extend(
                self.saved
                    .schematic
                    .sheets
                    .iter()
                    .filter_map(|s| s.file.map(|f| f.0))
                    .filter(|id| !is_schematic_file(&self.state, *id)),
            );
        }
        if ids.contains(&self.state.manifest.id) {
            saved_ids.extend(
                self.saved
                    .drawings
                    .keys()
                    .filter(|id| !self.state.drawings.contains_key(id))
                    .copied(),
            );
        }
        saved_ids
    }

    /// The live design can be valid even when the requested subset would
    /// publish references to models that exist only in the session.
    pub fn validate_library_save(&self, ids: &[Id]) -> Result<(), String> {
        if ids.is_empty()
            || ![self.state.symbols.id, self.state.footprints.id]
                .iter()
                .any(|id| self.dirty.contains(id))
        {
            return Ok(());
        }
        let ids = self.published_ids(ids);
        let mut next = self.saved.clone();
        copy_documents(&self.state, &mut next, &ids);
        eda_format::project_io::validate_project(&next).map_err(|e| {
            if let Some(component) = next
                .schematic
                .components
                .iter()
                .find(|c| !next.symbols.symbols.iter().any(|s| s.id == c.symbol_id))
            {
                return format!(
                    "Use Save All to save {} with its new symbol definition and project settings.",
                    component.designator
                );
            }
            format!("Save All to keep the design and linked libraries together. {e}")
        })?;
        self.check_terminals(&next, &ids, false)
    }

    // Stable IDs alone are insufficient. A pin or pad may have been
    // edited after the last instance was removed in just one generation.
    fn check_terminals(
        &self,
        next: &ProjectState,
        ids: &[Id],
        discard: bool,
    ) -> Result<(), String> {
        use crate::library::authoring::custom;
        use std::collections::HashSet;
        let mut symbols = HashSet::new();
        let mut footprints = HashSet::new();
        for state in [&self.state, &self.saved] {
            for sym in state.symbols.symbols.iter().filter(|s| custom(s)) {
                if !next
                    .symbols
                    .symbols
                    .iter()
                    .any(|s| s.id == sym.id && s.pins == sym.pins)
                {
                    symbols.insert(sym.id);
                }
                let fp = sym.import.as_ref().unwrap().footprint_id;
                if state
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == fp)
                    .map(|f| &f.pads)
                    != next
                        .footprints
                        .footprints
                        .iter()
                        .find(|f| f.id == fp)
                        .map(|f| &f.pads)
                {
                    footprints.insert(fp);
                }
            }
        }
        // A new alternate can reference a footprint already in the project.
        // Keep the binding with its placement even when both IDs still resolve.
        let bindings = |state: &ProjectState| {
            let mut pairs = HashSet::new();
            for sym in &state.symbols.symbols {
                if let Some(origin) = &sym.import {
                    pairs.insert((sym.id, origin.footprint_id));
                    pairs.extend(
                        origin
                            .alternate_footprint_ids
                            .iter()
                            .map(|&fp| (sym.id, fp)),
                    );
                }
            }
            pairs
        };
        let mut removed_bindings = bindings(&self.state);
        removed_bindings.extend(bindings(&self.saved));
        for pair in bindings(next) {
            removed_bindings.remove(&pair);
        }
        if symbols.is_empty() && footprints.is_empty() && removed_bindings.is_empty() {
            return Ok(());
        }
        // Check only instances sourced from the generation opposite the model.
        let opposite = |file, library| ids.contains(&file) != ids.contains(&library);
        let mismatch = next.schematic.components.iter().any(|c| {
            let Some(sheet) = next.schematic.sheets.iter().find(|x| x.id == c.sheet_id) else {
                return true;
            };
            let file = next.schematic.file_id(sheet);
            (opposite(file, next.symbols.id)
                && (symbols.contains(&c.symbol_id)
                    || c.footprint_id
                        .is_some_and(|fp| removed_bindings.contains(&(c.symbol_id, fp)))))
                || (opposite(file, next.footprints.id)
                    && c.footprint_id.is_some_and(|f| footprints.contains(&f)))
        }) || (opposite(next.pcb.id, next.footprints.id)
            && next
                .pcb
                .components
                .iter()
                .any(|c| footprints.contains(&c.footprint_id)));
        if mismatch {
            let action = if discard { "discard" } else { "save" };
            return Err(format!(
                "Cannot {action} separately after terminal changes. Use Save All or Undo."
            ));
        }
        Ok(())
    }

    pub fn swap_save_review(
        &mut self,
        review: Option<std::collections::BTreeMap<std::path::PathBuf, String>>,
    ) -> Option<std::collections::BTreeMap<std::path::PathBuf, String>> {
        self.saves.swap_review(review)
    }

    /// Publish from the live owner. Only the saved snapshot adopts an
    /// earlier file's revision. Undo and optimistic edits use the live stamps.
    pub fn publish_documents(
        &mut self,
        manifest: &std::path::Path,
        ids: &[Id],
        single: bool,
        resume: bool,
    ) -> Result<(), eda_format::FormatError> {
        crate::numbering::check_group(&self.saved, &self.state, ids)
            .map_err(eda_format::FormatError::Invalid)?;
        // A documentation edit (including a legacy job migration) can create
        // named members without going through the new-document dialog. Only
        // the linked manifest save may authorize those first publications.
        let mut new = Vec::new();
        if !resume && ids.contains(&self.state.manifest.id) {
            for doc in &self.state.manifest.documents {
                if ids.contains(&doc.id)
                    && !self
                        .saved
                        .manifest
                        .documents
                        .iter()
                        .any(|old| old.id == doc.id)
                {
                    new.push(doc.id);
                }
            }
        }
        let restored = if new.is_empty() {
            self.saves
                .publish(manifest, &self.state, ids, single, resume)?
        } else {
            self.saves
                .publish_additions(manifest, &self.state, ids, &new)?
        };
        self.mark_saved(ids);
        self.apply_saved_revisions(&restored);
        Ok(())
    }

    fn apply_saved_revisions(&mut self, restored: &std::collections::HashMap<Id, u64>) {
        let saved = &mut self.saved;
        if let Some(&revision) = restored.get(&saved.pcb.id) {
            saved.pcb.revision = revision;
        }
        if let Some(&revision) = restored.get(&saved.schematic.id) {
            saved.schematic.revision = revision;
        }
        for sheet in &mut saved.schematic.sheets {
            if let Some((id, stamp)) = &mut sheet.file
                && let Some(&revision) = restored.get(id)
            {
                *stamp = revision;
            }
        }
    }

    pub fn mark_saved(&mut self, ids: &[Id]) {
        let saved_ids = self.published_ids(ids);
        copy_documents(&self.state, &mut self.saved, &saved_ids);
        self.dirty.retain(|id| !ids.contains(id));
    }

    /// Validate the entire proposed discard together, including cross-document references.
    pub fn prepare_discard(&self, ids: &[Id]) -> Result<PreparedDiscard, String> {
        crate::numbering::check_group(&self.saved, &self.state, ids)?;
        let mut next = self.state.clone();
        let mut ids = ids.to_vec();
        if ids.contains(&self.state.manifest.id) {
            ids.extend(
                self.saved
                    .drawings
                    .keys()
                    .filter(|id| !self.state.drawings.contains_key(id))
                    .copied(),
            );
        }
        copy_documents(&self.saved, &mut next, &ids);
        eda_format::project_io::validate_project(&next).map_err(|e| e.to_string())?;
        self.check_terminals(&next, &ids, true)?;
        Ok(PreparedDiscard {
            state: next,
            revision: self.revision,
            ids,
        })
    }

    pub fn commit_discard(&mut self, prepared: PreparedDiscard) -> Result<(), EngineError> {
        self.commit_discard_as(prepared, Origin::Unspecified)
    }
    pub fn commit_discard_as(
        &mut self,
        prepared: PreparedDiscard,
        origin: Origin,
    ) -> Result<(), EngineError> {
        if self.revision != prepared.revision {
            return Err(EngineError::StaleRevision {
                actual: self.revision,
            });
        }
        let PreparedDiscard {
            state: mut next,
            ids,
            ..
        } = prepared;
        check_job_revisions(&self.state, &ids)?;
        advance_document_revisions(&self.state, &mut next, &ids);
        self.redo.clear();
        let pending_plots = self.record_plot_edits(&next);
        self.undo.push(HistoryItem {
            pending_plots,
            drag: None,
            action: HistoryAction {
                transaction_id: Id::new_v4(),
                label: "Discard document edits".into(),
                origin,
            },
            state: history::Snapshot::capture(&mut self.state, next, &self.undo),
            changed_document_ids: ids.clone(),
        });
        self.dirty.retain(|id| !ids.contains(id));
        self.revision = self.revision.next();
        Ok(())
    }

    fn update_dirty(&mut self, changed: &[Id]) {
        // Revision numbers are concurrency stamps. Undoing back to saved contents is clean.
        macro_rules! compare {
            ($field:ident) => {
                if changed.contains(&self.state.$field.id)
                    && !self.pending.contains_key(&self.state.$field.id)
                {
                    // Keep the disk snapshot intact for tagged release and
                    // checkout checks. Normalize only during the comparison.
                    let current = &mut self.state.$field;
                    let stamp =
                        std::mem::replace(&mut current.revision, self.saved.$field.revision);
                    let unchanged = self.saved.$field == *current;
                    current.revision = stamp;
                    if unchanged {
                        self.dirty.remove(&self.state.$field.id);
                    } else {
                        self.dirty.insert(self.state.$field.id);
                    }
                }
            };
        }
        compare!(manifest);
        for &id in changed {
            if let Some(d) = self.state.drawings.get(&id) {
                if self
                    .saved
                    .drawings
                    .get(&id)
                    .is_some_and(|s| s.content == d.content)
                {
                    self.dirty.remove(&id);
                } else {
                    self.dirty.insert(id);
                }
            }
        }
        for &id in changed {
            if !is_schematic_file(&self.state, id) && !is_schematic_file(&self.saved, id) {
                if !self.state.manifest.documents.iter().any(|d| d.id == id)
                    && id != self.state.manifest.id
                {
                    self.dirty.remove(&id);
                }
                continue;
            }
            let current = self.state.schematic.document(id);
            let mut saved = self.saved.schematic.document(id);
            if let (Some(current), Some(saved)) = (&current, &mut saved) {
                saved.revision = current.revision;
                for s in &mut saved.sheets {
                    if let Some(f) = &mut s.file {
                        f.1 = current.revision;
                    }
                }
            }
            if saved == current {
                self.dirty.remove(&id);
            } else if current.is_some() {
                self.dirty.insert(id);
            } else {
                self.dirty.remove(&id);
            }
        }
        compare!(pcb);
        compare!(symbols);
        compare!(footprints);
        compare!(output_job);
        for &id in changed {
            if let Some(j) = self.state.other_jobs.get(&id) {
                if self.saved.other_jobs.get(&id).is_some_and(|saved| {
                    let mut copy = saved.clone();
                    copy.revision = j.revision;
                    &copy == j
                }) {
                    self.dirty.remove(&id);
                } else {
                    self.dirty.insert(id);
                }
            }
        }
        if let Some(b) = &self.state.active_bom
            && changed.contains(&b.id)
        {
            if self
                .saved
                .active_bom
                .as_ref()
                .is_some_and(|s| s.id == b.id && s.settings == b.settings)
            {
                self.dirty.remove(&b.id);
            } else {
                self.dirty.insert(b.id);
            }
        }
    }

    pub fn history_actions(&self) -> [Option<&HistoryAction>; 2] {
        [
            self.undo.last().map(|h| &h.action),
            self.redo.last().map(|h| &h.action),
        ]
    }
    pub fn undo_tip(&self) -> Option<Id> {
        self.undo.last().map(|item| item.action.transaction_id)
    }

    pub fn redo_tip(&self) -> Option<Id> {
        self.redo.last().map(|item| item.action.transaction_id)
    }

    pub fn execute(
        &mut self,
        expected: ProjectRevision,
        command: Command,
    ) -> Result<CommandResult, EngineError> {
        self.execute_as(expected, command, Origin::Unspecified)
    }
    pub fn execute_as(
        &mut self,
        expected: ProjectRevision,
        command: Command,
        origin: Origin,
    ) -> Result<CommandResult, EngineError> {
        self.execute_with_options(expected, command, origin, true)
    }
    pub fn execute_with_options(
        &mut self,
        expected: ProjectRevision,
        command: Command,
        origin: Origin,
        optimize_wires: bool,
    ) -> Result<CommandResult, EngineError> {
        if expected != self.revision {
            return Err(EngineError::StaleRevision {
                actual: self.revision,
            });
        }
        let (command, dimension_choice) = match command {
            Command::ResolveDimensions { command, delete }
                if !matches!(
                    *command,
                    Command::ResolveDimensions { .. } | Command::Undo { .. } | Command::Redo { .. }
                ) =>
            {
                (*command, Some(delete))
            }
            other => (other, None),
        };
        if let Command::SetRoutingPolicy { policy } = &command {
            for prior in [&self.saved.pcb.board.routing, &self.state.pcb.board.routing] {
                for set in prior.sets.iter().filter(|g| g.force) {
                    if policy.group(Some(set.id)).is_none()
                        || prior
                            .rules
                            .iter()
                            .filter(|r| r.set == Some(set.id))
                            .any(|old| {
                                !policy
                                    .rules
                                    .iter()
                                    .any(|r| r.set == old.set && r.id == old.id)
                            })
                    {
                        return Err(EngineError::Signal(format!(
                            "Clear Force Batch Check for {} and save the PCB before removing or replacing its members.",
                            set.name
                        )));
                    }
                }
            }
        }
        if matches!(command, Command::ApplyEco { .. })
            && let Some(msg) = self.eco_warning()
        {
            return Err(EngineError::Signal(msg.into()));
        }
        if let Command::ApplyEco { ref proposal, .. } = command
            && proposal.project_revision != self.revision
        {
            return Err(EngineError::StaleEco);
        }
        let before = self.revision;
        let history = match command {
            Command::Undo { transaction_id } => Some((
                &mut self.undo,
                &mut self.redo,
                transaction_id,
                EngineError::WrongUndoTip,
            )),
            Command::Redo { transaction_id } => Some((
                &mut self.redo,
                &mut self.undo,
                transaction_id,
                EngineError::WrongRedoTip,
            )),
            _ => None,
        };
        if let Some((from, to, id, error)) = history {
            if from.last().map(|item| item.action.transaction_id) != Some(id) {
                return Err(error);
            }
            check_job_revisions(&self.state, &from.last().unwrap().changed_document_ids)?;
            let mut item = from.pop().expect("checked history tip");
            let mut next = item.state.restore();
            advance_document_revisions(&self.state, &mut next, &item.changed_document_ids);
            item.state = history::Snapshot::capture(&mut self.state, next, to);
            if self.pending.contains_key(&self.state.pcb.id)
                && let Some(snapshot) = &mut item.pending_plots
            {
                std::mem::swap(&mut self.pending_plots, snapshot);
            }
            let changed_document_ids = item.changed_document_ids.clone();
            to.push(item);
            self.update_dirty(&changed_document_ids);
            self.revision = self.revision.next();
            return Ok(CommandResult {
                teardrop_report: Vec::new(),
                transaction_id: Some(Id::new_v4()),
                previous_revision: before,
                new_revision: self.revision,
                changed_object_ids: Vec::new(),
                changed_document_ids,
                pending_eco_row_ids: Vec::new(),
            });
        }
        command.require_documents(&self.state.manifest)?;
        let mut next = self.state.clone();
        let direct_copper = matches!(
            &command,
            Command::DrawStroke { .. }
                | Command::PlaceViaWithTenting { .. }
                | Command::EditPrimitive { item: Some(_), .. }
        );
        let automatic_plots = matches!(
            command,
            Command::SetStack { .. } | Command::PublishStack { .. }
        );
        let label = command.history_label();
        // A rigid translation changes absolute coordinates without editing
        // the generated routing. Keep trial membership for later reroutes.
        let preserve_generated = matches!(
            &command,
            Command::MoveBoard { .. }
                | Command::ApplyRouteTrial { .. }
                | Command::ApplyGuidedRoutes { .. }
                | Command::ApplyLayoutBatch { .. }
                | Command::ApplyRouteBatch { .. }
        );
        // Only an explicit, revision-checked Un-Route choice can remove locks.
        let remove_locked = matches!(
            &command,
            Command::UnrouteAll {
                include_locked: true
            } | Command::UnrouteRoom {
                include_locked: true,
                ..
            } | Command::UnrouteComponent {
                include_locked: true,
                ..
            } | Command::UnrouteConnection {
                include_locked: Some(true),
                ..
            } | Command::UnrouteNet {
                include_locked: Some(true),
                ..
            }
        );
        let converting = match &command {
            Command::SetPowerPort { label_id, .. }
                if self
                    .state
                    .schematic
                    .labels
                    .iter()
                    .any(|l| l.id == *label_id && l.power.is_none()) =>
            {
                Some(*label_id)
            }
            _ => None,
        };
        let translation = match &command {
            Command::RepositionSchematicSelection {
                object_ids,
                transform,
                keep_connections: true,
            } => crate::schematic_selection::Translation::new(object_ids, *transform),
            _ => None,
        };
        // A generated bridge has no distinguishable provenance after a new
        // edit. At the immediate inverse we can recover the exact old paths,
        // including wire IDs, without guessing which vertices were authored.
        let inverse = self.undo.last().and_then(|tip| {
            let (prior, changed) = tip.drag.as_ref()?;
            translation
                .as_ref()?
                .reverses(prior)
                .then_some((&tip.state.schematic, changed))
        });
        let split_bus = matches!(
            &command,
            Command::SetSchematicBus {
                split: true,
                entry: false,
                bus_id: None,
                ..
            }
        );
        let prior_nodes = matches!(
            command,
            Command::PlaceBranchedWire { .. } | Command::PlaceInterfaceWire { split: true, .. }
        )
        .then(|| {
            crate::connectivity::schematic_junctions(&self.state)
                .into_iter()
                .collect()
        });
        // A directive-only edit cannot justify rewriting copper or wiring.
        let only_masks = match &command {
            Command::DeleteSchematicSelection { object_ids }
            | Command::OrientSchematicSelection { object_ids, .. }
            | Command::RepositionSchematicSelection { object_ids, .. } => {
                object_ids.iter().all(|id| {
                    self.state.schematic.sheets.iter().any(|p| {
                        p.masks.iter().any(|m| m.id == *id)
                            || p.directives.iter().any(|d| d.id == *id)
                    })
                })
            }
            _ => false,
        };
        let cleanup = !only_masks
            && matches!(
                &command,
                Command::OrientSchematicSelection { .. }
                    | Command::RepositionSchematicSelection { .. }
                    | Command::TransformSchematicComponent { .. }
                    | Command::MoveSchematicComponent { .. }
                    | Command::MoveJunction { .. }
                    | Command::MoveSchematicWireSegment { .. }
                    | Command::DeleteSchematicSelection { .. }
                    | Command::DeleteSchematicComponent { .. }
                    | Command::DeleteWireSegments { .. }
                    | Command::DeleteSchematicWire { .. }
                    | Command::DeleteJunction { .. }
                    | Command::SetSchematicBus { .. }
                    | Command::PlaceInterfaceWire { .. }
                    | Command::PlaceBranchedWire { .. }
                    | Command::PlaceWire { .. }
                    | Command::SetWireVertices { .. }
            );
        let mut teardrop_report = vec![];
        let (mut objects, mut documents, pending_eco_row_ids) =
            if let Some((original, changed)) = inverse {
                next.schematic.clone_from(original);
                (changed.clone(), vec![next.schematic.id], Vec::new())
            } else if let Command::UpdateFromLibraries {
                plan,
                function_approvals,
            } = command
            {
                crate::component_library::updates::apply(
                    &mut next,
                    expected,
                    &plan,
                    &function_approvals,
                )
                .map_err(|e| EngineError::LibraryImport(format!("{e:#}")))?
            } else {
                apply_reporting(
                    &mut next,
                    command,
                    optimize_wires,
                    true,
                    &mut teardrop_report,
                )?
            };
        next.pcb
            .validate_hatch_work()
            .map_err(|msg| EngineError::Signal(msg.into()))?;
        if documents.contains(&next.schematic.id) {
            crate::directives::sync_labels(&mut next.schematic);
            for old in self
                .state
                .schematic
                .labels
                .iter()
                .filter(|l| l.power_locked())
            {
                if !next.schematic.sheets.iter().any(|s| s.id == old.sheet_id) {
                    continue;
                }
                let current = next.schematic.labels.iter().find(|l| l.id == old.id);
                if current != Some(old) {
                    let mut unlocked = old.clone();
                    if let Some(a) = unlocked.power.as_mut().and_then(|p| p.custom.as_mut()) {
                        a.locked = false;
                    }
                    if current != Some(&unlocked) {
                        return Err(EngineError::Signal("Unlock the power port first".into()));
                    }
                }
            }
        }
        if documents.contains(&next.schematic.id)
            && self
                .state
                .schematic
                .components
                .iter()
                .any(|c| c.part_options.lock_value)
        {
            let locked = self
                .state
                .schematic
                .components
                .iter()
                .filter(|c| c.part_options.lock_value)
                .map(|c| (c.id, &c.value))
                .collect::<std::collections::HashMap<_, _>>();
            if next
                .schematic
                .components
                .iter()
                .any(|c| locked.get(&c.id).is_some_and(|v| **v != c.value))
            {
                return Err(EngineError::LibraryImport(
                    "Unlock Comment before changing its value".into(),
                ));
            }
        }
        if documents.contains(&next.pcb.id) || documents.contains(&next.footprints.id) {
            let before = objects.len();
            crate::teardrops::retire(&self.state, &mut next, &mut objects)?;
            if !next.pcb.board.land_policies.is_empty() {
                crate::land_policy::reconcile(&self.state, &mut next);
                if self.state.pcb.board.land_policies != next.pcb.board.land_policies
                    && !documents.contains(&next.pcb.id)
                {
                    documents.push(next.pcb.id);
                }
            }
            if objects.len() != before && !documents.contains(&next.pcb.id) {
                documents.push(next.pcb.id);
            }
        }
        if converting.is_some()
            && crate::connectivity::membership(&self.state)
                != crate::connectivity::membership(&next)
        {
            return Err(EngineError::WireEdit(
                "Conversion would split or join networks. Resolve differing supply spellings before converting.",
            ));
        }
        if next.manifest.constraints != self.state.manifest.constraints {
            crate::requirements::validate_source(&next).map_err(EngineError::Signal)?;
        }
        if let Some(m) = next
            .pcb
            .board
            .pours
            .imported_rules
            .as_mut()
            .and_then(|r| r.minima.as_mut())
            && !m.residuals.is_empty()
        {
            let before = &self.state.pcb;
            let mut preserve = std::collections::HashSet::new();
            // Match by object identity. An unrelated deletion or reorder must
            // not change the measured positions of surviving objects.
            let tracks: std::collections::HashMap<_, _> =
                before.tracks.iter().map(|t| (t.id, &t.vertices)).collect();
            for t in &next.pcb.tracks {
                if tracks.get(&t.id).copied() == Some(&t.vertices) {
                    preserve.insert(t.id);
                }
            }
            let vias: std::collections::HashMap<_, _> =
                before.vias.iter().map(|v| (v.id, v.position)).collect();
            for via in &next.pcb.vias {
                if vias.get(&via.id) == Some(&via.position) {
                    preserve.insert(via.id);
                }
            }
            let mut same = std::collections::HashSet::new();
            let parts: std::collections::HashMap<_, _> =
                before.components.iter().map(|c| (c.id, c)).collect();
            for b in &next.pcb.components {
                if let Some(a) = parts.get(&b.id)
                    && a.position == b.position
                    && a.rotation == b.rotation
                    && a.bottom == b.bottom
                    && a.footprint_id == b.footprint_id
                {
                    same.insert(a.id);
                }
            }
            preserve.extend(
                next.pcb
                    .pads
                    .iter()
                    .filter(|p| same.contains(&p.component_id))
                    .map(|p| p.id),
            );
            m.residuals.retain(|id, _| preserve.contains(id));
        }
        // Drop obsolete source precision after a native edit, so restoring
        // the old grid size later cannot resurrect stale scalar metadata.
        if next.pcb.tracks != self.state.pcb.tracks {
            for t in &mut next.pcb.tracks {
                t.width_nm = eda_model::dimension::retained_nm(t.width, t.width_nm);
            }
        }
        if next.pcb.vias != self.state.pcb.vias {
            for v in &mut next.pcb.vias {
                v.diameter_nm = eda_model::dimension::retained_nm(v.diameter, v.diameter_nm);
                v.drill_nm = eda_model::dimension::retained_nm(v.drill, v.drill_nm);
            }
        }
        if next.pcb.board.primitives != self.state.pcb.board.primitives {
            for o in &mut next.pcb.board.primitives {
                o.width_nm = eda_model::dimension::retained_nm(o.width, o.width_nm);
                o.drill_nm = eda_model::dimension::retained_nm(o.drill, o.drill_nm);
            }
        }
        if next.pcb.applied_constraints != self.state.pcb.applied_constraints
            || next.pcb.nets != self.state.pcb.nets
            || next.pcb.board.routing != self.state.pcb.board.routing
            || (next.manifest.managed().is_some() || !next.pcb.board.routing.empty())
                && (next.pcb.tracks != self.state.pcb.tracks
                    || next.pcb.vias != self.state.pcb.vias
                    || next.pcb.board.stack != self.state.pcb.board.stack
                    || next.pcb.board.primitives != self.state.pcb.board.primitives
                    || next.pcb.pads != self.state.pcb.pads)
        {
            crate::requirements::board(&next).map_err(EngineError::Signal)?;
        }
        if next.pcb.board.routing.active.is_some()
            || !next.pcb.board.routing.rules.is_empty()
            || crate::checks::physical::has_source_bounds(&next.pcb)
        {
            crate::checks::physical::guard_sizes(&self.state, &next, direct_copper)?;
        }
        if documents.contains(&Id::nil()) {
            return Err(EngineError::Hierarchy(
                "Required project document is missing".into(),
            ));
        }
        if documents.contains(&next.pcb.id) {
            if next.pcb.components != self.state.pcb.components
                || next.footprints != self.state.footprints
            {
                crate::drawings::reconcile(&mut next);
            }
            if inverse.is_none() {
                crate::captions::reconcile(&self.state.pcb, &mut next.pcb, &mut objects);
            }
            let p = &mut next.pcb;
            if !preserve_generated && !p.board.routing.generated.is_empty() {
                p.board.routing.generated.retain(|id, _| {
                    p.tracks
                        .iter()
                        .any(|t| t.id == *id && self.state.pcb.tracks.contains(t))
                        || p.vias
                            .iter()
                            .any(|v| v.id == *id && self.state.pcb.vias.contains(v))
                });
            }
        }
        if !remove_locked && documents.contains(&next.pcb.id) {
            crate::copper_lock::check(&self.state.pcb, &next.pcb)?;
        }
        if optimize_wires && cleanup && inverse.is_none() {
            crate::wire_cleanup::normalize(&self.state, &mut next, &mut objects);
        }
        if cleanup && inverse.is_none() && (optimize_wires || split_bus) {
            crate::bus::cleanup(
                &self.state,
                &mut next,
                &mut objects,
                optimize_wires,
                split_bus,
            );
        }
        if let Some(previous) = prior_nodes {
            crate::wire_edit::split_new_branches(&mut next, &previous, &mut objects);
        }
        if documents.contains(&next.schematic.id) {
            for label in next
                .schematic
                .labels
                .iter()
                .filter(|l| crate::connectivity::scalar_label(&next, l))
            {
                if crate::connectivity::ambiguous_crossing(&next, label.sheet_id, label.position)
                    && !self.state.schematic.labels.iter().any(|old| {
                        old.id == label.id
                            && converting != Some(old.id)
                            && crate::connectivity::scalar_label(&self.state, old)
                            && old.position == label.position
                            && old.sheet_id == label.sheet_id
                            && crate::connectivity::ambiguous_crossing(
                                &self.state,
                                old.sheet_id,
                                old.position,
                            )
                    })
                {
                    return Err(EngineError::WireEdit(
                        "Ambiguous crossing. Use Place → Junction before attaching a label or move the label away from the crossing.",
                    ));
                }
            }
        }
        if documents.contains(&next.schematic.id) {
            for sheet in &next.schematic.sheets {
                eda_format::project_io::validate_interface_names(sheet, &next.manifest)
                    .map_err(|e| EngineError::Hierarchy(e.to_string()))?;
            }
        }
        eda_format::project_io::validate_pin_functions(&next)
            .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
        eda_format::project_io::validate_automatic(&next)
            .map_err(|e| EngineError::Hierarchy(e.to_string()))?;
        if documents.contains(&next.schematic.id) && !next.schematic.channel_budget_ok() {
            return Err(EngineError::Hierarchy(
                "Limit of 4096 additional compiled sheets exceeded".into(),
            ));
        }
        if documents.contains(&next.schematic.id) && next.schematic.package_crosses_channel() {
            return Err(EngineError::Hierarchy(
                "Place all parts of a repeated package on its source sheet".into(),
            ));
        }
        if documents.contains(&next.schematic.id) {
            crate::channels::check_references(Some(&self.state.schematic), &next.schematic)?;
            crate::appearance::prune_anchors(&mut next);
        }
        crate::kicad_project::edges::refresh(&self.state.pcb.board, &mut next.pcb.board)
            .map_err(|e| EngineError::Signal(e.to_string()))?;
        if next.pcb.board != self.state.pcb.board
            && !crate::board_shape::valid_cuts(&next.pcb.board)
        {
            return Err(EngineError::SlideBlocked(
                "Board cutouts must stay inside the outline and cannot touch each other",
            ));
        }
        if !next.pcb.id.is_nil() {
            crate::placement::guard(&self.state, &mut next)?;
            crate::dimensions::reconcile(&self.state, &mut next, dimension_choice, &mut objects)?;
            if !next.pcb.valid_patterns() {
                return Err(EngineError::SlideBlocked(
                    "This edit would break a tuning pattern. Edit the pattern or explode it to free primitives first.",
                ));
            }
            crate::signals::validate(&next.pcb, &next.pcb.board.signals)?;
            next.pcb
                .board
                .routing
                .validate(&next.pcb)
                .map_err(EngineError::SlideBlocked)?;
            if !next.pcb.valid_stack() {
                return Err(EngineError::SlideBlocked(
                    "Copper layer or via span is unavailable in this stack",
                ));
            }
            if !next.pcb.valid_primitives()
                || !next.pcb.board.pours.valid(&next.pcb.nets)
                || next.pcb.board.fixed_copper.iter().any(|item| {
                    item.net_id
                        .is_some_and(|n| !next.pcb.nets.iter().any(|net| net.id == n))
                })
            {
                return Err(EngineError::PolygonNet);
            }
        }
        if next == self.state {
            return Ok(CommandResult {
                teardrop_report,
                transaction_id: None,
                previous_revision: before,
                new_revision: before,
                changed_object_ids: Vec::new(),
                changed_document_ids: Vec::new(),
                pending_eco_row_ids,
            });
        }
        if documents.contains(&next.schematic.id)
            && (next
                .schematic
                .sheets
                .iter()
                .chain(&self.state.schematic.sheets)
                .any(|s| s.file.is_some()))
        {
            documents.retain(|id| *id != next.schematic.id);
            let files: std::collections::BTreeSet<_> = next
                .schematic
                .sheets
                .iter()
                .chain(&self.state.schematic.sheets)
                .map(|s| next.schematic.file_id(s))
                .collect();
            documents.extend(
                files
                    .into_iter()
                    .filter(|&id| self.state.schematic.document(id) != next.schematic.document(id)),
            );
        }
        check_job_revisions(&self.state, &documents)?;
        advance_document_revisions(&self.state, &mut next, &documents);
        let transaction_id = Id::new_v4();
        self.redo.clear();
        let pending_plots = if automatic_plots {
            None
        } else {
            self.record_plot_edits(&next)
        };
        self.undo.push(HistoryItem {
            pending_plots,
            drag: translation.map(|t| {
                (
                    t.after_cleanup(&self.state.schematic, &next.schematic),
                    objects.clone(),
                )
            }),
            action: HistoryAction {
                transaction_id,
                origin,
                label: label.into(),
            },
            state: history::Snapshot::capture(&mut self.state, next, &self.undo),
            changed_document_ids: documents.clone(),
        });
        self.update_dirty(&documents);
        self.revision = self.revision.next();
        Ok(CommandResult {
            teardrop_report,
            transaction_id: Some(transaction_id),
            previous_revision: before,
            new_revision: self.revision,
            changed_object_ids: objects,
            changed_document_ids: documents,
            pending_eco_row_ids,
        })
    }
}

fn is_schematic_file(s: &ProjectState, id: Id) -> bool {
    s.schematic.id == id
        || s.schematic
            .sheets
            .iter()
            .any(|p| p.file.is_some_and(|f| f.0 == id))
}

fn copy_documents(src: &ProjectState, dst: &mut ProjectState, ids: &[Id]) {
    macro_rules! copy {
        ($field:ident) => {
            if ids.contains(&src.$field.id) {
                dst.$field.clone_from(&src.$field);
            }
        };
    }
    copy!(manifest);
    if src.schematic.id != dst.schematic.id && ids.contains(&src.schematic.id) {
        dst.schematic.clone_from(&src.schematic);
    }
    for id in ids {
        if let Some(job) = src.other_jobs.get(id) {
            dst.other_jobs.insert(*id, job.clone());
        } else {
            dst.other_jobs.remove(id);
        }
        if let Some(file) = src.drawings.get(id) {
            dst.drawings.insert(*id, file.clone());
        } else {
            dst.drawings.remove(id);
        }
    }
    let docs: Vec<_> = ids
        .iter()
        .copied()
        .filter(|&id| is_schematic_file(src, id) || is_schematic_file(dst, id))
        .collect();
    for &id in &docs {
        dst.schematic.replace_document(id, None);
    }
    for id in docs {
        if let Some(doc) = src.schematic.document(id) {
            dst.schematic.replace_document(id, Some(doc));
        }
    }
    copy!(pcb);
    copy!(symbols);
    copy!(footprints);
    copy!(output_job);
    if src.active_bom.as_ref().is_some_and(|d| ids.contains(&d.id)) {
        dst.active_bom.clone_from(&src.active_bom);
    }
}

fn check_job_revisions(state: &ProjectState, changed: &[Id]) -> Result<(), EngineError> {
    if state
        .jobs()
        .any(|j| j.revision >= u64::MAX - 1 && changed.contains(&j.id))
    {
        return Err(EngineError::Output("Output job revision exhausted".into()));
    }
    Ok(())
}
// Project history restores document contents. Revision counters always advance
// from the current session state, including when restoring an older snapshot.
fn advance_document_revisions(previous: &ProjectState, next: &mut ProjectState, changed: &[Id]) {
    if let (Some(old), Some(b)) = (&previous.active_bom, &mut next.active_bom) {
        b.revision = old
            .revision
            .saturating_add(u64::from(changed.contains(&b.id)));
    }
    for (id, job) in &mut next.other_jobs {
        if let Some(was) = previous.other_jobs.get(id) {
            job.revision = was.revision.saturating_add(u64::from(changed.contains(id)));
        }
    }
    for (id, file) in &mut next.drawings {
        file.revision = previous
            .drawings
            .get(id)
            .map_or(file.revision, |v| v.revision)
            + u64::from(changed.contains(id));
    }
    for sheet in &mut next.schematic.sheets {
        if let Some((id, rev)) = &mut sheet.file {
            *rev = previous
                .schematic
                .sheets
                .iter()
                .find_map(|s| s.file.filter(|f| f.0 == *id))
                .map_or(0, |f| f.1)
                + u64::from(changed.contains(id));
        }
    }
    for (id, prior, revision) in [
        (
            next.symbols.id,
            previous.symbols.revision,
            &mut next.symbols.revision,
        ),
        (
            next.footprints.id,
            previous.footprints.revision,
            &mut next.footprints.revision,
        ),
        (
            next.schematic.id,
            previous.schematic.revision,
            &mut next.schematic.revision,
        ),
        (next.pcb.id, previous.pcb.revision, &mut next.pcb.revision),
        (
            next.manifest.id,
            previous.manifest.revision,
            &mut next.manifest.revision,
        ),
        (
            next.output_job.id,
            previous.output_job.revision,
            &mut next.output_job.revision,
        ),
    ] {
        *revision = prior + u64::from(changed.contains(&id));
    }
}

/// Shared by pointer previews and the revision-checked command handler.
pub fn edit_routed_copper(
    state: &mut ProjectState,
    command: &Command,
) -> Result<Vec<Id>, EngineError> {
    match command {
        Command::InteractiveDrag { edit, options } => options.apply(state, edit),
        Command::DeformRouteCorner {
            track_id,
            vertex_index,
            offset,
        } => {
            crate::route_nodes::deform_corner(state, *track_id, *vertex_index, offset.to_native()?)
        }
        Command::DragRouteJunction {
            track_id,
            origin,
            position,
            push_obstacles,
            push_vias,
        } => crate::route_nodes::move_junction(
            state,
            *track_id,
            origin.to_native()?,
            position.to_native()?,
            crate::route_nodes::Neighbors {
                push_obstacles: *push_obstacles,
                push_vias: *push_vias,
            },
        ),
        Command::DragVia {
            via_id,
            position,
            push_obstacles,
            push_vias,
        } => crate::route_nodes::move_via(
            state,
            None,
            *via_id,
            position.to_native()?,
            crate::route_nodes::Neighbors {
                push_obstacles: *push_obstacles,
                push_vias: *push_vias,
            },
        ),
        Command::SlideTrackSegment {
            track_id,
            segment_index,
            offset,
            push_obstacles,
            push_vias,
            zero_miter,
            hug_at,
            push_first,
        } => {
            if let Some(grab) = hug_at {
                crate::hug::slide(
                    state,
                    *track_id,
                    *segment_index,
                    offset.to_native()?,
                    grab.to_native()?,
                    crate::hug::SlideOptions {
                        zero: *zero_miter,
                        push_vias: *push_vias,
                        push_first: *push_first && *push_obstacles,
                        allow_jump: *push_obstacles,
                    },
                )
            } else {
                crate::route_nodes::slide_tracks_with_miter(
                    state,
                    *track_id,
                    *segment_index,
                    offset.to_native()?,
                    *push_obstacles,
                    *zero_miter,
                    *push_vias,
                )
            }
        }
        _ => Err(EngineError::InvalidGeometry),
    }
    .map_err(|err| crate::copper_lock::describe(&state.pcb, err))
}

fn valid_rotation(rotation: u16) -> Result<(), EngineError> {
    if matches!(rotation, 0 | 90 | 180 | 270) {
        Ok(())
    } else {
        Err(EngineError::InvalidRotation)
    }
}

pub(crate) fn translated_pin(
    position: Point,
    local: Point,
    rotation: u16,
    mirrored: bool,
) -> Result<Point, EngineError> {
    let local = crate::geometry::rotate(local, rotation, mirrored);
    Ok(Point::new(
        position
            .x
            .checked_add(local.x)
            .ok_or(EngineError::InvalidGeometry)?,
        position
            .y
            .checked_add(local.y)
            .ok_or(EngineError::InvalidGeometry)?,
    ))
}

pub(crate) fn simplify_collinear_wire(vertices: &[Point]) -> Vec<Point> {
    let mut simple = Vec::with_capacity(vertices.len());
    for &point in vertices {
        if simple.last() == Some(&point) {
            continue;
        }
        simple.push(point);
        while simple.len() >= 3 {
            let end = simple.len();
            let (a, b, c) = (simple[end - 3], simple[end - 2], simple[end - 1]);
            if (a.x == b.x && b.x == c.x)
                || (a.y == b.y && b.y == c.y)
                || crate::connectivity::on_segment(b, a, c)
            {
                simple.remove(end - 2);
            } else {
                break;
            }
        }
    }
    simple
}

/// Keep rectilinear edges orthogonal and move existing angled leads directly.
/// Callers decide whether changing the endpoint's electrical attachment is
/// intentional before committing the resulting vertices.
pub fn orthogonal_wire_vertex_path(
    vertices: &[Point],
    index: usize,
    target: Point,
) -> Result<Vec<Point>, EngineError> {
    if vertices.len() < 2 || index >= vertices.len() {
        return Err(EngineError::InvalidGeometry);
    }
    let mut moved = vertices.to_vec();
    moved[index] = target;
    let mut path = vec![moved[0]];
    for (edge_index, pair) in moved.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        if a.x != b.x && a.y != b.y {
            let old = &vertices[edge_index..=edge_index + 1];
            if old[0].x != old[1].x && old[0].y != old[1].y {
                path.push(b);
                continue;
            }
            // The fixed end retains its original exit direction. Both
            // coordinates must come from the new pair, never the old tip.
            let moving_start = edge_index == index;
            let horizontal = old[0].y == old[1].y;
            let bend = if moving_start == horizontal {
                Point::new(a.x, b.y)
            } else {
                Point::new(b.x, a.y)
            };
            if bend != a && bend != b {
                path.push(bend);
            }
        }
        path.push(b);
    }
    let path = simplify_collinear_wire(&path);
    if path.len() < 2 || path.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(EngineError::InvalidGeometry);
    }
    Ok(path)
}

#[derive(Clone)]
struct PinWireAttachment {
    wire_id: Id,
    vertices: Vec<Point>,
    pin_at_start: bool,
    old_pin: Point,
    new_pin: Point,
}

fn reflow_parallel_pin_wires(
    state: &mut ProjectState,
    attachments: &[PinWireAttachment],
    sheet_id: Id,
    snap_grid_native: i64,
) {
    let mut groups = std::collections::HashMap::<(i64, bool), Vec<&PinWireAttachment>>::new();
    for attachment in attachments {
        let far = if attachment.pin_at_start {
            *attachment.vertices.last().expect("wire endpoint")
        } else {
            attachment.vertices[0]
        };
        if far.x == attachment.old_pin.x {
            continue;
        }
        groups
            .entry((attachment.old_pin.x, far.x < attachment.old_pin.x))
            .or_default()
            .push(attachment);
    }
    for ((_, far_is_left), mut group) in groups {
        if group.len() < 2 {
            continue;
        }
        group.sort_by_key(|item| item.new_pin.y);
        if group
            .iter()
            .any(|item| item.new_pin.x != group[0].new_pin.x)
        {
            continue;
        }
        let boundary = group
            .iter()
            .map(|item| {
                if item.pin_at_start {
                    item.vertices.last().expect("wire endpoint").x
                } else {
                    item.vertices[0].x
                }
            })
            .reduce(|a, b| if far_is_left { a.max(b) } else { a.min(b) })
            .expect("nonempty group");
        let pin_x = group[0].new_pin.x;
        let gap = (pin_x - boundary).abs();
        let low = pin_x.min(boundary);
        let high = pin_x.max(boundary);
        // A label's electrical hotspot stays on the fixed wire endpoint. Keep
        // vertical fanout legs beyond the text that extends right from it.
        // This uses the editor's nominal 1 mm/glyph size, plus one grid step.
        let label_reserve = if far_is_left {
            state
                .schematic
                .labels
                .iter()
                .filter(|label| label.sheet_id == sheet_id && label.position.x == boundary)
                .map(|label| label.name.chars().count() as i64 * 393_701 + snap_grid_native)
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        let first_clear_grid_index = (low + label_reserve).div_euclid(snap_grid_native) + 1;
        let last_grid_index = (high - 1).div_euclid(snap_grid_native);
        let first_grid_index = if last_grid_index - first_clear_grid_index + 1 >= group.len() as i64
        {
            first_clear_grid_index
        } else {
            low.div_euclid(snap_grid_native) + 1
        };
        let available = last_grid_index - first_grid_index + 1;
        if gap <= group.len() as i64 + 1 || available < group.len() as i64 {
            continue;
        }
        let anchor_index_for = |attachment: &PinWireAttachment| {
            let reached_boundary = |p: &Point| {
                if far_is_left {
                    p.x <= boundary
                } else {
                    p.x >= boundary
                }
            };
            if attachment.pin_at_start {
                attachment.vertices.iter().position(reached_boundary)
            } else {
                attachment.vertices.iter().rposition(reached_boundary)
            }
        };
        let Some(first_anchor_index) = anchor_index_for(group[0]) else {
            continue;
        };
        let shift_y = group[0].new_pin.y - group[0].vertices[first_anchor_index].y;
        let count = group.len() as i64 + 1;
        for (index, attachment) in group.into_iter().enumerate() {
            let rank = if shift_y < 0 {
                index as i64 + 1
            } else {
                count - index as i64 - 1
            };
            let from_low = rank * (available + 1) / count - 1;
            let grid_index = if boundary < pin_x {
                first_grid_index + from_low
            } else {
                last_grid_index - from_low
            };
            let lane_x = grid_index * snap_grid_native;
            let from_pin = &attachment.vertices[..];
            let Some(anchor_index) = anchor_index_for(attachment) else {
                continue;
            };
            let anchor = from_pin[anchor_index];
            let mut between = if anchor.y == attachment.new_pin.y {
                vec![anchor, attachment.new_pin]
            } else {
                vec![
                    anchor,
                    Point::new(lane_x, anchor.y),
                    Point::new(lane_x, attachment.new_pin.y),
                    attachment.new_pin,
                ]
            };
            let path = if attachment.pin_at_start {
                between.reverse();
                between.extend_from_slice(&from_pin[anchor_index + 1..]);
                between
            } else {
                let mut path = from_pin[..anchor_index].to_vec();
                path.extend(between);
                path
            };
            if let Some(wire) = state
                .schematic
                .wires
                .iter_mut()
                .find(|wire| wire.id == attachment.wire_id)
            {
                wire.vertices = simplify_collinear_wire(&path);
            }
        }
    }
}

/// Moves a placed part and stretches wire vertices attached exactly to its pins.
/// The desktop uses the same operation for a live preview before committing it.
pub fn move_schematic_component(
    state: &mut ProjectState,
    component_id: Id,
    position: Point,
    rotation: u16,
) -> Result<Vec<Id>, EngineError> {
    move_schematic_component_with_grid(state, component_id, position, rotation, 196_850)
}

pub fn move_schematic_component_with_grid(
    state: &mut ProjectState,
    component_id: Id,
    position: Point,
    rotation: u16,
    snap_grid_native: i64,
) -> Result<Vec<Id>, EngineError> {
    let mirrored = state
        .schematic
        .components
        .iter()
        .find(|c| c.id == component_id)
        .ok_or(EngineError::UnknownId)?
        .mirrored;
    transform_schematic_component(
        state,
        component_id,
        position,
        rotation,
        mirrored,
        SchematicWiring::Drag,
        snap_grid_native,
    )
}

#[derive(Clone, Copy)]
pub struct DragOptions {
    /// Use the sheet grid unless the caller specifies a different spacing.
    pub snap_grid_native: Option<i64>,
    pub optimize_wires: bool,
}

impl DragOptions {
    pub(crate) fn on_sheet(optimize_wires: bool) -> Self {
        Self {
            snap_grid_native: None,
            optimize_wires,
        }
    }
}

pub fn transform_schematic_component(
    state: &mut ProjectState,
    component_id: Id,
    position: Point,
    rotation: u16,
    mirrored: bool,
    wiring: SchematicWiring,
    snap_grid_native: i64,
) -> Result<Vec<Id>, EngineError> {
    transform_component_with_options(
        state,
        component_id,
        position,
        rotation,
        mirrored,
        wiring,
        DragOptions {
            snap_grid_native: Some(snap_grid_native),
            optimize_wires: true,
        },
    )
}

pub fn transform_component_with_options(
    state: &mut ProjectState,
    component_id: Id,
    position: Point,
    rotation: u16,
    mirrored: bool,
    wiring: SchematicWiring,
    options: DragOptions,
) -> Result<Vec<Id>, EngineError> {
    if options.snap_grid_native.is_some_and(|grid| grid <= 0) {
        return Err(EngineError::InvalidGeometry);
    }
    valid_rotation(rotation)?;
    let component = state
        .schematic
        .components
        .iter()
        .find(|component| component.id == component_id)
        .ok_or(EngineError::UnknownId)?;
    let symbol = state
        .symbols
        .symbols
        .iter()
        .find(|symbol| symbol.id == component.symbol_id)
        .ok_or(EngineError::MissingLibraryObject)?;
    if component.part_options.locked {
        return Err(EngineError::LibraryImport(
            "Unlock component before moving".into(),
        ));
    }
    let mut moved_pins = std::collections::HashMap::new();
    for pin in &symbol.pins {
        let from = translated_pin(
            component.position,
            pin.position,
            component.rotation,
            component.mirrored,
        )?;
        let to = translated_pin(position, pin.position, rotation, mirrored)?;
        moved_pins.insert(from, to);
    }
    if wiring == SchematicWiring::Move {
        let component = state
            .schematic
            .components
            .iter_mut()
            .find(|c| c.id == component_id)
            .ok_or(EngineError::UnknownId)?;
        component.position = position;
        component.rotation = rotation;
        component.mirrored = mirrored;
        return Ok(vec![component_id]);
    }
    let attachments = pin_attachments(state, component.sheet_id, &moved_pins);
    let sheet_id = component.sheet_id;
    if options.optimize_wires
        && wiring == SchematicWiring::Drag
        && rotation == component.rotation
        && mirrored == component.mirrored
    {
        // Parallel stubs ending on a column of labels use the specialized
        // fanout below to reserve clearance for the label text.
        let mut columns = std::collections::HashSet::new();
        let label_bundle = attachments.iter().any(|lead| {
            let far = if lead.pin_at_start {
                *lead.vertices.last().unwrap()
            } else {
                lead.vertices[0]
            };
            far.x != lead.old_pin.x
                && state
                    .schematic
                    .labels
                    .iter()
                    .any(|l| l.sheet_id == sheet_id && l.position == far)
                && !columns.insert((lead.old_pin.x, far.x))
        });
        if !label_bundle {
            let t = crate::schematic_selection::Transform {
                anchor: component.position,
                destination: position,
                rotation: 0,
            };
            return crate::schematic_selection::reposition_with_options(
                state,
                &[component_id],
                t,
                true,
                options,
            );
        }
    }
    let snap_grid_native = options.snap_grid_native.unwrap_or_else(|| {
        state
            .schematic
            .sheets
            .iter()
            .find(|s| s.id == sheet_id)
            .map_or(1, |s| s.snap_grid_native.max(1))
    });
    let original_nets = crate::schematic_selection::islands(state, &Default::default());
    let original_schematic = state.schematic.clone();
    let attached = crate::schematic_selection::pin_labels(
        state,
        sheet_id,
        &std::collections::HashSet::from([component_id]),
    );
    let component = state
        .schematic
        .components
        .iter_mut()
        .find(|component| component.id == component_id)
        .ok_or(EngineError::UnknownId)?;
    component.position = position;
    component.rotation = rotation;
    component.mirrored = mirrored;
    let mut changed = refit_pins(
        state,
        component_id,
        sheet_id,
        &moved_pins,
        &attachments,
        wiring,
        snap_grid_native,
    );
    for label in &mut state.schematic.labels {
        if attached.iter().any(|old| old.id == label.id) {
            label.position = moved_pins[&label.position];
            changed.push(label.id);
        }
    }
    if crate::schematic_selection::islands(state, &Default::default()) != original_nets {
        state.schematic = original_schematic;
        return Err(EngineError::ConnectivityChanged);
    }
    Ok(changed)
}

fn pin_attachments(
    state: &ProjectState,
    sheet_id: Id,
    moved_pins: &std::collections::HashMap<Point, Point>,
) -> Vec<PinWireAttachment> {
    let mut attachments = Vec::new();
    for wire in &state.schematic.wires {
        if wire.sheet_id != sheet_id || wire.vertices.len() < 2 {
            continue;
        }
        for (&old_pin, &new_pin) in moved_pins {
            let pin_at_start = wire.vertices.first() == Some(&old_pin);
            let pin_at_end = wire.vertices.last() == Some(&old_pin);
            if pin_at_start || pin_at_end {
                attachments.push(PinWireAttachment {
                    wire_id: wire.id,
                    vertices: wire.vertices.clone(),
                    pin_at_start,
                    old_pin,
                    new_pin,
                });
            }
        }
    }
    attachments
}

pub(crate) fn refit_replacement(
    state: &mut ProjectState,
    component_id: Id,
    sheet_id: Id,
    moved_pins: &std::collections::HashMap<Point, Point>,
) -> Vec<Id> {
    let grid = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.id == sheet_id)
        .map_or(1, |s| s.snap_grid_native.max(1));
    let attachments = pin_attachments(state, sheet_id, moved_pins);
    refit_pins(
        state,
        component_id,
        sheet_id,
        moved_pins,
        &attachments,
        SchematicWiring::Drag,
        grid,
    )
}

fn refit_pins(
    state: &mut ProjectState,
    component_id: Id,
    sheet_id: Id,
    moved_pins: &std::collections::HashMap<Point, Point>,
    attachments: &[PinWireAttachment],
    wiring: SchematicWiring,
    snap_grid_native: i64,
) -> Vec<Id> {
    let mut changed = vec![component_id];
    for wire in &mut state.schematic.wires {
        if wire.sheet_id != sheet_id {
            continue;
        }
        let original = wire.vertices.clone();
        let translated: Vec<_> = original
            .iter()
            .map(|vertex| moved_pins.get(vertex).copied().unwrap_or(*vertex))
            .collect();
        if translated == original {
            continue;
        }
        let mut vertices = vec![translated[0]];
        for (index, pair) in translated.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if a.x != b.x && a.y != b.y {
                let old = &original[index..=index + 1];
                let start_moved = a != old[0];
                let end_moved = b != old[1];
                let bend = if old[0].y == old[1].y {
                    if start_moved && !end_moved {
                        Point::new(a.x, b.y)
                    } else {
                        Point::new(b.x, a.y)
                    }
                } else if old[0].x == old[1].x {
                    if start_moved && !end_moved {
                        Point::new(b.x, a.y)
                    } else {
                        Point::new(a.x, b.y)
                    }
                } else {
                    Point::new(b.x, a.y)
                };
                let bend = if wiring == SchematicWiring::AlternateBend {
                    if bend == Point::new(a.x, b.y) {
                        Point::new(b.x, a.y)
                    } else {
                        Point::new(a.x, b.y)
                    }
                } else {
                    bend
                };
                if wiring != SchematicWiring::FreeDrag && bend != a && bend != b {
                    vertices.push(bend);
                }
            }
            vertices.push(b);
        }
        wire.vertices = vertices;
        changed.push(wire.id);
    }
    if wiring == SchematicWiring::Drag {
        reflow_parallel_pin_wires(state, attachments, sheet_id, snap_grid_native);
    }
    // Moving a pin out and back can create collinear detours. Drop those only
    // when the compiled net graph stays identical; a spur can touch another
    // pin, label, junction, or wire and must not be removed silently.
    let candidates: Vec<_> = state
        .schematic
        .wires
        .iter()
        .filter(|wire| changed.contains(&wire.id))
        .filter_map(|wire| {
            let simplified = simplify_collinear_wire(&wire.vertices);
            (simplified.len() >= 2 && simplified != wire.vertices).then_some((wire.id, simplified))
        })
        .collect();
    if !candidates.is_empty() {
        let topology_before_cleanup = crate::connectivity::compile(state);
        let mut original_paths = Vec::new();
        for (id, simplified) in candidates {
            if let Some(wire) = state.schematic.wires.iter_mut().find(|wire| wire.id == id) {
                original_paths.push((wire.id, std::mem::replace(&mut wire.vertices, simplified)));
            }
        }
        if crate::connectivity::compile(state) != topology_before_cleanup {
            for (id, original) in original_paths {
                if let Some(wire) = state.schematic.wires.iter_mut().find(|wire| wire.id == id) {
                    wire.vertices = original;
                }
            }
        }
    }
    changed
}

/// Move one orthogonal wire segment perpendicular to itself. Its previous
/// endpoints remain as fixed anchors, with short connecting jogs on each side.
pub fn move_schematic_wire_segment(
    state: &mut ProjectState,
    wire_id: Id,
    segment_index: usize,
    target: Point,
) -> Result<(), EngineError> {
    crate::wire_slide::apply(state, wire_id, segment_index, target).map(|_| ())
}

pub(crate) type ApplyEffects = (Vec<Id>, Vec<Id>, Vec<Id>);

pub(crate) fn bind_library_pins(
    symbol: &eda_model::Symbol,
    fp: &eda_model::Footprint,
    component: Id,
    bindings: &mut Vec<eda_model::PinBinding>,
    changed: &mut Vec<Id>,
) -> Result<(), EngineError> {
    for pin in &symbol.pins {
        for number in pin.pad_numbers() {
            let mut matching = fp.pads.iter().filter(|p| &p.number == number).peekable();
            if matching.peek().is_none() && !fp.details.unplaced_terminals.contains(number) {
                return Err(EngineError::MissingLibraryObject);
            }
            for pad in matching {
                let binding = eda_model::PinBinding {
                    id: Id::new_v4(),
                    component_id: component,
                    symbol_pin_id: pin.id,
                    footprint_pad_id: pad.id,
                };
                changed.push(binding.id);
                bindings.push(binding);
            }
        }
    }
    Ok(())
}

/// Compute only the existing tracks displaced by an uncommitted route.
pub fn preview_route_shove(
    state: &ProjectState,
    command: Command,
) -> Result<Vec<Track>, EngineError> {
    if !matches!(
        command,
        Command::CommitRoute {
            push_obstacles: true,
            ..
        } | Command::CommitRouteWithVias {
            push_obstacles: true,
            ..
        }
    ) {
        return Err(EngineError::InvalidGeometry);
    }
    Ok(preview_route_tracks(state, command)?.0)
}

/// Return displaced existing tracks and the actual proposed new copper, in leg order.
pub fn preview_route_tracks(
    state: &ProjectState,
    command: Command,
) -> Result<(Vec<Track>, Vec<Track>), EngineError> {
    let (edits, new) = preview_route_copper(state, command)?;
    Ok((edits.tracks, new))
}

/// Include through vias displaced by the draft and all affected arms.
pub fn preview_route_copper(
    state: &ProjectState,
    command: Command,
) -> Result<(crate::shove::Displaced, Vec<Track>), EngineError> {
    let cleanup = match &command {
        Command::RouteStep { step } => step.loop_removal,
        Command::CommitRoute { loop_removal, .. }
        | Command::CommitRouteWithVias { loop_removal, .. } => *loop_removal,
        _ => return Err(EngineError::InvalidGeometry),
    };
    let mut trial = state.clone();
    let (ids, _, _) = apply(&mut trial, command)?;
    crate::copper_lock::check(&state.pcb, &trial.pcb)?;
    if crate::checks::physical::has_source_bounds(&trial.pcb) {
        crate::checks::physical::guard_sizes(state, &trial, false)?;
    }
    let first = trial
        .pcb
        .tracks
        .iter()
        .position(|t| Some(&t.id) == ids.first())
        .unwrap_or(trial.pcb.tracks.len());
    let mut new = trial.pcb.tracks.split_off(first);
    // Display-only paths for exact circular primitives, with the same chord
    // tolerance as the board renderer. The transaction stores actual arcs.
    for arc in trial
        .pcb
        .board
        .primitives
        .iter()
        .skip(state.pcb.board.primitives.len())
        .filter(|o| o.stroke())
    {
        let layer = trial
            .pcb
            .board
            .layers()
            .into_iter()
            .find(|l| l.bit() == arc.layers())
            .ok_or(EngineError::InvalidGeometry)?;
        new.push(Track {
            width_nm: arc.width_nm,
            id: arc.id,
            net_id: arc.net_id.unwrap_or_default(),
            width: arc.width,
            layer,
            vertices: arc.path(),
            locked: false,
        });
    }
    let edits = if cleanup == LoopRemoval::Off {
        crate::shove::Displaced::between(state, &trial)
    } else {
        crate::shove::Displaced::rerouted(state, &trial)
    };
    Ok((edits, new))
}

/// Check the complete route, including vias and displaced tracks, before a one-click commit.
pub fn legal_route_completion(state: &ProjectState, command: &Command) -> bool {
    if !matches!(
        command,
        Command::RouteStep { .. }
            | Command::CommitRoute { .. }
            | Command::CommitRouteWithVias { .. }
    ) {
        return false;
    }
    let mut trial = state.clone();
    let Ok((changed, _, _)) = apply(&mut trial, command.clone()) else {
        return false;
    };
    if crate::copper_lock::check(&state.pcb, &trial.pcb).is_err() {
        return false;
    }
    let changed: std::collections::HashSet<_> = changed.into_iter().collect();
    !crate::checks::drc(&trial).iter().any(|f| {
        f.severity != eda_model::Severity::Warning
            && f.rule_id != "DRC_UNROUTED"
            && f.object_ids.iter().any(|id| changed.contains(id))
    })
}

fn finish_route(
    state: &mut ProjectState,
    ids: &mut Vec<Id>,
    walkaround: bool,
    push: bool,
    push_vias: bool,
) -> Result<(), EngineError> {
    if !walkaround {
        if push {
            ids.extend(crate::shove::settle_route(state, ids, push_vias)?);
        }
        return Ok(());
    }
    // Plan every leg without moving neighbors first. Only HugNPush may retry
    // with movable tracks excluded, and the entire proposal is then settled atomically.
    let mut last = EngineError::InvalidGeometry;
    for fixed_only in [false, true] {
        if fixed_only && !push {
            break;
        }
        let mut trial = state.clone();
        let result = (|| {
            for t in trial.pcb.tracks.iter_mut().filter(|t| ids.contains(&t.id)) {
                t.vertices = crate::hug::route(state, t, fixed_only, push_vias)?;
            }
            let moved = crate::shove::settle_route(&mut trial, ids, fixed_only && push_vias)?;
            if !moved.is_empty() && !fixed_only {
                return Err(EngineError::SlideBlocked(
                    "Clearance requires moving a neighboring track",
                ));
            }
            Ok(moved)
        })();
        match result {
            Ok(moved) => {
                ids.extend(moved);
                *state = trial;
                return Ok(());
            }
            Err(e)
                if matches!(e, EngineError::SlideObstruction { .. })
                    || !matches!(last, EngineError::SlideObstruction { .. }) =>
            {
                last = e
            }
            Err(_) => {}
        }
    }
    Err(crate::copper_lock::describe(&state.pcb, last))
}

fn remove_routes(state: &mut ProjectState, ids: Vec<Id>) -> Result<ApplyEffects, EngineError> {
    if ids.is_empty() {
        return Ok((vec![], vec![], vec![]));
    }
    let remove = ids
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    state.pcb.tracks.retain(|t| !remove.contains(&t.id));
    state.pcb.vias.retain(|v| !remove.contains(&v.id));
    state
        .pcb
        .board
        .primitives
        .retain(|o| !o.routed || !remove.contains(&o.id));
    Ok((ids, vec![state.pcb.id], vec![]))
}
fn apply_unroute(
    state: &mut ProjectState,
    mut plan: crate::unroute::Connection,
    keep_locked: bool,
) -> Result<ApplyEffects, EngineError> {
    if keep_locked {
        plan.keep_locked(&state.pcb);
    }
    if plan.track_count() == 0 && plan.vias.is_empty() {
        return Ok((vec![], vec![], vec![]));
    }
    let changed = plan.apply(state);
    Ok((changed, vec![state.pcb.id], vec![]))
}

// Catalog occurrences carry their requirements in the catalog record. When
// the link breaks a generic symbol must become an ERC-visible placeholder.
fn invalidate_order(c: &mut Component, generic_symbol: bool) {
    c.part_options.catalog_part = None;
    if generic_symbol {
        c.part_options.generic.get_or_insert_default();
    }
    if let Some(r) = &mut c.part_options.generic {
        r.invalidate();
    }
}

fn edit_members<T>(
    items: &mut [T],
    ids: Vec<Id>,
    id_of: impl Fn(&T) -> Id,
    mut edit: impl FnMut(&mut T),
) -> Result<Vec<Id>, EngineError> {
    let mut pending: std::collections::HashSet<_> = ids.iter().copied().collect();
    if pending.is_empty() || pending.len() != ids.len() {
        return Err(EngineError::UnknownId);
    }
    for item in items {
        if pending.remove(&id_of(item)) {
            edit(item);
        }
    }
    if !pending.is_empty() {
        return Err(EngineError::UnknownId);
    }
    Ok(ids)
}

pub(crate) fn apply(
    state: &mut ProjectState,
    command: Command,
) -> Result<ApplyEffects, EngineError> {
    apply_with_options(state, command, true)
}

pub(crate) fn apply_with_options(
    state: &mut ProjectState,
    command: Command,
    optimize_wires: bool,
) -> Result<ApplyEffects, EngineError> {
    apply_with_binding(state, command, optimize_wires, true)
}

/// Loose sheets have symbol snapshots only. Do not infer a physical binding
/// from the imported source's library metadata.
pub fn place_unbound(state: &mut ProjectState, command: Command) -> Result<(), EngineError> {
    if !matches!(
        command,
        Command::AddComponent {
            catalog_part: None,
            footprint_id: None,
            cut_wire: None,
            ..
        }
    ) {
        return Err(EngineError::InvalidGeometry);
    }
    apply_with_binding(state, command, true, false).map(|_| ())
}
fn apply_with_binding(
    state: &mut ProjectState,
    command: Command,
    optimize_wires: bool,
    bind: bool,
) -> Result<ApplyEffects, EngineError> {
    apply_reporting(state, command, optimize_wires, bind, &mut vec![])
}
fn apply_reporting(
    state: &mut ProjectState,
    command: Command,
    optimize_wires: bool,
    bind: bool,
    teardrop_report: &mut Vec<String>,
) -> Result<ApplyEffects, EngineError> {
    if command.output_edit() && state.output_job.id.is_nil() {
        return Err(EngineError::Output("Primary job unavailable".into()));
    }
    let targets: &[Id] = match &command {
        Command::DeleteSchematicSelection { object_ids }
        | Command::OrientSchematicSelection { object_ids, .. }
        | Command::RepositionSchematicSelection { object_ids, .. }
        | Command::SetGraphicalMode {
            component_ids: object_ids,
            ..
        }
        | Command::SetComponentValues {
            component_ids: object_ids,
            ..
        } => object_ids,
        Command::DeleteSchematicComponent { component_id }
        | Command::SetComponentUnit { component_id, .. } => std::slice::from_ref(component_id),
        _ => &[],
    };
    if !targets.is_empty()
        && state
            .schematic
            .components
            .iter()
            .any(|c| c.part_options.locked && targets.contains(&c.id))
    {
        return Err(EngineError::LibraryImport(
            "Unlock all selected components first".into(),
        ));
    }
    match command {
        Command::PlaceWithCaptions {
            jumper,
            pin_assignments,
            placement,
            schematic_only,
            exclude_from_sim,
            exclude_from_bom,
            exclude_from_pos_files,
            dnp,
            symbol_mode,
            parameters,
            hide_designator,
            hide_value,
            hide_comment,
            comment,
        } => {
            if !matches!(
                *placement,
                Command::AddComponent { .. }
                    | Command::PlaceLibrarySnapshot { .. }
                    | Command::PutSimulationSymbol {
                        placement: Some(_),
                        ..
                    }
                    | Command::PutGeneric { .. }
                    | Command::UseRevision { .. }
            ) {
                return Err(EngineError::InvalidGeometry);
            }
            let n = state.schematic.components.len();
            let effects = apply_with_binding(state, *placement, optimize_wires, bind)?;
            if state.schematic.components.len() != n + 1 {
                return Err(EngineError::InvalidGeometry);
            }
            if !symbol_mode.is_default() {
                let component_id = state.schematic.components[n].id;
                apply_with_binding(
                    state,
                    Command::SetSymbolMode {
                        component_id,
                        mode: symbol_mode,
                    },
                    optimize_wires,
                    bind,
                )?;
            }
            let sibling = state.schematic.components[n].package_id.is_some_and(|id| {
                state.schematic.components[..n]
                    .iter()
                    .any(|c| c.package_id == Some(id))
            });
            let opts = &mut state.schematic.components[n].part_options;
            if !sibling {
                if opts.linked_hardware && jumper {
                    return Err(EngineError::InvalidGeometry);
                }
                opts.exclude_from_pos_files = exclude_from_pos_files;
                opts.jumper = jumper;
                opts.schematic_only = schematic_only;
                opts.exclude_from_bom = exclude_from_bom;
                opts.dnp = dnp;
            }
            opts.pin_assignments.extend(pin_assignments);
            opts.exclude_from_sim = exclude_from_sim;

            opts.hide_comment = hide_comment;
            opts.comment = comment;
            let component_id = state.schematic.components[n].id;
            for field in parameters {
                apply_with_binding(
                    state,
                    Command::EditParameter {
                        component_id,
                        field: Box::new(field),
                        reset: false,
                    },
                    optimize_wires,
                    bind,
                )?;
            }
            let c = &mut state.schematic.components[n];
            let opts = &mut c.part_options;
            opts.hide_designator = hide_designator;
            opts.hide_value = hide_value;
            if let Some(sym) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id) {
                crate::parameters::apply_visibility(sym, opts);
            }
            if jumper {
                let c = &state.schematic.components[n];
                crate::connections::check_part(
                    state,
                    c,
                    c.footprint_id,
                    true,
                    &c.part_options.pin_connections,
                )?;
            }
            Ok(effects)
        }
        Command::Hierarchy { edit } => {
            let old = state.manifest.documents.len();
            let ids = edit.apply(state, optimize_wires)?;
            let mut docs = vec![state.schematic.id];
            if state.manifest.documents.len() != old {
                docs.push(state.manifest.id);
            }
            Ok((ids, docs, vec![]))
        }
        Command::PlaceSheetInstance {
            parent,
            child,
            name,
            position,
        } => {
            let id = crate::hierarchy::place_instance(
                state,
                parent,
                child,
                &name,
                position.to_native()?,
            )?;
            Ok((vec![id], vec![state.schematic.id], vec![]))
        }
        Command::AddFormattedChildSheet {
            parent,
            name,
            position,
            page,
        } => {
            let id = crate::hierarchy::add_child(state, parent, &name, position.to_native()?)?;
            let sheet = state
                .schematic
                .sheets
                .iter_mut()
                .find(|s| s.id == id)
                .ok_or(EngineError::UnknownId)?;
            page.install(sheet)
                .map_err(|e| EngineError::Hierarchy(e.into()))?;
            Ok((
                vec![id],
                vec![state.schematic.id, state.manifest.id],
                vec![],
            ))
        }
        Command::AddChildSheet {
            parent,
            name,
            position,
        } => {
            let id = crate::hierarchy::add_child(state, parent, &name, position.to_native()?)?;
            Ok((
                vec![id],
                vec![state.schematic.id, state.manifest.id],
                vec![],
            ))
        }
        Command::SetSheetGeometry {
            object,
            position,
            size,
        } => {
            let changed = crate::hierarchy::set_geometry_with_options(
                state,
                object,
                position.to_native()?,
                size.map(|p| p.to_native()).transpose()?,
                optimize_wires,
            )?;
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::RefactorToSheet {
            source,
            target,
            objects,
            position,
        } => {
            crate::hierarchy::refactor(
                state,
                source,
                target,
                &objects,
                Some(position.to_native()?),
            )?;
            Ok((objects, vec![state.schematic.id], vec![]))
        }
        Command::TransferToSheet { child, objects } => {
            crate::hierarchy::transfer(state, child, &objects)?;
            Ok((objects, vec![state.schematic.id], vec![]))
        }
        Command::PlaceSheetTerminal {
            facing,
            owner,
            position,
            name,
            io,
        } => {
            let id =
                crate::hierarchy::place_terminal(state, owner, position.to_native()?, &name, io)?;
            crate::hierarchy::face_port(state, id, facing)?;
            Ok((vec![id], vec![state.schematic.id], vec![]))
        }
        Command::EditSheetTerminal {
            terminal,
            name,
            io,
            facing,
        } => {
            crate::hierarchy::face_port(state, terminal, facing)?;
            crate::hierarchy::edit_terminal(state, terminal, &name, io)?;
            Ok((vec![terminal], vec![state.schematic.id], vec![]))
        }
        Command::SynchronizeChannelEntries { source, target } => {
            let targets = crate::hierarchy::matching_entries(
                &state.schematic,
                source,
                target,
                state.manifest.exact_names(),
            )?;
            for &id in &targets {
                crate::hierarchy::synchronize(state, source, id)?;
            }
            Ok((targets, vec![state.schematic.id], vec![]))
        }
        Command::SynchronizeSheetTerminals { source, target } => {
            crate::hierarchy::synchronize(state, source, target)?;
            Ok((vec![target], vec![state.schematic.id], vec![]))
        }
        Command::RestoreOutputJob { mut job } => {
            let id = job.id;
            job.revision = state.job(id).ok_or(EngineError::UnknownId)?.revision;
            state.install_job(*job);
            eda_format::project_io::validate_project(state)
                .map_err(|e| EngineError::Output(e.to_string()))?;
            crate::outputs::validate_file(state, id)
                .map_err(|e| EngineError::Output(e.to_string()))?;
            Ok((vec![id], vec![id], vec![]))
        }
        Command::RestoreBoard { mut board } => {
            if board.id != state.pcb.id {
                return Err(EngineError::UnknownId);
            }
            board.revision = state.pcb.revision;
            state.pcb = *board;
            eda_format::project_io::validate_project(state)
                .map_err(|e| EngineError::IncompatibleHistory(e.to_string()))?;
            Ok((vec![], vec![state.pcb.id], vec![]))
        }
        Command::RestoreSchematic { schematic } => {
            let id = schematic.id;
            if !is_schematic_file(state, id)
                || schematic
                    .sheets
                    .iter()
                    .any(|s| state.schematic.file_id(s) != id)
            {
                return Err(EngineError::UnknownId);
            }
            state.schematic.replace_document(id, Some(*schematic));
            eda_format::project_io::validate_project(state)
                .map_err(|e| EngineError::IncompatibleHistory(e.to_string()))?;
            Ok((vec![], vec![state.schematic.id], vec![]))
        }
        Command::SetPadProbeAccess { pad_id, enabled } => {
            let pad = state
                .pcb
                .pads
                .iter_mut()
                .find(|p| p.id == pad_id)
                .ok_or(EngineError::UnknownId)?;
            pad.assembly_accessible = enabled;
            Ok((vec![pad_id], vec![state.pcb.id], vec![]))
        }
        Command::SetTestpoint {
            object_id,
            stage,
            bottom,
            assigned,
        } => {
            crate::testpoints::set(state, object_id, stage, bottom, assigned)?;
            Ok((vec![object_id], vec![state.pcb.id], vec![]))
        }
        Command::ManageTestpoints {
            net_ids,
            stage,
            bottom,
            assign,
        } => {
            let ids = crate::testpoints::manage(state, &net_ids, stage, bottom, assign)?;
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::ArrangeComponents { arrangement } => Ok((
            arrangement.apply(state)?,
            vec![arrangement.document_id],
            vec![],
        )),
        Command::SetProbeStyle { stage, style } => Ok((
            crate::probe_rules::set_style(state, stage, style)?,
            vec![state.manifest.id],
            vec![],
        )),
        Command::SetProbeUsage {
            stage,
            net_id,
            count,
        } => Ok((
            crate::probe_rules::set_usage(state, stage, net_id, count)?,
            vec![state.manifest.id],
            vec![],
        )),
        edit @ (Command::SetViaTenting { .. } | Command::ResetViaTenting { .. }) => {
            let (via_ids, top, bottom, inherit) = match edit {
                Command::SetViaTenting {
                    via_ids,
                    top,
                    bottom,
                } => (via_ids, top, bottom, false),
                Command::ResetViaTenting { via_ids, bottom } => {
                    let defaults = state.pcb.board.via_tenting;
                    (
                        via_ids,
                        (!bottom).then_some(defaults[0]),
                        bottom.then_some(defaults[1]),
                        true,
                    )
                }
                _ => unreachable!(),
            };
            let ids: std::collections::HashSet<_> = via_ids.iter().copied().collect();
            if ids.is_empty() || ids.len() != via_ids.len() || (top.is_none() && bottom.is_none()) {
                return Err(EngineError::InvalidGeometry);
            }
            if state
                .pcb
                .vias
                .iter()
                .filter(|v| ids.contains(&v.id))
                .count()
                != ids.len()
            {
                return Err(EngineError::UnknownId);
            }
            for via in state.pcb.vias.iter().filter(|v| ids.contains(&v.id)) {
                if via.locked {
                    return Err(crate::copper_lock::LOCKED);
                }
                if top.is_some() && via.layer_mask & 1 == 0
                    || bottom.is_some() && via.layer_mask & 2 == 0
                {
                    return Err(EngineError::SlideBlocked(
                        "Selected via does not reach this face",
                    ));
                }
            }
            for via in state.pcb.vias.iter_mut().filter(|v| ids.contains(&v.id)) {
                if let Some(t) = top {
                    via.protection.inherit_tenting[0] = inherit;
                    via.tented[0] = t;
                }
                if let Some(t) = bottom {
                    via.protection.inherit_tenting[1] = inherit;
                    via.tented[1] = t;
                }
            }
            Ok((via_ids, vec![state.pcb.id], vec![]))
        }
        Command::SetPadFaces {
            pad_id,
            faces,
            paste_expansion,
        } => {
            if faces
                .solder
                .iter()
                .flatten()
                .any(|v| v.unsigned_abs() > 100_000_000)
            {
                return Err(EngineError::InvalidGeometry);
            }
            let result = apply_with_binding(
                state,
                Command::SetPadExpansions {
                    pad_id,
                    mask_expansion: None,
                    paste_expansion,
                },
                optimize_wires,
                bind,
            )?;
            state
                .pcb
                .pads
                .iter_mut()
                .find(|p| p.id == pad_id)
                .ok_or(EngineError::UnknownId)?
                .faces = Some(faces);
            if crate::solder_mask::custom_ids(state).contains(&pad_id)
                && [1, 2].into_iter().any(|bit| {
                    crate::solder_mask::custom_windows(state, bit, false, None)
                        .iter()
                        .any(|w| w.id == pad_id && w.vertices.is_empty())
                })
            {
                return Err(EngineError::InvalidParameters(
                    "Reduce negative solder mask expansion to leave a nonempty custom aperture"
                        .into(),
                ));
            }
            Ok(result)
        }
        Command::SetPadExpansions {
            pad_id,
            mask_expansion,
            paste_expansion,
        } => {
            let pad = state
                .pcb
                .pads
                .iter_mut()
                .find(|p| p.id == pad_id)
                .ok_or(EngineError::UnknownId)?;
            let (fp, land) = state
                .footprints
                .footprints
                .iter()
                .find_map(|fp| {
                    fp.pads
                        .iter()
                        .find(|p| p.id == pad.footprint_pad_id)
                        .map(|p| (fp, p))
                })
                .ok_or(EngineError::UnknownId)?;
            if paste_expansion.is_some() && (land.drill != 0 || !matches!(land.layer_mask, 1 | 2)) {
                return Err(EngineError::InvalidGeometry);
            }
            if [mask_expansion, paste_expansion]
                .into_iter()
                .flatten()
                .any(|v| v.unsigned_abs() > 100_000_000)
            {
                return Err(EngineError::InvalidGeometry);
            }
            if land.custom.is_some() {
                for (paste, amount) in [(true, paste_expansion), (false, mask_expansion)] {
                    if let Some(d) = amount.filter(|v| *v < 0)
                        && crate::custom_land::enabled(land, paste)
                        && crate::custom_land::contours(fp, land, d).is_empty()
                    {
                        return Err(EngineError::InvalidParameters(
                            "Reduce negative expansion to leave a nonempty custom aperture".into(),
                        ));
                    }
                }
            }
            pad.faces = None;
            pad.mask_expansion = mask_expansion;
            pad.paste_expansion = paste_expansion;
            Ok((vec![pad_id], vec![state.pcb.id], vec![]))
        }
        Command::SetDesignatorStroke {
            component_ids,
            width,
            unit,
        } => {
            let stroke = parse_length(&width, unit).map_err(|_| EngineError::InvalidGeometry)?;
            let ids: std::collections::HashSet<_> = component_ids.iter().copied().collect();
            if ids.is_empty() || ids.len() != component_ids.len() {
                return Err(EngineError::InvalidGeometry);
            }
            let mut found = 0;
            for part in state
                .pcb
                .components
                .iter_mut()
                .filter(|p| ids.contains(&p.id))
            {
                let mut style = crate::legend::editable_style(part);
                if style.stroke != stroke {
                    style.stroke = stroke;
                    if !style.valid() {
                        return Err(EngineError::InvalidGeometry);
                    }
                    part.legend = Some(style);
                }
                found += 1;
            }
            if found != ids.len() {
                return Err(EngineError::UnknownId);
            }
            Ok((component_ids, vec![state.pcb.id], vec![]))
        }
        Command::SetDesignatorStyle {
            component_id,
            style,
        } => {
            if style.is_some_and(|s| !s.valid()) {
                return Err(EngineError::InvalidGeometry);
            }
            let part = state
                .pcb
                .components
                .iter_mut()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            part.legend = style;
            Ok((vec![component_id], vec![state.pcb.id], vec![]))
        }
        Command::SetViaDimensions {
            via_id,
            diameter,
            drill,
            unit,
        } => {
            let length = |s: &str| {
                eda_model::dimension::parse_size(s, unit).map_err(|_| EngineError::InvalidGeometry)
            };
            let diameter_nm = eda_model::dimension::entered_nm(&diameter, unit);
            let drill_nm = eda_model::dimension::entered_nm(&drill, unit);
            let (diameter, drill) = (length(&diameter)?, length(&drill)?);
            if drill <= 0 || diameter <= drill {
                return Err(EngineError::InvalidGeometry);
            }
            let before = state.clone();
            let via = state
                .pcb
                .vias
                .iter_mut()
                .find(|v| v.id == via_id)
                .ok_or(EngineError::UnknownId)?;
            if (via.diameter, via.drill) == (diameter, drill)
                && diameter_nm.is_none_or(|n| Some(n) == via.diameter_nm)
                && drill_nm.is_none_or(|n| Some(n) == via.drill_nm)
            {
                return Ok((vec![], vec![], vec![]));
            }
            if via.diameter != diameter || diameter_nm.is_some() {
                via.diameter_nm = diameter_nm;
            }
            if via.drill != drill || drill_nm.is_some() {
                via.drill_nm = drill_nm;
            }
            via.diameter = diameter;
            via.drill = drill;
            crate::checks::via::guard_resize(&before, state, &[via_id])?;
            Ok((vec![via_id], vec![state.pcb.id], vec![]))
        }
        Command::DragFreePad { id, position } => Ok((
            crate::route_nodes::drag_pad(state, id, position)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::MoveCopperText { ids, delta } => {
            let mut remaining = ids
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>();
            if ids.is_empty() || remaining.len() != ids.len() {
                return Err(EngineError::InvalidGeometry);
            }
            for o in &mut state.pcb.board.primitives {
                if o.copper_text() && remaining.remove(&o.id) {
                    if o.locked {
                        return Err(crate::copper_lock::LOCKED);
                    }
                    let a = &mut o.points[0];
                    a.x =
                        a.x.checked_add(delta.x)
                            .ok_or(EngineError::InvalidGeometry)?;
                    a.y =
                        a.y.checked_add(delta.y)
                            .ok_or(EngineError::InvalidGeometry)?;
                }
            }
            if !remaining.is_empty() {
                return Err(EngineError::UnknownId);
            }
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::ReviewCopperText {
            object_id,
            disposition,
        } => {
            crate::captions::review(&mut state.pcb, object_id, disposition)?;
            Ok((vec![object_id], vec![state.pcb.id], vec![]))
        }
        Command::TextParameters {
            previous,
            parameters,
        } => {
            if previous != state.pcb.board.parameters || !parameters.valid() {
                return Err(EngineError::InvalidGeometry);
            }
            state.pcb.board.parameters = parameters;
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::DrawingVisibility { layers } => {
            let d = &mut state.pcb.board.drawings;
            let mut ids = vec![];
            for (id, visible) in layers {
                let m = d
                    .layers
                    .iter_mut()
                    .find(|m| m.contains(id))
                    .ok_or(EngineError::InvalidGeometry)?;
                let layer = if id == m.id {
                    &mut m.definition.first
                } else {
                    m.definition
                        .bottom
                        .as_mut()
                        .ok_or(EngineError::InvalidGeometry)?
                };
                layer.style.visible = visible;
                ids.push(id);
            }
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::DrawingLayer { id, value, confirm } => Ok((
            crate::drawings::edit(state, id, value, confirm).map_err(EngineError::Signal)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::DrawStroke { items, previous } => Ok((
            crate::primitive::draw(state, items, previous)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::ResolveDimensions { .. } => Err(EngineError::InvalidGeometry),
        edit @ (Command::PlaceViaWithTenting { .. } | Command::EditPrimitive { .. }) => {
            let (object_id, item, explicit) = match edit {
                Command::PlaceViaWithTenting { item }
                    if item.kind == eda_model::primitive::Kind::Via =>
                {
                    (None, Some(item), true)
                }
                Command::EditPrimitive { object_id, item } => (object_id, item, false),
                _ => return Err(EngineError::InvalidGeometry),
            };
            let before = item
                .as_ref()
                .filter(|p| {
                    state.pcb.vias.iter().any(|v| {
                        Some(v.id) == object_id
                            && ((p.width, p.drill) != (v.diameter, v.drill)
                                || p.span.is_some_and(|[a, b]| {
                                    state.pcb.board.span(a, b) != Some(v.layer_mask)
                                }))
                    })
                })
                .map(|_| state.clone());
            let requested = item.as_ref().is_some_and(|p| {
                p.kind == eda_model::primitive::Kind::Via
                    && (p.span.is_some()
                        || !state
                            .pcb
                            .vias
                            .iter()
                            .any(|v| Some(v.id) == object_id && Some(v.net_id) == p.net_id))
            });
            let id = crate::primitive::edit(state, object_id, item, explicit)?;
            if requested {
                if let Some(v) = state.pcb.vias.iter().find(|v| v.id == id) {
                    let limits = crate::checks::via::placed_settings(state, v);
                    crate::checks::via::validate_span(
                        state,
                        v.layer_mask,
                        &limits,
                        v.diameter,
                        v.drill,
                    )?;
                    if v.layer_mask != 3 || state.pcb.board.routing.active.is_some() {
                        crate::checks::physical::guard(state, &[id])?;
                    }
                } else if let Some(p) = state.pcb.board.primitives.iter().find(|p| p.id == id) {
                    let mask = p.via_mask(&state.pcb.board);
                    let limits = crate::checks::physical::settings(
                        state,
                        Id::nil(),
                        state.pcb.board.expand(mask),
                    );
                    crate::checks::via::validate_span(state, mask, &limits, p.width, p.drill)?;
                }
            }
            if let Some(old) = before {
                crate::checks::via::guard_resize(&old, state, &[id])?;
            }
            Ok((vec![id], vec![state.pcb.id], vec![]))
        }
        Command::SetFixedCopper {
            object_id,
            kind,
            layer,
            mut vertices,
            net_id,
            auto_net,
            locked,
        } => {
            use eda_model::pcb::{CopperKind, FixedCopper};
            let id = object_id.unwrap_or_else(Id::new_v4);
            if kind == CopperKind::Fill && vertices.len() == 2 {
                vertices = FixedCopper::rectangle(vertices[0], vertices[1]);
            }
            let mut item = FixedCopper {
                id,
                kind,
                layer,
                vertices,
                net_id,
                locked,
            };
            if !item.valid_geometry() || (net_id.is_some() && auto_net) {
                return Err(EngineError::InvalidGeometry);
            }
            if auto_net {
                item.net_id = crate::fixed_copper::adopted_net(state, &item)?;
            }
            let items = &mut state.pcb.board.fixed_copper;
            if object_id.is_some() {
                let old = items
                    .iter_mut()
                    .find(|v| v.id == id)
                    .ok_or(EngineError::UnknownId)?;
                if old.locked
                    && (old.vertices != item.vertices
                        || old.kind != kind
                        || old.net_id != item.net_id
                        || old.layer != layer)
                {
                    return Err(crate::copper_lock::LOCKED);
                }
                *old = item;
            } else {
                items.push(item);
            }
            Ok((vec![id], vec![state.pcb.id], vec![]))
        }
        Command::RemoveFixedCopper { object_id } => {
            let items = &mut state.pcb.board.fixed_copper;
            let index = items
                .iter()
                .position(|v| v.id == object_id)
                .ok_or(EngineError::UnknownId)?;
            if items[index].locked {
                return Err(crate::copper_lock::LOCKED);
            }
            items.remove(index);
            Ok((vec![object_id], vec![state.pcb.id], vec![]))
        }
        Command::SetBoardGraphic { previous, graphic } => {
            let graphics = &mut state.pcb.board.graphics;
            let id = previous
                .as_ref()
                .or(graphic.as_ref())
                .ok_or(EngineError::InvalidGeometry)?
                .id;
            let index = graphics.iter().position(|g| g.id == id);
            if index.map(|i| &graphics[i]) != previous.as_ref() {
                return Err(EngineError::UnknownId);
            }
            if let Some(g) = graphic {
                if g.id != id || !g.valid_geometry() {
                    return Err(EngineError::InvalidGeometry);
                }
                if let Some(i) = index {
                    graphics[i] = g;
                } else {
                    graphics.push(g);
                }
            } else if let Some(i) = index {
                graphics.remove(i);
            }
            Ok((vec![id], vec![state.pcb.id], vec![]))
        }
        Command::SetMountingHole {
            mask_open,
            hole_id,
            position,
            diameter,
            unit,
        } => {
            let position = position.to_native()?;
            let diameter =
                parse_length(&diameter, unit).map_err(|_| EngineError::InvalidGeometry)?;
            if diameter <= 0 {
                return Err(EngineError::InvalidGeometry);
            }
            let id = hole_id.unwrap_or_else(Id::new_v4);
            let mut hole = eda_model::pcb::MountingHole {
                mask_open: mask_open.unwrap_or_default(),
                id,
                position,
                diameter,
            };
            if hole_id.is_some() {
                let old = state
                    .pcb
                    .board
                    .mounting_holes
                    .iter_mut()
                    .find(|h| h.id == id)
                    .ok_or(EngineError::UnknownId)?;
                if mask_open.is_none() {
                    hole.mask_open = old.mask_open;
                }
                *old = hole;
            } else {
                state.pcb.board.mounting_holes.push(hole);
            }
            if let Some(problem) = crate::checks::drc(state)
                .into_iter()
                .find(|f| f.object_ids.contains(&id))
            {
                return Err(EngineError::Signal(problem.explanation));
            }
            if crate::geometry::nonplated_holes(state).iter().any(|other| {
                other.id != id
                    && (other.position.x.abs_diff(position.x) as f64)
                        .hypot(other.position.y.abs_diff(position.y) as f64)
                        < (diameter as f64 + other.diameter as f64) / 2.
            }) {
                return Err(EngineError::InvalidGeometry);
            }
            Ok((vec![id], vec![state.pcb.id], vec![]))
        }
        Command::RemoveMountingHole { hole_id } => {
            let holes = &mut state.pcb.board.mounting_holes;
            let i = holes
                .iter()
                .position(|h| h.id == hole_id)
                .ok_or(EngineError::UnknownId)?;
            holes.remove(i);
            Ok((vec![hole_id], vec![state.pcb.id], vec![]))
        }

        Command::CreateVariant {
            name,
            description,
            copy_from,
        } => {
            let name = crate::variants::name(state, &name, None)?;
            let (parts, vary_paste) = match copy_from {
                Some(id) => {
                    let source = state
                        .manifest
                        .variants
                        .get(&id)
                        .ok_or(EngineError::UnknownId)?;
                    (source.parts.clone(), source.vary_paste)
                }
                None => (Default::default(), false),
            };
            let id = Id::new_v4();
            if let Some(source) = copy_from {
                for g in state.manifest.variant_groups.values_mut() {
                    if let Some(&option) = g.subscribers.get(&source) {
                        g.subscribers.insert(id, option);
                    }
                }
            }
            state.manifest.variants.insert(
                id,
                eda_model::project::AssemblyVariant {
                    name,
                    description,
                    vary_paste,
                    parts,
                },
            );
            Ok((vec![id], vec![state.manifest.id], vec![]))
        }
        Command::EditVariant {
            variant_id,
            name,
            description,
        } => {
            let name = crate::variants::name(state, &name, Some(variant_id))?;
            let variant = state
                .manifest
                .variants
                .get_mut(&variant_id)
                .ok_or(EngineError::UnknownId)?;
            variant.name = name;
            variant.description = description;
            Ok((vec![variant_id], vec![state.manifest.id], vec![]))
        }
        Command::DeleteVariant { variant_id } => {
            if crate::release::profiles(state).iter().any(|(p, j)| {
                j.id != state.output_job.id
                    && (j.variant_id == Some(variant_id)
                        || p.publication
                            .variants
                            .values()
                            .any(|id| *id == Some(variant_id)))
            }) {
                return Err(EngineError::InvalidVariant(
                    "Clear variant selections in other Output Job files first".into(),
                ));
            }
            if let Some(l) = &state.output_job.layout
                && std::iter::once(&l.active)
                    .chain(l.inactive.iter().map(|(p, _)| p))
                    .any(|p| {
                        p.publication
                            .variants
                            .values()
                            .any(|v| *v == Some(variant_id))
                    })
            {
                return Err(EngineError::InvalidVariant(
                    "Clear per-output variant selections before deleting".into(),
                ));
            }
            if let Some((_, j)) = state.output_job.layout.as_ref().and_then(|l| {
                l.inactive
                    .iter()
                    .find(|(_, j)| j.variant_id == Some(variant_id))
            }) {
                return Err(EngineError::InvalidVariant(format!(
                    "Select another variant in Output Job {} before deleting",
                    j.name
                )));
            }
            if state.output_job.variant_id == Some(variant_id) {
                return Err(EngineError::InvalidVariant("Select another assembly variant in the Output Job before deleting this variant".into()));
            }
            for g in state.manifest.variant_groups.values_mut() {
                g.subscribers.remove(&variant_id);
            }
            state
                .manifest
                .variants
                .remove(&variant_id)
                .ok_or(EngineError::UnknownId)?;
            Ok((vec![variant_id], vec![state.manifest.id], vec![]))
        }
        Command::EditVariantGroup { edit } => {
            let id = crate::variants::edit_group(state, *edit)?;
            Ok((vec![id], vec![state.manifest.id], vec![]))
        }
        Command::VaryComponents {
            variant_id,
            component_ids,
            change,
        } => {
            crate::variants::edit_parts(state, variant_id, &component_ids, change)?;
            Ok((component_ids, vec![state.manifest.id], vec![]))
        }
        Command::SetVariantPaste {
            variant_id,
            enabled,
        } => {
            let variant = state
                .manifest
                .variants
                .get_mut(&variant_id)
                .ok_or(EngineError::UnknownId)?;
            variant.vary_paste = enabled;
            Ok((vec![variant_id], vec![state.manifest.id], vec![]))
        }
        Command::SetOutputVariant { variant_id } => {
            if variant_id.is_some_and(|id| !state.manifest.variants.contains_key(&id)) {
                return Err(EngineError::UnknownId);
            }
            state.output_job.variant_id = variant_id;
            Ok((vec![state.output_job.id], vec![state.output_job.id], vec![]))
        }
        Command::SetFabricationOutput { output, enabled } => {
            state.output_job.set_fabrication_enabled(output, enabled);
            Ok((vec![state.output_job.id], vec![state.output_job.id], vec![]))
        }
        Command::AddJobOutput { output } => {
            if !output.is_job_output() {
                return Err(EngineError::InvalidGeometry);
            }
            if state.output_job.has_job_output(output) {
                return Ok((vec![], vec![], vec![]));
            }
            if let Some(l) = &mut state.output_job.layout
                && let Some(g) = eda_model::outputs::Generator::ALL
                    .into_iter()
                    .find(|g| g.assembly() == Some(output))
            {
                l.active.rows.push(g);
            }
            state.output_job.add_job_output(output);
            Ok((vec![state.output_job.id], vec![state.output_job.id], vec![]))
        }
        Command::SetAssemblyOutput { output, enabled } => {
            if state.output_job.assembly_enabled(output) == enabled {
                return Ok((vec![], vec![], vec![]));
            }
            if output.is_job_output() {
                state.output_job.add_job_output(output);
            }
            if let Some(g) = eda_model::outputs::Generator::ALL
                .into_iter()
                .find(|g| g.assembly() == Some(output))
            {
                crate::outputs::link(&mut state.output_job, g, enabled);
            }
            state.output_job.set_assembly_enabled(output, enabled);
            state
                .output_job
                .check_layout()
                .map_err(|e| EngineError::Output(e.into()))?;
            Ok((vec![state.output_job.id], vec![state.output_job.id], vec![]))
        }
        Command::MoveJunction {
            junction_id,
            position,
        } => {
            let at = position.to_native()?;
            let junction = state
                .schematic
                .junctions
                .iter()
                .find(|j| j.id == junction_id)
                .ok_or(EngineError::UnknownId)?;
            if state
                .schematic
                .junctions
                .iter()
                .any(|j| j.id != junction_id && j.sheet_id == junction.sheet_id && j.position == at)
            {
                return Err(EngineError::InvalidGeometry);
            }
            state
                .schematic
                .junctions
                .iter_mut()
                .find(|j| j.id == junction_id)
                .ok_or(EngineError::UnknownId)?
                .position = at;
            Ok((vec![junction_id], vec![state.schematic.id], vec![]))
        }
        Command::DeleteJunction { junction_id } => {
            let index = state
                .schematic
                .junctions
                .iter()
                .position(|j| j.id == junction_id)
                .ok_or(EngineError::UnknownId)?;
            state.schematic.junctions.remove(index);
            Ok((vec![junction_id], vec![state.schematic.id], vec![]))
        }
        Command::SetDrcWaiver {
            author,
            key,
            reason,
            enabled,
        } => {
            crate::reporting::set_waiver(state, key, reason, enabled, author)?;
            Ok((vec![state.manifest.id], vec![state.manifest.id], vec![]))
        }
        Command::NumberSheets { edit } => crate::numbering::apply(state, *edit),
        Command::SetProjectOptions {
            references,
            automatic,
            buses,
            parameters,
            modes,
            net_colors,
        } => {
            let mut next = state.manifest.clone();
            if let Some(r) = references {
                r.store(&mut next);
            }
            if let Some(options) = buses {
                if options.aliases != next.bus_options().aliases {
                    crate::bus::validate_aliases(&options.aliases).map_err(|(i, j, e)| {
                        EngineError::Signal(format!(
                            "Alias {} member {} · {e}",
                            options.aliases[i].name,
                            j + 1
                        ))
                    })?;
                }
                next.set_bus_options(&options);
            }
            if let Some(options) = net_colors {
                options.store(&mut next);
            }
            if let Some(rows) = parameters {
                next.set_parameters(&rows)
                    .map_err(EngineError::InvalidParameters)?;
            }
            for (key, mode) in modes {
                crate::reporting::set(&mut next, &key, mode)?;
            }
            state.manifest = next;
            if let Some(enabled) = automatic {
                crate::numbering::set_automatic(state, enabled)?;
            }
            Ok((vec![state.manifest.id], vec![state.manifest.id], vec![]))
        }
        Command::SetProjectParameters { parameters } => {
            state
                .manifest
                .set_parameters(&parameters)
                .map_err(EngineError::InvalidParameters)?;
            Ok((vec![state.manifest.id], vec![state.manifest.id], vec![]))
        }
        Command::SetErcMode { rule_id, mode } => {
            crate::reporting::set(&mut state.manifest, &rule_id, mode)?;
            Ok((vec![state.manifest.id], vec![state.manifest.id], vec![]))
        }
        Command::ReviewAnnotation { review } => {
            let ids = review.apply(state)?;
            Ok((ids, vec![state.schematic.id], vec![]))
        }
        Command::AnnotateSchematic {
            numbering,
            reset_duplicates,
            sheet_id,
        } => {
            if sheet_id.is_some_and(|id| !state.schematic.sheets.iter().any(|s| s.id == id)) {
                return Err(EngineError::UnknownId);
            }
            if numbering.start == 0 {
                return Err(EngineError::InvalidGeometry);
            }
            let review =
                crate::annotation::numbering_review(state, reset_duplicates, sheet_id, numbering);
            let ids = review.apply(state)?;
            Ok((ids, vec![state.schematic.id], vec![]))
        }
        Command::SetWireWidth { wire_id, width_um } => {
            if width_um.is_some_and(|x| !(10..=5000).contains(&x)) {
                return Err(EngineError::InvalidGeometry);
            }
            state
                .schematic
                .wires
                .iter_mut()
                .find(|w| w.id == wire_id)
                .ok_or(EngineError::UnknownId)?
                .width_um = width_um;
            Ok((vec![wire_id], vec![state.schematic.id], vec![]))
        }
        Command::MoveStyledLabel {
            label_id,
            position,
            style,
        } => {
            // Commit both the drop and its previewed appearance in one history item.
            let position = position.to_native()?;
            let result = apply(state, Command::SetLabelStyle { label_id, style })?;
            let label = state
                .schematic
                .labels
                .iter_mut()
                .find(|l| l.id == label_id)
                .ok_or(EngineError::UnknownId)?;
            label.position = position;
            Ok(result)
        }
        Command::SetLabelStyle { label_id, style } => {
            if !style.valid() {
                return Err(EngineError::InvalidGeometry);
            }
            state
                .schematic
                .labels
                .iter_mut()
                .find(|l| l.id == label_id && l.power.is_none())
                .ok_or(EngineError::UnknownId)?
                .style = style;
            Ok((vec![label_id], vec![state.schematic.id], vec![]))
        }
        Command::PlaceStyledLabel {
            sheet_id,
            position,
            name,
            style,
        } => {
            if !style.valid() {
                return Err(EngineError::InvalidGeometry);
            }
            let result = apply(
                state,
                Command::PlaceNetLabel {
                    sheet_id,
                    position,
                    name,
                },
            )?;
            state
                .schematic
                .labels
                .last_mut()
                .expect("placed label")
                .style = style;
            Ok(result)
        }
        Command::CutWire {
            span,
            center,
            length,
        } => crate::wire_edit::cut(state, span, center, length),
        Command::BreakWire {
            wire_id,
            segment_index,
            position,
            half_gap_native,
        } => {
            let index = state
                .schematic
                .wires
                .iter()
                .position(|w| w.id == wire_id)
                .ok_or(EngineError::UnknownId)?;
            let w = &state.schematic.wires[index];
            let edge = w
                .vertices
                .windows(2)
                .nth(segment_index)
                .ok_or(EngineError::InvalidGeometry)?;
            let (left, right) = crate::connectivity::cut_ends(
                edge[0],
                edge[1],
                position.to_native()?,
                half_gap_native,
            )
            .ok_or(EngineError::InvalidGeometry)?;
            crate::wire_edit::check_ends(state, w, [left, right])?;
            let w = &mut state.schematic.wires[index];
            let mut tail = w.vertices.split_off(segment_index + 1);
            w.vertices.push(left);
            tail.insert(0, right);
            let sheet_id = w.sheet_id;
            let width_um = w.width_um;
            let color = w.color;
            let id = Id::new_v4();
            state.schematic.wires.push(Wire {
                width_um,
                color,
                id,
                sheet_id,
                vertices: tail,
            });
            Ok((vec![wire_id, id], vec![state.schematic.id], vec![]))
        }
        Command::MoveBoardEdge {
            edge_index,
            position,
        } => {
            state.pcb.board.outline = crate::board_shape::move_edge(
                &state.pcb.board.outline,
                edge_index,
                position.to_native()?,
            )
            .ok_or(EngineError::InvalidGeometry)?;
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::CopperTools { spec } => {
            let ids = crate::pours::apply(state, &spec)?;
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::SignalTools { spec } => crate::signals::apply(state, &spec),
        Command::BoardTools { spec } => {
            let ids = crate::placement::apply(state, &spec)?;
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::ApplyLayoutBatch { review } => Ok((
            crate::planning::batch::commit(state, review, true)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::ApplyRouteBatch { review } => Ok((
            crate::planning::batch::commit(state, review, false)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::ApplyGuidedRoutes { spec } => Ok((
            crate::planning::guided::apply(state, &spec)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::ApplyRouteTrial { spec } => Ok((
            crate::planning::apply(state, spec)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::SetRoutingPlan { spec } => {
            spec.validate(&state.pcb)
                .map_err(|m| EngineError::Signal(m.into()))?;
            state.pcb.board.routing.planning = spec;
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::SetRoutingPolicy { mut policy } => {
            let prior = &state.pcb.board.routing;
            if prior.kicad_default != policy.kicad_default
                || prior.kicad_default.is_some()
                    && (prior.classes.iter().find(|c| c.name == "Default")
                        != policy.classes.iter().find(|c| c.name == "Default")
                        || prior.kicad_default.as_ref().is_some_and(|scope| {
                            scope
                                .supplied
                                .keys()
                                .any(|k| !policy.classes.iter().any(|c| &c.name == k))
                        }))
            {
                return Err(EngineError::Signal("KiCad Default follows inherited settings. Keep the imported class names and edit the supplying memberships.".into()));
            }
            policy.update_default();
            if prior.user_classes != policy.user_classes
                || prior.component_classes != policy.component_classes
                || prior.user_classes.iter().any(|(name, owner)| {
                    !policy.classes.iter().any(|c| {
                        &c.name == name && owner.members.iter().all(|id| c.nets.contains(id))
                    })
                })
                || prior.generated_classes != policy.generated_classes
                || prior.generated_classes.keys().any(|name| {
                    prior.classes.iter().find(|c| c.name == *name)
                        != policy.classes.iter().find(|c| c.name == *name)
                })
            {
                return Err(EngineError::Signal(
                    "Edit generated membership on the schematic and update the PCB".into(),
                ));
            }
            policy
                .import_notes
                .clone_from(&state.pcb.board.routing.import_notes);
            policy
                .generated
                .clone_from(&state.pcb.board.routing.generated);
            policy
                .validate(&state.pcb)
                .map_err(EngineError::SlideBlocked)?;
            state.pcb.board.routing = policy;
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::PublishStack { stack, mut details } => {
            details
                .source
                .clone_from(&state.pcb.board.stack_details.source);
            state.pcb.board.stack_details = details;
            apply_with_binding(state, Command::SetStack { stack }, optimize_wires, bind)
        }
        Command::SetStack { stack } => {
            let mask = stack.iter().fold(0, |bits, r| bits | r.layer.bit());
            let changed_foils = state.pcb.board.mask() ^ mask;
            if changed_foils != 0 {
                let book = crate::publishing::Book::read(state)
                    .map_err(|e| EngineError::Signal(e.to_string()))?;
                for d in book.documents {
                    for o in d.sheets.iter().flat_map(|sh| &sh.items) {
                        if let crate::publishing::Film::Copper(l) = o.film
                            && l.bit() & changed_foils != 0
                        {
                            return Err(EngineError::Signal(format!(
                                "Change Layer in drawing {} before removing or reusing {}",
                                d.title,
                                l.key()
                            )));
                        }
                    }
                }
            }
            let b = &mut state.pcb.board;
            let before = b.layers();
            let previous = b.clone();
            b.copper_layers = stack.len() as u8;
            b.stack_details
                .foils
                .retain(|k, _| stack.iter().any(|r| r.layer.key() == *k));
            b.stack_details.implicit_gap = None;
            if b.stack_details.symmetry && !b.stack_details.mismatch(&stack).is_empty() {
                return Err(EngineError::SlideBlocked(
                    "Release Stack Symmetry or mirror the physical properties before changing the stack.",
                ));
            }
            // Keep the receiving project's mechanical override for label-only edits.
            let mut implicit = eda_model::stack::preset(2);
            if let Some(top) = stack.first() {
                implicit[0].material.clone_from(&top.material)
            }
            if previous.stack.is_empty() && stack == implicit {
                b.stack_details.implicit_gap = Some(stack[0].material.clone());
                if !state.pcb.valid_stack() {
                    return Err(EngineError::InvalidGeometry);
                }
                return Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]));
            }
            b.stack = stack;
            let affected: Vec<_> = state
                .pcb
                .vias
                .iter()
                .filter(|v| !b.retains_drill(&previous, v))
                .map(|v| v.id.to_string())
                .collect();
            if !affected.is_empty() {
                return Err(EngineError::Signal(format!(
                    "Stack change would alter drill span, process or lands. Revise these vias first in Properties or restore their definitions: {}",
                    affected.join(", ")
                )));
            }
            if b.stack.is_empty() || !state.pcb.valid_stack() {
                return Err(EngineError::SlideBlocked(
                    "Invalid stack or a layer is in use. Check layer names, copper, dielectric thickness, net assignments and via spans.",
                ));
            }
            let mut docs = vec![state.pcb.id];
            for job in migrated_jobs(state, &before, &state.pcb.board)? {
                docs.push(job.id);
                state.install_job(job);
            }
            Ok((vec![state.pcb.board.id], docs, vec![]))
        }
        Command::RepourPolygons { selected } => {
            let ids = crate::land_policy::repour(state, selected)?;
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::SetPolygons { mut polygons } => {
            for z in &mut polygons {
                if let Some(old) = state.pcb.board.pours.polygons.iter().find(|p| p.id == z.id) {
                    z.kicad.clone_from(&old.kicad);
                }
                if z.same_net.is_none() && matches!(z.zone, eda_model::pcb::Zone::Pour(_)) {
                    z.same_net = match state.pcb.board.pours.polygons.iter().find(|p| p.id == z.id)
                    {
                        Some(old) => old.same_net.clone(),
                        None => Some(eda_model::pcb::SameNet::PolygonsOnly),
                    };
                }
            }
            if !crate::pours::valid_references(&state.pcb, &polygons) {
                return Err(EngineError::InvalidGeometry);
            }
            state.pcb.board.pours.polygons = polygons;
            if !state.pcb.board.pours.valid(&state.pcb.nets)
                || state.pcb.board.pours.polygons.iter().any(|z| {
                    !crate::board_shape::valid_outline(&z.outline)
                        || z.voids
                            .iter()
                            .any(|h| !crate::board_shape::valid_outline(h))
                })
            {
                return Err(EngineError::InvalidGeometry);
            }
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::SetLocationMark { slot, position } => {
            if slot >= 10
                || [position.x, position.y]
                    .iter()
                    .any(|v| v.unsigned_abs() >= i64::MAX as u64 / 2)
            {
                return Err(EngineError::InvalidGeometry);
            }
            state.pcb.board.location_marks.get_or_insert([None; 10])[slot as usize] =
                Some(position);
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::SetBoardOutline { vertices } => {
            let points = vertices
                .iter()
                .map(Coordinate::to_native)
                .collect::<Result<Vec<_>, _>>()?;
            if !crate::board_shape::valid_outline(&points) {
                return Err(EngineError::InvalidGeometry);
            }
            state.pcb.board.outline = points;
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::MoveBoard { offset } => {
            let objects = crate::board_shape::translate_board(state, offset.to_native()?)?;
            Ok((objects, vec![state.pcb.id], vec![]))
        }
        Command::SetViaDrills {
            via_ids,
            drill,
            unit,
        } => {
            let drill_nm = eda_model::dimension::entered_nm(&drill, unit);
            let drill = eda_model::dimension::parse_size(&drill, unit)
                .map_err(|_| EngineError::InvalidGeometry)?;
            let wanted: std::collections::HashSet<_> = via_ids.iter().copied().collect();
            if wanted.is_empty() || wanted.len() != via_ids.len() {
                return Err(EngineError::InvalidGeometry);
            }
            let before = state.clone();
            let mut count = 0;
            for via in state.pcb.vias.iter_mut().filter(|v| wanted.contains(&v.id)) {
                if drill <= 0 || drill >= via.diameter {
                    return Err(EngineError::InvalidGeometry);
                }
                if via.drill != drill || drill_nm.is_some() {
                    via.drill_nm = drill_nm;
                    via.drill = drill;
                }
                count += 1;
            }
            if count != wanted.len() {
                return Err(EngineError::UnknownId);
            }
            crate::checks::via::guard_resize(&before, state, &via_ids)?;
            Ok((via_ids, vec![state.pcb.id], vec![]))
        }
        Command::UnrouteConnection {
            object_id,
            position,
            layer,
            include_locked,
        } => {
            let plan = crate::unroute::connection(state, object_id, position.to_native()?, layer)
                .ok_or(EngineError::InvalidCopperSelection)?;
            if include_locked.is_none() && plan.locked_count(&state.pcb) != 0 {
                return Err(crate::copper_lock::LOCKED);
            }
            apply_unroute(state, plan, include_locked == Some(false))
        }
        Command::UnrouteRoom {
            room_name,
            include_crossing,
            include_locked,
        } => {
            let plan = crate::unroute::room(state, &room_name, include_crossing, include_locked)?;
            apply_unroute(state, plan, false)
        }
        Command::UnrouteComponent {
            component_id,
            include_locked,
        } => {
            let plan = crate::unroute::component(state, component_id)?;
            apply_unroute(state, plan, !include_locked)
        }
        Command::SetCopperLocked {
            object_ids,
            enabled,
        } => {
            let changed = crate::copper_lock::set(&mut state.pcb, object_ids, enabled)?;
            let docs = if changed.is_empty() {
                vec![]
            } else {
                vec![state.pcb.id]
            };
            Ok((changed, docs, vec![]))
        }
        Command::SetPreserveLoops { net_id, enabled } => {
            let net = state
                .pcb
                .nets
                .iter_mut()
                .find(|n| n.id == net_id)
                .ok_or(EngineError::UnknownId)?;
            if net.preserve_loops == enabled {
                return Ok((vec![], vec![], vec![]));
            }
            net.preserve_loops = enabled;
            Ok((vec![net_id], vec![state.pcb.id], vec![]))
        }
        Command::CleanNets { net_id } => {
            if net_id.is_some_and(|id| !state.pcb.nets.iter().any(|n| n.id == id)) {
                return Err(EngineError::UnknownId);
            }
            let plan = crate::unroute::duplicates(&state.pcb, net_id);
            if plan.intervals.is_empty() {
                return Ok((vec![], vec![], vec![]));
            }
            let changed = plan.apply(state);
            Ok((changed, vec![state.pcb.id], vec![]))
        }
        Command::UnrouteNet {
            net_id,
            include_locked,
        } => {
            if !state.pcb.nets.iter().any(|net| net.id == net_id) {
                return Err(EngineError::UnknownId);
            }
            // Preserve the strict behavior of clients that do not specify a policy.
            let routing =
                crate::unroute::routing(&state.pcb, Some(net_id), include_locked.unwrap_or(false));
            if include_locked.is_none() && routing.locked != 0 {
                return Err(crate::copper_lock::LOCKED);
            }
            remove_routes(state, routing.ids)
        }
        Command::UnrouteAll { include_locked } => {
            let routing = crate::unroute::routing(&state.pcb, None, include_locked);
            remove_routes(state, routing.ids)
        }
        Command::DeleteRoutedCopper { object_ids } => {
            let ids: std::collections::HashSet<_> = object_ids.iter().copied().collect();
            let count = state
                .pcb
                .tracks
                .iter()
                .filter(|t| ids.contains(&t.id))
                .count()
                + state
                    .pcb
                    .vias
                    .iter()
                    .filter(|v| ids.contains(&v.id) && !v.testpoints.contains(&true))
                    .count();
            if ids.is_empty() || count != object_ids.len() {
                return Err(EngineError::InvalidCopperSelection);
            }
            state.pcb.tracks.retain(|t| !ids.contains(&t.id));
            state.pcb.vias.retain(|v| !ids.contains(&v.id));
            Ok((object_ids, vec![state.pcb.id], vec![]))
        }
        Command::EditCells { document_id, edits } => cells::apply(state, document_id, edits),
        Command::SetTrackWidths {
            track_ids,
            width,
            unit,
        } => {
            let width_nm = eda_model::dimension::entered_nm(&width, unit);
            let width = eda_model::dimension::parse_size(&width, unit)
                .map_err(|_| EngineError::InvalidGeometry)?;
            if width <= 0 {
                return Err(EngineError::InvalidGeometry);
            }
            let ids = edit_members(
                &mut state.pcb.tracks,
                track_ids,
                |t| t.id,
                |t| {
                    if t.width != width || width_nm.is_some() {
                        t.width = width;
                        t.width_nm = width_nm;
                    }
                },
            )?;
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::SetComponentValues {
            component_ids,
            value,
        } => {
            if component_ids
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != component_ids.len()
            {
                return Err(EngineError::UnknownId);
            }
            let packages: std::collections::HashSet<_> = component_ids
                .iter()
                .map(|id| {
                    state
                        .schematic
                        .components
                        .iter()
                        .find(|c| c.id == *id)
                        .map(|c| c.physical_id())
                        .ok_or(EngineError::UnknownId)
                })
                .collect::<Result<_, _>>()?;
            if state.schematic.components.iter().any(|c| {
                (c.part_options.locked || c.part_options.lock_value)
                    && packages.contains(&c.physical_id())
            }) {
                return Err(EngineError::LibraryImport(
                    "A package member is locked".into(),
                ));
            }
            let mut ids = Vec::new();
            let mut generic_symbols = std::collections::HashSet::new();
            for c in &state.schematic.components {
                if packages.contains(&c.physical_id()) {
                    ids.push(c.id);
                    if let Some(symbol) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id)
                        && crate::generic::family_of(symbol).is_some()
                        && generic_symbols.insert(c.symbol_id)
                    {
                        crate::generic::validate_value(symbol, &value)?;
                    }
                }
            }
            let ids = edit_members(
                &mut state.schematic.components,
                ids,
                |c| c.id,
                |c| {
                    if c.value != value {
                        invalidate_order(c, generic_symbols.contains(&c.symbol_id));
                    }
                    c.value.clone_from(&value)
                },
            )?;
            Ok((ids, vec![state.schematic.id], vec![]))
        }
        Command::AcquireResistor { part } => crate::sourcing::acquire(state, *part),
        Command::SetStepModel { footprint, model } => {
            if let Some(previous) = crate::mechanical::linked(state, footprint)
                && let Some(next) = &model
                && previous.count() != next.count()
                && previous.count() > 1
            {
                return Err(EngineError::LibraryImport(
                    "Cannot discard STEP siblings. Use 3D Body to replace one occurrence.".into(),
                ));
            }
            if let Some(m) = &model {
                crate::mechanical::validate_replacement(
                    m,
                    crate::mechanical::linked(state, footprint),
                )
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            }
            let fp = state
                .footprints
                .footprints
                .iter_mut()
                .find(|f| f.id == footprint)
                .ok_or_else(|| EngineError::LibraryImport("Unknown footprint".into()))?;
            use eda_model::schematic::OriginalBody;
            let details = &mut fp.details;
            if model.is_some() {
                if details.step_before_override.is_none() {
                    details.step_before_override = Some(match details.step.take() {
                        Some(original) => OriginalBody::Embedded(Box::new(original)),
                        None => OriginalBody::Inherited,
                    });
                }
                details.step = model;
            } else if let Some(original) = details.step_before_override.take() {
                details.step = match original {
                    OriginalBody::Inherited => None,
                    OriginalBody::Embedded(original) => Some(*original),
                };
            } else {
                // Older files do not distinguish an authored STEP alongside
                // primitive bodies from a PCB override. Never guess and delete it.
                return Err(EngineError::LibraryImport(
                    "No recorded STEP override to revert. Library body preserved.".into(),
                ));
            }
            Ok((vec![footprint], vec![state.footprints.id], vec![]))
        }
        Command::FreeBody { id, value } => {
            let changed = crate::mechanical::edit(state, id, value.map(|b| *b))
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            Ok((vec![changed], vec![state.pcb.id], vec![]))
        }
        Command::ComponentClearance { rules } => {
            state.pcb.board.assembly.rules = rules;
            state
                .pcb
                .board
                .assembly
                .validate()
                .map_err(EngineError::LibraryImport)?;
            Ok((vec![state.pcb.board.id], vec![state.pcb.id], vec![]))
        }
        Command::MechanicalRules {
            thickness_um,
            height_um,
            clearance_um,
        } => {
            if !(10..=50000).contains(&thickness_um) {
                return Err(EngineError::LibraryImport(
                    "Board thickness must be 0.01–50 mm".into(),
                ));
            }
            let settings = state
                .manifest
                .extensions
                .entry("extension.mechanical".into())
                .or_default();
            for (key, value) in [
                ("ThicknessUm", thickness_um),
                ("HeightUm", height_um),
                ("ClearanceUm", clearance_um),
            ] {
                settings.insert(key.into(), value.to_string());
            }
            Ok((vec![state.pcb.board.id], vec![state.manifest.id], vec![]))
        }
        Command::DeleteCustomParts { symbols } => {
            crate::library::authoring::delete(state, &symbols)
                .map_err(|e| EngineError::LibraryImport(e.to_string()))
        }
        Command::SaveCustomPart { mut part, previous } => {
            // PCB override history belongs only to the same unchanged model
            // on the original footprint, never to a copy or a newly authored body.
            part.footprint.details.step_before_override = previous
                .as_ref()
                .and_then(|_| {
                    state
                        .footprints
                        .footprints
                        .iter()
                        .find(|fp| fp.id == part.footprint.id)
                })
                .filter(|fp| fp.details.step == part.footprint.details.step)
                .and_then(|fp| fp.details.step_before_override.clone());
            if let Some(view) = part.footprint.details.view.take() {
                let view = state
                    .footprints
                    .resolve_profile(view, previous.as_ref().map(|_| part.footprint.id))
                    .map_err(EngineError::LibraryImport)?;
                part.footprint.details.view = Some(view);
            }
            if let Some(view) = part.symbol.view {
                view.validate().map_err(EngineError::LibraryImport)?;
            }
            if let Some(rev) = &previous
                && let Some(symbol) = state
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == part.symbol.id)
                && let Some(mut old) = crate::library::authoring::open(state, symbol)
                && old
                    .symbol
                    .import
                    .as_ref()
                    .is_some_and(|o| &o.revision == rev)
                && (old.footprint.details.view != part.footprint.details.view
                    || old.symbol.view != part.symbol.view)
            {
                let symbol_changed = old.symbol.view != part.symbol.view;
                let footprint_changed = old.footprint.details.view != part.footprint.details.view;
                old.symbol.view = part.symbol.view;
                old.footprint
                    .details
                    .view
                    .clone_from(&part.footprint.details.view);
                old.symbol.import.as_mut().unwrap().revision = part
                    .symbol
                    .import
                    .as_ref()
                    .map(|o| o.revision.clone())
                    .unwrap_or_default();
                if old == *part {
                    let mut objects = vec![];
                    let mut documents = vec![];
                    if symbol_changed {
                        let s = state
                            .symbols
                            .symbols
                            .iter_mut()
                            .find(|s| s.id == old.symbol.id)
                            .unwrap();
                        s.view = part.symbol.view;
                        objects.push(s.id);
                        documents.push(state.symbols.id);
                    }
                    if footprint_changed {
                        let f = state
                            .footprints
                            .footprints
                            .iter_mut()
                            .find(|f| f.id == old.footprint.id)
                            .unwrap();
                        f.details.view = part.footprint.details.view;
                        objects.push(f.id);
                        documents.push(state.footprints.id);
                    }
                    return Ok((objects, documents, vec![]));
                }
            }
            crate::library::authoring::prepare_save(state, &part, previous.as_deref())
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            // A caller may send back the opened definition with only the edited
            // fields changed. Never leave its old revision usable by another draft.
            // View-only updates have already returned above.
            if let Some(previous) = previous
                && let Some(origin) = part.symbol.import.as_mut()
                && origin.revision == previous
            {
                origin.revision = Id::new_v4().to_string();
            }
            apply(state, Command::ImportLibraryPart { part })
        }
        Command::UpdateFromLibraries { .. } => Err(EngineError::LibraryImport(
            "Review library updates as a separate transaction".into(),
        )),
        Command::UseRevision { entry, target } => {
            crate::component_library::apply(state, *entry, target)
                .map_err(|e| EngineError::LibraryImport(e.to_string()))
        }
        Command::SetActiveBom { settings } => {
            settings
                .validate()
                .map_err(EngineError::InvalidParameters)?;
            let b = state.active_bom.as_mut().ok_or(EngineError::UnknownId)?;
            b.settings = *settings;
            Ok((vec![b.id], vec![b.id], vec![]))
        }
        Command::EditSolutions { design_id, edit } => {
            crate::active_bom::apply(state, design_id, *edit)
                .map_err(|e| EngineError::LibraryImport(e.to_string()))
        }
        Command::GenerateFootprints { tables } => {
            crate::generic::batch::apply_batch(state, &tables)
        }
        Command::PutGeneric { spec, target } => crate::generic::put(state, *spec, target),
        Command::ImportLibraryPart { part } => {
            part.validate()
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            let mut documents = Vec::new();
            let mut objects = Vec::new();
            for mut footprint in std::iter::once(part.footprint).chain(part.alternates) {
                if let Some(v) = footprint.details.view.take() {
                    footprint.details.view = Some(
                        state
                            .footprints
                            .resolve_profile(v, None)
                            .map_err(EngineError::LibraryImport)?,
                    );
                }
                if let Some(existing) = state
                    .footprints
                    .footprints
                    .iter_mut()
                    .find(|f| f.id == footprint.id)
                {
                    if existing == &footprint {
                        continue;
                    }
                    if existing.legend.is_empty()
                        && existing.details == footprint.details
                        && existing.name == footprint.name
                        && existing.pads == footprint.pads
                    {
                        existing.legend = footprint.legend;
                        objects.extend(existing.legend.iter().map(|l| l.id));
                        objects.push(existing.id);
                    } else {
                        return Err(EngineError::LibraryImport(
                            "existing footprint differs; explicit update required".into(),
                        ));
                    }
                } else {
                    objects.push(footprint.id);
                    objects.extend(footprint.pads.iter().map(|p| p.id));
                    objects.extend(footprint.legend.iter().map(|l| l.id));
                    state.footprints.footprints.push(footprint);
                }
                if !documents.contains(&state.footprints.id) {
                    documents.push(state.footprints.id);
                }
            }
            for mut symbol in std::iter::once(part.symbol).chain(part.other_units) {
                if let Some(existing) = state.symbols.symbols.iter_mut().find(|s| {
                    s.id == symbol.id
                        || s.import
                            .as_ref()
                            .zip(symbol.import.as_ref())
                            .is_some_and(|(a, b)| {
                                crate::library::canonical_provider(&a.provider)
                                    == crate::library::canonical_provider(&b.provider)
                                    && a.device_key == b.device_key
                                    && s.unit == symbol.unit
                            })
                }) {
                    // Preserve the recorded provider spelling on re-import of an older project.
                    if let (Some(old), Some(new)) = (&existing.import, &mut symbol.import)
                        && old.provider != new.provider
                        && crate::library::canonical_provider(&old.provider)
                            == crate::library::canonical_provider(&new.provider)
                    {
                        new.provider.clone_from(&old.provider);
                    }
                    if let (Some(old), Some(new)) = (&mut existing.import, &symbol.import)
                        && old.alternate_footprint_ids.is_empty()
                        && !new.alternate_footprint_ids.is_empty()
                    {
                        old.alternate_footprint_ids = new.alternate_footprint_ids.clone();
                        objects.push(existing.id);
                        documents.push(state.symbols.id);
                    }
                    symbol.display.placement_style = existing.display.placement_style;
                    crate::appearance::retain_styles(existing, &mut symbol)?;
                    // A new digest alone is safe. All other differences still
                    // fail the full comparison below and roll back this command.
                    if existing.artwork.iter().any(|g| g.ink.local)
                        && let (Some(old), Some(new)) = (&mut existing.import, &symbol.import)
                        && old.revision != new.revision
                    {
                        old.revision.clone_from(&new.revision);
                        objects.push(existing.id);
                        if !documents.contains(&state.symbols.id) {
                            documents.push(state.symbols.id);
                        }
                    }
                    if existing != &symbol {
                        return Err(EngineError::LibraryImport(
                            "existing device differs; explicit update required".into(),
                        ));
                    }
                } else {
                    documents.push(state.symbols.id);
                    objects.push(symbol.id);
                    objects.extend(symbol.pins.iter().map(|p| p.id));
                    objects.extend(symbol.artwork.iter().map(|g| g.id));
                    state.symbols.symbols.push(symbol);
                }
            }
            eda_format::project_io::validate_project(state)
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            Ok((objects, documents, vec![]))
        }
        Command::ReplaceVirtual {
            component_id,
            footprint_id,
            pads,
        } => crate::simulation::virtual_parts::replace(state, component_id, footprint_id, pads)
            .map_err(|e| EngineError::LibraryImport(e.to_string())),
        Command::PutSimulationSymbol { symbol, placement } => {
            let key = symbol.id;
            if !symbol.simulation_only() || symbol.unit.is_some() || symbol.pins.is_empty() ||
                placement.as_deref().is_some_and(|cmd|!matches!(cmd,Command::AddComponent{symbol_id,footprint_id:None,catalog_part:None,..} if *symbol_id==key)){
                return Err(EngineError::InvalidGeometry)
            }
            for m in &symbol.import.as_ref().unwrap().spice_models {
                crate::simulation::spice::definition(m)
                    .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            }
            let mut docs = vec![];
            if let Some(old) = state.symbols.symbols.iter().find(|s| s.id == key) {
                if old != symbol.as_ref() {
                    return Err(EngineError::LibraryImport(
                        "Simulation symbol changed · select again".into(),
                    ));
                }
            } else {
                state.symbols.symbols.push(*symbol);
                docs.push(state.symbols.id);
            }
            let (mut ids, mut changes, pending) = if let Some(cmd) = placement {
                apply_with_binding(state, *cmd, optimize_wires, false)?
            } else {
                Default::default()
            };
            if !docs.is_empty() {
                ids.push(key);
                changes.extend(docs);
            }
            eda_format::project_io::validate_project(state)
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            Ok((ids, changes, pending))
        }
        Command::PlaceLibrarySnapshot {
            definition,
            placement,
        } => {
            if !matches!(&*placement, Command::AddComponent {symbol_id, footprint_id:None,catalog_part:None,..} if *symbol_id == definition.symbol.id)
            {
                return Err(EngineError::InvalidGeometry);
            }
            let added = definition
                .acquire(state)
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            let (mut ids, mut docs, pending) =
                apply_with_binding(state, *placement, optimize_wires, false)?;
            if added {
                ids.push(definition.symbol.id);
                docs.extend([state.symbols.id, state.manifest.id]);
            }
            eda_format::project_io::validate_project(state)
                .map_err(|e| EngineError::LibraryImport(e.to_string()))?;
            Ok((ids, docs, pending))
        }
        Command::AddComponent {
            catalog_part,
            package_id,
            mirrored,
            cut_wire,
            footprint_id,
            sheet_id,
            symbol_id,
            position,
            rotation,
            designator,
            value,
        } => {
            valid_rotation(rotation)?;
            if !state.schematic.sheets.iter().any(|s| s.id == sheet_id) {
                return Err(EngineError::UnknownId);
            }
            let symbol = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            let id = Id::new_v4();
            let is_generic = crate::generic::family_of(symbol).is_some();
            if is_generic {
                crate::generic::validate_value(symbol, &value)?;
            }
            let mut changed = vec![id];
            if let Some(fp) = footprint_id
                && symbol.import.as_ref().is_some_and(|o| {
                    o.provider != crate::fixture::STARTER_PROVIDER
                        && !(o.provider == "kicad-symbol" && o.footprint_id.is_nil())
                        && o.footprint_id != fp
                        && !o.alternate_footprint_ids.contains(&fp)
                })
            {
                return Err(EngineError::MissingLibraryObject);
            }
            let footprint_id = footprint_id.or_else(|| {
                symbol
                    .import
                    .as_ref()
                    .filter(|o| bind && !o.footprint_id.is_nil())
                    .map(|o| o.footprint_id)
            });
            if let Some(selected) = catalog_part
                && !state.symbols.catalog_parts.iter().any(|p| {
                    p.id == selected
                        && p.symbol_id == symbol_id
                        && Some(p.footprint_id) == footprint_id
                        && p.resistor.value_label() == value
                })
            {
                return Err(EngineError::LibraryImport(
                    "Selected catalog part differs from placement".into(),
                ));
            }
            if let Some(fp_id) = footprint_id {
                let fp = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == fp_id)
                    .ok_or(EngineError::MissingLibraryObject)?;
                bind_library_pins(symbol, fp, id, &mut state.schematic.bindings, &mut changed)?;
            }
            let package_id = match (symbol.unit, package_id) {
                (Some(unit), Some(package)) => {
                    let siblings: Vec<_> = state
                        .schematic
                        .components
                        .iter()
                        .filter(|c| c.package_id == Some(package))
                        .collect();
                    if siblings.is_empty()
                        || siblings.iter().any(|c| {
                            state
                                .symbols
                                .symbols
                                .iter()
                                .any(|s| s.id == c.symbol_id && s.overlaps_unit(symbol))
                                || c.designator != designator
                                || c.value != value
                                || c.footprint_id != footprint_id
                                || !state.symbols.symbols.iter().any(|s| {
                                    s.id == c.symbol_id
                                        && s.unit.is_some_and(|u| u.family == unit.family)
                                })
                        })
                    {
                        return Err(EngineError::LibraryImport(
                            "Unit unavailable or package properties differ".into(),
                        ));
                    }
                    Some(package)
                }
                (Some(_), None) => Some(Id::new_v4()),
                (None, None) => None,
                (None, Some(_)) => return Err(EngineError::InvalidGeometry),
            };
            let exclude_from_sim = symbol.simulation_excluded_by_default();
            let locked_by_default = symbol.unit.is_some_and(|u| u.locked_by_default);
            let position = position.to_native()?;
            if let Some(wire) = cut_wire {
                changed.extend(crate::wire_insert::cut(
                    state,
                    sheet_id,
                    symbol_id,
                    position,
                    (rotation, mirrored),
                    wire,
                )?);
            }
            let mut part_options = package_id
                .and_then(|id| {
                    state
                        .schematic
                        .components
                        .iter()
                        .find(|c| c.package_id == Some(id))
                })
                .map(|c| c.part_options.clone())
                .unwrap_or_default();
            // A common terminal represents the same electrical pin on each unit.
            // Never inherit another gate's display labels, visibility or dedicated pins.
            let mut inherited = std::mem::take(&mut part_options.pin_assignments);
            if let Some(sym) = state.symbols.symbols.iter().find(|s| s.id == symbol_id) {
                for pin in sym.pins.iter().filter(|p| p.shared) {
                    if let Some(active) = inherited.remove(&pin.number).and_then(|a| a.active) {
                        part_options
                            .pin_assignments
                            .entry(pin.number.clone())
                            .or_default()
                            .active = Some(active);
                    }
                }
            }
            part_options.no_connect.clear();
            part_options.class_name.clear();
            part_options.source_classes.clear();
            part_options.fields.clear();
            part_options.field_values.clear();
            part_options.exclude_from_sim = exclude_from_sim;
            part_options.locked = false;
            part_options.swap_groups = None;
            part_options.comment = None;
            part_options.hide_comment = false;
            part_options.hide_designator = false;
            part_options.hide_value = false;
            part_options.designator_offset = None;
            part_options.value_offset = None;
            part_options.designator_rotation = None;
            part_options.value_rotation = None;
            part_options.lock_part = locked_by_default;
            part_options.catalog_part = catalog_part;
            if let Some(s) = state.symbols.symbols.iter().find(|v| v.id == symbol_id) {
                if let Some(h) = &s.display.hardware {
                    h.apply(&mut part_options);
                }
                crate::parameters::primary_visibility(s, &mut part_options);
            }
            if is_generic && catalog_part.is_none() {
                part_options.generic = Some(Default::default());
            }
            state.schematic.components.push(Component {
                part_options,
                package_id,
                mirrored,
                id,
                sheet_id,
                symbol_id,
                position,
                rotation,
                designator,
                value,
                footprint_id,
            });
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::SetPlacementMode { symbol_id } => {
            let u = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == symbol_id && !s.pins.is_empty())
                .and_then(|s| s.unit)
                .ok_or(EngineError::MissingLibraryObject)?;
            let root = state
                .symbols
                .symbols
                .iter_mut()
                .find(|s| s.id == u.family)
                .ok_or(EngineError::MissingLibraryObject)?;
            root.display.placement_style = (u.style != 1).then_some(u.style);
            Ok((vec![root.id], vec![state.symbols.id], vec![]))
        }
        Command::SetGraphicalMode {
            component_ids,
            style,
        } => {
            let mut changed = vec![];
            for id in component_ids {
                changed.extend(crate::multipart_modes::switch(state, id, style)?);
            }
            let docs = if changed.is_empty() {
                vec![]
            } else {
                vec![state.schematic.id]
            };
            Ok((changed, docs, vec![]))
        }
        Command::UpdateLibraryUnits { family_id, units } => Ok((
            crate::multipart::update_definitions(state, family_id, units)?,
            vec![state.symbols.id],
            vec![],
        )),
        Command::SetSchematicAppearance { edits } => crate::appearance::apply(state, edits),
        Command::EditParameter {
            component_id,
            field,
            reset,
        } => {
            let c = state
                .schematic
                .components
                .iter_mut()
                .find(|v| v.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            let sym = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == c.symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            let o = &mut c.part_options;
            let previous = crate::parameters::fields(sym, o)
                .find(|f| f.id == field.id)
                .ok_or(EngineError::UnknownId)?;
            let old_value = o.field_values.get(&previous.id).unwrap_or(&previous.value);
            let ordinary = matches!(
                crate::parameters::role(previous),
                CaptionField::Parameter(_)
            );
            if o.locked
                || reset && previous.locked
                || field.key != previous.key
                || ((previous.locked || !ordinary)
                    && (field.name != previous.name || (!reset && field.value != *old_value)))
            {
                return Err(EngineError::LibraryImport(
                    "Unlock the parameter before changing its name or value".into(),
                ));
            }
            if reset && !sym.display.fields.iter().any(|v| v.id == field.id) {
                return Err(EngineError::MissingLibraryObject);
            }
            if !reset
                && (field.name.trim().is_empty()
                    || field.name.contains(char::is_control)
                    || field.name != previous.name
                        && crate::parameters::fields(sym, o)
                            .any(|v| v.name.eq_ignore_ascii_case(&field.name))
                    || field.value != *old_value && field.value.contains(char::is_control)
                    || !field.valid())
            {
                return Err(EngineError::InvalidGeometry);
            }
            let moved = field.offset != previous.offset
                || field.rotation != previous.rotation
                || field.automatic != previous.automatic;
            if ordinary && !reset && field.value != *old_value {
                if field.key == "Component Class"
                    && let Some(raw) = o.source_classes.last_mut()
                {
                    raw.clone_from(&field.value)
                }
                o.field_values.insert(field.id, field.value.clone());
            }
            if moved || reset {
                crate::parameters::project_position(o, &field, !reset && !field.automatic);
            }
            o.fields.retain(|v| v.id != field.id);
            if !reset {
                o.fields.push(*field);
            }
            crate::parameters::primary_visibility(sym, o);
            Ok((vec![component_id], vec![state.schematic.id], vec![]))
        }
        Command::SetSchematicCaptions { placements } => {
            let mut changed = Vec::new();
            for (id, field, position, angle) in placements {
                if set_caption(state, id, field, Some(position.to_native()?), Some(angle))? {
                    changed.push(id);
                }
            }
            changed.sort_unstable();
            changed.dedup();
            let docs = if changed.is_empty() {
                vec![]
            } else {
                vec![state.schematic.id]
            };
            Ok((changed, docs, vec![]))
        }
        Command::SetSchematicTextPositions { positions } => {
            let mut changed = Vec::new();
            for (id, field, position) in positions {
                if set_text_position(state, id, field, Some(position.to_native()?))? {
                    changed.push(id);
                }
            }
            changed.sort_unstable();
            changed.dedup();
            let docs = if changed.is_empty() {
                vec![]
            } else {
                vec![state.schematic.id]
            };
            Ok((changed, docs, vec![]))
        }
        Command::SetSchematicTextPosition {
            object_id,
            field,
            position,
        } => {
            let changed = set_text_position(
                state,
                object_id,
                field,
                position.map(|p| p.to_native()).transpose()?,
            )?;
            Ok((
                vec![object_id],
                if changed {
                    vec![state.schematic.id]
                } else {
                    vec![]
                },
                vec![],
            ))
        }
        Command::SetSymbolMode { component_id, mode } => {
            let c = state
                .schematic
                .components
                .iter_mut()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            let symbol = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id);
            if !symbol.is_some_and(crate::generic::supports_modes) {
                return Err(EngineError::LibraryImport(
                    "No alternate display mode for this symbol".into(),
                ));
            }
            if c.part_options.symbol_mode == mode {
                return Ok(Default::default());
            }
            c.part_options.symbol_mode = mode;
            Ok((vec![component_id], vec![state.schematic.id], vec![]))
        }
        Command::SetPartOptions {
            component_id,
            options,
        } => {
            let source = state
                .schematic
                .components
                .iter()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            let old = &source.part_options;
            if old.jumper != options.jumper || old.pin_connections != options.pin_connections {
                let mut updated = source.clone();
                updated.part_options = options.clone();
                crate::connections::check_part(
                    state,
                    &updated,
                    source.footprint_id,
                    options.jumper,
                    &options.pin_connections,
                )?;
            }
            if options.jumper && (!options.on_board() || options.exclude_from_bom) {
                return Err(EngineError::Signal(
                    "Jumpers require a PCB footprint and BOM participation.".into(),
                ));
            }
            if old.pin_assignments != options.pin_assignments && old.locked {
                return Err(EngineError::LibraryImport(format!(
                    "Unlock {} before editing pins.",
                    source.designator
                )));
            }
            let mut common_changes = vec![];
            if source.package_id.is_some()
                && old.pin_assignments != options.pin_assignments
                && let Some(sym) = state
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == source.symbol_id)
            {
                for pin in sym.pins.iter().filter(|p| p.shared) {
                    let before = old
                        .pin_assignments
                        .get(&pin.number)
                        .and_then(|a| a.active.as_ref());
                    let after = options
                        .pin_assignments
                        .get(&pin.number)
                        .and_then(|a| a.active.as_ref());
                    if before != after {
                        common_changes.push((pin.number.clone(), after.cloned()));
                    }
                }
            }
            if old.linked_hardware != options.linked_hardware
                || old.mechanical != options.mechanical
                || (options.linked_hardware && options.jumper)
            {
                return Err(EngineError::LibraryImport(
                    "Keep the original electrical or pinless binding".into(),
                ));
            }
            let package_changed = old.exclude_from_pos_files != options.exclude_from_pos_files
                || old.reconcile_assembly != options.reconcile_assembly
                || old.schematic_only != options.schematic_only
                || old.dnp != options.dnp
                || old.exclude_from_bom != options.exclude_from_bom;
            if package_changed || old.exclude_from_sim != options.exclude_from_sim {
                if old.locked
                    || package_changed
                        && state.schematic.components.iter().any(|c| {
                            c.physical_id() == source.physical_id() && c.part_options.locked
                        })
                {
                    return Err(EngineError::LibraryImport(
                        "Unlock the affected parts first".into(),
                    ));
                }
                if old.schematic_only != options.schematic_only {
                    if old.mechanical.is_some()
                        || state
                            .symbols
                            .symbols
                            .iter()
                            .find(|s| s.id == source.symbol_id)
                            .is_none_or(|s| {
                                (s.pins.is_empty() && !old.linked_hardware) || s.simulation_only()
                            })
                    {
                        return Err(EngineError::LibraryImport(
                            "Choose an electrical component with pins".into(),
                        ));
                    }
                    if !options.schematic_only
                        && let Some(issue) = crate::eco::links::mapping_issue(state, source)
                    {
                        return Err(EngineError::LibraryImport(format!(
                            "{issue}. Assign a compatible footprint before choosing Standard."
                        )));
                    }
                }
            }
            let c = state
                .schematic
                .components
                .iter_mut()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;

            if options
                .no_connect
                .iter()
                .any(|n| !c.part_options.no_connect.contains(n))
            {
                return Err(EngineError::InvalidGeometry);
            }
            c.part_options
                .no_connect
                .retain(|n| options.no_connect.contains(n));
            if c.part_options.locked && options.class_name != c.part_options.class_name {
                return Err(EngineError::Signal("Unlock this part first".into()));
            }
            c.part_options.jumper = options.jumper;
            c.part_options.pin_connections = options.pin_connections.clone();
            c.part_options.class_name = options.class_name;
            c.part_options.pin_assignments = options.pin_assignments;
            c.part_options.schematic_only = options.schematic_only;
            c.part_options.exclude_from_sim = options.exclude_from_sim;
            c.part_options.exclude_from_pos_files = options.exclude_from_pos_files;
            c.part_options.reconcile_assembly = options.reconcile_assembly;
            c.part_options.exclude_from_bom = options.exclude_from_bom;
            c.part_options.dnp = options.dnp;
            c.part_options.locked = options.locked;
            c.part_options.hide_designator = options.hide_designator;
            c.part_options.hide_value = options.hide_value;
            if let Some(sym) = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id)
                && crate::parameters::apply_visibility(sym, &mut c.part_options)
                && c.part_options.locked
            {
                return Err(EngineError::InvalidGeometry);
            }
            c.part_options.comment = options.comment;
            c.part_options.hide_comment = options.hide_comment;
            c.part_options.lock_value = options.lock_value;
            c.part_options.lock_designator = options.lock_designator;
            if c.package_id.is_none() {
                return Ok((vec![component_id], vec![state.schematic.id], vec![]));
            }
            let pkg = c.package_id;
            c.part_options.lock_part = options.lock_part;
            let mut ids = vec![];
            for p in state
                .schematic
                .components
                .iter_mut()
                .filter(|p| p.package_id == pkg)
            {
                if p.id != component_id {
                    for (n, active) in &common_changes {
                        if state.symbols.symbols.iter().any(|s| {
                            s.id == p.symbol_id
                                && s.pins.iter().any(|pin| pin.shared && pin.number == *n)
                        }) {
                            if p.part_options.locked {
                                return Err(EngineError::LibraryImport(format!(
                                    "Unlock all parts of {} before changing shared pin {n}.",
                                    p.designator
                                )));
                            }
                            let a = p.part_options.pin_assignments.entry(n.clone()).or_default();
                            a.active.clone_from(active);
                            a.unresolved = None;
                        }
                    }
                }
                p.part_options.jumper = options.jumper;
                p.part_options.pin_connections = options.pin_connections.clone();
                p.part_options.schematic_only = options.schematic_only;
                p.part_options.exclude_from_bom = options.exclude_from_bom;
                p.part_options.exclude_from_pos_files = options.exclude_from_pos_files;
                p.part_options.reconcile_assembly = options.reconcile_assembly;
                p.part_options.dnp = options.dnp;
                p.part_options.lock_designator = options.lock_designator;
                p.part_options.matching_id.clone_from(&options.matching_id);
                ids.push(p.id);
            }
            Ok((ids, vec![state.schematic.id], vec![]))
        }
        Command::PackComponents {
            sheet_id,
            strict_matching,
        } => {
            if sheet_id.is_some_and(|id| !state.schematic.sheets.iter().any(|s| s.id == id)) {
                return Err(EngineError::UnknownId);
            }
            let rows = crate::multipart::packing(state, sheet_id, strict_matching);
            let changed = crate::multipart::apply_packing(state, rows)?;
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::InteractiveGateSwap { first, second } => {
            crate::multipart::interactive_pads(state, first, second)?;
            let changed = crate::multipart::stage_board_swap(state, first, second)?;
            Ok((changed, vec![state.pcb.id], vec![]))
        }
        Command::StageBoardGateSwap { first, second } => {
            let changed = crate::multipart::stage_board_swap(state, first, second)?;
            Ok((changed, vec![state.pcb.id], vec![]))
        }
        Command::ResolveBoardGateSwap {
            board_component_id,
            back_annotate,
        } => {
            let board = state
                .pcb
                .components
                .iter()
                .find(|c| c.id == board_component_id)
                .ok_or(EngineError::UnknownId)?;
            let swap = board.pending_gate_swap.ok_or(EngineError::StaleEco)?;
            let mut changed = vec![board_component_id];
            let mut docs = vec![state.pcb.id];
            if back_annotate {
                let current = |id| {
                    state
                        .schematic
                        .components
                        .iter()
                        .find(|c| c.id == id && c.physical_id() == board.source_component_id)
                        .map(|c| c.symbol_id)
                };
                if current(swap.first) != Some(swap.first_symbol)
                    || current(swap.second) != Some(swap.second_symbol)
                {
                    return Err(EngineError::StaleEco);
                }
                let (ids, _, _) = apply(
                    state,
                    Command::SwapPackageUnits {
                        first: swap.first,
                        second: swap.second,
                    },
                )?;
                crate::multipart::check_board_assignments(state, swap.first, swap.second)?;
                changed.extend(ids);
                docs.push(state.schematic.id);
            }
            state
                .pcb
                .components
                .iter_mut()
                .find(|c| c.id == board_component_id)
                .unwrap()
                .pending_gate_swap = None;
            Ok((changed, docs, vec![]))
        }
        Command::SwapPackageUnits { first, second } => {
            let indices = [first, second]
                .map(|id| state.schematic.components.iter().position(|p| p.id == id));
            let [Some(a), Some(b)] = indices else {
                return Err(EngineError::UnknownId);
            };
            let (left, right) = (
                &state.schematic.components[a],
                &state.schematic.components[b],
            );
            if a == b
                || left.package_id.is_none()
                || left.package_id != right.package_id
                || left.part_options.locked
                || right.part_options.locked
                || left.part_options.lock_part
                || right.part_options.lock_part
                || !crate::multipart::interchangeable(state, left.symbol_id, right.symbol_id)
            {
                return Err(EngineError::LibraryImport(
                    "Select two interchangeable, unlocked gates in the same package".into(),
                ));
            }
            crate::signals::check_gates(state, left, right)?;
            let (sa, sb) = (left.symbol_id, right.symbol_id);
            // Preserve explicit occurrence overrides. If the other symbol has
            // no equivalent default, carry its validated declaration across too.
            let overrides = [
                left.part_options.swap_groups.clone(),
                right.part_options.swap_groups.clone(),
            ];
            let mut ids = crate::multipart::rebind(state, a, sb)?;
            ids.extend(crate::multipart::rebind(state, b, sa)?);
            for (i, source, override_group) in [
                (a, sb, overrides[1].as_ref()),
                (b, sa, overrides[0].as_ref()),
            ] {
                let options = &mut state.schematic.components[i].part_options;
                if options.swap_groups.is_none()
                    && let Some(group) = override_group
                    && state.symbols.swap_groups.get(&source) != Some(group.as_ref())
                {
                    options.swap_groups = Some(group.clone());
                }
            }
            Ok((ids, vec![state.schematic.id], vec![]))
        }
        Command::SetComponentUnit {
            component_id,
            symbol_id,
        } => {
            let source = state
                .schematic
                .components
                .iter()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            let symbol = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            let unit = symbol.unit.ok_or(EngineError::InvalidGeometry)?;
            if source.package_id.is_none()
                || symbol.pins.is_empty()
                || !state.symbols.symbols.iter().any(|s| {
                    s.id == source.symbol_id && s.unit.is_some_and(|u| u.family == unit.family)
                })
                || state.schematic.components.iter().any(|c| {
                    c.id != component_id
                        && c.package_id == source.package_id
                        && state
                            .symbols
                            .symbols
                            .iter()
                            .any(|s| s.id == c.symbol_id && s.overlaps_unit(symbol))
                })
            {
                return Err(EngineError::LibraryImport(
                    "Choose a free part of the same package".into(),
                ));
            }
            if source.symbol_id == symbol_id {
                return Ok((vec![], vec![], vec![]));
            }
            // Whole-package representations spanning multiple dedicated parts
            // still require the distinct part-reassignment workflow.
            let old = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == source.symbol_id)
                .ok_or(EngineError::MissingLibraryObject)?;
            if old.unit.is_some_and(|u| u.same_slot(unit))
                && !state.symbols.symbols.iter().any(|other| {
                    other.unit.is_some_and(|u| {
                        u.family == unit.family && u.number != unit.number && u.style == 1
                    }) && (old.overlaps_unit(other) || symbol.overlaps_unit(other))
                })
            {
                let ids = crate::multipart_modes::switch(state, component_id, unit.style)?;
                return Ok((ids, vec![state.schematic.id], vec![]));
            }
            if source.part_options.lock_part {
                return Err(EngineError::LibraryImport(
                    "Unlock the part before reassignment".into(),
                ));
            }
            let index = state
                .schematic
                .components
                .iter()
                .position(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            let changed = crate::multipart::rebind(state, index, symbol_id)?;
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::SetComponent {
            component_id,
            designator,
            value,
            footprint_id,
        } => {
            if let Some(Some(id)) = footprint_id
                && !state
                    .footprints
                    .footprints
                    .iter()
                    .any(|footprint| footprint.id == id)
            {
                return Err(EngineError::MissingLibraryObject);
            }
            let package = state
                .schematic
                .components
                .iter()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?
                .physical_id();
            let mut changed = Vec::new();
            for component in state
                .schematic
                .components
                .iter_mut()
                .filter(|c| c.physical_id() == package)
            {
                if component.part_options.locked {
                    return Err(EngineError::LibraryImport(
                        "Unlock component before editing".into(),
                    ));
                }
                if component.part_options.lock_value
                    && value.as_ref().is_some_and(|v| v != &component.value)
                {
                    return Err(EngineError::LibraryImport(
                        "Unlock Comment before changing its value".into(),
                    ));
                }
                if component.part_options.lock_designator
                    && designator
                        .as_ref()
                        .is_some_and(|name| name != &component.designator)
                {
                    return Err(EngineError::LibraryImport(
                        "Unlock designator before renaming".into(),
                    ));
                }
                if component.part_options.mechanical.is_some() && footprint_id.flatten().is_some() {
                    return Err(EngineError::InvalidGeometry);
                }
                let symbol = state
                    .symbols
                    .symbols
                    .iter()
                    .find(|s| s.id == component.symbol_id);
                if symbol.is_some_and(|s| s.simulation_only()) && footprint_id.flatten().is_some() {
                    return Err(EngineError::LibraryImport(
                        "Replace virtual part and confirm terminal mapping first".into(),
                    ));
                }
                if let Some(Some(fp)) = footprint_id
                    && let Some(symbol) = symbol
                    && let Some(target) = state.footprints.footprints.iter().find(|f| f.id == fp)
                    && (target.details.mounting_hole || component.part_options.linked_hardware)
                    && !target.valid_mounting_hole(symbol)
                {
                    return Err(EngineError::LibraryImport(
                        "Keep the matching electrical or pinless footprint type".into(),
                    ));
                }
                let generic_symbol = symbol.and_then(crate::generic::family_of).is_some();
                if let Some(Some(fp)) = footprint_id
                    && !component.part_options.jumper
                    && (component.package_id.is_some()
                        || generic_symbol
                        || component.part_options.generic.is_some())
                    && symbol.and_then(|s| s.import.as_ref()).is_some_and(|o| {
                        !(o.provider == "kicad-symbol" && o.footprint_id.is_nil())
                            && o.footprint_id != fp
                            && !o.alternate_footprint_ids.contains(&fp)
                    })
                {
                    return Err(EngineError::LibraryImport(
                        "Choose a footprint mapped to the package pin inventory".into(),
                    ));
                }
                if let Some(value) = &value
                    && *value != component.value
                    && let Some(symbol) = symbol
                {
                    crate::generic::validate_value(symbol, value)?;
                }
                let component_id = component.id;
                changed.push(component_id);
                if let Some(name) = designator.clone() {
                    component.designator = name;
                }
                if value.as_ref().is_some_and(|v| v != &component.value)
                    || footprint_id.is_some_and(|fp| fp != component.footprint_id)
                {
                    invalidate_order(component, generic_symbol);
                }
                if let Some(value) = value.clone() {
                    component.value = value;
                }
                let changed_footprint =
                    footprint_id.is_some_and(|binding| binding != component.footprint_id);
                if let Some(binding) = footprint_id {
                    component.footprint_id = binding;
                }
                if changed_footprint {
                    changed.extend(
                        state
                            .schematic
                            .bindings
                            .iter()
                            .filter(|binding| binding.component_id == component_id)
                            .map(|binding| binding.id),
                    );
                    state
                        .schematic
                        .bindings
                        .retain(|binding| binding.component_id != component_id);
                    if let Some(id) = component.footprint_id
                        && let Some(symbol) = state
                            .symbols
                            .symbols
                            .iter()
                            .find(|s| s.id == component.symbol_id)
                        && (component.part_options.jumper
                            || symbol.import.as_ref().is_some_and(|o| {
                                o.footprint_id == id || o.alternate_footprint_ids.contains(&id)
                            })
                            || state
                                .manifest
                                .extensions
                                .get("extension.kicad_libraries")
                                .is_some_and(|sources| {
                                    sources.contains_key(&id.to_string())
                                        || sources.contains_key(&symbol.id.to_string())
                                }))
                    {
                        let fp = state
                            .footprints
                            .footprints
                            .iter()
                            .find(|f| f.id == id)
                            .ok_or(EngineError::MissingLibraryObject)?;
                        bind_library_pins(
                            symbol,
                            fp,
                            component_id,
                            &mut state.schematic.bindings,
                            &mut changed,
                        )?;
                    }
                }
            }
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::OrientSchematicSelection {
            object_ids,
            transform,
            keep_connections,
        } => Ok((
            crate::schematic_selection::plan(
                state,
                &object_ids,
                transform,
                keep_connections,
                DragOptions::on_sheet(optimize_wires),
                None,
            )?,
            vec![state.schematic.id],
            vec![],
        )),
        Command::RepositionSchematicSelection {
            object_ids,
            transform,
            keep_connections,
        } => Ok((
            crate::schematic_selection::reposition_with_options(
                state,
                &object_ids,
                transform,
                keep_connections,
                DragOptions::on_sheet(optimize_wires),
            )?,
            vec![state.schematic.id],
            vec![],
        )),
        Command::SmartPaste {
            set,
            sheet_id,
            transform,
        } => Ok((
            set.paste(state, sheet_id, transform)?,
            vec![state.schematic.id],
            vec![],
        )),
        Command::PasteSchematicSelection {
            block,
            sheet_id,
            transform,
            reset_designators,
        } => {
            let libraries = block
                .portable()
                .then(|| (state.symbols.clone(), state.footprints.clone()));
            let ids = block.paste(state, sheet_id, transform, reset_designators)?;
            let mut docs = vec![state.schematic.id];
            if let Some((symbols, footprints)) = libraries {
                if state.symbols != symbols {
                    docs.push(state.symbols.id);
                }
                if state.footprints != footprints {
                    docs.push(state.footprints.id);
                }
            }
            Ok((ids, docs, vec![]))
        }
        Command::TransformSchematicComponent {
            component_id,
            position,
            rotation,
            mirrored,
            wiring,
            snap_grid_native,
        } => {
            let changed = transform_component_with_options(
                state,
                component_id,
                position.to_native()?,
                rotation,
                mirrored,
                wiring,
                DragOptions {
                    snap_grid_native: Some(snap_grid_native),
                    optimize_wires,
                },
            )?;
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::MoveSchematicComponent {
            component_id,
            position,
            rotation,
            snap_grid_native,
        } => {
            valid_rotation(rotation)?;
            let mirrored = state
                .schematic
                .components
                .iter()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?
                .mirrored;
            apply_with_options(
                state,
                Command::TransformSchematicComponent {
                    component_id,
                    position,
                    rotation,
                    mirrored,
                    wiring: SchematicWiring::Drag,
                    snap_grid_native: snap_grid_native.unwrap_or(196_850),
                },
                optimize_wires,
            )
        }
        Command::SetSheetDrawing {
            sheet_id,
            notes,
            mut graphics,
        } => {
            let old = state
                .schematic
                .sheets
                .iter()
                .find(|p| p.id == sheet_id)
                .ok_or(EngineError::UnknownId)?;
            for i in graphics.iter_mut().filter_map(|g| g.image.as_mut()) {
                if i.data.is_none() {
                    i.data = old
                        .graphics
                        .iter()
                        .filter_map(|g| g.image.as_ref())
                        .find(|g| g.id == i.id && g.sha256 == i.sha256)
                        .and_then(|g| g.data.clone());
                }
            }
            eda_model::schematic::validate_images(
                state
                    .schematic
                    .sheets
                    .iter()
                    .filter(|s| s.id != sheet_id)
                    .flat_map(|s| &s.graphics)
                    .chain(&graphics),
            )
            .map_err(|e| EngineError::InvalidParameters(format!("{e:#}")))?;
            if notes.iter().any(|v| !v.valid_note()) || graphics.iter().any(|g| !g.valid()) {
                return Err(EngineError::InvalidGeometry);
            }
            let sheet = state
                .schematic
                .sheets
                .iter_mut()
                .find(|p| p.id == sheet_id)
                .ok_or(EngineError::UnknownId)?;
            // Drawings are revision-bound, ordered records. Require an explicit
            // unlock before an edit or deletion, including via whole-sheet MCP.
            let mut text = notes.iter();
            for old in sheet.notes.iter().filter(|t| t.locked()) {
                let mut unlocked = old.clone();
                unlocked.sheet.as_mut().unwrap().locked = false;
                if !text.any(|t| t == old || t == &unlocked) {
                    return Err(EngineError::InvalidParameters(
                        "Unlock text in Properties before editing".into(),
                    ));
                }
            }
            let mut remaining = graphics.iter();
            for old in sheet.graphics.iter().filter(|g| g.style.locked) {
                if !remaining.any(|g| {
                    if g.style.locked {
                        return g == old;
                    }
                    let mut unlocked = old.clone();
                    unlocked.style.locked = false;
                    g == &unlocked
                }) {
                    return Err(EngineError::InvalidParameters(
                        "Unlock drawing in Properties before editing".into(),
                    ));
                }
            }
            sheet.notes = notes;
            sheet.graphics = graphics;
            if sheet.graphics.iter().any(|g| g.image.is_some()) {
                eda_format::project_io::validate_project(state)
                    .map_err(|e| EngineError::InvalidParameters(e.to_string()))?;
            }
            Ok((vec![sheet_id], vec![state.schematic.id], vec![]))
        }
        Command::SetSchematicPage {
            sheet_id,
            width_native,
            height_native,
            page,
        } => {
            if !page.fits(width_native, height_native) {
                return Err(EngineError::InvalidGeometry);
            }
            let sheet = state
                .schematic
                .sheets
                .iter_mut()
                .find(|s| s.id == sheet_id)
                .ok_or(EngineError::UnknownId)?;
            sheet.width = width_native;
            sheet.height = height_native;
            let mut page = page;
            page.document_blank = page.document_number.is_empty()
                && (sheet.page.document_blank || !sheet.page.document_number.is_empty());
            sheet.page = page;
            Ok((vec![sheet_id], vec![state.schematic.id], vec![]))
        }
        Command::SetSchematicGrid {
            sheet_id,
            snap_grid_native,
            visible_grid,
        } => {
            if !(19_685..=3_937_008).contains(&snap_grid_native) {
                return Err(EngineError::InvalidGeometry);
            }
            let sheet = state
                .schematic
                .sheets
                .iter_mut()
                .find(|sheet| sheet.id == sheet_id)
                .ok_or(EngineError::UnknownId)?;
            sheet.snap_grid_native = snap_grid_native;
            sheet.visible_grid = visible_grid;
            Ok((vec![sheet_id], vec![state.schematic.id], vec![]))
        }
        Command::DeleteSchematicSelection { mut object_ids } => {
            if state
                .schematic
                .sheets
                .iter()
                .flat_map(|p| &p.symbols)
                .any(|sym| object_ids.contains(&sym.id) && state.schematic.repeated(sym.child))
            {
                return Err(EngineError::Hierarchy("Cannot delete a repeated sheet symbol here. Undo placement to remove a newly added occurrence.".into()));
            }
            let mut drawings = object_ids.clone();
            for sheet in &mut state.schematic.sheets {
                for group in std::iter::once(&mut sheet.ports)
                    .chain(sheet.symbols.iter_mut().map(|s| &mut s.entries))
                {
                    group.retain(|p| {
                        !object_ids.contains(&p.id) || {
                            drawings.retain(|id| *id != p.id);
                            false
                        }
                    });
                }
            }
            if drawings.is_empty() && !object_ids.is_empty() {
                return Ok((object_ids, vec![state.schematic.id], vec![]));
            }
            let block = crate::schematic_selection::Block::capture(state, &drawings)?;
            let selected: std::collections::HashSet<_> = object_ids.iter().copied().collect();
            if selected.len() != object_ids.len() {
                return Err(EngineError::InvalidGeometry);
            }
            let sch = &mut state.schematic;
            sch.components.retain(|c| !selected.contains(&c.id));
            for p in &mut sch.sheets {
                if p.masks.iter().any(|m| m.locked && selected.contains(&m.id)) {
                    return Err(EngineError::LibraryImport(
                        "Unlock the compile mask first".into(),
                    ));
                }
                if p.directives
                    .iter()
                    .any(|d| d.locked && selected.contains(&d.id))
                {
                    return Err(EngineError::Signal("Unlock this directive first".into()));
                }
                p.directives.retain(|d| !selected.contains(&d.id));
                p.masks.retain(|m| !selected.contains(&m.id));
                p.buses.retain(|b| !selected.contains(&b.id));
            }
            sch.wires.retain(|w| !selected.contains(&w.id));
            sch.labels.retain(|l| !selected.contains(&l.id));
            sch.junctions.retain(|j| !selected.contains(&j.id));
            sch.bindings.retain(|b| !selected.contains(&b.component_id));
            object_ids.extend(block.bindings.iter().map(|b| b.id));
            Ok((object_ids, vec![sch.id], vec![]))
        }
        Command::DeleteSchematicComponent { component_id } => {
            let before = state.schematic.components.len();
            state
                .schematic
                .components
                .retain(|component| component.id != component_id);
            if before == state.schematic.components.len() {
                return Err(EngineError::UnknownId);
            }
            let mut changed = vec![component_id];
            changed.extend(
                state
                    .schematic
                    .bindings
                    .iter()
                    .filter(|binding| binding.component_id == component_id)
                    .map(|binding| binding.id),
            );
            state
                .schematic
                .bindings
                .retain(|binding| binding.component_id != component_id);
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::PlaceSignalHarness {
            sheet_id,
            vertices,
            harness,
            width_um,
            color,
        } => {
            if !harness.valid() {
                return Err(EngineError::Hierarchy(
                    "Specify a link, type and distinct entry names".into(),
                ));
            }
            let position = vertices
                .first()
                .ok_or(EngineError::InvalidGeometry)?
                .clone();
            let (mut ids, docs, eco) = apply(
                state,
                Command::SetSchematicBus {
                    split: false,
                    sheet_id,
                    vertices,
                    bus_id: None,
                    entry: false,
                    width_um,
                    color,
                },
            )?;
            ids.extend(
                apply(
                    state,
                    Command::PlaceNetLabel {
                        sheet_id,
                        position,
                        name: harness.declaration(),
                    },
                )?
                .0,
            );
            Ok((ids, docs, eco))
        }
        Command::SetDirective { directive } => Ok((
            crate::directives::edit(state, directive)?,
            vec![state.schematic.id],
            vec![],
        )),
        Command::SetCompileMasks { masks } => {
            let sheet_id = masks.first().ok_or(EngineError::UnknownId)?.sheet_id;
            let page = state
                .schematic
                .sheets
                .iter_mut()
                .find(|p| p.id == sheet_id)
                .ok_or(EngineError::UnknownId)?;
            let mut ids = vec![];
            for mut m in masks {
                if !m.valid() || m.sheet_id != sheet_id {
                    return Err(EngineError::InvalidGeometry);
                }
                if m.id.is_nil() {
                    m.id = Id::new_v4();
                    page.masks.push(m);
                } else {
                    let old = page
                        .masks
                        .iter_mut()
                        .find(|a| a.id == m.id)
                        .ok_or(EngineError::UnknownId)?;
                    if old.locked
                        && (eda_model::schematic::CompileMask { locked: true, ..m }) != *old
                    {
                        return Err(EngineError::LibraryImport(
                            "Unlock the compile mask first".into(),
                        ));
                    }
                    *old = m;
                }
                ids.push(m.id);
            }
            Ok((ids, vec![state.schematic.id], vec![]))
        }
        Command::SetSchematicBus {
            split: _,
            sheet_id,
            bus_id,
            entry,
            width_um,
            color,
            vertices,
        } => {
            let page = state
                .schematic
                .sheets
                .iter_mut()
                .find(|p| p.id == sheet_id)
                .ok_or(EngineError::UnknownId)?;
            let id = bus_id.unwrap_or_else(Id::new_v4);
            let bus = eda_model::schematic::Bus {
                id,
                sheet_id,
                entry,
                width_um,
                color,
                vertices: vertices
                    .iter()
                    .map(Coordinate::to_native)
                    .collect::<Result<_, _>>()?,
            };
            if !bus.valid()
                || bus
                    .vertices
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    != bus.vertices.len()
            {
                return Err(EngineError::InvalidGeometry);
            }
            if bus_id.is_some() {
                let old = page
                    .buses
                    .iter_mut()
                    .find(|b| b.id == id && b.entry == entry)
                    .ok_or(EngineError::UnknownId)?;
                *old = bus;
            } else {
                page.buses.push(bus);
            }
            Ok((vec![id], vec![state.schematic.id], vec![]))
        }
        Command::PlaceInterfaceWire {
            sheet_id, vertices, ..
        } => {
            let (mut ids, docs, eco) = apply_with_binding(
                state,
                Command::PlaceWire { sheet_id, vertices },
                optimize_wires,
                bind,
            )?;
            let wire = state.schematic.wires.last().ok_or(EngineError::UnknownId)?;
            for (owner, point, name, io) in crate::hierarchy::wire_entries(state, wire)? {
                ids.push(crate::hierarchy::place_terminal(
                    state, owner, point, &name, io,
                )?);
            }
            Ok((ids, docs, eco))
        }
        Command::PlaceBranchedWire { sheet_id, vertices }
        | Command::PlaceWire { sheet_id, vertices } => {
            if !state.schematic.sheets.iter().any(|s| s.id == sheet_id) {
                return Err(EngineError::UnknownId);
            }
            let points = vertices
                .iter()
                .map(Coordinate::to_native)
                .collect::<Result<Vec<_>, _>>()?;
            if !crate::connectivity::valid_wire(&points) {
                return Err(EngineError::InvalidGeometry);
            }
            let id = Id::new_v4();
            state.schematic.wires.push(Wire {
                width_um: None,
                color: Default::default(),
                id,
                sheet_id,
                vertices: points,
            });
            Ok((vec![id], vec![state.schematic.id], vec![]))
        }
        Command::SetWireVertices { wire_id, vertices } => {
            let points = vertices
                .iter()
                .map(Coordinate::to_native)
                .collect::<Result<Vec<_>, _>>()?;
            let changed = crate::schematic_selection::reshape_wire(state, wire_id, points)?;
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::MoveSchematicWireSegment {
            wire_id,
            segment_index,
            target,
        } => {
            let changed =
                crate::wire_slide::apply(state, wire_id, segment_index, target.to_native()?)?;
            Ok((changed, vec![state.schematic.id], vec![]))
        }
        Command::DeleteWireSegments { segments } => crate::wire_edit::remove(state, segments),
        Command::DeleteSchematicWire { wire_id } => {
            let before = state.schematic.wires.len();
            state.schematic.wires.retain(|wire| wire.id != wire_id);
            if state.schematic.wires.len() == before {
                return Err(EngineError::UnknownId);
            }
            Ok((vec![wire_id], vec![state.schematic.id], vec![]))
        }
        Command::PlaceJunction { sheet_id, position } => {
            if !state
                .schematic
                .sheets
                .iter()
                .any(|sheet| sheet.id == sheet_id)
            {
                return Err(EngineError::UnknownId);
            }
            let point = position.to_native()?;
            if let Some(existing) = state
                .schematic
                .junctions
                .iter()
                .find(|item| item.sheet_id == sheet_id && item.position == point)
            {
                return Ok((vec![existing.id], vec![], vec![]));
            }
            let id = Id::new_v4();
            state.schematic.junctions.push(Junction {
                id,
                sheet_id,
                position: point,
            });
            Ok((vec![id], vec![state.schematic.id], vec![]))
        }
        Command::PlacePowerPort {
            mirrored,
            hide_name,
            sheet_id,
            position,
            style,
            name,
            rotation,
        } => {
            if !state.schematic.sheets.iter().any(|s| s.id == sheet_id) {
                return Err(EngineError::UnknownId);
            }
            let id = Id::new_v4();
            let label = NetLabel {
                style: Default::default(),
                color: Default::default(),
                id,
                sheet_id,
                position: position.to_native()?,
                name: name.unwrap_or_else(|| style.default_name().into()),
                global: style != eda_model::schematic::PowerStyle::Flag,
                power: Some(eda_model::schematic::PowerPort {
                    custom: None,
                    mirrored,
                    hide_name,
                    caption_rotation: None,
                    caption_offset: None,
                    style,
                    rotation,
                }),
            };
            if !label.valid_power(state.manifest.exact_names()) || crate::bus::label(state, &label)
            {
                return Err(EngineError::InvalidGeometry);
            }
            state.schematic.labels.push(label);
            Ok((vec![id], vec![state.schematic.id], vec![]))
        }
        Command::SetPowerPort {
            locked,
            fields,
            color,
            mirrored,
            hide_name,
            label_id,
            position,
            style,
            name,
            rotation,
        } => {
            let label = state
                .schematic
                .labels
                .iter_mut()
                .find(|l| l.id == label_id)
                .ok_or(EngineError::UnknownId)?;
            let mut next = label.clone();
            if next.power.is_none()
                && label.global
                && let Some(style) = style
            {
                if name.as_ref().is_some_and(|n| n != &label.name)
                    || position
                        .as_ref()
                        .is_some_and(|p| p.to_native().ok() != Some(label.position))
                {
                    return Err(EngineError::WireEdit(
                        "Convert the label first, then move or rename the port separately.",
                    ));
                }
                next.power = Some(eda_model::schematic::PowerPort {
                    custom: None,
                    mirrored: false,
                    hide_name: false,
                    caption_rotation: None,
                    caption_offset: None,
                    style,
                    rotation: 0,
                });
            }
            let port = next.power.as_mut().ok_or(EngineError::InvalidGeometry)?;
            if let Some(value) = locked {
                port.custom
                    .as_mut()
                    .ok_or(EngineError::InvalidGeometry)?
                    .locked = value;
            }
            if let Some(rgb) = color {
                next.color = Some(rgb);
            }
            if let Some(edits) = fields {
                let art = port.custom.as_mut().ok_or(EngineError::InvalidGeometry)?;
                for f in edits {
                    let old = art
                        .symbol
                        .display
                        .fields
                        .iter_mut()
                        .find(|v| v.id == f.id)
                        .ok_or(EngineError::UnknownId)?;
                    if f.key != old.key
                        || f.name != old.name
                        || f.value != old.value
                        || f.locked != old.locked
                        || old.locked
                        || !f.valid()
                        || f.automatic
                        || f.auto_orientation.is_some()
                    {
                        return Err(EngineError::InvalidGeometry);
                    }
                    if f.key == "Value" {
                        port.hide_name = f.hidden;
                        if f.offset != old.offset {
                            port.caption_offset = None;
                        }
                        if f.rotation != old.rotation {
                            port.caption_rotation = None;
                        }
                    }
                    *old = f;
                }
            }
            if let Some(v) = hide_name {
                port.hide_name = v;
                if let Some(a) = port.custom.as_mut()
                    && let Some(f) = a
                        .symbol
                        .display
                        .fields
                        .iter_mut()
                        .find(|f| f.key == "Value")
                {
                    f.hidden = v;
                }
            }
            if let Some(v) = mirrored {
                port.mirrored = v;
            }
            if let Some(style) = style {
                if style != eda_model::schematic::PowerStyle::Custom
                    && (style == eda_model::schematic::PowerStyle::Flag) != label.is_power_flag()
                {
                    return Err(EngineError::InvalidGeometry);
                }
                port.style = style;
            }
            if let Some(r) = rotation {
                port.rotation = r;
            }
            if let Some(n) = name {
                next.name = n;
            }
            if let Some(p) = position {
                next.position = p.to_native()?;
            }
            if !next.valid_power(state.manifest.exact_names())
                || (next.power.is_some()
                    && crate::bus::declaration_on(
                        &state.schematic.sheets,
                        state.manifest.exact_names(),
                        next.sheet_id,
                        next.position,
                        &next.name,
                    ))
            {
                return Err(EngineError::InvalidGeometry);
            }
            if next == *label {
                return Ok((vec![label_id], vec![], vec![]));
            }
            *label = next;
            Ok((vec![label_id], vec![state.schematic.id], vec![]))
        }
        Command::PlaceNetLabel {
            sheet_id,
            position,
            name,
        } => {
            crate::bus::check_declaration(&name, state.manifest.exact_names())?;
            if !state.schematic.sheets.iter().any(|s| s.id == sheet_id) {
                return Err(EngineError::UnknownId);
            }
            if !eda_model::schematic::valid_signal(&name, state.manifest.exact_names()) {
                return Err(EngineError::InvalidGeometry);
            }
            let id = Id::new_v4();
            state.schematic.labels.push(NetLabel {
                style: Default::default(),
                color: Default::default(),
                power: None,
                global: false,
                id,
                sheet_id,
                position: position.to_native()?,
                name,
            });
            Ok((vec![id], vec![state.schematic.id], vec![]))
        }
        Command::SetNetLabel {
            label_id,
            name,
            position,
        } => {
            let label = state
                .schematic
                .labels
                .iter_mut()
                .find(|l| l.id == label_id)
                .ok_or(EngineError::UnknownId)?;
            if name.as_ref().is_some_and(|name| {
                !eda_model::schematic::valid_signal(name, state.manifest.exact_names())
            }) {
                return Err(EngineError::InvalidGeometry);
            }
            let position = position
                .map(|p| p.to_native())
                .transpose()?
                .unwrap_or(label.position);
            let name = name.unwrap_or_else(|| label.name.clone());
            if name != label.name {
                crate::bus::check_declaration(&name, state.manifest.exact_names())?;
            }
            if label.position == position && label.name == name {
                return Ok((vec![label_id], vec![], vec![]));
            }
            let next = NetLabel {
                position,
                name,
                ..label.clone()
            };
            if !next.valid_power(state.manifest.exact_names())
                || (next.power.is_some()
                    && crate::bus::declaration_on(
                        &state.schematic.sheets,
                        state.manifest.exact_names(),
                        next.sheet_id,
                        next.position,
                        &next.name,
                    ))
            {
                return Err(EngineError::InvalidGeometry);
            }
            *label = next;
            Ok((vec![label_id], vec![state.schematic.id], vec![]))
        }
        Command::DeleteNetLabel { label_id } => {
            let index = state
                .schematic
                .labels
                .iter()
                .position(|l| l.id == label_id)
                .ok_or(EngineError::UnknownId)?;
            state.schematic.labels.remove(index);
            Ok((vec![label_id], vec![state.schematic.id], vec![]))
        }
        Command::ReplaceRequirements { rows } => {
            crate::requirements::replace(state, rows)?;
            Ok((vec![state.manifest.id], vec![state.manifest.id], vec![]))
        }
        Command::RemoveConstraint { constraint_id } => {
            let index = state
                .manifest
                .constraints
                .iter()
                .position(|c| c.id == constraint_id)
                .ok_or(EngineError::UnknownId)?;
            state.manifest.constraints.remove(index);
            Ok((vec![constraint_id], vec![state.manifest.id], vec![]))
        }
        Command::SetConstraint {
            scope_kind,
            scope_id,
            rule_id,
            value,
            unit,
        } => {
            let supported = matches!(
                rule_id.as_str(),
                "DRC_CLEARANCE"
                    | "DRC_TRACK_WIDTH"
                    | "TRACK_WIDTH_PREFERRED"
                    | "DRC_TRACK_WIDTH_MAX"
                    | "DRC_DRILL_COPPER"
                    | "DRC_BOARD_EDGE"
                    | "DRC_ANNULAR_RING"
                    | "DRC_MIN_HOLE_SIZE"
                    | "DRC_MAX_HOLE_SIZE"
                    | "MASK_EXPANSION_TOP"
                    | "MASK_EXPANSION_BOTTOM"
                    | "PASTE_EXPANSION_TOP"
                    | "PASTE_EXPANSION_BOTTOM"
                    | "DRC_SILK_MASK"
                    | "DRC_SILK_CLEARANCE"
                    | "DRC_SILK_TEXT_WIDTH"
                    | "DRC_MASK_SLIVER"
                    | "DRC_HOLE_CLEARANCE"
                    | "DRC_NET_ANTENNAE"
            );
            let supported = supported || crate::checks::via::RULES.contains(&rule_id.as_str());
            let scoped = (scope_kind == "project" && scope_id == state.manifest.id)
                || (scope_kind == "net"
                    && matches!(
                        rule_id.as_str(),
                        "DRC_TRACK_WIDTH" | "TRACK_WIDTH_PREFERRED" | "DRC_TRACK_WIDTH_MAX"
                    )
                    && state.pcb.nets.iter().any(|net| net.id == scope_id));
            if !supported
                || !scoped
                || !matches!(unit, Unit::Millimeter | Unit::Mil)
                || parse_length(&value, unit).map_or(true, |number| {
                    if rule_id == "DRC_NET_ANTENNAE" {
                        return number < 0;
                    }
                    number <= 0
                        && !matches!(
                            rule_id.as_str(),
                            "MASK_EXPANSION_TOP"
                                | "MASK_EXPANSION_BOTTOM"
                                | "PASTE_EXPANSION_TOP"
                                | "PASTE_EXPANSION_BOTTOM"
                        )
                })
            {
                return Err(EngineError::InvalidGeometry);
            }
            let width_ids = [
                "DRC_TRACK_WIDTH",
                "TRACK_WIDTH_PREFERRED",
                "DRC_TRACK_WIDTH_MAX",
            ];
            if width_ids.contains(&rule_id.as_str()) {
                let limits = width_ids.map(|id| {
                    if id == rule_id {
                        parse_length(&value, unit).ok()
                    } else {
                        state
                            .manifest
                            .constraints
                            .iter()
                            .find(|c| {
                                c.scope_kind == scope_kind
                                    && c.scope_id == scope_id
                                    && c.rule_id == id
                            })
                            .and_then(|c| {
                                parse_length(
                                    &c.value,
                                    if c.unit == "mil" {
                                        Unit::Mil
                                    } else {
                                        Unit::Millimeter
                                    },
                                )
                                .ok()
                            })
                    }
                });
                if !limits.into_iter().flatten().is_sorted() {
                    return Err(EngineError::SlideBlocked(
                        "Minimum, preferred and maximum source widths must be ordered",
                    ));
                }
            }
            if matches!(rule_id.as_str(), "DRC_MIN_HOLE_SIZE" | "DRC_MAX_HOLE_SIZE") {
                let minimum = rule_id == "DRC_MIN_HOLE_SIZE";
                let other = if minimum {
                    "DRC_MAX_HOLE_SIZE"
                } else {
                    "DRC_MIN_HOLE_SIZE"
                };
                if let Some(c) = state
                    .manifest
                    .constraints
                    .iter()
                    .find(|c| c.rule_id == other && c.scope_kind == "project")
                {
                    let other_value = parse_length(
                        &c.value,
                        if c.unit == "mil" {
                            Unit::Mil
                        } else {
                            Unit::Millimeter
                        },
                    )
                    .map_err(|_| EngineError::InvalidGeometry)?;
                    let value =
                        parse_length(&value, unit).map_err(|_| EngineError::InvalidGeometry)?;
                    if minimum && value > other_value || !minimum && value < other_value {
                        return Err(EngineError::InvalidGeometry);
                    }
                }
            }
            let unit = if unit == Unit::Millimeter {
                "mm"
            } else {
                "mil"
            };
            if let Some(existing) = state.manifest.constraints.iter_mut().find(|item| {
                item.scope_kind == scope_kind
                    && item.scope_id == scope_id
                    && item.rule_id == rule_id
            }) {
                existing.value = value;
                existing.unit = unit.into();
                Ok((vec![existing.id], vec![state.manifest.id], vec![]))
            } else {
                let id = Id::new_v4();
                state.manifest.constraints.push(Constraint {
                    id,
                    rule_id,
                    scope_kind,
                    scope_id,
                    value,
                    unit: unit.into(),
                });
                Ok((vec![id], vec![state.manifest.id], vec![]))
            }
        }
        Command::ForOutputJob { job_id, operation } => {
            if !operation.output_edit() && !matches!(*operation, Command::SetDocumentation { .. }) {
                return Err(EngineError::InvalidGeometry);
            }
            state
                .with_job(job_id, |state| {
                    apply_reporting(state, *operation, optimize_wires, bind, teardrop_report)
                })
                .ok_or(EngineError::UnknownId)?
        }
        Command::EditOutputs { edit } => {
            let ids = crate::outputs::edit(state, edit).map_err(EngineError::Output)?;
            Ok((ids.clone(), ids, vec![]))
        }
        Command::SetDocumentation { book } => {
            let ids = crate::publishing::set_book(state, book)
                .map_err(|e| EngineError::Signal(e.to_string()))?;
            Ok((ids.clone(), ids, vec![]))
        }
        Command::SetOutputJob {
            gerber_layers,
            drill_enabled,
            drc_enabled,
        } => {
            if !eda_model::OutputJob::valid_layers(&gerber_layers) {
                return Err(EngineError::InvalidGeometry);
            }
            if gerber_layers.is_empty()
                && state.output_job.layout.as_ref().is_some_and(|l| {
                    l.active
                        .folders
                        .iter()
                        .any(|f| f.links.contains(&eda_model::outputs::Generator::Gerber))
                })
            {
                return Err(EngineError::Output(
                    "Unlink Gerber before clearing every layer".into(),
                ));
            }
            if let Some(l) = &mut state.output_job.layout
                && l.active.all_copper.is_some()
                && gerber_layers != state.output_job.gerber_layers
            {
                l.active.all_copper = Some(false);
            }
            state.output_job.gerber_layers = gerber_layers;
            crate::outputs::link(
                &mut state.output_job,
                eda_model::outputs::Generator::Drill,
                drill_enabled,
            );
            crate::outputs::link(
                &mut state.output_job,
                eda_model::outputs::Generator::Drc,
                drc_enabled,
            );
            state.output_job.drill_enabled = drill_enabled;
            state.output_job.drc_enabled = drc_enabled;
            state
                .output_job
                .check_layout()
                .map_err(|e| EngineError::Output(e.into()))?;
            Ok((vec![state.output_job.id], vec![state.output_job.id], vec![]))
        }
        Command::DragPcbComponent {
            component_id,
            position,
        } => {
            let ids = crate::drag_component(state, component_id, position.to_native()?)?;
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::MovePcbComponent {
            component_id,
            position,
            rotation,
            bottom,
        } => {
            let component = state
                .pcb
                .components
                .iter_mut()
                .find(|c| c.id == component_id)
                .ok_or(EngineError::UnknownId)?;
            component.position = position.to_native()?;
            component.rotation = rotation;
            component.bottom = bottom;
            Ok((vec![component_id], vec![state.pcb.id], vec![]))
        }
        Command::DeformRouteCorner { .. }
        | Command::DragRouteJunction { .. }
        | Command::DragVia { .. }
        | Command::InteractiveDrag { .. }
        | Command::SlideTrackSegment { .. } => {
            let ids = edit_routed_copper(state, &command)?;
            Ok((ids, vec![state.pcb.id], vec![]))
        }
        Command::EditRoutes {
            track_ids,
            action,
            segment_index,
            radius_um,
        } => {
            let changed =
                crate::route_edit::edit(state, track_ids, action, segment_index, radius_um)?;
            let docs = if changed.is_empty() {
                vec![]
            } else {
                vec![state.pcb.id]
            };
            Ok((changed, docs, vec![]))
        }
        Command::UnwindRoutes {
            picks,
            both_directions,
        } => Ok((
            crate::unwind::apply(state, picks, both_directions)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::Teardrops {
            ids,
            remove,
            settings,
        } => {
            let changed =
                crate::teardrops::apply(state, ids.as_deref(), remove, settings, teardrop_report)?;
            let docs = if changed.is_empty() {
                vec![]
            } else {
                vec![state.pcb.id]
            };
            Ok((changed, docs, vec![]))
        }
        Command::ReviseRouting { ids, vias, effort } => {
            let changed = interactive::revise(state, &ids, vias, effort)?;
            let docs = if changed.is_empty() {
                vec![]
            } else {
                vec![state.pcb.id]
            };
            Ok((changed, docs, vec![]))
        }
        Command::RouteStep { step } => step.commit(state),
        Command::GlossTracks => Ok((crate::gloss::board(state), vec![state.pcb.id], vec![])),
        Command::CommitRoute {
            push_obstacles,
            push_vias,
            walkaround,
            loop_removal,
            radius_um,
            auto_neck,
            remove_antennas,
            net_id,
            layer,
            width,
            width_unit,
            vertices,
        } => {
            if !state.pcb.nets.iter().any(|net| net.id == net_id) {
                return Err(EngineError::UnknownId);
            }
            if !state.pcb.board.signal(layer) {
                return Err(EngineError::InvalidGeometry);
            }
            let width_nm = eda_model::dimension::entered_nm(&width, width_unit);
            let width = eda_model::dimension::parse_size(&width, width_unit)
                .map_err(|_| EngineError::InvalidGeometry)?;
            let points = vertices
                .iter()
                .map(Coordinate::to_native)
                .collect::<Result<Vec<_>, _>>()?;
            if width <= 0 || points.len() < 2 || points.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(EngineError::InvalidGeometry);
            }
            let plan = crate::unroute::replacement(
                state,
                net_id,
                (points[0], layer),
                (*points.last().unwrap(), layer),
                loop_removal,
                remove_antennas,
            );
            let id = Id::new_v4();
            state.pcb.tracks.push(Track {
                width_nm,
                locked: false,
                id,
                net_id,
                layer,
                width,
                vertices: points,
            });
            let mut changed = vec![id];
            if auto_neck && (push_obstacles || walkaround) {
                crate::neck::apply(state, &mut changed)?;
            }
            let removed = crate::unroute::replace_if_wide(state, plan, &changed, &[]);
            let created = changed.len();
            finish_route(state, &mut changed, walkaround, push_obstacles, push_vias)?;
            if let Some(radius) = radius_um {
                crate::route_edit::round_route(
                    state,
                    &mut changed,
                    created,
                    eda_model::stack::native_um(radius),
                )?;
            }
            crate::checks::physical::guard(state, &changed)?;
            if remove_antennas && loop_removal != LoopRemoval::Off && radius_um.is_none() {
                let cuts = crate::unroute::trim_interior(state, net_id, &changed[..created], &[]);
                changed.extend(cuts);
            }
            changed.extend(removed);
            Ok((changed, vec![state.pcb.id], vec![]))
        }
        Command::CommitRouteWithVias {
            push_obstacles,
            push_vias,
            walkaround,
            loop_removal,
            radius_um,
            auto_neck,
            remove_antennas,
            net_id,
            width,
            width_unit,
            legs,
        } => {
            if !state.pcb.nets.iter().any(|net| net.id == net_id) {
                return Err(EngineError::UnknownId);
            }
            let width_nm = eda_model::dimension::entered_nm(&width, width_unit);
            let width = eda_model::dimension::parse_size(&width, width_unit)
                .map_err(|_| EngineError::InvalidGeometry)?;
            if width <= 0 || legs.len() < 2 {
                return Err(EngineError::InvalidGeometry);
            }
            let parsed = legs
                .iter()
                .map(|leg| {
                    if !state.pcb.board.signal(leg.layer) {
                        return Err(EngineError::InvalidGeometry);
                    }
                    let points = leg
                        .vertices
                        .iter()
                        .map(Coordinate::to_native)
                        .collect::<Result<Vec<_>, _>>()?;
                    if points.len() < 2 || points.windows(2).any(|pair| pair[0] == pair[1]) {
                        return Err(EngineError::InvalidGeometry);
                    }
                    let w = leg
                        .width
                        .as_deref()
                        .map(|v| eda_model::dimension::parse_size(v, width_unit))
                        .transpose()
                        .map_err(|_| EngineError::InvalidGeometry)?
                        .unwrap_or(width);
                    if w <= 0 {
                        return Err(EngineError::InvalidGeometry);
                    }
                    Ok((leg.layer, points, w))
                })
                .collect::<Result<Vec<_>, EngineError>>()?;
            for (index, pair) in parsed.windows(2).enumerate() {
                let same_layer = pair[0].0 == pair[1].0;
                if pair[0].1.last() != pair[1].1.first()
                    || (same_layer
                        && (legs[index].via.is_some()
                            || (legs[index].width.is_none() && legs[index + 1].width.is_none())))
                {
                    return Err(EngineError::InvalidGeometry);
                }
            }
            if legs.last().is_some_and(|leg| leg.via.is_some()) {
                return Err(EngineError::InvalidGeometry);
            }
            let first = &parsed[0];
            let last = parsed.last().unwrap();
            let plan = crate::unroute::replacement(
                state,
                net_id,
                (first.1[0], first.0),
                (*last.1.last().unwrap(), last.0),
                loop_removal,
                remove_antennas,
            )
            .filter(|plan| {
                !state.pcb.vias.iter().any(|v| {
                    plan.vias.contains(&v.id)
                        && parsed
                            .windows(2)
                            .any(|pair| pair[0].0 != pair[1].0 && pair[1].1[0] == v.position)
                })
            });
            let mut changed = Vec::new();
            for (index, (layer, vertices, leg_width)) in parsed.iter().enumerate() {
                let id = Id::new_v4();
                state.pcb.tracks.push(Track {
                    width_nm: legs[index].width.as_ref().map_or(width_nm, |w| {
                        eda_model::dimension::entered_nm(w, width_unit)
                    }),
                    locked: false,
                    id,
                    net_id,
                    layer: *layer,
                    width: *leg_width,
                    vertices: vertices.clone(),
                });
                changed.push(id);
                let transition = *vertices.last().expect("validated leg");
                if parsed.get(index + 1).is_some_and(|next| next.0 != *layer)
                    && !state.pcb.vias.iter().any(|v| {
                        v.net_id == net_id && v.position == transition && {
                            let mask = state.pcb.board.expand(v.layer_mask);
                            mask & layer.bit() != 0 && mask & parsed[index + 1].0.bit() != 0
                        }
                    })
                {
                    let transition_mask = state.pcb.board.transition(*layer, parsed[index + 1].0);
                    if state.pcb.vias.iter().any(|v| {
                        v.position == transition
                            && state.pcb.board.expand(v.layer_mask)
                                & state.pcb.board.expand(transition_mask)
                                != 0
                    }) {
                        return Err(EngineError::SlideBlocked(
                            "Existing via does not connect both layers on this net",
                        ));
                    }
                    let r = crate::checks::physical::via_effective(state, net_id, transition_mask);
                    let (diameter, drill, diameter_nm, drill_nm) =
                        if let Some(via) = &legs[index].via {
                            let (d, h) = via.dimensions()?;
                            let (dn, hn) = via.nanometres();
                            (d, h, dn, hn)
                        } else {
                            let (d, h) = crate::checks::via::precise_size(
                                &r,
                                *leg_width,
                                crate::checks::via::SizeMode::Preferred,
                            )?;
                            (
                                d.native(),
                                h.native(),
                                Some(d.nm() as i64),
                                Some(h.nm() as i64),
                            )
                        };
                    crate::checks::via::validate_span(
                        state,
                        transition_mask,
                        &r.settings,
                        diameter,
                        drill,
                    )?;
                    let id = Id::new_v4();
                    state.pcb.vias.push(Via {
                        protection: eda_model::pcb::ViaProtection::inherited(),
                        diameter_nm,
                        drill_nm,
                        micro: None,
                        locked: false,
                        testpoints: [false; 4],
                        tented: state.pcb.board.via_tenting,
                        id,
                        net_id,
                        position: transition,
                        diameter,
                        drill,
                        layer_mask: transition_mask,
                    });
                    changed.push(id);
                }
            }
            if auto_neck && (push_obstacles || walkaround) {
                crate::neck::apply(state, &mut changed)?;
            }
            let removed = crate::unroute::replace_if_wide(state, plan, &changed, &[]);
            let created = changed.len();
            finish_route(state, &mut changed, walkaround, push_obstacles, push_vias)?;
            if let Some(radius) = radius_um {
                crate::route_edit::round_route(
                    state,
                    &mut changed,
                    created,
                    eda_model::stack::native_um(radius),
                )?;
            }
            crate::checks::physical::guard(state, &changed)?;
            if remove_antennas && loop_removal != LoopRemoval::Off && radius_um.is_none() {
                let cuts = crate::unroute::trim_interior(state, net_id, &changed[..created], &[]);
                changed.extend(cuts);
            }
            changed.extend(removed);
            Ok((changed, vec![state.pcb.id], vec![]))
        }
        Command::Connections { edit } => crate::connections::apply(state, edit),
        Command::SetComponentLinks { changes } => Ok((
            crate::eco::links::apply(state, changes)?,
            vec![state.pcb.id],
            vec![],
        )),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        } => {
            crate::eco::check_pending_swaps(state)?;
            if proposal.schematic_revision != state.schematic.revision
                || proposal.symbol_revision != state.symbols.revision
                || proposal.footprint_revision != state.footprints.revision
                || proposal.constraint_revision != state.manifest.revision
                || proposal.pcb_revision != state.pcb.revision
            {
                return Err(EngineError::StaleEco);
            }
            crate::eco::verify_selection(state, &proposal, &enabled_row_ids)
                .map_err(EngineError::Signal)?;
            let result = crate::eco::execute_verified(state, &proposal, &enabled_row_ids);
            if !result.executed.is_empty() {
                let mut names = std::collections::HashSet::new();
                let mut nets = std::collections::HashSet::new();
                if state.pcb.components.iter().any(|c| {
                    !c.designator.ends_with('?') && !names.insert(c.designator.to_ascii_uppercase())
                }) || state.pcb.nets.iter().any(|n| !nets.insert(&n.name))
                {
                    return Err(EngineError::Signal(
                        "Duplicate PCB designator or net name. Review the linked changes together."
                            .into(),
                    ));
                }
            }
            if proposal.rows.iter().any(|r| {
                result.executed.contains(&r.id)
                    && matches!(
                        r.operation,
                        crate::eco::EcoOperation::DifferentialPairs { .. }
                    )
            }) && crate::signals::resolve(&crate::channels::expanded(state))?
                != state.pcb.board.signals.pairs
            {
                return Err(EngineError::Signal(
                    "Net assignments changed. Refresh the pair comparison".into(),
                ));
            }
            let documents = if result.executed.is_empty() {
                vec![]
            } else {
                vec![state.pcb.id]
            };
            Ok((result.executed, documents, result.pending))
        }
        Command::Undo { .. } | Command::Redo { .. } => unreachable!("handled before apply"),
    }
}

impl Engine {
    /// Reopen a validated disk snapshot under the existing host lock.
    /// Keep the session identity but invalidate every pre-close revision.
    pub fn reopen_project(&mut self, state: ProjectState) {
        self.drafts = [false; 2];
        self.reload_checkout(state);
    }
    pub(crate) fn reload_checkout(&mut self, state: ProjectState) {
        let next = self.revision.next();
        let drafts = self.drafts;
        *self = Self::new(state);
        self.drafts = drafts;
        self.revision = next;
    }
    pub(crate) fn stage_revision(
        &mut self,
        mut state: ProjectState,
        label: String,
        origin: Origin,
    ) -> Result<(), EngineError> {
        let mut ids = vec![state.manifest.id];
        ids.extend(state.manifest.documents.iter().map(|d| d.id));
        check_job_revisions(&self.state, &ids)?;
        advance_document_revisions(&self.state, &mut state, &ids);
        self.redo.clear();
        let pending_plots = self.record_plot_edits(&state);
        self.undo.push(HistoryItem {
            pending_plots,
            drag: None,
            action: HistoryAction {
                transaction_id: Id::new_v4(),
                label,
                origin,
            },
            state: history::Snapshot::capture(&mut self.state, state, &self.undo),
            changed_document_ids: ids.clone(),
        });
        self.update_dirty(&ids);
        self.revision = self.revision.next();
        Ok(())
    }
}

pub fn migrated_jobs(
    state: &ProjectState,
    before: &[Layer],
    b: &eda_model::Board,
) -> Result<Vec<eda_model::OutputJob>, EngineError> {
    let mut changes = vec![];
    for source in state.jobs() {
        if let Some(job) = migrate_plots(state, source, before, b)? {
            changes.push(job)
        }
    }
    Ok(changes)
}
pub fn migrated_job(
    state: &ProjectState,
    before: &[Layer],
    b: &eda_model::Board,
) -> Result<Option<eda_model::OutputJob>, EngineError> {
    migrate_plots(state, &state.output_job, before, b)
}
fn migrate_plots(
    state: &ProjectState,
    source: &eda_model::OutputJob,
    before: &[Layer],
    b: &eda_model::Board,
) -> Result<Option<eda_model::OutputJob>, EngineError> {
    let mut job = source.clone();
    let mut changed = false;
    // On shrink a legacy subset can suddenly look complete. Remember intent
    // before the missing layers disappear, including inactive profiles.
    let ambiguous = |j: &eda_model::OutputJob| {
        let includes = |l: &Layer| j.gerber_layers.contains(&l.gerber());
        !before.iter().all(includes) && b.layers().iter().all(includes)
    };
    if job.layout.is_none() && ambiguous(&job) {
        job.layout = Some(eda_model::outputs::Layout {
            active: crate::outputs::profile_for(state, source),
            inactive: vec![],
        });
    }
    if let Some(layout) = job.layout.as_mut() {
        if layout.active.all_copper.is_none() && ambiguous(source) {
            layout.active.all_copper = Some(false);
            changed = true;
        }
        for (p, j) in &mut layout.inactive {
            if p.all_copper.is_none() && ambiguous(j) {
                p.all_copper = Some(false);
                changed = true;
            }
        }
    }
    let mut adjust = |job: &mut eda_model::OutputJob,
                      intent: Option<bool>|
     -> Result<(), EngineError> {
        let old = job.gerber_layers.clone();
        job.gerber_layers
            .retain(|s| Layer::from_plot(s).is_none_or(|l| l.bit() & b.mask() != 0));
        if intent.unwrap_or_else(|| before.iter().all(|l| old.contains(&l.gerber()))) {
            let mut ordered = b.layers().into_iter().map(|l| l.gerber());
            for name in &mut job.gerber_layers {
                if Layer::from_plot(name).is_some()
                    && let Some(layer) = ordered.next()
                {
                    *name = layer;
                }
            }
            // Keep new foils beside the last copper slot. Appending after
            // unrelated films moves Bottom past them when a draft is discarded.
            let end = job
                .gerber_layers
                .iter()
                .rposition(|name| Layer::from_plot(name).is_some())
                .map_or(job.gerber_layers.len(), |i| i + 1);
            job.gerber_layers.splice(end..end, ordered);
        }
        if job.gerber_layers != old {
            if job.gerber_layers.is_empty() {
                return Err(EngineError::SlideBlocked(
                    "Select a replacement Gerber layer in each affected Output Job before removing its last layer",
                ));
            }
            changed = true;
        }
        Ok(())
    };
    let intent = job.layout.as_ref().and_then(|l| l.active.all_copper);
    adjust(&mut job, intent)?;
    if let Some(layout) = &mut job.layout {
        for (p, j) in &mut layout.inactive {
            adjust(j, p.all_copper)?
        }
    }

    Ok(changed.then_some(job))
}

impl Command {
    pub fn output_edit(&self) -> bool {
        matches!(
            self,
            Self::SetOutputVariant { .. }
                | Self::SetFabricationOutput { .. }
                | Self::AddJobOutput { .. }
                | Self::SetAssemblyOutput { .. }
                | Self::EditOutputs { .. }
                | Self::SetOutputJob { .. }
        )
    }
}

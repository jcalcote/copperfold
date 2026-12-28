use super::palette::{self, Palette, rgb};
use crate::desktop::surface;
use eda_engine::alignment::symbol_body_corners;
mod active_bom;
mod assembly;
mod automatic_refs;
mod board_move;
mod board_nets;
mod board_reports;
mod board_shape;
mod bus_options;
mod buses;
mod cam;
mod captions;
mod colors;
mod compile_mask;
mod component_editor;
mod copper_lock;
mod cross_select;
mod diagnostics;
mod directives;
mod drawing_layers;
mod eco_dialog;
mod eco_links;
mod eco_nets;
mod fixed;
mod footprint_layers;
mod footprint_library;
mod footprint_manager;
mod free;
mod gestures;
mod graphical;
mod graphics;
mod group;
mod health;
mod hierarchy;
mod history;
mod holes;
pub(crate) mod import_wizard;
mod interactive;
mod jump;
mod jumpers;
mod layouts;
mod library_units;
mod library_updates;
mod measure;
mod mechanical;
mod memory;
mod model_place;
mod model_wizard;
mod mouser_key;
mod multipart;
mod net_labels;
mod net_tools;
mod object_list;
mod offline;
mod outputs;
mod pad_arrays;
mod physical;
mod pin_functions;
mod placement;
mod polygons;
mod primitive;
mod production;
mod project_library;
mod property_context;
mod references;
mod releaser;
mod render3d;
mod route_pick;
mod route_rounding;
mod route_sizes;
mod schematic_blocks;
mod schematic_nets;
mod selection;
mod similar;
mod simulation;
mod simulation_filter;
mod source_control;
mod sourcing;
mod stack;
pub(super) mod symbol_fields;
mod symbol_library;
mod symbol_styles;
mod variants;
mod vertices;
mod wire_settings;
mod wiring;
mod zoom;
use selection::{SchematicFilter, Selection};
mod active_bar;
mod shortcuts;
use shortcuts::Action as EditorAction;
mod batch;
mod copper;
mod designators;
mod documents;
mod file_view;
mod insight;
mod membership;
mod navigation;
mod project_row;
mod rename;
mod validated;
use navigation::EditorView;
mod footprint_batch;
mod guided;
mod layer_sets;
mod layout_tools;
mod pad_stack;
mod panes;
mod planning;
mod room_pick;
mod route_display;
mod route_edit;
mod signal_tools;
mod timing;
mod tuning;
mod windows;
use documents::Documents;
mod alignment;
mod annotation;
mod drawing;
mod drill_plots;
mod drop_feedback;
mod exchange;
mod missing;
mod numbering;
mod pad_masks;
mod panel_groups;
mod panel_tools;
mod parameters;
mod pcb_workspace;
mod plot_setup;
mod preferences;
pub(super) fn manage_missing() -> bool {
    static ACTIVE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ACTIVE.get_or_init(|| {
        preferences::Preferences::load()
            .unwrap_or_default()
            .manage_missing
    })
}
mod probe_report;
mod probe_rules;
mod project_picker;
mod publishing;
mod query_panel;
mod reports;
mod requirements;
pub(crate) mod salvage;
mod sheet_page;
pub(crate) mod startup;
mod templates;
mod testpoints;
use super::library::LibraryBrowser;
use eda_engine::eco::{EcoOperation, EcoProposal};
use eda_engine::{Command, Coordinate, RouteLeg};
use eda_model::{
    DocumentKind, Finding, Id, Layer, Point, ProjectRevision, ProjectState, Severity, Unit,
};
use eda_session::host::Host;
use eda_session::ipc::{Client, Operation};
#[cfg(test)]
use eda_session::owner::SessionMode;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use panel_groups::{DockState, PanelTab};
use pcb_workspace::*;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const MM_PER_MIL: f32 = 0.0254;
const NATIVE_PER_MM: f32 = 50_000_000.0 / 127.0;

fn schematic_length(s: &str, mils: bool) -> Option<i64> {
    let t = s.trim().to_ascii_lowercase();
    let (number, unit) = if let Some(n) = t.strip_suffix("mil") {
        (n, Unit::Mil)
    } else if let Some(n) = t.strip_suffix("mm") {
        (n, Unit::Millimeter)
    } else {
        (t.as_str(), if mils { Unit::Mil } else { Unit::Millimeter })
    };
    eda_model::units::parse_length(number, unit)
        .ok()
        .filter(|v| v.unsigned_abs() <= i64::MAX as u64 / 4)
}

fn grid_native_step(grid_mm: f32) -> i64 {
    ((f64::from(grid_mm) * f64::from(NATIVE_PER_MM)).round() as i64).max(1)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConflictMode {
    Ignore,
    Check,
    Push,
    Walkaround,
    HugNPush,
}

impl ConflictMode {
    fn label(self) -> &'static str {
        match self {
            Self::Ignore => "Ignore Obstacles",
            Self::Check => "Stop At First Obstacle",
            Self::Push => "Push Obstacles",
            Self::Walkaround => "Walkaround Obstacles",
            Self::HugNPush => "HugNPush Obstacles",
        }
    }
    fn choices() -> &'static [Self] {
        &[
            Self::Check,
            Self::Walkaround,
            Self::HugNPush,
            Self::Push,
            Self::Ignore,
        ]
    }
    fn pushes(self) -> bool {
        matches!(self, Self::Push | Self::HugNPush)
    }
    fn walks(self) -> bool {
        matches!(self, Self::Walkaround | Self::HugNPush)
    }
}

#[derive(Clone, Copy)]
enum RouteHandle {
    Segment(Id, usize, Point),
    Corner(Id, usize),
    Junction(Id, Point),
    Via(Id, Point),
}
impl RouteHandle {
    fn id(self) -> Id {
        match self {
            Self::Segment(id, ..)
            | Self::Corner(id, _)
            | Self::Junction(id, _)
            | Self::Via(id, _) => id,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Corner(..) => "Corner · Deform",
            Self::Segment(..) => "Track",
            Self::Junction(..) => "T-junction",
            Self::Via(..) => "Via",
        }
    }

    fn command(
        self,
        grab: Point,
        target: Point,
        mode: ConflictMode,
        zero_miter: bool,
        push_vias: bool,
        options: eda_engine::commands::interactive::Drag,
    ) -> Command {
        let delta = Point::new(target.x - grab.x, target.y - grab.y);
        let edit = match self {
            Self::Corner(track_id, vertex_index) => Command::DeformRouteCorner {
                track_id,
                vertex_index,
                offset: coordinate(delta),
            },
            Self::Segment(track_id, segment_index, pickup) => Command::SlideTrackSegment {
                track_id,
                segment_index,
                offset: coordinate(delta),
                zero_miter,
                push_first: mode == ConflictMode::Push,
                hug_at: (mode.pushes() || mode.walks()).then(|| coordinate(pickup)),
                push_obstacles: mode.pushes(),
                push_vias,
            },
            Self::Junction(track_id, origin) => Command::DragRouteJunction {
                push_obstacles: mode.pushes(),
                push_vias,
                track_id,
                origin: coordinate(origin),
                position: coordinate(Point::new(origin.x + delta.x, origin.y + delta.y)),
            },
            Self::Via(via_id, origin) => Command::DragVia {
                push_obstacles: mode.pushes(),
                push_vias,
                via_id,
                position: coordinate(if target == grab { origin } else { target }),
            },
        };
        Command::InteractiveDrag {
            edit: Box::new(edit),
            options,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    Symbols,
    Footprints,
    Schematic,
    Child(Id),
    Pcb,
    Stackup,
    OutputJob(Id),
    Bom,
    Drawing(Id),
}
impl Tab {
    fn job_id(self) -> Option<Id> {
        if let Self::OutputJob(id) = self {
            Some(id)
        } else {
            None
        }
    }
    fn library(self) -> Option<usize> {
        match self {
            Self::Symbols => Some(0),
            Self::Footprints => Some(1),
            _ => None,
        }
    }
    fn is_design(self) -> bool {
        self.is_schematic() || self == Self::Pcb
    }
    fn is_schematic(self) -> bool {
        matches!(self, Self::Schematic | Self::Child(_))
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Blanket,
    ParameterSet,
    CompileMask,
    Select,
    Component,
    Wire,
    Junction,
    Label,
    Route,
    Unroute,
    UnrouteConnection,
    UnrouteComponent,
    CleanNet,
    Measure,
    MeasurePrimitives,
    ConnectedCopper,
    SelectNet,
    SelectComponentNets,
    SelectPhysical,
    SelectPhysicalLayer,
    SelectComponentConnections,
    SelectConnection,
    NetColor(Option<[u8; 3]>),
    BreakWire,
    Probe,
    EditOutline,
    RedefineOutline,
    MoveOutline,
    MoveBoard,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CornerStyle {
    Arc45,
    Arc90,
    Orthogonal,
    Track45,
    AnyAngle,
}
impl CornerStyle {
    const ROUTING: [Self; 5] = [
        Self::Track45,
        Self::Arc45,
        Self::Orthogonal,
        Self::Arc90,
        Self::AnyAngle,
    ];
    fn curved(self) -> bool {
        matches!(self, Self::Arc45 | Self::Arc90)
    }
    const ALL: [Self; 3] = [Self::Track45, Self::Orthogonal, Self::AnyAngle];
    fn label(self) -> &'static str {
        match self {
            Self::Arc45 => "Track 45 with Arc",
            Self::Arc90 => "Track 90 with Arc",
            Self::Track45 => "Track 45",
            Self::Orthogonal => "Track 90",
            Self::AnyAngle => "Any Angle",
        }
    }
    fn next(self) -> Self {
        match self {
            Self::Arc45 | Self::Arc90 => Self::Track45,
            Self::Track45 => Self::Orthogonal,
            Self::Orthogonal => Self::AnyAngle,
            Self::AnyAngle => Self::Track45,
        }
    }
}

fn corner_path(start: Point, end: Point, style: CornerStyle, forward: bool) -> Vec<Point> {
    if start == end {
        return Vec::new();
    }
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    if dx == 0 || dy == 0 {
        return vec![end];
    }
    let bend = match style {
        CornerStyle::AnyAngle => return vec![end],
        CornerStyle::Orthogonal | CornerStyle::Arc90 => {
            if forward {
                Point::new(end.x, start.y)
            } else {
                Point::new(start.x, end.y)
            }
        }
        CornerStyle::Track45 | CornerStyle::Arc45 => {
            let diagonal = dx.abs().min(dy.abs());
            if dx.abs() == dy.abs() {
                return vec![end];
            }
            let diagonal_x = dx.signum() * diagonal;
            let diagonal_y = dy.signum() * diagonal;
            if forward {
                Point::new(start.x + diagonal_x, start.y + diagonal_y)
            } else {
                Point::new(end.x - diagonal_x, end.y - diagonal_y)
            }
        }
    };
    vec![bend, end]
}

struct ComponentDraft {
    id: Id,
    designator: String,
    value: String,
    footprint_id: Option<Id>,
    conflicted: bool,
}

fn component_lock(ui: &mut egui::Ui, locked: &mut bool, target: &str) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(23., 20.), egui::Sense::click());
    if response.clicked() {
        *locked = !*locked;
    }
    let ink = ui.style().interact_selectable(&response, *locked);
    let center = rect.center();
    let painter = ui.painter();
    painter.rect_filled(rect, 3., ink.bg_fill);
    let body = Rect::from_center_size(center + egui::vec2(0., 2.), egui::vec2(10., 8.));
    painter.rect_filled(body, 1., ink.fg_stroke.color);
    painter.circle_filled(body.center(), 1.4, ink.bg_fill);
    let offset = if *locked { 0. } else { 4. };
    let arch = [
        (-3., -1.),
        (-3., -5.),
        (-1., -7.),
        (1., -7.),
        (3., -5.),
        (3., -1.),
    ];
    painter.add(egui::Shape::line(
        arch.into_iter()
            .map(|(x, y)| center + egui::vec2(x + offset, y))
            .collect(),
        Stroke::new(1.5, ink.fg_stroke.color),
    ));
    response.on_hover_text(format!(
        "{} {target}",
        if *locked { "Unlock" } else { "Lock" }
    ));
}

impl ComponentDraft {
    // The warning changes widget order while editing. Keep text focus and
    // local undo tied to the field, component and project session.
    fn fields(
        &mut self,
        ui: &mut egui::Ui,
        session: Id,
        options: &mut eda_model::schematic::PartOptions,
    ) -> (egui::Response, egui::Response, Option<&'static str>) {
        if self.conflicted {
            ui.colored_label(
                Color32::YELLOW,
                "This part changed in another client. Review before applying.",
            );
        }
        let compact = ui.available_width() < 242.;
        let mut browse = None;
        let mut field = |ui: &mut egui::Ui,
                         label: &str,
                         text: &mut String,
                         hide: &mut bool,
                         locked: &mut bool,
                         reference: bool,
                         owner_locked: bool| {
            let title = if reference { "designator" } else { "value" };
            if compact {
                ui.label(label);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                if !compact {
                    ui.add_sized([75., 20.], egui::Label::new(label));
                }
                let edit = ui
                    .add_enabled(
                        !owner_locked && !*locked,
                        egui::TextEdit::singleline(text)
                            .desired_width((ui.available_width() - 96.).max(32.))
                            .id_salt((title, session, self.id)),
                    )
                    .on_hover_text(if reference {
                        "Package designator"
                    } else {
                        "Component value"
                    });
                if ui
                    .add_enabled(!owner_locked && !*locked, egui::Button::new("…"))
                    .on_hover_text("Smart Edit")
                    .clicked()
                {
                    browse = Some(if reference { "Designator" } else { "Value" });
                }
                ui.add_enabled_ui(!owner_locked, |ui| {
                    let mut visible = !*hide;
                    footprint_layers::visibility_eye(ui, &mut visible, title);
                    *hide = !visible;
                });
                ui.add_enabled_ui(!owner_locked, |ui| {
                    component_lock(
                        ui,
                        locked,
                        if reference {
                            "package designator"
                        } else {
                            "comment"
                        },
                    );
                });
                edit
            })
            .inner
        };
        let name = field(
            ui,
            "Designator",
            &mut self.designator,
            &mut options.hide_designator,
            &mut options.lock_designator,
            true,
            options.locked,
        );
        let value_edit = field(
            ui,
            "Comment",
            &mut self.value,
            &mut options.hide_value,
            &mut options.lock_value,
            false,
            options.locked,
        );
        (name, value_edit, browse)
    }
}

fn sync_component_draft(
    draft: Option<&mut ComponentDraft>,
    previous: Option<&ProjectState>,
    current: &ProjectState,
) {
    let Some(draft) = draft else { return };
    let Some(old) = previous.and_then(|state| {
        state
            .schematic
            .components
            .iter()
            .find(|component| component.id == draft.id)
    }) else {
        return;
    };
    let Some(new) = current
        .schematic
        .components
        .iter()
        .find(|component| component.id == draft.id)
    else {
        return;
    };
    if (old.part_options.generic.is_some() || old.part_options.catalog_part.is_some())
        && (draft.designator != old.designator
            || draft.value != old.value
            || draft.footprint_id != old.footprint_id)
    {
        draft.conflicted = true;
    }
    if draft.designator == old.designator {
        draft.designator = new.designator.clone();
    } else if old.designator != new.designator {
        draft.conflicted = true;
    }
    if draft.value == old.value {
        draft.value = new.value.clone();
    } else if old.value != new.value {
        draft.conflicted = true;
    }
    if draft.footprint_id == old.footprint_id {
        draft.footprint_id = new.footprint_id;
    } else if old.footprint_id != new.footprint_id {
        draft.conflicted = true;
    }
}

pub struct DesktopApp {
    group: group::Group,
    free: free::Files,
    mechanical: mechanical::View3d,
    simulation: simulation::Dashboard,
    stack_ui: stack::Editor,
    pcb_ui: PcbWorkspace,
    client: Client,
    missing: missing::Panel,
    _host: Option<Host>,
    template_edit: Option<Box<templates::EditRequest>>,
    open_requested: Option<std::path::PathBuf>,
    switch_requested: Option<project_picker::Destination>,
    open_notice: Option<String>,
    board_failed: bool,
    preparing: Option<std::thread::JoinHandle<eda_engine::pours::PreparedFill>>,
    state: Option<ProjectState>,
    revision: Option<ProjectRevision>,
    refreshed: Instant,
    tab: Tab,
    documents: Documents,
    panes: panes::Panes,
    bar_choice: [usize; 2],
    clearance_visible: bool,
    command_help: bool,
    views: layer_sets::LayerSets,
    preferences: preferences::Preferences,
    preferences_dialog: preferences::PreferencesDialog,
    customization: Option<shortcuts::Customization>,
    draftsman: Option<publishing::Editor>,
    new_drawing: Option<publishing::NewDocument>,
    publisher: Option<publishing::Editor>,
    drawing: drawing::Editor,
    page_draft: Option<sheet_page::PageDraft>,
    schematic_camera: Option<Camera>,
    pcb_camera: Option<Camera>,
    fit_view: Option<FitTarget>,
    zoom_open: bool,
    restore_view: bool,
    zoom_history: [zoom::ZoomHistory; 2],
    zoom_request: Option<f32>,
    navigation: zoom::Navigation,
    similar: similar::Similar,
    designator_editor: Option<designators::Editor>,
    plotted_legend: bool,
    assembly_overlay: bool,
    graphics: graphics::Graphics,
    primitive: primitive::Editor,
    fixed: fixed::Editor,
    holes: holes::HoleEditor,
    measurement: measure::Measurement,
    via_draft: Option<placement::ViaDraft>,
    pad_masks: Option<pad_masks::PadMasks>,
    object_list: object_list::ObjectList,
    position_draft: Option<placement::PositionDraft>,
    property_context: property_context::Context,
    health: health::Health,
    jump: jump::Jump,
    jumpers: jumpers::Tools,
    jump_marker: Option<(Tab, Point)>,
    focused: Option<(Tab, Point)>,
    drc_dialog: bool,
    picker: Option<project_picker::Picker>,
    resolve: Option<project_picker::Resolve>,
    tool: Tool,

    selection: Selection,
    sch_filter: SchematicFilter,
    pin_panel: pin_functions::Panel,
    component_draft: Option<ComponentDraft>,
    dragging: bool,
    wire_vertex_drag: Option<(Id, usize)>,
    wire_segment_drag: Option<(Id, usize)>,
    drag_free: bool,
    vertex_action: u8,
    middle: bool,
    hugging: u8,
    route_drag: Option<(RouteHandle, Point)>,
    connected_tracks: bool,
    smart_component_snap: bool,
    drag_offset: Point,
    drag_axis: Option<bool>,
    preview_rotation: u16,
    preview_mirrored: bool,
    drag_keep_connections: bool,
    alternate_bend: bool,
    directive: directives::Editor,
    last_directive: Option<Tool>,
    compile_mask: compile_mask::Editor,
    block_editor: schematic_blocks::BlockEditor,
    next_drag_mode: Option<bool>,
    placement_paused: bool,
    placement_options: eda_model::schematic::PartOptions,
    focus_designator: bool,
    repeat_move: bool,
    focus_label_name: bool,
    pause_position: Point,
    symbol: Option<Id>,
    unit_editor: Option<library_units::UnitEditor>,
    manual_swap: Option<multipart::ManualSwap>,
    gate_swap: Option<(Id, Id, ProjectRevision)>,
    review_back_annotation: bool,

    part_change: Option<(Id, Id, ProjectRevision)>,
    foreign: Option<project_library::Foreign>,
    foreign_history: HashMap<Id, eda_model::Symbol>,
    placement_package: Option<Id>,
    placement_footprint: Option<Id>,
    cam: Option<cam::Editor>,
    bom: Option<active_bom::Dialog>,
    bom_editor: active_bom::Dialog,
    bom_creation: Option<active_bom::Creation>,
    library_updates: Option<library_updates::Dialog>,
    sourcing: sourcing::Browser,
    manufacturer: sourcing::Browser,
    placement_catalog: Option<Id>,
    preview_pin: Option<String>,
    designator: String,
    value: String,
    power_axis: Option<(Point, Option<bool>)>,
    power_port: Option<eda_model::schematic::PowerPort>,
    label: String,
    label_draft: Option<net_labels::LabelDraft>,
    caption_drag: Option<captions::Drag>,
    caption_edit: captions::Editor,
    label_drag: Option<net_labels::Drag>,
    net: Option<Id>,
    layer: Layer,
    width: String,
    slide_mode: ConflictMode,
    routing_mode: ConflictMode,
    unwind: route_edit::Front,
    copper_edit: Option<copper::Editor>,
    from_to: Option<planning::Controls>,
    guided: Option<guided::Panel>,
    batch: Option<batch::Panel>,
    batch_defaults: eda_engine::planning::batch::Request,
    batch_strategy_name: Option<String>,
    preflight: Option<planning::Editor>,
    speed: Option<timing::Editor>,
    tuning: tuning::State,
    signal_edit: Option<signal_tools::Edit>,
    room_pick: Option<room_pick::Pick>,
    layout_tools: Option<layout_tools::Layout>,
    footprint_manager: Option<footprint_manager::Dialog>,
    footprint_batch: Option<footprint_batch::Dialog>,
    package_wizard: Option<layout_tools::Wizard>,
    route_edit: Option<route_edit::Edit>,
    radius_mm: f64,
    auto_neck: bool,
    last_legal_slide: Option<Point>,
    zero_miter: bool,
    push_vias: bool,
    width_mode: route_pick::WidthMode,
    user_width: String,
    via_mode: route_pick::WidthMode,
    via_diameter: String,
    via_drill: String,
    unlock_copper: Option<(Id, &'static str, ProjectRevision)>,
    size_picker: Option<route_sizes::Picker>,
    snap_to_copper: bool,
    route_line: Option<route_pick::Connection>,
    pickup_width: bool,
    picked_width: bool,
    constraint_net: Option<Id>,
    net_width_slot: usize,
    constraint_rule: String,
    constraint_value: String,
    grid: f32,
    pcb_grid: f32,
    pcb_grid_mils: bool,
    show_pcb_grid: bool,
    board_color: Color32,
    workspace_color: Color32,
    path: Vec<Point>,
    gesture: interactive::Gesture,
    snap_current: bool,
    via_list: bool,
    snap_dialog: bool,
    snap_tracks: bool,
    snap_pads: bool,
    corner_style: CornerStyle,
    wire_forward: bool,
    harness_dialog: Option<buses::HarnessDraft>,
    harness: Option<eda_engine::bus::Harness>,
    bus: Option<buses::Draft>,
    wire_mode: wiring::Mode,
    grid_override: bool,
    label_style: eda_model::schematic::LabelStyle,
    inline_label: Option<(eda_model::NetLabel, String)>,
    last_label_click: Option<(Id, f64)>,
    avoid_crossings: bool,
    corner_forward: bool,
    links: Option<eco_links::Draft>,
    eco: Option<EcoProposal>,
    eco_view: eco_dialog::Review,
    eco_checks: HashMap<Id, eda_engine::eco::RowCheck>,
    eco_done: Option<eda_engine::CommandResult>,
    enabled: HashSet<Id>,
    diagnostics: diagnostics::Diagnostics,
    primitive_pair: Vec<(Id, String)>,
    measure_selection: bool,
    net_status_open: bool,
    report_mils: bool,
    show_board_report: bool,
    original_outline: Vec<Point>,
    polygons: polygons::Manager,
    board_edge: Option<(board_shape::Handle, Vec<Point>)>,
    wire_vertices: Option<vertices::Vertices>,
    annotate: Option<annotation::Draft>,
    numbering: Option<numbering::Draft>,
    annotation_settings: Option<annotation::Settings>,
    git: source_control::Panel,
    releaser: Option<releaser::Panel>,
    comparator: history::compare::Options,
    review_duplicate_vias: bool,
    show_project_options: bool,
    show_schematic_grid: bool,
    flow: requirements::Flow,
    show_constraints: bool,
    physical_ui: physical::Editor,
    snippets: schematic_blocks::Snippets,
    view_top_copper: bool,
    view_bottom_copper: bool,
    view_designators: bool,
    view_comments: bool,
    drill_group: Option<holes::DrillGroup>,
    panel_mode: holes::PcbPanelMode,
    queries: [query_panel::Editor; 4],
    drill_preview: drill_plots::Preview,
    arrangement: Option<alignment::Draft>,
    probe_report: Option<probe_report::Report>,
    probe_cache: testpoints::Cache,
    testpoints: testpoints::Manager,
    variants: variants::Manager,
    assembly_search: String,
    dimension_prompt: Option<(ProjectRevision, Box<Command>)>,
    drawing_layers: drawing_layers::Panel,
    artwork: Option<usize>,
    annotation_visible: [bool; 3],
    mask_visible: [bool; 2],
    paste_visible: [bool; 2],
    view_connections: bool,
    sch_nets: schematic_nets::NetNavigator,
    board_net_search: String,
    net_name_query: Option<String>,
    room_boundary: Option<net_tools::Boundary>,
    unroute_pending: Option<net_tools::Pending>,
    styles: Option<symbol_styles::Styles>,
    colors: colors::Colors,
    edit_loops: Option<(Id, bool, ProjectRevision)>,
    highlight_net: Option<Id>,
    library: Option<Box<footprint_library::Editor>>,
    symbol_library: Option<Box<symbol_library::Editor>>,
    new_symbol: bool,
    new_library: bool,
    library_error: Option<footprint_library::Failure>,
    libraries: [project_library::Browser; 2],
    component_editor: Option<component_editor::Editor>,
    library_browser: LibraryBrowser,
    offline: offline::Browser,
    model_place: model_place::Placement,
    model_wizard: Option<model_wizard::Wizard>,
    component_search: String,
    component_history: Vec<String>,
    component_source: usize,
    model_filter: simulation_filter::Filter,
    focus_components: bool,
    remove_loops: bool,
    remove_via_loops: bool,
    remove_antennas: bool,
    hidden_connections: HashSet<Id>,
    history_actions: [Option<eda_engine::undo::HistoryAction>; 2],
    ratsnest: Vec<(Id, Point, Point)>,
    output_dir: String,
    inspected_output: Option<(String, Result<eda_engine::export::OutputInspection, String>)>,
    output_result: Option<eda_engine::export::OutputManifest>,
    output_ui: outputs::Editor,
    exchange: Option<exchange::Draft>,
    production: Option<production::Pending>,
    plot_setup: Option<plot_setup::Draft>,
    report_setup: Option<reports::Draft>,
    output_generated_dir: Option<std::path::PathBuf>,
    import_wizard: import_wizard::ImportWizard,
    new_project_open: bool,
    new_project: startup::NewProject,
    status: String,
    tool_prompt: Option<String>,
}

#[derive(Clone, Copy)]
struct ComponentDrop(Id, Tab, Id, Option<ProjectRevision>);

fn drag_zoom_factor(dy: f32) -> f32 {
    (-dy / 150.).clamp(-4., 4.).exp()
}

impl DesktopApp {
    fn acquire_model(
        &mut self,
        part: eda_engine::library::LibraryPart,
        chosen: Id,
        symbol_id: Id,
    ) -> bool {
        let name = part.symbol.name.clone();
        let exclude = part.symbol.simulation_excluded_by_default();
        let value = eda_engine::library::datasheets::placement_value(&part.symbol).to_owned();
        if self.execute_result(Command::ImportLibraryPart {
            part: Box::new(part),
        }) {
            self.reveal(PanelTab::Components);
            self.reset_editor_interaction();
            self.component_source = 0;
            self.component_search = name.clone();
            self.symbol = Some(symbol_id);
            self.placement_options = Default::default();
            self.placement_options.exclude_from_sim = exclude;
            self.placement_catalog = None;
            self.placement_package = None;
            self.placement_footprint = Some(chosen);
            self.preview_pin = None;
            self.preview_rotation = 0;
            self.preview_mirrored = false;
            self.value = value;
            if let Some(state) = &self.state {
                self.designator = next_designator(
                    state,
                    self.documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&state.schematic),
                    symbol_id,
                );
            }
            true
        } else {
            false
        }
    }

    pub fn new(client: Client, host: Option<Host>) -> Self {
        let output_dir = client
            .record
            .manifest_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("outputs")
            .display()
            .to_string();
        let loaded_preferences = preferences::Preferences::load();
        let preference_error = loaded_preferences
            .as_ref()
            .err()
            .map(|e| format!("Could not load Preferences: {e}"));
        let comparator = history::compare::Options::load(&client.record.manifest_path);
        let mut app = Self {
            simulation: Default::default(),
            preferences: loaded_preferences.unwrap_or_default(),
            preferences_dialog: Default::default(),
            customization: None,
            documents: Default::default(),
            panes: Default::default(),
            bar_choice: [0; 2],
            clearance_visible: true,
            command_help: false,
            views: Default::default(),
            draftsman: None,
            new_drawing: None,
            publisher: None,
            drawing: Default::default(),
            page_draft: None,
            stack_ui: Default::default(),
            pcb_ui: PcbWorkspace::default(),
            client,
            missing: Default::default(),
            _host: host,
            template_edit: None,
            open_requested: None,
            switch_requested: None,
            open_notice: None,
            board_failed: false,
            preparing: None,
            state: None,
            revision: None,
            refreshed: Instant::now(),
            tab: Tab::Schematic,
            schematic_camera: None,
            pcb_camera: None,
            zoom_open: false,
            restore_view: false,
            zoom_history: Default::default(),
            fit_view: None,
            zoom_request: None,
            navigation: Default::default(),
            similar: Default::default(),
            designator_editor: None,
            plotted_legend: false,
            assembly_overlay: false,
            graphics: Default::default(),
            primitive: Default::default(),
            fixed: Default::default(),
            holes: Default::default(),
            measurement: Default::default(),
            via_draft: None,
            pad_masks: None,
            jumpers: Default::default(),
            object_list: Default::default(),
            position_draft: None,
            property_context: Default::default(),
            health: Default::default(),
            jump: Default::default(),
            jump_marker: None,
            focused: None,
            drc_dialog: false,
            picker: None,
            free: Default::default(),
            group: Default::default(),
            resolve: None,
            tool: Tool::Select,

            selection: Default::default(),
            sch_filter: Default::default(),
            pin_panel: Default::default(),
            component_draft: None,
            dragging: false,
            wire_vertex_drag: None,
            wire_segment_drag: None,
            route_drag: None,
            drag_free: false,
            vertex_action: 0,
            middle: false,
            hugging: 0,
            connected_tracks: true,
            smart_component_snap: true,
            drag_offset: Point::new(0, 0),
            drag_axis: None,
            preview_rotation: 0,
            preview_mirrored: false,
            drag_keep_connections: true,
            alternate_bend: false,
            block_editor: Default::default(),
            directive: Default::default(),
            last_directive: None,
            compile_mask: Default::default(),
            next_drag_mode: None,
            placement_paused: false,
            placement_options: Default::default(),
            focus_designator: false,
            repeat_move: false,
            focus_label_name: false,
            pause_position: Point::default(),
            symbol: None,
            unit_editor: None,
            manual_swap: None,
            gate_swap: None,
            review_back_annotation: false,

            part_change: None,
            foreign: None,
            foreign_history: Default::default(),
            placement_package: None,
            placement_footprint: None,
            placement_catalog: None,
            cam: None,
            bom: None,
            bom_editor: Default::default(),
            bom_creation: None,
            library_updates: None,
            sourcing: Default::default(),
            manufacturer: Default::default(),
            preview_pin: None,
            designator: "U1".into(),
            value: String::new(),
            power_axis: None,
            power_port: None,
            label: "NET".into(),
            label_draft: None,
            caption_drag: None,
            caption_edit: Default::default(),
            label_drag: None,
            net: None,
            layer: Layer::TopCopper,
            width: "0.25".into(),
            slide_mode: ConflictMode::Push,
            routing_mode: ConflictMode::Walkaround,
            unwind: Default::default(),
            copper_edit: None,
            from_to: None,
            guided: None,
            batch: None,
            batch_defaults: Default::default(),
            batch_strategy_name: None,
            preflight: None,
            speed: None,
            tuning: Default::default(),
            signal_edit: None,
            room_pick: None,
            layout_tools: None,
            footprint_manager: None,
            footprint_batch: None,
            package_wizard: None,
            route_edit: None,
            radius_mm: 0.5,
            auto_neck: false,
            last_legal_slide: None,
            zero_miter: false,
            push_vias: false,
            width_mode: route_pick::WidthMode::Preferred,
            user_width: "0.25".into(),
            via_mode: route_pick::WidthMode::Preferred,
            via_diameter: "0.6".into(),
            via_drill: "0.3".into(),
            unlock_copper: None,
            size_picker: None,
            snap_to_copper: true,
            route_line: None,
            pickup_width: false,
            picked_width: false,
            constraint_net: None,
            net_width_slot: 0,
            constraint_rule: "DRC_CLEARANCE".into(),
            constraint_value: "0.20".into(),
            grid: 0.5,
            pcb_grid: 0.5,
            pcb_grid_mils: false,
            show_pcb_grid: true,
            board_color: Color32::BLACK,
            workspace_color: Color32::from_rgb(224, 226, 228),
            path: Vec::new(),
            gesture: Default::default(),
            snap_current: false,
            via_list: false,
            snap_dialog: false,
            snap_tracks: true,
            snap_pads: true,
            corner_style: CornerStyle::Track45,
            wire_forward: true,
            harness_dialog: None,
            harness: None,
            bus: None,
            wire_mode: Default::default(),
            grid_override: false,
            label_style: Default::default(),
            inline_label: None,
            last_label_click: None,
            avoid_crossings: true,
            corner_forward: true,
            eco: None,
            links: None,
            eco_view: Default::default(),
            eco_checks: HashMap::new(),
            eco_done: None,
            enabled: HashSet::new(),
            diagnostics: Default::default(),
            primitive_pair: Vec::new(),
            measure_selection: false,
            net_status_open: false,
            report_mils: false,
            show_board_report: false,
            original_outline: Vec::new(),
            polygons: Default::default(),
            board_edge: None,
            wire_vertices: None,
            annotate: None,
            numbering: None,
            annotation_settings: None,
            git: Default::default(),
            releaser: None,
            comparator,
            review_duplicate_vias: false,
            show_project_options: false,
            show_schematic_grid: true,
            flow: Default::default(),
            show_constraints: false,
            physical_ui: Default::default(),
            snippets: Default::default(),
            view_top_copper: true,
            view_bottom_copper: true,
            view_designators: true,
            view_comments: false,
            drill_group: None,
            panel_mode: Default::default(),
            queries: Default::default(),
            drill_preview: Default::default(),
            arrangement: None,
            probe_report: None,
            probe_cache: Default::default(),
            testpoints: Default::default(),
            variants: Default::default(),
            assembly_search: String::new(),
            dimension_prompt: None,
            drawing_layers: Default::default(),
            artwork: None,
            annotation_visible: [true; 3],
            mask_visible: [false; 2],
            paste_visible: [false; 2],
            view_connections: true,
            sch_nets: Default::default(),
            board_net_search: String::new(),
            net_name_query: None,
            room_boundary: None,
            unroute_pending: None,
            styles: None,
            colors: Default::default(),
            edit_loops: None,
            highlight_net: None,
            library: None,
            symbol_library: None,
            new_symbol: false,
            new_library: false,
            library_error: None,
            libraries: Default::default(),
            component_editor: None,
            mechanical: Default::default(),
            library_browser: LibraryBrowser::default(),
            offline: Default::default(),
            model_place: Default::default(),
            model_wizard: None,
            component_search: String::new(),
            component_history: vec![],
            component_source: 0,
            model_filter: Default::default(),
            focus_components: false,
            remove_loops: true,
            remove_via_loops: false,
            remove_antennas: false,
            hidden_connections: HashSet::new(),
            history_actions: [None, None],
            ratsnest: Vec::new(),
            output_dir,
            inspected_output: None,
            output_result: None,
            output_ui: Default::default(),
            exchange: None,
            plot_setup: None,
            production: None,
            report_setup: None,
            output_generated_dir: None,
            import_wizard: Default::default(),
            new_project_open: false,
            new_project: Default::default(),
            tool_prompt: None,
            status: preference_error.unwrap_or_else(|| "Ready".into()),
        };
        match layer_sets::LayerSets::load() {
            Ok(views) => app.views = views,
            Err(e) => app.status = format!("Could not load layer sets: {e}"),
        }

        let options = &app.preferences.routing;
        app.width_mode = options.width;
        app.via_mode = options.via;
        app.pickup_width = options.pickup;
        [app.user_width, app.via_diameter, app.via_drill] = options.sizes.clone();
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        if let Some(head) = self.document_status()
            && self.revision == Some(head)
            && self.state.is_some()
        {
            self.refreshed = Instant::now();
            return;
        }
        match self.client.request(Operation::EditorDocuments) {
            Ok(response) if response.error_code.is_some() => {
                self.status = response
                    .error_message
                    .unwrap_or_else(|| "Refresh failed".into())
            }
            Ok(response) => {
                if self.tab == Tab::Pcb && self.dragging {
                    self.route_drag = None;
                    self.dragging = false;
                    self.status = "Drag canceled because the project changed".into();
                }
                self.pcb_ui.clear_gesture(&mut self.status);
                if self.tab == Tab::Pcb {
                    self.placement_paused = false;
                }
                if self.revision != Some(response.project_revision)
                    && self.panes.probe.take().is_some()
                {
                    self.jump_marker = None;
                }
                if self.revision != Some(response.project_revision) {
                    for tab in self.documents.cross.mirrored.drain() {
                        if tab != self.tab {
                            self.documents.selections.remove(&tab);
                        }
                    }
                    self.documents.cross = Default::default();
                    self.selection.pins.clear();
                    if self.tab == Tab::Pcb {
                        self.selection.narrowed = None;
                    }
                    self.release_trace(false);
                    if self.tab.is_schematic() && self.selection.discard_partial() {
                        self.status =
                            "Partial selection cleared · project changed · reselect before editing"
                                .into();
                    }
                    self.clear_caption_edit();
                    if self.dragging
                        && (self.wire_vertex_drag.is_some() || self.wire_segment_drag.is_some())
                    {
                        self.dragging = false;
                        self.wire_vertex_drag = None;
                        self.wire_segment_drag = None;
                        self.status = "Wire drag canceled because the project changed".into();
                    }
                }
                if let Some(value) = response.result {
                    match serde_json::from_value(value) {
                        Ok((state, history, pending, dirty, coupled_job)) => {
                            self.revision = Some(response.project_revision);
                            self.documents.coupled_job = coupled_job;
                            self.documents.pending = pending;
                            self.documents.dirty = dirty;
                            self.history_actions = history;
                            sync_component_draft(
                                self.component_draft.as_mut(),
                                self.state.as_ref(),
                                &state,
                            );
                            if self.tool != Tool::Component
                                && let Some(current) = state
                                    .symbols
                                    .symbols
                                    .iter()
                                    .find(|s| Some(s.id) == self.symbol)
                                && let Some(previous) = self.state.as_ref().and_then(|s| {
                                    s.symbols.symbols.iter().find(|s| s.id == current.id)
                                })
                                && self.state.as_ref().is_some_and(|s| {
                                    graphical::preferred(&s.symbols.symbols, previous).id
                                        != graphical::preferred(&state.symbols.symbols, current).id
                                })
                            {
                                self.symbol =
                                    Some(graphical::preferred(&state.symbols.symbols, current).id);
                            }
                            selection::retain_present(&mut self.selection.ids, &state, self.tab);
                            for (&tab, ids) in &mut self.documents.selections {
                                selection::retain_present(ids, &state, tab);
                            }
                            self.pcb_ui.bodies = state
                                .footprints
                                .footprints
                                .iter()
                                .map(|fp| (fp.id, FootprintBody::from_model(fp)))
                                .collect();
                            self.colors.refresh(&state);
                            if self.preparing.is_none() && !self.board_failed {
                                if self.state.is_none() && needs_pour(&state) {
                                    self.preparing = Some(prepare_board(state.clone()));
                                    self.ratsnest.clear();
                                } else {
                                    self.ratsnest = ratsnest(&state);
                                }
                            }
                            self.variants.refresh(&state, self.revision);
                            // A replacement may arrive between two refreshes. A
                            // single-instance tab must not adopt a new owner.
                            let changed = [
                                (Tab::Schematic, state.schematic.id),
                                (Tab::Pcb, state.pcb.id),
                                (Tab::Symbols, state.symbols.id),
                                (Tab::Footprints, state.footprints.id),
                                (
                                    Tab::Bom,
                                    state.active_bom.as_ref().map_or(Id::nil(), |b| b.id),
                                ),
                            ]
                            .into_iter()
                            .filter_map(|(t, id)| {
                                self.document_id(t)
                                    .is_some_and(|old| old != id)
                                    .then_some(t)
                            })
                            .collect::<Vec<_>>();
                            for t in &changed {
                                if let Some(i) = t.library() {
                                    self.libraries[i] = Default::default();
                                }
                            }
                            if changed.contains(&Tab::Bom) {
                                let previous = std::mem::take(&mut self.bom_editor);
                                if previous.pending_edit() {
                                    self.bom = Some(previous);
                                }
                            }
                            if changed.contains(&Tab::Pcb) {
                                self.pcb_camera = None;
                                self.zoom_history[1] = Default::default();
                            }

                            self.documents.full_schematic = state
                                .schematic
                                .sheets
                                .iter()
                                .any(|s| s.file.is_some())
                                .then(|| state.schematic.clone());
                            let drawings = navigation::drawings(&state);
                            let dirty_stack = self.stack_ui.editing();
                            let present = |tab: &Tab| {
                                !changed.contains(tab)
                                    && match tab {
                                        Tab::Drawing(id) => drawings.contains(id),
                                        Tab::Child(id) => {
                                            state.manifest.documents.iter().any(|d| d.id == *id)
                                        }
                                        Tab::Schematic => {
                                            state.manifest.has(DocumentKind::Schematic)
                                        }
                                        Tab::Stackup => {
                                            dirty_stack
                                                || (!changed.contains(&Tab::Pcb)
                                                    && state.manifest.has(DocumentKind::Pcb))
                                        }
                                        Tab::Pcb => state.manifest.has(DocumentKind::Pcb),
                                        Tab::Symbols => {
                                            state.manifest.has(DocumentKind::SymbolLibrary)
                                        }
                                        Tab::Footprints => {
                                            state.manifest.has(DocumentKind::FootprintLibrary)
                                        }
                                        Tab::Bom => state.active_bom.is_some(),
                                        Tab::OutputJob(id) => state.job(*id).is_some(),
                                    }
                            };
                            self.documents.tabs.retain(present);
                            self.documents.marks.retain(|tab, _| present(tab));
                            self.reconcile_sheet_pane();
                            if !present(&self.tab) {
                                if self.state.is_none() && self.documents.tabs.is_empty() {
                                    if present(&Tab::Pcb) {
                                        self.documents.tabs.push(Tab::Pcb);
                                    } else if let Some(job) = state.jobs().next() {
                                        self.documents.tabs.push(Tab::OutputJob(job.id));
                                    }
                                }
                                self.tab = self
                                    .documents
                                    .tabs
                                    .first()
                                    .copied()
                                    .unwrap_or(Tab::Schematic);
                                self.reset_editor_interaction();
                                self.selection.ids = self
                                    .documents
                                    .selections
                                    .remove(&self.tab)
                                    .unwrap_or_default();
                                self.restore_sheet_camera(self.tab);
                                self.documents.focus = self.documents.tabs.first().copied();
                            }
                            if self.documents.focus.as_ref().is_some_and(|t| !present(t)) {
                                self.documents.focus = None;
                            }
                            self.documents.selections.retain(|t, _| present(t));
                            self.documents.filters.retain(|t, _| present(t));
                            self.documents.nav.cameras.retain(|t, _| present(t));
                            self.documents
                                .nav
                                .drawing_views
                                .retain(|id, _| drawings.contains(id));
                            self.documents.nav.insight = insight::Index::new(&state);
                            if self.placement_package.is_some()
                                && !state
                                    .schematic
                                    .components
                                    .iter()
                                    .any(|c| c.package_id == self.placement_package)
                            {
                                self.placement_package = None;
                                if let Some(symbol) = self.symbol {
                                    self.designator =
                                        next_designator(&state, &state.schematic, symbol);
                                }
                            }
                            self.state = Some(state);
                            self.sync_stack();
                            self.sync_navigation();
                            self.project_active_sheet();
                            if let Some(state) = &self.state {
                                selection::retain_present(&mut self.selection.ids, state, self.tab);
                            }
                            if self.tab.is_schematic() {
                                self.load_schematic_grid();
                            }
                        }
                        Err(error) => self.status = format!("Project read failed: {error}"),
                    }
                }
            }
            Err(error) => self.status = error.to_string(),
        }
        self.refreshed = Instant::now();
    }

    fn execute(&mut self, command: Command) {
        self.execute_result(command);
    }

    fn schematic_wiring(&self) -> eda_engine::commands::SchematicWiring {
        use eda_engine::commands::SchematicWiring::*;
        if !self.drag_keep_connections {
            Move
        } else if !self.preferences.drag_orthogonal && !self.alternate_bend {
            FreeDrag
        } else if self.alternate_bend {
            AlternateBend
        } else {
            Drag
        }
    }
    fn orient_part(&mut self, c: &eda_model::Component, rotation: u16, mirrored: bool) {
        self.execute(Command::TransformSchematicComponent {
            component_id: c.id,
            position: coordinate(c.position),
            rotation,
            mirrored,
            wiring: if self.preferences.always_drag {
                eda_engine::commands::SchematicWiring::Drag
            } else {
                eda_engine::commands::SchematicWiring::Move
            },
            snap_grid_native: grid_native_step(self.grid),
        });
    }

    fn insertion_at(
        &self,
        state: &ProjectState,
        point: Point,
        symbol: &eda_model::Symbol,
    ) -> Result<Option<eda_engine::wire_insert::Insertion>, eda_engine::EngineError> {
        if !self.preferences.optimize_wires || !self.preferences.components_cut_wires {
            return Ok(None);
        }
        let Some(sheet) = state.schematic.sheets.first() else {
            return Ok(None);
        };
        eda_engine::wire_insert::oriented_candidate(
            state,
            sheet.id,
            symbol,
            point,
            (self.preview_rotation, self.preview_mirrored),
            (grid_native_step(self.grid) / 2).max(1),
        )
    }

    fn load_schematic_grid(&mut self) {
        if let Some(sheet) = self
            .state
            .as_ref()
            .and_then(|state| state.schematic.sheets.first())
        {
            self.grid = sheet.snap_grid_native as f32 / NATIVE_PER_MM;
            self.show_schematic_grid = sheet.visible_grid;
        }
    }

    fn commit_schematic_grid(&mut self) {
        if let Some(sheet_id) = self
            .state
            .as_ref()
            .and_then(|state| state.schematic.sheets.first())
            .map(|sheet| sheet.id)
        {
            let pending = self.tool == Tool::Component
                && self.offline.pending.is_some()
                && self.offline.pending_owner == Some((self.revision, self.tab));
            let next = self.revision.map(ProjectRevision::next);
            if self.execute_result(Command::SetSchematicGrid {
                sheet_id,
                snap_grid_native: grid_native_step(self.grid),
                visible_grid: self.show_schematic_grid,
            }) && pending
            {
                self.offline.pending_owner = Some((next, self.tab));
            }
        }
    }

    // An inactive schematic pane still owns the live camera while the PCB
    // has focus. Reconcile the peer immediately after a close or removal.
    fn reconcile_sheet_pane(&mut self) {
        if self
            .documents
            .hierarchy
            .last_sheet
            .is_some_and(|t| !self.documents.tabs.contains(&t))
        {
            let replacement = self
                .documents
                .tabs
                .iter()
                .copied()
                .filter(|t| t.is_schematic())
                .min_by_key(|t| *t != Tab::Schematic);
            if let Some(tab) = replacement {
                self.restore_sheet_camera(tab);
            } else {
                self.schematic_camera = None;
                self.zoom_history[0] = Default::default();
            }
            self.documents.hierarchy.last_sheet = replacement;
        }
    }

    fn restore_sheet_camera(&mut self, tab: Tab) {
        if tab.is_schematic() && self.documents.hierarchy.last_sheet != Some(tab) {
            if let Some(old) = self.documents.hierarchy.last_sheet
                && self.documents.tabs.contains(&old)
            {
                self.documents.nav.cameras.insert(
                    old,
                    (
                        self.schematic_camera,
                        std::mem::take(&mut self.zoom_history[0]),
                    ),
                );
            }
            (self.schematic_camera, self.zoom_history[0]) =
                self.documents.nav.cameras.remove(&tab).unwrap_or_default();
            self.focused = None;
        }
    }
    fn select_tab(&mut self, tab: Tab) {
        if let Some(id) = tab.job_id()
            && self.state.as_ref().is_none_or(|s| s.job(id).is_none())
        {
            self.status = "Output job unavailable. Review the project path.".into();
            return;
        }
        if self.tab != tab {
            self.cancel_sequence();
        }
        self.simulation.data.active = false;
        if tab == Tab::Stackup {
            self.sync_stack();
        } else if self.document_id(tab).is_none() {
            self.status = "Add the requested document to this project first.".into();
            return;
        }
        if (self.tab != tab || self.flow.editing()) && !self.can_activate() {
            return;
        }
        if self.tab != tab && (self.tab.job_id().is_some() || tab.job_id().is_some()) {
            self.output_ui = Default::default();
            self.inspected_output = None;
            self.output_result = None;
            self.output_generated_dir = None;
        }
        self.free.cancel_drag();
        self.free.active = None;
        self.free.focus = None;
        self.flow.active = None;
        if self.tab == Tab::Pcb {
            self.pcb_grid = self.grid;
            self.mechanical.navigation.reset();
        }
        if self.tab != tab || self.documents.tabs.is_empty() {
            self.restore_primary();
            self.release_trace(tab.is_schematic());
            if self.tab.is_schematic() && self.selection.discard_partial() {
                self.status = "Partial selection cleared · sheet changed".into();
            }
            if self.documents.tabs.contains(&self.tab) {
                self.documents
                    .selections
                    .insert(self.tab, self.selection.in_pick_order());
                self.documents
                    .cross
                    .pins
                    .insert(self.tab, self.selection.pins.clone());
                self.documents.cross.channels.remove(&self.tab);
                if let Some(channel) = self.documents.hierarchy.compiled {
                    self.documents.cross.channels.insert(self.tab, channel);
                }
            }
            self.documents.hierarchy.compiled = self.documents.cross.channels.remove(&tab);
            let probe = self.panes.probe.filter(|(target, _, _)| *target == tab);
            self.reset_editor_interaction();
            self.panes.probe = probe;
            if let Some((_, _, at)) = probe
                && self.preferences.probe_zoom
            {
                self.focused = Some((tab, at));
            }
            self.selection
                .restore_ids(self.documents.selections.remove(&tab).unwrap_or_default());
            self.selection.pins = self.documents.cross.pins.remove(&tab).unwrap_or_default();
        }
        if !self.documents.tabs.contains(&tab) {
            self.documents.tabs.push(tab);
        }
        self.restore_sheet_camera(tab);
        self.documents.nav.constraint_focus = false;
        self.documents.nav.panel.attachment = None;
        self.documents.focus = Some(tab);
        self.group.focus = None;
        self.tab = tab;
        if tab.is_schematic() && self.sch_filter.text.active() {
            self.selection.clear_objects();
        }
        self.free
            .windows
            .reveal(EditorView::Document(tab).owned(self.session()));
        self.sync_navigation();
        if tab == Tab::Bom {
            self.reveal(PanelTab::Properties);
        }
        if matches!(tab, Tab::Drawing(_)) {
            self.ensure_drawing();
            self.reveal(PanelTab::Properties);
        }
        self.project_active_sheet();
        self.show_trace();
        if let Some(state) = &self.state {
            selection::retain_present(&mut self.selection.ids, state, self.tab);
        }
        match tab {
            Tab::Schematic | Tab::Child(_) => self.load_schematic_grid(),
            Tab::Pcb => self.grid = self.pcb_grid,
            Tab::Symbols
            | Tab::Footprints
            | Tab::Stackup
            | Tab::Bom
            | Tab::OutputJob(_)
            | Tab::Drawing(_) => {}
        }
    }

    fn set_tool_prompt(&mut self, prompt: impl Into<String>) {
        self.status = prompt.into();
        self.tool_prompt = Some(self.status.clone());
    }
    fn end_tool_prompt(&mut self) {
        // A tool can report a more recent validation or save failure.
        // Only expire the prompt that this tool actually published.
        if self.tool_prompt.take().as_deref() == Some(&self.status) {
            self.status = "Ready".into();
        }
    }
    fn reset_editor_interaction(&mut self) {
        self.object_list.cancel_transaction();
        self.end_tool_prompt();
        self.room_pick = None;
        self.jumpers = Default::default();
        self.sch_nets.interactive = false;
        self.navigation = Default::default();
        self.zoom_open = false;
        self.zoom_request = None;
        self.restore_view = false;
        self.fit_view = None;
        self.cancel_foreign();
        self.drawing = Default::default();
        self.directive.reset_interaction();
        self.compile_mask = Default::default();
        self.bus = None;
        self.harness = None;
        self.harness_dialog = None;
        self.copper_edit = None;
        self.from_to = None;
        self.guided = None;
        self.batch = None;
        self.preflight = None;
        self.speed = None;
        self.tuning.cancel();
        self.manual_swap = None;
        self.signal_edit = None;
        self.primitive = Default::default();
        self.fixed = Default::default();
        self.graphics = Default::default();
        self.simulation.cancel_probe();
        self.polygons = Default::default();
        self.focus_label_name = false;
        self.documents.hierarchy.cancel_placement();
        self.next_drag_mode = None;
        self.repeat_move = false;
        self.block_editor.cancel();
        self.primitive_pair.clear();
        self.original_outline.clear();
        self.board_edge = None;
        self.label_draft = None;
        self.clear_caption_edit();
        self.label_drag = None;
        self.position_draft = None;
        self.placement_paused = false;
        self.selection.origin = None;
        self.component_draft = None;
        self.page_draft = None;
        self.jump_marker = None;
        self.similar = Default::default();
        self.selection.rectangle = None;
        self.documents
            .memory
            .iter_mut()
            .for_each(|bank| bank.close());
        self.designator_editor = None;
        self.pad_masks = None;
        self.net_name_query = None;
        self.room_boundary = None;
        self.unroute_pending = None;
        self.jump.open = false;
        self.pcb_ui.clear_gesture(&mut self.status);
        self.command_help = false;
        self.panes.probe = None;
        self.selection.replace(None);
        self.clear_draft();
        self.tool = Tool::Select;
        self.dragging = false;
        self.wire_segment_drag = None;
        self.route_drag = None;
        self.wire_vertex_drag = None;
    }

    fn execute_result(&mut self, command: Command) -> bool {
        let command = if let Some(job_id) = self.tab.job_id()
            && (command.output_edit() || matches!(command, Command::SetDocumentation { .. }))
        {
            Command::ForOutputJob {
                job_id,
                operation: Box::new(command),
            }
        } else {
            command
        };
        self.execute_with_report(command, None)
    }
    fn execute_with_report(&mut self, command: Command, report: Option<&mut Vec<String>>) -> bool {
        if !matches!(command, Command::SetDirective { .. }) && self.finish_directive_first() {
            return false;
        }
        if !self.edit_targets_allowed(&command) {
            self.status = "Edit canceled · target excluded by selection filter".into();
            return false;
        }
        let population_history = match &command {
            Command::Undo { transaction_id } | Command::Redo { transaction_id } => {
                self.variants.owns(*transaction_id)
            }
            _ => false,
        };
        let population_edit = matches!(
            command,
            Command::CreateVariant { .. }
                | Command::EditVariant { .. }
                | Command::DeleteVariant { .. }
                | Command::SetVariantPaste { .. }
                | Command::EditVariantGroup { .. }
                | Command::VaryComponents { .. }
        );
        if self.documents.hierarchy.compiled.is_some()
            && !population_edit
            && !population_history
            && !matches!(
                command,
                Command::ApplyEco { .. }
                    | Command::SetDocumentation { .. }
                    | Command::SetProjectOptions { .. }
                    | Command::NumberSheets { .. }
                    | Command::SetProjectParameters { .. }
            )
            && !matches!(&command,Command::SetSchematicAppearance{edits} if edits.iter().all(|e|matches!(e,eda_engine::appearance::Edit::Net{..}|eda_engine::appearance::Edit::ClearNets)))
        {
            self.status =
                "Compiled channel is read only · Select Editor to change all channels".into();
            return false;
        }
        let mut succeeded = false;
        if let Some(revision) = self.revision {
            let applied_eco = matches!(&command, Command::ApplyEco { .. });
            let retry = self
                .state
                .as_ref()
                .is_some_and(|s| {
                    s.pcb
                        .board
                        .primitives
                        .iter()
                        .any(|o| o.references != [None; 2])
                })
                .then(|| Box::new(command.clone()));
            match self.client.execute_with_options(
                revision,
                command,
                self.preferences.optimize_wires,
            ) {
                Ok(response) => {
                    succeeded = response.error_code.is_none();
                    if succeeded
                        && population_edit
                        && let Some(id) = response
                            .result
                            .as_ref()
                            .and_then(|r| r.get("transaction_id")?.as_str()?.parse().ok())
                    {
                        self.variants.track_edit(id);
                    }
                    if let Some(rows) = report
                        && let Some(receipt) = response
                            .result
                            .as_ref()
                            .and_then(|v| v.get("teardrop_report"))
                        && let Ok(saved) = serde_json::from_value(receipt.clone())
                    {
                        *rows = saved;
                    }
                    if applied_eco && response.error_code.is_none() {
                        self.eco_done =
                            response.result.and_then(|v| serde_json::from_value(v).ok());
                        self.pcb_camera = None;
                        self.select_tab(Tab::Pcb);
                        self.tool = Tool::Select;
                    }
                    self.status = response.error_message.unwrap_or_else(|| {
                        format!("Revision {}", response.project_revision.sequence)
                    })
                }
                Err(error) => self.status = error.to_string(),
            }
            if self.status.contains(eda_engine::dimensions::DELETION)
                && let Some(command) = retry
            {
                self.dimension_prompt = Some((revision, command));
            }
            self.refresh();
        }
        succeeded
    }

    fn request(&mut self, operation: Operation) {
        let report = self.group.inactive && matches!(operation, Operation::SaveDocument { .. });
        self.request_local(operation);
        if report && !self.closing() && self.group.close.is_none() {
            self.open_feedback(format!(
                "{} · {}",
                self.client.record.manifest_path.display(),
                self.status
            ));
        }
    }
    fn request_local(&mut self, operation: Operation) {
        if matches!(operation, Operation::SaveAll) {
            self.group.close = Some(group::Scope::Save);
            return;
        }
        if !self.save_requirements(&operation) {
            return;
        }
        let mut saved = None;
        let operation = if let Operation::SaveDocument { document_id } = operation {
            if !self.flush_drawing() {
                return;
            }
            let Some(expected_revision) = self.revision else {
                return;
            };
            let deps = match self.dependencies(vec![document_id], expected_revision) {
                Ok(ids) => ids,
                Err(e) => {
                    self.status = e.to_string();
                    self.refresh();
                    return;
                }
            };
            if self.name_before_save(&deps) {
                return;
            }
            if deps.iter().any(|id| *id != document_id)
                || self
                    .state
                    .as_ref()
                    .is_some_and(|s| [s.symbols.id, s.footprints.id].contains(&document_id))
                    && !deps.is_empty()
            {
                self.group.close = Some(group::Scope::Linked(self.session(), document_id));
                return;
            }
            self.git.refresh = true;
            let path = &self.client.record.manifest_path;
            saved = Some(
                self.state
                    .as_ref()
                    .and_then(|s| s.manifest.documents.iter().find(|d| d.id == document_id))
                    .map_or_else(|| path.clone(), |d| path.with_file_name(&d.path)),
            );
            Operation::SaveCurrent {
                expected_revision: Some(expected_revision),
                document_id: Some(document_id),
            }
        } else {
            operation
        };
        match self.client.request(operation) {
            Ok(response) => {
                self.status = response.error_message.unwrap_or_else(|| {
                    if let Some(path) = saved {
                        return format!("Saved {}", path.display());
                    }
                    format!(
                        "Completed at revision {}",
                        response.project_revision.sequence
                    )
                })
            }
            Err(error) => self.status = error.to_string(),
        }
        self.refresh();
    }

    fn generate_outputs(&mut self) {
        let selected = self.output_view();
        if selected.as_ref().is_some_and(|s| {
            eda_engine::outputs::profile(s)
                .folder()
                .is_some_and(|f| f.links.iter().any(eda_engine::health::affected))
        }) && self.health_blocked()
        {
            return;
        }
        let Some(checked_revision) = self.revision else {
            self.status = "Project is still opening".into();
            return;
        };
        self.inspected_output = None;
        self.output_result = None;
        self.output_generated_dir = None;
        let base = std::path::PathBuf::from(&self.output_dir);
        let mut destination = base;
        if let Some(state) = &selected
            && state.output_job.layout.is_none()
            && let Some(folder) = eda_engine::outputs::profile(state).folder()
        {
            match eda_engine::export::directory(&destination, folder, checked_revision) {
                Ok(path) => {
                    if !path.as_os_str().is_empty() {
                        destination.push(path);
                    }
                }
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            }
        }
        self.production(
            "Generate Outputs",
            Operation::OutputsGenerate {
                job_id: self.tab.job_id(),
                destination: destination.clone(),
                checked_revision,
            },
            move |app, reply| match reply {
                Ok(response) if response.error_code.is_none() => {
                    match response
                        .result
                        .and_then(|value| serde_json::from_value(value).ok())
                    {
                        Some(result) => {
                            let result: eda_engine::export::OutputManifest = result;
                            app.status = format!(
                                "Generated {} files at revision {}",
                                result.files.len(),
                                result.project_revision.sequence
                            );
                            let mut dir = destination;
                            if let Some(c) = &result.container
                                && !c.directory.as_os_str().is_empty()
                            {
                                dir.push(&c.directory);
                            }
                            app.status.push_str(&format!(
                                " · {} · {}",
                                result.validation_status,
                                dir.display()
                            ));
                            if app.tab.job_id() == Some(result.job_file_id)
                                && app.revision == Some(result.project_revision)
                            {
                                app.output_result = Some(result);
                                app.output_generated_dir = Some(dir);
                            }
                        }
                        None => app.status = "Output manifest could not be read".into(),
                    }
                }
                Ok(response) => {
                    app.status = response
                        .error_message
                        .unwrap_or_else(|| "Output generation failed".into())
                }
                Err(error) => app.status = error.to_string(),
            },
        );
    }

    fn propose(&mut self) {
        self.compare_board(true)
    }

    fn compare_board(&mut self, match_components: bool) {
        if let Some(s) = &self.state
            && let Err(e) = s
                .manifest
                .require(&[DocumentKind::Schematic, DocumentKind::Pcb])
        {
            self.status = e;
            return;
        }
        match self.client.propose_eco() {
            Ok(proposal) => {
                if let Some(m) = proposal.unavailable {
                    self.status = m;
                    self.eco = None;
                    return;
                }
                self.eco_checks.clear();
                self.eco_done = None;
                self.enabled = proposal
                    .rows
                    .iter()
                    .filter(|row| row.enabled)
                    .map(|row| row.id)
                    .collect();
                self.eco_view = eco_dialog::Review::new(&proposal, self.state.as_ref());
                self.eco = Some(proposal);
                if match_components {
                    self.component_links(true);
                } else {
                    self.net_prompt();
                }
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    fn quick_open(&mut self, ui: &mut egui::Ui) {
        if free::quick(ui) {
            self.pick_files()
        }
        if surface::quick(ui, "Open Project", "Open Project…", true) {
            self.picker = Some(project_picker::Picker::recent(Some(
                &self.client.record.manifest_path,
            )));
        }
    }

    fn history_controls(&mut self, ui: &mut egui::Ui, quick: bool) {
        for (index, verb) in ["Undo", "Redo"].into_iter().enumerate() {
            if self.tab == Tab::Stackup {
                self.stack_ui.history_button(ui, index == 1, quick);
                continue;
            }
            let action = self.history_actions[index].as_ref();
            let label = action.map_or_else(
                || verb.to_string(),
                |a| format!("{verb} {} ({})", a.label, a.origin.name()),
            );
            let key = if index == 0 { "Ctrl+Z" } else { "Ctrl+Y" };
            let transaction =
                action.map_or_else(String::new, |a| format!("\n{}", a.transaction_id));
            let clicked = if quick {
                surface::quick(
                    ui,
                    verb,
                    &format!("{label} ({key}){transaction}"),
                    action.is_some(),
                )
            } else {
                ui.add_enabled(
                    action.is_some(),
                    egui::Button::new((surface::gutter(verb), label)).shortcut_text(key),
                )
                .on_hover_text(transaction)
                .clicked()
            };
            if clicked {
                if !quick {
                    ui.close();
                }
                self.change_history(index == 1);
            }
        }
    }

    fn change_history(&mut self, redo: bool) {
        if !self.flush_drawing() {
            return;
        }
        if let Some(action) = &self.history_actions[usize::from(redo)] {
            let transaction_id = action.transaction_id;
            self.execute(if redo {
                Command::Redo { transaction_id }
            } else {
                Command::Undo { transaction_id }
            });
        } else {
            self.status = if redo {
                "Nothing to redo"
            } else {
                "Nothing to undo"
            }
            .into();
        }
    }

    fn clear_draft(&mut self) {
        self.path.clear();
        self.gesture = Default::default();
        self.route_line = None;
        self.picked_width = false;
    }

    fn commit_path(&mut self) {
        if self.path.len() < 2 {
            self.clear_draft();
            return;
        }
        let command = match self.tab {
            Tab::Schematic | Tab::Child(_) => self
                .state
                .as_ref()
                .and_then(|state| state.schematic.sheets.first())
                .map(|sheet| {
                    if let Some(bus) = self.bus {
                        if let Some(harness) = &self.harness {
                            bus.harness_command(sheet.id, &self.path, harness.clone())
                        } else {
                            bus.command(sheet.id, &self.path, self.preferences.wiring.split)
                        }
                    } else {
                        let sheet_id = sheet.id;
                        let vertices = self.path.iter().copied().map(coordinate).collect();
                        if self.preferences.wiring.automatic_entries && !sheet.symbols.is_empty() {
                            Command::PlaceInterfaceWire {
                                sheet_id,
                                vertices,
                                split: self.preferences.wiring.split,
                            }
                        } else if self.preferences.wiring.split {
                            Command::PlaceBranchedWire { sheet_id, vertices }
                        } else {
                            Command::PlaceWire { sheet_id, vertices }
                        }
                    }
                }),
            Tab::Pcb => self.route_command(&self.path),
            Tab::Symbols
            | Tab::Footprints
            | Tab::Stackup
            | Tab::Bom
            | Tab::OutputJob(_)
            | Tab::Drawing(_) => None,
        };
        if let Some(command) = command
            && !self.execute_result(command)
        {
            return;
        }
        self.remember_bus();
        self.clear_draft();
    }

    fn conflict_mode(&self) -> ConflictMode {
        if self.tool == Tool::Route {
            self.routing_mode
        } else {
            self.slide_mode
        }
    }
    fn set_conflict_mode(&mut self, mode: ConflictMode) {
        if self.tool == Tool::Route {
            self.routing_mode = mode
        } else {
            self.slide_mode = mode
        }
        self.last_legal_slide = None;
    }

    fn route_vertices(&self, path: &[Point]) -> Vec<Coordinate> {
        if matches!(self.corner_style, CornerStyle::Track45 | CornerStyle::Arc45) {
            route_rounding::vertices(path)
        } else {
            path.iter().copied().map(coordinate).collect()
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        let active = !self.documents.tabs.is_empty();
        if active && self.tab.is_design() {
            self.design_bars(ui);
            return;
        }
        use shortcuts::Fixed;
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| self.fixed_contents(ui, Fixed::File));
            if active && let Some(i) = self.tab.library() {
                ui.menu_button("Edit", |ui| self.libraries[i].locate_menu(ui));
            }
            if active && self.tab == Tab::Stackup {
                ui.menu_button("Edit", |ui| {
                    ui.add_enabled_ui(self.stack_writable(), |ui| self.stack_ui.controls(ui, true));
                });
            }
            if active && self.tab.job_id().is_some() {
                ui.menu_button("Edit", |ui| self.output_edit_menu(ui));
            }
            if let Some(e) = self.active_drawing() {
                ui.menu_button("Edit", |ui| e.edit_menu(ui));
            }
            ui.menu_button("Project", |ui| self.fixed_contents(ui, Fixed::Project));
            ui.menu_button("Design", |ui| self.fixed_contents(ui, Fixed::Design));
            if !active || !self.tab.is_schematic() {
                ui.menu_button("Simulate", |ui| {
                    for name in ["Simulation Dashboard", "Run Simulation    F9"] {
                        ui.add_enabled(false, egui::Button::new(name))
                            .on_disabled_hover_text("Open a project schematic first");
                    }
                    ui.weak("Open a project schematic first");
                });
            }
            if active && self.tab == Tab::Bom {
                ui.menu_button("Reports", |ui| self.fixed_contents(ui, Fixed::Reports));
            }
            if let Some(e) = self.active_drawing() {
                ui.menu_button("Place", |ui| e.place_menu(ui));
            }
            ui.menu_button("Tools", |ui| self.fixed_contents(ui, Fixed::Tools));
            ui.menu_button("View", |ui| self.fixed_contents(ui, Fixed::View));
            self.window_documents(ui);
            startup::updates::help(ui);
        });
    }
    fn fixed_contents(&mut self, ui: &mut egui::Ui, section: shortcuts::Fixed) {
        use shortcuts::{Fixed, access};
        let active = !self.documents.tabs.is_empty();
        let pcb_update = self
            .state
            .as_ref()
            .and_then(|s| {
                s.manifest
                    .documents
                    .iter()
                    .find(|d| d.kind == eda_model::DocumentKind::Pcb)
            })
            .map_or_else(
                || "Update PCB Document".into(),
                |d| format!("Update PCB Document {}", file_name(&d.path)),
            );
        match section {
            Fixed::File => {
                ui.menu_button((surface::gutter(""), "New"), |ui| {
                    if !self.closing() && ui.button((surface::gutter(""), "Project…")).clicked() {
                        self.new_project
                            .begin(&mut self.new_project_open, &self.preferences.document_path);
                        ui.close();
                    }
                    ui.separator();
                    self.new_documents(ui);
                    if ui
                        .button((surface::gutter("Library"), "Library…"))
                        .clicked()
                    {
                        self.new_symbol = false;
                        self.new_library = true;
                        ui.close();
                    }
                    if ui
                        .button((surface::gutter("CAM"), "CAM Document"))
                        .clicked()
                    {
                        self.cam.get_or_insert_with(Default::default).focus = true;
                        ui.close();
                    }

                    if ui
                        .button((surface::gutter("Component"), "Component…"))
                        .clicked()
                    {
                        self.footprint_request(footprint_library::Request::Component);
                        ui.close();
                    }
                    ui.separator();
                    self.new_group_button(ui);
                });
                if free::menu(ui) {
                    self.pick_files();
                }
                if ui.button("Open Simulation Data…").clicked() {
                    self.simulation.data.choose();
                    ui.close()
                }
                ui.separator();
                if access(ui, "&Open Project…", "") {
                    ui.close();
                    self.picker = Some(project_picker::Picker::recent(Some(
                        &self.client.record.manifest_path,
                    )));
                }
                if let Some(e) = self.active_drawing() {
                    e.dxf_menu(ui);
                }
                if active
                    && matches!(self.tab, Tab::Drawing(_))
                    && ui.button((surface::gutter(""), "Export to PDF…")).clicked()
                {
                    if self.flush_drawing()
                        && let Some(e) = self.active_drawing()
                    {
                        e.export();
                    }
                    ui.close();
                }
                if active && self.tab == Tab::Pcb {
                    ui.menu_button((surface::gutter(""), "Export"), |ui| {
                        if ui.button("STEP 3D…").clicked() {
                            self.export_step();
                            ui.close();
                        }
                    });
                }
                if active
                    && self.tab.library().is_none()
                    && self.tab.job_id().is_none()
                    && self.tab != Tab::Bom
                    && self.tab != Tab::Stackup
                    && ui
                        .add(
                            egui::Button::new((surface::gutter(""), "Print…"))
                                .shortcut_text("Ctrl+P"),
                        )
                        .clicked()
                {
                    self.print_active();
                    ui.close();
                }
                if active
                    && (self.tab.is_schematic() || self.tab == Tab::Pcb)
                    && ui.button((surface::gutter(""), "Print Preview")).clicked()
                {
                    self.print_active();
                    ui.close();
                }
                self.library_file_menu(ui);
                self.import_wizard.menu(ui);
                self.saved_menu(ui);
                if ui
                    .add_enabled(
                        !self.documents.tabs.is_empty(),
                        egui::Button::new((
                            surface::gutter("Save"),
                            if self.tab == Tab::Stackup {
                                "Save to PCB    Ctrl+S"
                            } else {
                                "Save    Ctrl+S"
                            },
                        )),
                    )
                    .clicked()
                {
                    self.save_tab(self.tab);
                    ui.close();
                }
                if active && self.tab != Tab::Stackup {
                    self.snapshot_menu(ui, self.tab);
                }
                self.copy_button(ui, false);
                if ui
                    .add_enabled(
                        !self.documents.tabs.is_empty(),
                        egui::Button::new((surface::gutter(""), "Close Document    Ctrl+F4")),
                    )
                    .clicked()
                {
                    self.start_close(ui.ctx(), self.tab);
                    ui.close();
                }
                if ui.button((surface::gutter(""), "Close Project")).clicked() {
                    self.group.close = Some(group::Scope::Project(self.session()));
                    ui.close();
                }
                if ui
                    .button((surface::gutter("Save All"), "Save All"))
                    .clicked()
                {
                    self.request(Operation::SaveAll);
                    ui.close();
                }
                if active && self.tab == Tab::Pcb {
                    use eda_engine::testpoints::Stage;
                    for (label, stage) in [
                        ("Fabrication Outputs", Stage::Fabrication),
                        ("Assembly Outputs", Stage::Assembly),
                    ] {
                        ui.menu_button((surface::gutter(""), label), |ui| {
                            if matches!(stage, Stage::Fabrication) {
                                self.direct_menu(ui);
                            } else if ui.button("Generates pick and place files…").clicked() {
                                self.open_report(eda_model::outputs::Generator::PickPlace, true);
                                ui.close();
                            }
                            if ui.button("Test Point Report…").clicked() {
                                self.open_probe_report(stage, false);
                                ui.close();
                            }
                        });
                    }
                }
                if self.run_button(ui, (surface::gutter(""), "Generate Outputs")) {
                    self.generate_outputs();
                    ui.close();
                }
            }
            Fixed::Edit => {
                self.history_controls(ui, false);
                ui.separator();
                if self.tab == Tab::Pcb {
                    ui.menu_button("Origin", |ui| {
                        if ui.button("Set").clicked() {
                            self.reset_editor_interaction();
                            self.pcb_ui.setting_origin = true;
                            self.status = "Click to set relative origin".into();
                            ui.close();
                        }
                        if ui.button("Reset").clicked() {
                            self.pcb_ui.origin = Point::default();
                            ui.close();
                        }
                    });
                    ui.menu_button("Move", |ui| self.move_menu(ui));
                }
                self.jump_menu(ui);
                self.align_menu(ui);
                ui.menu_button("Deselect", |ui| self.selection_choices(ui, false));
                self.memory_menu(ui);
                if self.tab != Tab::Pcb {
                    self.increment_part_menu(ui);
                    self.schematic_edit_menu(ui);
                    self.refactor_menu(ui);
                    ui.menu_button("Select", |ui| {
                        self.selection_choices(ui, true);
                        if ui.button("PCB Components").clicked() {
                            self.jump_to_counterparts();
                            ui.close();
                        }
                    });
                    if ui.button("Break Wire").clicked() {
                        self.reset_editor_interaction();
                        self.tool = Tool::BreakWire;
                        self.status =
                            "Break Wire · click to cut two snap steps · Esc to finish".into();
                        ui.close();
                    }
                    return;
                }
                ui.menu_button("Select", |ui| {
                    self.selection_choices(ui, true);
                    if ui.button("All Locked").clicked() {
                        self.select_locked();
                        ui.close();
                    }
                    for (label, tool) in [
                        ("Net", Tool::SelectNet),
                        ("Component Nets", Tool::SelectComponentNets),
                        ("Physical Connection", Tool::SelectPhysical),
                        (
                            "Physical Connection Single Layer",
                            Tool::SelectPhysicalLayer,
                        ),
                        ("Component Connections", Tool::SelectComponentConnections),
                    ] {
                        if ui.button(label).clicked() {
                            self.begin_copper_selection(tool);
                            ui.close();
                        }
                    }
                    if ui.button("Off Grid Pads").clicked() {
                        self.reset_editor_interaction();
                        self.select_off_grid_pads();
                        ui.close();
                    }
                    self.command_button(ui, EditorAction::ConnectedCopper);

                    if ui
                        .add_enabled(
                            !self.preferences.popup_enabled,
                            egui::Button::new("Select overlapped    Shift+Tab"),
                        )
                        .clicked()
                    {
                        self.pcb_ui.cycle = true;
                        ui.close();
                    }
                });
            }
            Fixed::Place if self.tab.is_schematic() => {
                if ui.button("Reuse Block").clicked() {
                    self.reveal(PanelTab::Reuse);
                    ui.close();
                }
                ui.menu_button("Directives", |ui| self.directive_menu(ui));
                self.bus_menu(ui);
                self.drawing_menu(ui);
                self.terminal_menu(ui);
                self.power_menu(ui);
            }
            Fixed::Place => {
                self.body_menu(ui);
                self.place_route(ui);
                self.jumper_place(ui);
                self.polygon_place(ui);
            }
            Fixed::Project => {
                self.project_documents_button(ui);
                self.membership_buttons(ui);
                self.close_project_documents_button(ui);
                ui.menu_button("Add New to Project", |ui| self.new_documents(ui));
                if active && self.tab.is_design() {
                    self.release_button(ui);
                }
                self.add_child_button(ui);
                if self.state.is_some() && ui.button("ActiveBOM…").clicked() {
                    self.open_bom();
                    ui.close();
                }
                if access(ui, "&Variants…", &self.fixed_hint(Fixed::Project, 'V')) {
                    self.variants.open_all();
                    ui.close();
                }
                self.component_variant_menu(ui);
                self.free.storage.physical(ui);

                if !self.documents.project_closed {
                    ui.menu_button("History & Version Control", |ui| {
                        self.git.menu(ui);
                        if let Some(legacy) = history::entries(ui) {
                            self.open_local_history(legacy);
                            ui.close();
                        }
                    });
                }
                if ui.button("Close Project").clicked() {
                    self.group.close = Some(group::Scope::Project(self.session()));
                    ui.close();
                }
                let project_name = self.state.as_ref().map_or("", |s| s.manifest.name.as_str());
                if ui
                    .button(format!("Validate PCB Project {project_name}"))
                    .clicked()
                {
                    self.check(Operation::ErcRun);
                    ui.close();
                }
                if ui.button("Project Options…").clicked() {
                    self.show_project_options = true;
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Component Links…").clicked() {
                    self.eco = None;
                    self.component_links(false);
                    ui.close();
                }
                if ui.button(&pcb_update).clicked() {
                    self.propose();
                    ui.close();
                }
            }
            Fixed::Design => {
                if active && self.tab == Tab::Pcb && ui.button("Classes…").clicked() {
                    self.open_physical_tab(1);
                    ui.close();
                }
                if active && self.drawing_target().is_some() {
                    self.template_menu(ui);
                }
                if active && self.tab == Tab::Pcb {
                    self.timing_button(ui);
                    self.signal_button(ui, signal_tools::Page::Pairs, "Differential Pairs Editor…");
                    self.layout_button(ui, layout_tools::Mode::Lands, "Pad Stacks…", None);
                }
                if active && self.tab == Tab::Pcb {
                    ui.menu_button("Rooms", |ui| {
                        if ui
                            .button("Create Rectangular Room from selected components")
                            .clicked()
                        {
                            self.create_room();
                            ui.close();
                        }
                        self.layout_button(ui, layout_tools::Mode::Rooms, "Define Rooms…", None);
                        if ui.button("Move Room").clicked() {
                            self.start_pick(room_pick::Stage::Move);
                            ui.close();
                        }
                        self.layout_button(
                            ui,
                            layout_tools::Mode::Move,
                            "Move Room or Selection…",
                            None,
                        );
                        if ui.button("Copy Room Formats…").clicked() {
                            self.start_pick(room_pick::Stage::Copy(None));
                            ui.close();
                        }
                    });
                }
                self.hierarchy_menu(ui);
                if active && self.tab.is_schematic() && ui.button(&pcb_update).clicked() {
                    self.propose();
                    ui.close();
                }
                if active
                    && self.tab == Tab::Pcb
                    && ui
                        .button(format!(
                            "Import Changes from {}",
                            self.client
                                .record
                                .manifest_path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                        ))
                        .clicked()
                {
                    self.propose();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Update Schematics…").clicked() {
                    self.review_back_annotation = true;
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Layer Stack Manager").clicked() {
                    self.open_stack();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb {
                    ui.menu_button("Board Shape", |ui| self.cutout_menu(ui));
                }
                if active && self.tab == Tab::Pcb && access(ui, "&Edit Board Shape", "") {
                    self.reset_editor_interaction();
                    self.tool = Tool::EditOutline;
                    self.status = "Drag edge or vertex · Shift+Space changes handle mode · Ctrl-click insert or remove · Shift suppresses guides".into();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Redefine Board Shape").clicked() {
                    self.begin_outline_tool(Tool::RedefineOutline);
                    self.status="Click vertices · Shift+Space mode · Space bend · 1 single/paired · Backspace · right-click/Esc closes · arcs unavailable".into();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Modify Board Shape").clicked() {
                    self.begin_outline_tool(Tool::RedefineOutline);
                    self.pcb_ui.outline.modify = true;
                    self.status = "Start on an edge and rejoin the perimeter · Esc cancels".into();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Move Board Shape").clicked() {
                    self.begin_outline_tool(Tool::MoveOutline);
                    self.status =
                        "Place the lower-left corner of the board bounds · Esc to cancel".into();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Move Board").clicked() {
                    self.begin_outline_tool(Tool::MoveBoard);
                    self.status =
                        "Place the board and its contents by the lower-left corner · Esc to cancel"
                            .into();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Mounting Holes…").clicked() {
                    self.holes = holes::HoleEditor::new();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb {
                    ui.menu_button("Netlist",|ui|{
                        if ui.button("Clean Single Nets").clicked(){
                            self.reset_editor_interaction();
                            self.tool=Tool::CleanNet;
                            self.status="Pick copper to clean stacked tracks · click empty space for net names · Esc to finish".into();
                            ui.close();
                        }
                        if ui.button("Clean All Nets").clicked(){
                            self.reset_editor_interaction();
                            self.clean_tracks(None);
                            ui.close();
                        }
                    });
                }
                self.requirement_menu(ui, active);
            }
            Fixed::Route => {
                self.setup_button(ui);

                self.tune_buttons(ui, None);
                self.signal_button(
                    ui,
                    signal_tools::Page::PairRoute,
                    "Interactive Differential Pair Routing",
                );
                self.signal_button(ui, signal_tools::Page::Bus, "Interactive Multi-Routing");
                ui.menu_button("Fanout", |ui| {
                    if ui.button("Component").clicked() {
                        self.start_pick(room_pick::Stage::Fanout(false));
                        ui.close();
                    }
                    if ui.button("Selected Components").clicked() {
                        self.selected_fanout();
                        ui.close();
                    }
                    if ui.button("Pad").clicked() {
                        self.start_pick(room_pick::Stage::Fanout(true));
                        ui.close();
                    }
                });
                self.layout_button(ui, layout_tools::Mode::Thermal, "Thermal Via Array…", None);
                if ui.button("Review Duplicate Vias…").clicked() {
                    self.review_duplicate_vias = true;
                    ui.close();
                }
                self.route_actions(ui, None);
                if ui.button("Gloss All Tracks").clicked() {
                    self.execute(Command::GlossTracks);
                    ui.close();
                }
            }
            Fixed::Unroute => {
                if access(ui, "&Connection", "") {
                    self.reset_editor_interaction();
                    self.tool = Tool::UnrouteConnection;
                    self.set_tool_prompt(
                        "Pick a track, via or pad to un-route one connection · Esc to finish",
                    );
                    ui.close();
                }
                if access(ui, "C&omponent", "") {
                    self.reset_editor_interaction();
                    self.tool = Tool::UnrouteComponent;
                    self.set_tool_prompt(
                        "Pick a component or click empty space for designators · Esc to finish",
                    );
                    ui.close();
                }
                if access(ui, "&Room", "") {
                    self.start_pick(room_pick::Stage::Unroute);
                    ui.close();
                }
            }
            Fixed::Simulate => {
                if active
                    && self.tab.is_schematic()
                    && let Some(name) = self.simulation.menu(ui)
                {
                    if name.is_empty() {
                        self.component_search.clear();
                        self.component_source = 3;
                        self.reveal(PanelTab::Components);
                    } else {
                        match eda_engine::simulation::virtual_parts::generic(name) {
                            Ok((s, v)) => self.begin_virtual(s, v, None, None),
                            Err(e) => self.open_feedback(format!("{e:#}")),
                        }
                    }
                }
            }
            Fixed::Reports => {
                if self.tab.is_schematic() {
                    self.automatic_references_menu(ui);
                    if ui.button("Bill of Materials…").clicked() {
                        self.open_report(eda_model::outputs::Generator::Bom, true);
                        ui.close();
                    }
                    return;
                }
                if ui.button("Bill of Materials…").clicked() {
                    self.open_report(eda_model::outputs::Generator::Bom, true);
                    ui.close();
                }
                if self.tab == Tab::Bom {
                    return;
                }
                if ui.button("Board Information…").clicked() {
                    self.show_board_report = true;
                    ui.close();
                }
                if ui.button("Netlist Status…").clicked() {
                    self.report_mils = self.pcb_grid_mils;
                    self.generate_net_status();
                    self.net_status_open = true;
                    ui.close();
                }
                if self.mechanical.active {
                    if ui.button("Measure 3D Objects").clicked() {
                        self.measure_3d();
                        ui.close();
                    }
                    return;
                }
                if ui
                    .add_enabled(
                        !self.selection.ids.is_empty(),
                        egui::Button::new("Measure Selected Objects"),
                    )
                    .clicked()
                {
                    self.report_mils = self.pcb_grid_mils;
                    self.measure_selection = true;
                    ui.close();
                }
                if ui.button("Measure Primitives").clicked() {
                    self.reset_editor_interaction();
                    self.tool = Tool::MeasurePrimitives;
                    self.status =
                        "Click two copper primitives to measure their edge clearance".into();
                    ui.close();
                }
                if ui.button("Measure Distance    Ctrl+M").clicked() {
                    self.start_measurement();
                    ui.close();
                }
            }
            Fixed::Placement => {
                if active
                    && self.tab == Tab::Pcb
                    && access(
                        ui,
                        "Reposition Selected &Components",
                        &format!("I, C    {}", self.fixed_hint(Fixed::Placement, 'C')),
                    )
                {
                    self.reposition_selected();
                    ui.close();
                }
            }
            Fixed::Tools => {
                if active && self.tab.is_schematic() && ui.button("Select PCB Components").clicked()
                {
                    self.jump_to_counterparts();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb {
                    ui.menu_button("Convert", |ui| self.explode_menu(ui));
                }
                if active
                    && (self.tab.is_schematic()
                        || matches!(self.tab, Tab::Pcb | Tab::Footprints | Tab::Symbols))
                    && ui.button("Footprint Manager…").clicked()
                {
                    self.open_manager();
                    ui.close();
                }
                if active
                    && (self.tab == Tab::Symbols || self.tab.is_schematic())
                    && ui.button("XSpice Model Wizard…").clicked()
                {
                    self.open_wizard(None);
                    ui.close();
                }
                if active && self.tab.is_schematic() {
                    ui.menu_button("Convert", |ui| self.snippet_create_button(ui));
                    if ui.button("Up/Down Hierarchy").clicked() {
                        self.begin_hierarchy_navigation();
                        ui.close();
                    }
                }
                if active && self.tab == Tab::Pcb && self.mechanical.active {
                    ui.menu_button("3D Body Placement", |ui| {
                        if ui.button("Measure Distances").clicked() {
                            self.vertex_3d();
                            ui.close();
                        }
                    });
                }
                if active && self.tab == Tab::Stackup {
                    ui.add_enabled_ui(self.stack_writable(), |ui| {
                        self.stack_ui.tools(ui, self.state.as_ref())
                    });
                    return;
                }
                if active && self.tab.job_id().is_some() {
                    self.output_tools(ui);
                }
                if let Some(e) = self.active_drawing() {
                    e.tools(ui);
                    ui.separator();
                }
                if active && self.tab.is_schematic() && self.documents.hierarchy.compiled.is_none()
                {
                    if ui.button("Item Manager…").clicked() {
                        self.item_manager();
                        ui.close();
                    }
                    if ui.button("Update From Libraries…").clicked() {
                        self.open_updates(None);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.update_selection().is_empty(),
                            egui::Button::new("Update Selected From Libraries…"),
                        )
                        .clicked()
                    {
                        self.start_updates(None, true);
                        ui.close();
                    }
                }
                if active
                    && self.component_editor.is_none()
                    && ui.button("Footprints Batch Generator…").clicked()
                {
                    self.footprint_batch = Some(Default::default());
                    ui.close();
                }
                if active
                    && self.component_editor.is_none()
                    && ui.button("Footprint Wizard…").clicked()
                {
                    self.footprint_request(footprint_library::Request::Wizard);
                    ui.close();
                }
                if active && (self.tab == Tab::Pcb || self.tab.is_schematic()) {
                    if self.tab.is_schematic() {
                        if ui.button("Configure Pin Swapping…").clicked() {
                            self.swap_setup(false);
                            ui.close();
                        }
                    } else {
                        self.signal_button(ui, signal_tools::Page::Swap, "Configure Pin Swapping…");
                    }
                    ui.menu_button("Pin/Part Swapping", |ui| {
                        if ui.button("Configure…").clicked() {
                            self.swap_setup(false);
                            ui.close();
                        }
                        if self.tab == Tab::Pcb
                            && ui.button("Automatic Pin/Net Optimizer…").clicked()
                        {
                            self.swap_setup(true);
                            ui.close();
                        }
                        if self.tab == Tab::Pcb {
                            self.interactive_swaps(ui);
                        }
                        if self.tab == Tab::Pcb && ui.button("Interactive Part Swapping").clicked()
                        {
                            self.begin_manual_swap();
                            ui.close();
                        }
                    });
                }
                if active && self.tab == Tab::Pcb {
                    self.layout_button(
                        ui,
                        layout_tools::Mode::Lands,
                        "Remove Unused Pad Shapes…",
                        None,
                    );
                    ui.menu_button("Via Stitching / Shielding", |ui| {
                        self.copper_button(ui, copper::Mode::Stitch, "Add Stitching to Net…", None);
                        self.copper_button(ui, copper::Mode::Shield, "Add Shielding to Net…", None);
                        self.layout_button(ui, layout_tools::Mode::Shield, "Shield Segment…", None);
                    });
                }
                if active && self.tab.is_schematic() && self.documents.hierarchy.compiled.is_none()
                {
                    if ui.button("Normalize Symbol Fills…").clicked() {
                        self.edit_styles(None);
                        ui.close();
                    }
                    self.recover_menu(ui);
                }
                if active && self.tab == Tab::Pcb {
                    self.teardrop_menu(ui);
                    ui.menu_button("Split Planes", |ui| self.split_menu(ui));
                    ui.menu_button("Polygon Pours", |ui| self.polygon_tools(ui));
                }
                if self.tab.is_schematic() && active {
                    ui.menu_button("Annotation", |ui| {
                        self.annotation_menu(ui);
                        ui.separator();
                        self.number_menu(ui);
                    });
                }
                if active
                    && self.tab.is_design()
                    && ui.button("Jump to Corresponding Components").clicked()
                {
                    self.jump_to_counterparts();
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && ui.button("Testpoint Manager…").clicked() {
                    self.testpoints.open = true;
                    ui.close();
                }
                if access(ui, "&Preferences…", "") {
                    if active && self.tab.is_design() {
                        self.editor_preferences();
                    } else {
                        self.open_preferences();
                    }
                    ui.close();
                }
                if ui.button("Design Rule Check").clicked() {
                    self.drc_dialog = true;
                    ui.close();
                }
                if active && self.tab == Tab::Pcb && !self.mechanical.active {
                    if ui
                        .add_enabled(
                            self.tool == Tool::Select,
                            egui::Button::new("Browse Violations    Shift+V"),
                        )
                        .clicked()
                    {
                        self.browse_violations();
                        ui.close();
                    }
                    if access(
                        ui,
                        "Reset Error &Markers",
                        &self.fixed_hint(Fixed::Tools, 'M'),
                    ) {
                        self.reset_error_markers();
                        ui.close();
                    }
                }
            }
            Fixed::Check => {
                if access(
                    ui,
                    "&Run Design Rule Check",
                    &self.fixed_hint(Fixed::Check, 'R'),
                ) {
                    self.check(Operation::DrcRun);
                    ui.close();
                }
                if ui.button("Design Rule Check…").clicked() {
                    self.drc_dialog = true;
                    ui.close();
                }
            }
            Fixed::View => {
                self.full_button(ui);
                if active && self.tab == Tab::Pcb {
                    ui.menu_button("Jumpers", |ui| self.jumper_menu(ui, false));
                }
                if let Some(e) = self.active_drawing() {
                    e.view_menu(ui);
                }
                if active && !self.viewing_3d() && (self.tab.is_schematic() || self.tab == Tab::Pcb)
                {
                    self.net_color_menu(ui);
                    ui.separator();
                }
                if active && self.tab == Tab::Pcb {
                    if ui.button("Board Planning Mode    1").clicked() {
                        self.mode(false);
                        self.pcb_ui.outline.planning = true;
                        ui.close();
                    }
                    for (label, on) in [
                        ("2D Layout Mode    2", false),
                        ("3D Layout Mode    3", true),
                    ] {
                        if ui
                            .selectable_label(self.mechanical.active == on, label)
                            .clicked()
                        {
                            self.mode(on);
                            ui.close();
                        }
                    }
                }
                if active && self.tab == Tab::Pcb {
                    if self.mechanical.active {
                        ui.menu_button("3D View Control", |ui| self.mechanical.orientations(ui));
                    } else {
                        ui.menu_button("Connections", |ui| {
                            for (label, show, part) in [
                                ("Show Net", true, false),
                                ("Hide Net", false, false),
                                ("Show Component", true, true),
                                ("Hide Component", false, true),
                            ] {
                                if ui.button(label).clicked() {
                                    self.reset_editor_interaction();
                                    self.pcb_ui.pickup.connection = Some((show, part));
                                    self.status =
                                        "Click target or empty space to choose · right-click ends"
                                            .into();
                                    ui.close();
                                }
                            }
                            ui.checkbox(
                                &mut self.pcb_ui.pickup.all_lines,
                                "All Connections in Single Layer Mode",
                            );
                            if ui.button("Show All").clicked() {
                                self.view_connections = true;
                                self.hidden_connections.clear();
                                ui.close();
                            }
                            if ui.button("Hide All").clicked() {
                                if let Some(s) = &self.state {
                                    self.hidden_connections =
                                        s.pcb.nets.iter().map(|n| n.id).collect();
                                }
                                ui.close();
                            }
                            let ids = self
                                .state
                                .as_ref()
                                .map(|s| {
                                    s.pcb
                                        .pads
                                        .iter()
                                        .filter(|p| {
                                            self.selection.contains(p.component_id)
                                                || self.selection.contains(p.id)
                                        })
                                        .filter_map(|p| p.net_id)
                                        .collect::<HashSet<_>>()
                                })
                                .unwrap_or_default();
                            for (label, show) in [
                                ("Show Component Nets", true),
                                ("Hide Component Nets", false),
                            ] {
                                if ui
                                    .add_enabled(!ids.is_empty(), egui::Button::new(label))
                                    .clicked()
                                {
                                    if show {
                                        self.view_connections = true;
                                        self.hidden_connections.retain(|id| !ids.contains(id));
                                    } else {
                                        self.hidden_connections.extend(&ids);
                                    }
                                    ui.close();
                                }
                            }
                        });
                    }
                }
                if active && self.tab.is_design() {
                    shortcuts::submenu(ui, "&Toolbars", None, |ui| self.toolbar_options(ui));
                }
                ui.menu_button("Desktop Layouts", |ui| self.free.docks.layouts_menu(ui));
                if active && self.tab.is_design() {
                    self.zoom_menu(ui);
                }
                if active
                    && self.tab.is_design()
                    && !self.viewing_3d()
                    && ui.button("Jump…    J").clicked()
                {
                    self.open_jump();
                    ui.close();
                }
                ui.menu_button("Panels", |ui| self.panel_menu(ui));
                if active && self.tab.is_schematic() {
                    if ui.button("Toggle Units").clicked() {
                        let mut w = self.preferences.wiring.clone();
                        w.mils = !w.mils;
                        self.save_wiring(w);
                        ui.close();
                    }
                    ui.menu_button("Grids", |ui| {
                        let mut w = self.preferences.wiring.clone();
                        w.grids(ui);
                        self.save_wiring(w);
                        let mut changed = ui
                            .checkbox(
                                &mut self.show_schematic_grid,
                                "Visible Grid  (Ctrl+Shift+G)",
                            )
                            .changed();
                        ui.horizontal(|ui| {
                            let factor = if self.preferences.wiring.mils {
                                MM_PER_MIL
                            } else {
                                1.
                            };
                            let mut value = self.grid / factor;
                            ui.label(if self.preferences.wiring.mils {
                                "Snap Grid mil"
                            } else {
                                "Snap Grid mm"
                            });
                            if ui
                                .add(
                                    egui::DragValue::new(&mut value)
                                        .range(0.05 / factor..=10. / factor),
                                )
                                .changed()
                            {
                                self.grid = value * factor;
                                changed = true;
                            }
                        });
                        if changed {
                            self.commit_schematic_grid();
                        }
                    });
                }
                if active && self.tab == Tab::Pcb && ui.button("View Configuration  (L)").clicked()
                {
                    self.pcb_ui.view_options = false;
                    self.reveal(PanelTab::View);
                    ui.close();
                }

                ui.checkbox(&mut self.free.docks.layout.status, "Status Bar");
                if active && self.tab.is_design() {
                    self.status_options(ui);
                }
            }
            Fixed::Window => self.window_contents(ui),
            Fixed::Help => {
                startup::updates::items(ui);
                ui.separator();
                if access(ui, "&Help for Current Command", "F1") {
                    self.command_help = true;
                    ui.close();
                }
            }
        }
    }

    fn panel_menu(&mut self, ui: &mut egui::Ui) {
        self.panel_entries(ui);
    }

    fn project_rows(&mut self, ui: &mut egui::Ui, prefix: &str) {
        if self.group.inactive
            && manage_missing()
            && let Some(host) = &self._host
        {
            let index = &mut self.documents.nav.insight;
            if index
                .checked
                .is_none_or(|t| t.elapsed() > Duration::from_millis(750))
            {
                index.missing = host.missing_files();
                index.checked = Some(Instant::now());
            }
            let names = index.missing.clone();
            if !names.is_empty() {
                let label = format!(
                    "!  {} · {} missing · Repair…",
                    self.client.record.manifest_path.display(),
                    names.len()
                );
                if ui.button(label).clicked() {
                    self.show_owner();
                }
                for n in &names {
                    ui.weak(n);
                }
                if self
                    .state
                    .as_ref()
                    .is_some_and(|s| s.manifest.documents.iter().any(|d| names.contains(&d.path)))
                {
                    return;
                }
            }
        }
        if let Some(state) = &self.state {
            let project_name = state.manifest.name.clone();
            let documents = state.manifest.documents.clone();
            let schematic_count = self
                .documents
                .full_schematic
                .as_ref()
                .unwrap_or(&state.schematic)
                .components
                .len();
            let full = self
                .documents
                .full_schematic
                .as_ref()
                .unwrap_or(&state.schematic);
            let repeated = full
                .sheets
                .iter()
                .flat_map(|p| &p.symbols)
                .any(|s| s.channel.is_some());
            let physical_count = repeated.then(|| {
                full.components
                    .iter()
                    .map(|c| (c.sheet_id, c.physical_id()))
                    .collect::<std::collections::HashSet<_>>()
                    .into_iter()
                    .map(|(id, _)| full.instances(id).count().max(1))
                    .sum::<usize>()
            });
            let pcb_count = state.pcb.components.len();
            let net_count = state.pcb.nets.len();
            let project_id = state.manifest.id;
            let manifest = &self.client.record.manifest_path;
            let filename = manifest.file_name().unwrap_or_default().to_string_lossy();
            let label = format!("{prefix}{filename}");
            let selected = self.group.selected
                && self.free.focus.is_none()
                && self.documents.focus.is_none()
                && self.documents.nav.panel.attachment.is_none()
                && !self.documents.nav.constraint_focus;
            let mut details = format!("{project_name} · {}", self.git.summary_text());
            if self.preferences.files.paths {
                details.push_str(&format!("\n{}", manifest.display()));
            }
            if !documents.iter().any(|d| d.kind == DocumentKind::Schematic) {
                details.push_str("\nNo schematic");
            } else if let Some(count) = physical_count {
                details.push_str(&format!(
                    "\n{schematic_count} symbols · {count} physical parts"
                ));
            } else {
                details.push_str(&format!("\n{schematic_count} schematic parts"));
            }
            if documents.iter().any(|d| d.kind == DocumentKind::Pcb) {
                details.push_str(&format!("\n{pcb_count} PCB parts · {net_count} nets"));
            } else {
                details.push_str("\nNo PCB");
            }
            let id = ui.make_persistent_id(("expanded", self.session()));
            let (project, expanded) = project_row::disclosure(
                ui,
                id,
                self.preferences.files.expansion != 0,
                !self.documents.nav.search.trim().is_empty(),
                |ui| {
                    project_row::Row {
                        kind: "Project",
                        name: &label,
                        selected: !self.group.inactive && self.free.active.is_none(),
                        focused: selected,
                        strong: !self.group.inactive,
                        open: true,
                        dirty: self.documents.dirty.contains(&project_id),
                        vcs: self
                            .preferences
                            .files
                            .vcs
                            .then(|| self.git.badge(&filename)),
                    }
                    .show(ui, id.with("name"))
                },
            );
            let icon = insight::icon(&project);
            if self.preferences.previews[0]
                && let Some(v) = self.insight(&project, icon, None)
            {
                self.activate_row(v);
            }
            if project.hover_pos().is_some_and(|h| h.x >= icon.right()) {
                project.clone().on_hover_text(details);
            }
            if self.git.changed_on_disk() && ui.button("Files changed · Reload…").clicked() {
                self.git.show(0);
                self.show_owner();
            }
            self.drop_free(&project);
            self.project_drop(&project);
            if project.clicked() || project.secondary_clicked() {
                self.group.selected = true;
                self.documents.nav.panel.attachment = None;
                self.free.focus = None;
                self.documents.nav.constraint_focus = false;
                self.documents.focus = None;
            }
            project.context_menu(|ui| {
                self.membership_buttons(ui);
                if ui.button(self.git.summary_text()).clicked() {
                    self.git.show(0);
                    self.show_owner();
                    ui.close();
                }
                if ui.button("Explore").clicked() {
                    self.explore_project();
                    ui.close();
                }
                if ui.button("Project Options…").clicked() {
                    self.show_project_options = true;
                    self.show_owner();
                    ui.close();
                }
                self.release_button(ui);
                if ui.button("Variants…").clicked() {
                    self.variants.open_all();
                    self.show_owner();
                    ui.close();
                }
                ui.menu_button("Add New to Project", |ui| self.new_documents(ui));
                if ui.button("Validate PCB Project").clicked() {
                    self.show_owner();
                    self.check(Operation::ErcRun);
                    ui.close();
                }

                self.add_child_button(ui);
                if self.state.is_some() && ui.button("ActiveBOM…").clicked() {
                    self.open_bom();
                    ui.close();
                }
                if ui.should_close() {
                    self.show_owner();
                }
                self.project_close_menu(ui);
                self.copy_button(ui, true);
                self.rename_menu(ui, None);
                if ui.button("Save Project").clicked() {
                    self.request(Operation::SaveDocument {
                        document_id: project_id,
                    });
                    ui.close();
                }
            });

            if expanded {
                project_row::indent(ui, "content", |ui| {
                    self.variant_project_tree(ui);
                    self.member_tree(ui);
                    self.drc_tree(ui);
                    self.simulation_documents(ui);
                    self.validated_tree(ui);
                });
            }
        }
    }

    fn document_name(&self, tab: Tab) -> String {
        let (kind, fallback) = match tab {
            Tab::Schematic | Tab::Child(_) => (DocumentKind::Schematic, "Schematic"),
            Tab::Stackup => return format!("{} [Stackup]", self.document_name(Tab::Pcb)),
            Tab::Pcb => (DocumentKind::Pcb, "PCB"),
            Tab::Drawing(id) => {
                return self
                    .state
                    .as_ref()
                    .and_then(|s| s.manifest.documents.iter().find(|d| d.id == id))
                    .map(|d| d.path.clone())
                    .unwrap_or_else(|| {
                        self.drawing_index(id)
                            .map(|i| self.drawing_title(i))
                            .unwrap_or_else(|| "Removed drawing".into())
                    });
            }
            Tab::Bom => (DocumentKind::ActiveBom, "ActiveBOM"),
            Tab::Symbols => (DocumentKind::SymbolLibrary, "SCH Library"),
            Tab::Footprints => (DocumentKind::FootprintLibrary, "PCB Library"),
            Tab::OutputJob(_) => (DocumentKind::OutputJob, "Output Job"),
        };
        self.state
            .as_ref()
            .and_then(|state| {
                state.manifest.documents.iter().find(|document| {
                    document.kind == kind && Some(document.id) == self.document_id(tab)
                })
            })
            .map(|document| document.path.clone())
            .unwrap_or_else(|| fallback.to_owned())
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("Panels", |ui| self.panel_menu(ui));
                ui.separator();
                ui.label(format!(
                    "Revision {}",
                    self.revision.map_or(0, |revision| revision.sequence)
                ));
                ui.separator();
                if self.tab == Tab::Pcb {
                    ui.label(self.layer_title(self.layer));
                    let p = self.pcb_ui.cursor;
                    let o = self.pcb_ui.origin;
                    let f = if self.pcb_grid_mils {
                        0.0001
                    } else {
                        0.00000254
                    };
                    ui.monospace(format!(
                        "X {:.3}  Y {:.3}",
                        (p.x - o.x) as f64 * f,
                        (p.y - o.y) as f64 * f
                    ));
                }
                if self.tab.is_schematic() {
                    let p = self.pause_position;
                    let f = if self.preferences.wiring.mils {
                        MM_PER_MIL
                    } else {
                        1.
                    };
                    ui.monospace(format!(
                        "X {:.2}  Y {:.2}",
                        p.x as f32 * 0.00000254 / f,
                        p.y as f32 * 0.00000254 / f
                    ));
                }
                if matches!(self.tab, Tab::Drawing(_)) {
                    if let Some(editor) = self.active_drawing() {
                        ui.label(format!("Grid: {} mm", editor.drawing_grid()));
                    }
                } else if self.tab == Tab::Pcb && self.pcb_grid_mils
                    || self.tab.is_schematic() && self.preferences.wiring.mils
                {
                    ui.label(format!("Grid: {:.3} mil", self.grid / MM_PER_MIL));
                } else if self.tab == Tab::Pcb {
                    ui.label(format!("Grid: {:.4} mm", self.grid));
                } else {
                    ui.label(format!("Grid: {:.2} mm", self.grid));
                }
                // Allocate the remaining width to the message after Panels and editor context.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if self.preparing.is_some() {
                        ui.spinner();
                        ui.label("Preparing PCB copper…");
                        ui.separator();
                    }
                    if !self.online_status(ui) {
                        // Label shows the full message on hover when elided.
                        let message = if self.tool == Tool::Wire
                            && self.tool_prompt.as_deref() == Some(&self.status)
                        {
                            self.wire_status()
                        } else {
                            self.status.clone()
                        };
                        ui.add(egui::Label::new(message).truncate());
                    }
                });
            });
        });
    }

    fn constraint_manager(&mut self, ui: &mut egui::Ui) {
        if !self.show_constraints {
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        self.physical_manager(ui.ctx(), state);
    }

    fn view_settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.pcb_ui.view_options, false, "Layers & Colors");
            ui.selectable_value(&mut self.pcb_ui.view_options, true, "View Options");
        });
        if self.pcb_ui.view_options {
            ui.heading("General Settings");
            let mut active = self.mechanical.active;
            if ui.checkbox(&mut active, "3D").changed() {
                self.mode(active);
            }
            self.mechanical.display_options(ui);
            if active {
                return;
            }
        } else {
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba(&mut self.board_color);
                ui.label("Board area");
            });
            ui.horizontal(|ui| {
                ui.color_edit_button_srgba(&mut self.workspace_color);
                ui.label("2D workspace");
            });
            self.layer_set_controls(ui);
            self.layer_visibility(ui);
            self.mechanical_layers(ui);
            for (i, name) in ["Top Overlay", "Bottom Overlay", "Mechanical 1"]
                .iter()
                .enumerate()
            {
                ui.checkbox(&mut self.annotation_visible[i], *name);
            }
            ui.checkbox(&mut self.mask_visible[0], "Top Solder Mask");
            ui.checkbox(&mut self.mask_visible[1], "Bottom Solder Mask");
            ui.checkbox(&mut self.paste_visible[0], "Top Paste");
            ui.checkbox(&mut self.paste_visible[1], "Bottom Paste");
            self.pcb_ui.mode_config(ui);
            ui.separator();
            ui.heading("View Options");
        }
        self.queries[1].levels.controls(ui, true);
        ui.checkbox(&mut self.show_pcb_grid, "Show Grid");
        ui.checkbox(&mut self.view_connections, "Connection lines");
        let mut show = !self.colors.hide_board;
        if ui.checkbox(&mut show, "Show Net Color Override").changed() {
            self.colors.hide_board = !show;
        }
        ui.checkbox(
            &mut self.pcb_ui.pickup.all_lines,
            "All Connections in Single Layer Mode",
        );
        ui.checkbox(&mut self.view_designators, "Component designators");
        egui::ComboBox::from_label("Testpoints")
            .selected_text(
                self.testpoints
                    .overlay
                    .map_or("Hidden".into(), |s| format!("{s:?}")),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut self.testpoints.overlay, None, "Hidden");
                for s in [
                    eda_engine::testpoints::Stage::Fabrication,
                    eda_engine::testpoints::Stage::Assembly,
                ] {
                    ui.selectable_value(&mut self.testpoints.overlay, Some(s), format!("{s:?}"));
                }
            });
        ui.checkbox(&mut self.plotted_legend, "Preview plotted overlay");
        ui.checkbox(&mut self.assembly_overlay, "Mark Not Fitted components");
        ui.checkbox(&mut self.view_comments, "Component comments");
        if let Some(state) = &self.state {
            egui::ComboBox::from_id_salt("highlight_net")
                .selected_text(
                    self.highlight_net
                        .and_then(|id| state.pcb.nets.iter().find(|net| net.id == id))
                        .map_or("All nets", |net| net.name.as_str()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.highlight_net, None, "All nets");
                    for net in &state.pcb.nets {
                        ui.selectable_value(&mut self.highlight_net, Some(net.id), &net.name);
                    }
                });
        }
    }

    fn open_parts(&mut self) {
        self.reset_editor_interaction();
        self.reveal(PanelTab::Components);
        self.focus_components = true;
        self.status = "Select a component to place".into();
    }

    fn cancel_filtered_placement(&mut self) {
        if self.tool == Tool::Component && self.model_filter.placing.take().is_some() {
            self.placement_paused = false;
            self.tool = Tool::Select;
            self.status = "Filtered component · placement canceled".into();
        }
    }
    fn component_browser(&mut self, ui: &mut egui::Ui) {
        // The dock already scrolls. Allow the placement controls below the
        // bounded results and generic lists their full natural height.
        ui.set_max_height(f32::INFINITY);
        let Some(state) = self.state.clone() else {
            return;
        };
        if !self.tab.is_schematic() || !self.documents.tabs.contains(&self.tab) {
            ui.label("Activate a schematic document to place a component.");
            return;
        }
        let field =
            sourcing::search_field(ui, &mut self.component_search, "Search parts, 20k, 100nF…");
        if std::mem::take(&mut self.focus_components) {
            field.request_focus();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Clear").clicked() {
                self.component_search.clear();
                field.request_focus();
            }
            ui.menu_button("History", |ui| {
                if self.component_history.is_empty() {
                    ui.weak("No recent searches");
                }
                for text in &self.component_history {
                    if ui.button(text).clicked() {
                        self.component_search.clone_from(text);
                        ui.close();
                    }
                }
            });
            let mut sources = vec![
                "All sources",
                "Project",
                "Generic",
                "Simulation Generic Components",
            ];
            if self.preferences.libraries.show {
                sources.push("SPICE Libraries");
            }
            if self.component_source >= sources.len() {
                self.component_source = 0;
            }
            egui::ComboBox::from_id_salt("component source")
                .selected_text(sources[self.component_source])
                .show_ui(ui, |ui| {
                    for (i, text) in sources.iter().enumerate() {
                        ui.selectable_value(&mut self.component_source, i, *text);
                    }
                });
        });
        if field.lost_focus() && !self.component_search.trim().is_empty() {
            self.component_history
                .retain(|s| s != &self.component_search);
            self.component_history
                .insert(0, self.component_search.clone());
            self.component_history.truncate(12);
        }
        ui.separator();
        self.simulation.library.activate(ui);
        if self.component_source >= 2 && self.model_filter.placing.is_some() {
            self.cancel_filtered_placement();
        }
        if self.component_source == 3 {
            self.generic_panel(ui);
            return;
        }
        if self.component_source == 4 {
            if let Some((s, path, r)) = self.simulation.library.tree(ui, &self.component_search) {
                let name = eda_engine::library::datasheets::placement_value(&s).to_owned();
                self.begin_virtual(s, name, path, Some(r));
            }
            return;
        }
        let owner = (self.revision, self.tab);
        if ui.button("Manufacturer Part Search…").clicked()
            || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
        {
            self.search_manufacturer();
            return;
        }
        ui.collapsing("Manage, create and import…", |ui| {
            self.offline.library(ui, &state, owner);
            if ui.button("Part Choices…").clicked() {
                self.open_bom();
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Open revision…").clicked()
                    && let Err(e) = self.offline.load_revision(&state, None, owner)
                {
                    self.status = e.to_string();
                }
                if ui.button("New Component…").clicked() {
                    self.footprint_request(footprint_library::Request::Component);
                }
                if ui
                    .button("Open Part…")
                    .on_hover_text("Load a Copperfold .cfpart copy")
                    .clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Copperfold component", &eda_format::native::PART.0)
                        .pick_file()
                {
                    match component_editor::Editor::load(&path) {
                        Ok(editor) => self.component_editor = Some(editor),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            });
            if ui.button("Import Library Part…").clicked() {
                self.library_browser.open = true;
            }
            if ui.button("Import from File…").clicked() {
                self.library_browser.files();
            }
        });
        if self.component_source != 1
            && let Some(spec) = self.offline.tiles(ui, &self.component_search, owner)
        {
            self.offline.clear_draft();
            self.start_generic(spec);
            return;
        }
        if self.component_source == 2 {
            return;
        }
        use eda_engine::generic::component_match;
        let mut any = false;
        let mut matched_selected = false;
        ui.separator();
        use eda_engine::simulation::discovery::Device;
        use simulation_filter::Coverage;
        let index = self.simulation.library.index.clone();
        let mut symbols = state.symbols.symbols.clone();
        symbols.sort_by(|left, right| left.name.cmp(&right.name));
        let duplicate_names: HashSet<_> = symbols
            .windows(2)
            .filter(|pair| pair[0].name == pair[1].name)
            .map(|pair| pair[0].name.as_str())
            .collect();
        let search = self.component_search.clone();
        let resistance = eda_engine::sourcing::resistance(&search);
        let mut evidence = HashMap::new();
        for p in &state.symbols.catalog_parts {
            if !search.is_empty()
                && !component_match(&p.resistor.mpn, &search)
                && !component_match(&p.resistor.manufacturer, &search)
                && !component_match(&p.order_code, &search)
                && resistance != Some(p.resistor.resistance_milliohms)
            {
                continue;
            }
            let device = Device::resistor(&p.resistor);
            evidence.insert(p.id, (index.supplier_models(&device), Coverage::Unknown));
        }
        for symbol in symbols
            .iter()
            .filter(|s| s.unit.is_none_or(|u| u.family == s.id))
        {
            if !component_match(&symbol.name, &search)
                && !symbol.import.as_ref().is_some_and(|origin| {
                    component_match(&origin.provider, &search)
                        || (origin.provider == "datasheets"
                            && resistance.is_some()
                            && origin
                                .parameters
                                .get("Resistance (mΩ)")
                                .and_then(|v| v.parse::<u64>().ok())
                                == resistance)
                })
            {
                continue;
            }
            let fallback = if !self.simulation.library.ready || index.incomplete {
                Coverage::Unknown
            } else {
                Coverage::No
            };
            evidence.insert(
                symbol.id,
                (index.symbol_models(&Device::symbol(symbol)), fallback),
            );
        }
        let coverage =
            |(models, missing): &(Vec<&eda_engine::simulation::discovery::Entry>, Coverage)| {
                if models.is_empty() {
                    *missing
                } else {
                    Coverage::Yes
                }
            };
        self.model_filter
            .show(ui, evidence.values().map(coverage), true);
        self.model_filter.header(ui);
        evidence.retain(|_, result| self.model_filter.allows(coverage(result)));
        if self
            .model_filter
            .placing
            .is_some_and(|id| !evidence.contains_key(&id))
        {
            self.cancel_filtered_placement();
        }
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for p in &state.symbols.catalog_parts {
                    let Some((models, _)) = evidence.get(&p.id) else {
                        continue;
                    };
                    any = true;
                    matched_selected |= self.placement_catalog == Some(p.id);
                    let response = self.model_filter.row(
                        ui,
                        &format!("{} · {}", p.resistor.mpn, p.order_code),
                        self.placement_catalog == Some(p.id),
                        models,
                    );
                    let mut place = response.double_clicked()
                        || (response.clicked() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    response.context_menu(|ui| {
                        if ui.button("Place").clicked() {
                            place = true;
                            ui.close();
                        }
                    });
                    if response.clicked() || response.drag_started() || place {
                        self.select_catalog_part(p, place);
                        self.model_filter.placing = (self.tool == Tool::Component).then_some(p.id);
                        if response.clicked() && !place {
                            response.request_focus();
                        }
                    }
                    response.dnd_set_drag_payload(ComponentDrop(
                        self.session(),
                        self.tab,
                        p.symbol_id,
                        self.revision,
                    ));
                }
                for symbol in &symbols {
                    let Some((models, _)) = evidence.get(&symbol.id) else {
                        continue;
                    };
                    any = true;
                    let selected = (self.symbol == Some(symbol.id)
                        && self.placement_catalog.is_none())
                        || self.symbol.is_some_and(|id| {
                            symbols.iter().any(|s| {
                                s.id == id && s.unit.is_some_and(|u| u.family == symbol.id)
                            })
                        });
                    matched_selected |= selected;
                    let details = duplicate_names
                        .contains(symbol.name.as_str())
                        .then(|| component_identity(&state, symbol));
                    let response = self.model_filter.row(
                        ui,
                        details
                            .as_ref()
                            .map_or(symbol.name.as_str(), |(label, _)| label.as_str()),
                        selected,
                        models,
                    );
                    if let Some((_, tooltip)) = details {
                        response.clone().on_hover_text(tooltip);
                    }
                    let can_place =
                        self.tab.is_schematic() && self.documents.tabs.contains(&self.tab);
                    let mut place =
                        response.clicked() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if response.clicked() && !place {
                        response.request_focus();
                    }
                    response.context_menu(|ui| {
                        if self.documents.hierarchy.compiled.is_none()
                            && ui.button("Edit Symbol Appearance…").clicked()
                        {
                            self.edit_styles(Some(symbol.id));
                            ui.close();
                        }
                        if ui.button("Create Component…").clicked() {
                            self.footprint_request(footprint_library::Request::Component);
                            ui.close();
                        }
                        let authored = eda_engine::library::authoring::custom(symbol);
                        if ui
                            .add_enabled(authored, egui::Button::new("Edit Component…"))
                            .on_disabled_hover_text(
                                "Only local authored components can be edited here",
                            )
                            .clicked()
                        {
                            if let Some(part) = eda_engine::library::authoring::open(&state, symbol)
                            {
                                self.component_editor = Some(component_editor::Editor::edit(part));
                            }
                            ui.close();
                        }
                        ui.menu_button("Operations", |ui| {
                            if ui
                                .add_enabled(authored, egui::Button::new("Make a copy…"))
                                .on_disabled_hover_text(
                                    "Only local authored components support independent copies",
                                )
                                .clicked()
                            {
                                if let Some(part) =
                                    eda_engine::library::authoring::open(&state, symbol)
                                {
                                    let mut editor = component_editor::Editor::edit(part);
                                    editor.make_copy(self.revision);
                                    self.component_editor = Some(editor);
                                }
                                ui.close();
                            }
                        });
                        if ui
                            .add_enabled(can_place, egui::Button::new("Place"))
                            .clicked()
                        {
                            place = true;
                            ui.close();
                        }
                    });
                    if (place || response.clicked() || response.drag_started())
                        && (!selected
                            || self.placement_catalog.is_some()
                            || self.offline.pending.is_some()
                            || (eda_engine::generic::family_of(symbol).is_some()
                                && self.offline.pending_owner != Some(owner)))
                    {
                        self.placement_catalog = None;
                        self.placement_package = None;
                        self.offline.pending = None;
                        self.symbol = Some(graphical::preferred(&state.symbols.symbols, symbol).id);
                        self.placement_footprint = if symbol
                            .import
                            .as_ref()
                            .is_none_or(|o| o.footprint_id.is_nil())
                        {
                            let mut bindings = state
                                .schematic
                                .components
                                .iter()
                                .filter(|part| part.symbol_id == symbol.id)
                                .filter_map(|part| part.footprint_id);
                            bindings
                                .next()
                                .filter(|id| bindings.all(|other| other == *id))
                        } else {
                            None
                        };
                        self.preview_pin = None;
                        self.placement_options = Default::default();
                        self.placement_options.exclude_from_sim =
                            symbol.simulation_excluded_by_default();
                        if let Some(h) = &symbol.display.hardware {
                            h.apply(&mut self.placement_options);
                        }
                        eda_engine::parameters::primary_visibility(
                            symbol,
                            &mut self.placement_options,
                        );
                        self.value = if let Some(f) = eda_engine::generic::family_of(symbol) {
                            self.offline.pending_owner = Some(owner);
                            f.default.into()
                        } else {
                            eda_engine::library::datasheets::placement_value(symbol).to_owned()
                        };
                        self.designator = next_designator(
                            &state,
                            self.documents
                                .full_schematic
                                .as_ref()
                                .unwrap_or(&state.schematic),
                            symbol.id,
                        );
                        self.preview_rotation = 0;
                        self.preview_mirrored = false;
                    }
                    if let Some(id) = self.symbol {
                        response.dnd_set_drag_payload(ComponentDrop(
                            self.session(),
                            self.tab,
                            id,
                            self.revision,
                        ));
                    }
                    if place || (can_place && response.double_clicked()) {
                        self.model_filter.placing = Some(symbol.id);
                        self.tool = Tool::Component;
                        self.selection.replace(None);
                        self.placement_paused = false;
                    }
                }
            });
        if !any {
            ui.weak("No project matches. Clear the search or try Manufacturer Part Search.");
        }
        if !matched_selected {
            return;
        }
        if let Some((models, _)) = self
            .placement_catalog
            .or(self.symbol)
            .and_then(|id| evidence.get(&id))
        {
            self.model_filter.details(ui, models);
        }
        ui.separator();
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|symbol| Some(symbol.id) == self.symbol)
        {
            if let Some(p) = self
                .placement_catalog
                .and_then(|id| state.symbols.catalog_parts.iter().find(|p| p.id == id))
            {
                ui.strong(&p.resistor.mpn);
                ui.label(format!("{} · {}", p.resistor.value_label(), p.order_code));
                if let Some(fp) = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| f.id == p.footprint_id)
                {
                    ui.label(format!("{} pins · {}", symbol.pins.len(), fp.name));
                    ui.collapsing("Preview models", |ui| {
                        let display = eda_engine::generic::display_symbol(
                            symbol,
                            self.placement_options
                                .symbol_mode
                                .iec(self.preferences.iec_symbols),
                        );
                        super::library::preview_models(ui, &display, fp, &mut self.preview_pin)
                    });
                }
                if ui.button("Place").clicked() {
                    self.select_catalog_part(p, true);
                    self.model_filter.placing = Some(p.id);
                }
                return;
            }
            if let Some((_, pending)) = &self.offline.pending
                && pending.id == symbol.id
            {
                ui.label(format!("{} · {}", self.value, self.offline.pending_title));
                return;
            }
            self.package_picker(ui, &state, symbol);
            let symbol = state
                .symbols
                .symbols
                .iter()
                .find(|s| Some(s.id) == self.symbol)
                .unwrap_or(symbol);
            ui.strong(&symbol.name);
            ui.label(format!("{} pins · {}", symbol.pins.len(), self.value));
            if symbol.simulation_only() {
                if ui.button("Place").clicked() {
                    self.tool = Tool::Component;
                    self.placement_paused = false;
                    self.selection.replace(None);
                }
                if let Some(a) = symbol.import.as_ref().and_then(|o| o.spice_models.first())
                    && eda_engine::simulation::extraction::Recipe::reopen(a).is_ok()
                    && ui.button("Revise in XSpice Model Wizard…").clicked()
                {
                    self.open_wizard(Some(a))
                }
                model_place::details(ui, symbol);
                return;
            }
            if (symbol.import.is_some() || symbol.unit.is_some() || !symbol.display.is_default())
                && ui.button("Edit Library Parts…").clicked()
            {
                self.unit_editor = self
                    .revision
                    .map(|rev| library_units::UnitEditor::new(&state, symbol, rev));
            }
            if let Some(origin) = &symbol.import
                && !origin.footprint_id.is_nil()
            {
                let id = self.placement_footprint.unwrap_or(origin.footprint_id);
                let choices = state.footprints.footprints.iter().filter(|f| {
                    f.id == origin.footprint_id || origin.alternate_footprint_ids.contains(&f.id)
                });
                egui::ComboBox::from_id_salt("place-footprint")
                    .selected_text(
                        choices
                            .clone()
                            .find(|f| f.id == id)
                            .map_or("Footprint", |f| f.name.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for fp in choices {
                            ui.selectable_value(
                                &mut self.placement_footprint,
                                Some(fp.id),
                                &fp.name,
                            );
                        }
                    });
            }
            let chosen = self
                .placement_footprint
                .or_else(|| symbol.import.as_ref().map(|o| o.footprint_id));
            if let Some(fp) = state
                .footprints
                .footprints
                .iter()
                .find(|f| Some(f.id) == chosen)
            {
                if symbol
                    .import
                    .as_ref()
                    .is_none_or(|o| o.footprint_id.is_nil())
                {
                    ui.label(&fp.name);
                }
                if let Some(family) = eda_engine::generic::family_of(symbol)
                    && ui.button("Configure Generic…").clicked()
                    && let Some(mut spec) =
                        eda_engine::generic::Spec::for_footprint(&state, family, fp.id)
                {
                    spec.value.clone_from(&self.value);
                    spec.mode = self.placement_options.symbol_mode;
                    self.offline.edit(spec, None, owner);
                }
                ui.collapsing("Preview models", |ui| {
                    let display = eda_engine::generic::display_symbol(
                        symbol,
                        self.placement_options
                            .symbol_mode
                            .iec(self.preferences.iec_symbols),
                    );
                    super::library::preview_models(ui, &display, fp, &mut self.preview_pin);
                });
            } else {
                ui.weak("No footprint selected");
                ui.collapsing("Preview symbol", |ui| graphical::preview(ui, symbol));
            }
            if ui
                .add_enabled(
                    self.documents.tabs.contains(&self.tab) && self.tab.is_schematic(),
                    egui::Button::new("Place"),
                )
                .on_disabled_hover_text("Open a schematic to place this component")
                .clicked()
            {
                self.tool = Tool::Component;
                self.selection.replace(None);
                self.placement_paused = false;
                self.model_filter.placing = Some(symbol.unit.map_or(symbol.id, |u| u.family));
                self.status = format!("Click the schematic to place {}", symbol.name);
            }
        }
    }

    fn schematic_grid_controls(&mut self, ui: &mut egui::Ui) {
        let mut grid_changed = ui
            .horizontal(|ui| {
                ui.label("Snap Grid mm");
                ui.add(egui::DragValue::new(&mut self.grid).range(0.05..=10.0))
                    .changed()
            })
            .inner;
        grid_changed |= ui
            .checkbox(&mut self.show_schematic_grid, "Visible Grid")
            .changed();
        if grid_changed {
            self.commit_schematic_grid();
        }
    }
    fn configure_placed_generic(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        spec: eda_engine::generic::Spec,
    ) -> bool {
        if let Some(link) = self
            .state
            .as_ref()
            .and_then(|s| s.schematic.components.iter().find(|c| c.id == id))
            .and_then(|c| c.part_options.library_revision.as_deref())
        {
            offline::basis(ui, link);
        }
        if !ui
            .button("Configure Generic…")
            .on_hover_text("Open revision to compare a local file")
            .clicked()
        {
            return false;
        }
        self.offline.edit(spec, Some(id), (self.revision, self.tab));
        true
    }

    fn properties_body(&mut self, ui: &mut egui::Ui) {
        if self.tab == Tab::Pcb && self.body_panel(ui) {
            return;
        }
        if self.tab == Tab::Pcb && self.pattern_properties(ui) {
            return;
        }
        if self.tab.is_schematic()
            && self.selection.single().is_some_and(|id| {
                self.state
                    .as_ref()
                    .is_some_and(|s| s.schematic.components.iter().any(|c| c.id == id))
            })
        {
            // The docking host scrolls. Give component rows their full height
            // before laying out the first field so controls never stack at the bottom.
            ui.set_max_height(f32::INFINITY);
        }
        if self.tab == Tab::Stackup {
            return self.stack_editor(ui, true);
        }
        if self.tab.library().is_some() {
            self.library_summary(ui);
            return;
        }
        if self.tab == Tab::Bom {
            self.bom_properties(ui);
            return;
        }
        if matches!(self.tab, Tab::Drawing(_)) {
            if let Some(e) = self.active_drawing() {
                e.drawing_controls(ui);
            }
            return;
        }
        if self.tab.is_schematic()
            && let Some(tab) = self.documents.hierarchy.compiled
        {
            ui.strong("Compiled channel · Read only");
            ui.label("Select Editor to change the shared source.");
            let physical = self.documents.full_schematic.as_ref().and_then(|full| {
                let id = self.selection.single()?;
                let (part, _, _, name) = eda_engine::channels::physical_occurrences(full)
                    .find(|(part, _, channel, _)| part.id == id && *channel == Some(tab))?;
                let mut physical = part.clone();
                physical.designator = name;
                Some(physical)
            });
            if let Some(physical) = physical
                && let Some(state) = self.state.clone()
            {
                ui.heading(&physical.designator);
                ui.label(&physical.value);
                self.probe_component_pins(ui, &state, &physical);
            }
            return;
        }
        if self.tab.is_schematic() && self.drawing_properties(ui) {
            return;
        }
        if self.tab.is_schematic()
            && self.tool == Tool::Select
            && !self.selection.captions.is_empty()
        {
            self.caption_properties(ui);
            return;
        }
        if self.tab.is_schematic() && (self.directive_properties(ui) || self.mask_properties(ui)) {
            return;
        }
        if self.tab.is_schematic()
            && self.tool == Tool::Select
            && let Some(s) = self.state.clone()
            && self.bus_properties(ui, &s)
        {
            return;
        }
        if self.documents.tabs.is_empty() {
            ui.label("No active document");
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        if self.tab == Tab::Pcb
            && (self.primitive_properties(ui, &state) || self.fixed_properties(ui, &state))
        {
            return;
        }
        if self.tool == Tool::BreakWire {
            let mut w = self.preferences.wiring.clone();
            ui.heading("Break Wire");
            w.cutter(ui);
            self.save_wiring(w);
            return;
        }
        if self.tab.is_schematic() && self.tool == Tool::Label {
            ui.strong(if self.power_port.is_some() {
                "Power Port"
            } else {
                "Net Label"
            });
            if let Some(port) = &mut self.power_port {
                net_labels::appearance(ui, port);
                if port.style == eda_model::schematic::PowerStyle::Flag {
                    ui.label("ERC power flag · drives only the attached net");
                    if self.placement_paused && ui.button("Resume Placement").clicked() {
                        self.resume_interaction();
                    }
                    return;
                }
            }
            if self.power_port.is_none() {
                net_labels::rotation_controls(ui, &mut self.label_style);
            }
            net_labels::name_heading(
                ui,
                self.state
                    .as_ref()
                    .is_some_and(|s| s.manifest.exact_names()),
                self.power_port.is_some(),
            );
            let mut edit = egui::TextEdit::singleline(&mut self.label)
                .desired_width(ui.available_width())
                .show(ui);
            if std::mem::take(&mut self.focus_label_name) {
                edit.response.request_focus();
                let end = egui::text::CCursor::new(self.label.chars().count());
                edit.state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        end,
                    )));
                edit.state.store(ui.ctx(), edit.response.id);
            }
            if self.power_port.is_none() {
                net_labels::style_controls(ui, &mut self.label_style);
            }
            if !self.can_resume() {
                ui.colored_label(
                    Color32::DARK_RED,
                    "Enter a scalar net name without surrounding spaces.",
                );
            }
            if self.placement_paused
                && ui
                    .add_enabled(self.can_resume(), egui::Button::new("Resume Placement"))
                    .clicked()
            {
                self.resume_interaction();
            }
            return;
        }
        if self.tab.is_schematic() && self.tool == Tool::Wire {
            if let Some(b) = &mut self.bus {
                b.options(ui, self.harness.as_ref());
            }
            if self.bus.is_none_or(|b| !b.entry) {
                self.wire_options(ui);
            }
            if self.placement_paused && ui.button("Resume").clicked() {
                self.resume_interaction();
            }
            return;
        }
        if self.tab == Tab::Pcb
            && self.dragging
            && self.route_drag.is_none()
            && let Some(c) = state
                .pcb
                .components
                .iter()
                .find(|c| Some(c.id) == self.selection.single())
        {
            ui.strong(format!("Move Component · {}", c.designator));
            if c.connections.discrete && self.placement_paused {
                self.connection_button(ui, &state, c.id, jumpers::Kind::Pads);
            }
            if self.pcb_ui.pickup.sequence.is_none()
                && ui
                    .checkbox(&mut self.pcb_ui.pickup.connected, "Drag connected tracks")
                    .changed()
            {
                self.sync_connected_drag(c.rotation, c.bottom);
            }
            if !self.pcb_ui.pickup.connected {
                self.component_orientation(ui, c, true);
            }
            if !self.pcb_ui.pickup.connected
                && ui
                    .button(format!("Rotate {}°", self.preferences.step()))
                    .clicked()
            {
                self.set_move_rotation(self.pcb_ui.pickup.rotation + self.preferences.step());
            }
            if self.placement_paused && ui.button("Resume").clicked() {
                self.resume_interaction();
            }
            return;
        }
        if self.tab.is_schematic() && self.placement_paused && self.block_properties(ui) {
            return;
        }
        if self.tab.is_schematic() && self.dragging && self.placement_paused {
            ui.checkbox(&mut self.drag_keep_connections, "Drag attached wires");
            ui.checkbox(&mut self.preview_mirrored, "Mirrored");
            if ui.button("Rotate 90°").clicked() {
                self.preview_rotation = (self.preview_rotation + 270) % 360;
            }
            if ui.button("Resume").clicked() {
                self.resume_interaction();
            }
            return;
        }
        if self.tab.is_schematic() && self.hierarchy_properties(ui, &state) {
            return;
        }
        self.copper_lock_properties(ui, &state);
        if self.tab.is_schematic() && !self.selection.pins.is_empty() {
            ui.strong(format!("Pins · {}", self.selection.pins.len()));
            for &key in &self.selection.pins {
                if let Some((_, name)) = cross_select::pin_info(&state, key) {
                    ui.label(name);
                }
            }
            if self.selection.ids.is_empty() {
                return;
            }
        }
        if self.pin_properties(ui, &state) || self.selection_properties(ui, &state) {
            return;
        }
        let board =
            self.tab == Tab::Pcb && self.tool == Tool::Select && self.selection.ids.is_empty();
        let sliding = self.tab == Tab::Pcb && self.route_drag.is_some();
        if self.tab == Tab::Pcb {
            if sliding {
                ui.strong("Interactive Sliding");
            } else if self.tool == Tool::Route {
                ui.strong("Interactive Routing");
                let mut draft = self.preferences.clone();
                if ui
                    .checkbox(&mut draft.pin_swapping, "Pin Swapping")
                    .changed()
                {
                    match draft.save_checked(&self.preferences) {
                        Ok(()) => self.preferences = draft,
                        Err(e) => self.status = e.to_string(),
                    }
                }
            } else if board {
                ui.strong("Board");
                egui::CollapsingHeader::new("Selection Filter")
                    .default_open(true)
                    .show_unindented(ui, |ui| self.type_controls(ui));
                self.copper_reviews(ui, &state);
                if ui.button("Board Information…").clicked() {
                    self.show_board_report = true;
                }
            }
            if self.placement_paused && ui.button("Resume").clicked() {
                self.resume_interaction();
            }
        }
        if board {
            ui.horizontal(|ui| {
                ui.label("Snap Grid");
                let unit_mm = if self.pcb_grid_mils { MM_PER_MIL } else { 1.0 };
                let mut value = self.grid / unit_mm;
                if ui
                    .add(
                        egui::DragValue::new(&mut value)
                            .speed(0.0254 / unit_mm)
                            .range(0.001 / unit_mm..=10.0 / unit_mm)
                            .max_decimals(4),
                    )
                    .changed()
                {
                    self.grid = value * unit_mm;
                }
                egui::ComboBox::from_id_salt("pcb-grid-units")
                    .selected_text(if self.pcb_grid_mils { "mil" } else { "mm" })
                    .width(40.)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.pcb_grid_mils, false, "mm");
                        ui.selectable_value(&mut self.pcb_grid_mils, true, "mil");
                    });
            });
            ui.checkbox(&mut self.pcb_ui.pickup.center, "Snap To Center");
            ui.checkbox(&mut self.smart_component_snap, "Smart Component Snap")
                .on_hover_text(
                    "Pick up a footprint by a nearby pad to place that pad on the grid.",
                );
        } else if self.tab.is_schematic() {
            if self.tool == Tool::Select
                && self.selection.ids.is_empty()
                && let Some(sheet) = state.schematic.sheets.first()
            {
                self.document_options(ui, sheet);
                return;
            }
            if !state
                .schematic
                .labels
                .iter()
                .any(|l| l.power.is_none() && Some(l.id) == self.selection.single())
            {
                self.schematic_grid_controls(ui);
            }
        }
        match self.tab {
            Tab::Schematic | Tab::Child(_) => {
                if let Some(component) = state
                    .schematic
                    .components
                    .iter()
                    .find(|component| Some(component.id) == self.selection.single())
                    .filter(|_| self.tool != Tool::Component)
                {
                    ui.strong("General");
                    self.connection_button(ui, &state, component.id, jumpers::Kind::Pins);
                    if self.component_draft.as_ref().map(|draft| draft.id) != Some(component.id) {
                        self.component_draft = Some(ComponentDraft {
                            id: component.id,
                            designator: component.designator.clone(),
                            value: component.value.clone(),
                            footprint_id: component.footprint_id,
                            conflicted: false,
                        });
                    }
                    let allow_caption_edit = self.documents.hierarchy.compiled.is_none()
                        && self.sch_filter.components
                        && self.allows(component.id);
                    let draft = self.component_draft.as_mut().expect("component draft");
                    if draft.conflicted
                        && (component.part_options.generic.is_some()
                            || component.part_options.catalog_part.is_some())
                    {
                        ui.colored_label(
                            Color32::YELLOW,
                            "Project changed. Reload the part before editing.",
                        );
                        if ui.button("Reload Properties").clicked() {
                            self.component_draft = None;
                        }
                        return;
                    }
                    let effective = eda_engine::parameters::options(&state, component);
                    let mut captions = effective.clone();
                    let (name, value_edit, browse) = ui
                        .add_enabled_ui(allow_caption_edit, |ui| {
                            draft.fields(ui, self.client.record.session_id, &mut captions)
                        })
                        .inner;
                    if let Some(key) = browse {
                        if draft.conflicted
                            || draft.designator != component.designator
                            || draft.value != component.value
                            || draft.footprint_id != component.footprint_id
                        {
                            self.status =
                                "Apply or cancel the component draft before Smart Edit".into();
                        } else {
                            self.single_smart(ui, Some(key));
                        }
                        return;
                    }
                    if captions != effective {
                        self.execute(Command::SetPartOptions {
                            component_id: component.id,
                            options: captions,
                        });
                        return;
                    }
                    if self.documents.hierarchy.compiled.is_none() {
                        let enabled = self.sch_filter.components
                            && self.allows(component.id)
                            && component.package_id.is_none()
                            && !component.part_options.lock_part
                            && !component.part_options.locked;
                        if let Some(sym) = state
                            .symbols
                            .symbols
                            .iter()
                            .find(|s| s.id == component.symbol_id && !s.simulation_only())
                        {
                            let mut options = effective.clone();
                            self.unit_picker(ui, &state, component);
                            ui.label(format!(
                                "Description · {}",
                                options
                                    .source_parameters
                                    .get("Description")
                                    .or_else(|| options.mechanical.as_ref()?.get("Description"))
                                    .or_else(|| sym.import.as_ref()?.parameters.get("Description"))
                                    .unwrap_or(&component.value)
                            ));
                            ui.add_enabled_ui(
                                !options.locked
                                    && self.sch_filter.components
                                    && self.allows(component.id),
                                |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label("ClassName");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut options.class_name)
                                                .desired_width(134.),
                                        );
                                    });
                                    for name in &options.source_classes {
                                        ui.label(format!("KiCad Component Class · {name}"));
                                    }
                                    multipart::participation(
                                        ui,
                                        &mut options,
                                        true,
                                        component.package_id.is_some(),
                                    );
                                },
                            );
                            if let Some(c) = state
                                .pcb
                                .components
                                .iter()
                                .find(|c| c.source_component_id == component.physical_id())
                            {
                                pad_stack::participation(ui, c, Some(&options));
                                if c.assembly_flags()
                                    .is_some_and(|h| h != &options.assembly_flags())
                                {
                                    let pending = c.placement.as_ref().is_some_and(|choice| {
                                        choice.reconcile != options.reconcile_assembly
                                    });
                                    let text = if pending {
                                        "Cancel assembly reconciliation"
                                    } else {
                                        "Reconcile PCB from schematic…"
                                    };
                                    if ui.add_enabled(
                                        !options.locked && self.sch_filter.components && self.allows(component.id),
                                        egui::Button::new(text),
                                    ).on_hover_text(
                                        "Request all three choices in Update PCB. Review and execute the ECO to apply."
                                    ).clicked() {
                                        options.reconcile_assembly = !options.reconcile_assembly;
                                    }
                                }
                            }
                            if let Some(fp) = &options.source_footprint {
                                ui.small(format!(
                                    "Source footprint · {}",
                                    if fp.is_empty() { "none" } else { fp }
                                ));
                            }
                            if component.footprint_id.is_none() && options.mechanical.is_none() {
                                ui.small("Unbound · assign a footprint before PCB transfer.");
                            }

                            let key = ui.make_persistent_id(("role_error", component.id));
                            if options != effective {
                                let ok = self.execute_result(Command::SetPartOptions {
                                    component_id: component.id,
                                    options,
                                });
                                ui.data_mut(|d| {
                                    d.insert_temp(key, (!ok).then(|| self.status.clone()))
                                });
                                return;
                            }
                            if let Some(message) =
                                ui.data(|d| d.get_temp::<Option<String>>(key)).flatten()
                            {
                                ui.colored_label(Color32::ORANGE, message);
                                if ui.small_button("Dismiss").clicked() {
                                    ui.data_mut(|d| d.remove::<Option<String>>(key));
                                }
                            }
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Design Item ID");
                            if ui
                                .add_enabled(enabled, egui::Button::new("…"))
                                .on_hover_text("Replace Component")
                                .clicked()
                            {
                                self.open_updates(Some(component.id));
                            }
                            if component.part_options.generic.is_some()
                                && ui
                                    .add_enabled(enabled, egui::Button::new("Replace"))
                                    .clicked()
                            {
                                self.open_updates(Some(component.id));
                            }
                        });
                        if let Some(sym) = state
                            .symbols
                            .symbols
                            .iter()
                            .find(|sym| sym.id == component.symbol_id)
                        {
                            ui.add(egui::Label::new(&sym.name).truncate())
                                .on_hover_text(sym.id.to_string());
                        }
                    }
                    ui.add_enabled_ui(allow_caption_edit && !component.part_options.locked, |ui| {
                        self.position_editor(
                            ui,
                            component.id,
                            component.position,
                            component.rotation,
                            false,
                        );
                    });
                    if let Some(sym) = state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == component.symbol_id)
                    {
                        self.component_parameters(ui, component, sym);
                    }
                    self.placed_modes(ui, &state, &[component]);
                    // Catalog placements can share the stock symbol without
                    // carrying editable generic requirements.
                    let mut mode = component.part_options.symbol_mode;
                    if state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == component.symbol_id)
                        .is_some_and(eda_engine::generic::supports_modes)
                        && offline::mode_choice(ui, &mut mode, self.preferences.iec_symbols)
                    {
                        self.execute(Command::SetSymbolMode {
                            component_id: component.id,
                            mode,
                        });
                    }
                    if let Some(spec) = eda_engine::generic::Spec::from_component(&state, component)
                    {
                        ui.strong(if spec.ratings.reviewed {
                            "Generic · Reviewed"
                        } else {
                            "Generic · Review required"
                        });
                        ui.label(format!(
                            "{} · {}",
                            spec.value,
                            if let Some(recipe) = &spec.physical {
                                recipe.designation.as_str()
                            } else if spec.arrays.is_empty() {
                                &spec.package
                            } else {
                                "Pad array"
                            }
                        ));
                        if let Some(recipe) = &spec.physical
                            && let Ok(Some(s)) = eda_engine::generic::physical::calculate(recipe)
                        {
                            ui.label(format!(
                                "{} · {}",
                                s.label(),
                                if s.overridden {
                                    "Override active"
                                } else {
                                    "Calculated"
                                }
                            ));
                        }
                        self.configure_placed_generic(ui, component.id, spec);
                    }
                    let virtual_symbol = state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == component.symbol_id && s.simulation_only());
                    if let Some(s) = virtual_symbol
                        && self.replacement(ui, &state, component, s)
                    {
                        return;
                    }
                    self.placed_part_picker(ui, &state, component);
                    self.component_colors(ui, component);
                    self.probe_component_pins(ui, &state, component);
                    let available = state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| s.id == component.symbol_id)
                        .and_then(|s| s.import.as_ref())
                        .map_or(0, |o| o.spice_models.len());
                    let full = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&state.schematic);
                    let scope = eda_engine::channels::drawing_scope(
                        full,
                        self.documents.hierarchy.compiled,
                    );
                    let physical = scope.map_or(component.id, |id| {
                        eda_engine::channels::scoped(id, component.id)
                    });
                    if eda_engine::directives::analyze(&state)
                        .exclusions
                        .get(&component.physical_id())
                        .is_some_and(|x| x.simulation)
                    {
                        ui.strong("Excluded from simulation by rule area");
                    } else {
                        self.simulation.component_models(
                            ui,
                            physical,
                            component,
                            available,
                            |unit| {
                                full.components.iter().any(|c| {
                                    c.physical_id() == component.physical_id()
                                        && c.part_options.exclude_from_sim
                                        && state.symbols.symbols.iter().any(|s| {
                                            s.id == c.symbol_id
                                                && s.unit.is_some_and(|u| u.number == unit)
                                        })
                                })
                            },
                        );
                    }
                    self.auto_text_button(
                        ui,
                        component.id,
                        captions::CaptionField::Designator,
                        component.part_options.designator_offset,
                    );
                    self.auto_text_button(
                        ui,
                        component.id,
                        captions::CaptionField::Value,
                        component.part_options.value_offset,
                    );
                    let mut opts = effective;
                    if ui.checkbox(&mut opts.locked, "Locked").changed()
                        || (!opts.locked && caption_options(ui, &mut opts))
                    {
                        self.execute(Command::SetPartOptions {
                            component_id: component.id,
                            options: opts,
                        });
                        return;
                    }
                    if component.part_options.locked {
                        ui.label("Unlock component before editing.");
                        return;
                    }
                    let Some(draft) = self.component_draft.as_mut() else {
                        return;
                    };
                    if virtual_symbol.is_none() {
                        ui.label("Footprint");
                        let labels =
                            footprint_manager::binding_labels(&state.footprints.footprints);
                        let current = draft.footprint_id.map_or("None", |id| {
                            labels.get(&id).map_or("Missing footprint", String::as_str)
                        });
                        egui::ComboBox::from_id_salt("component_footprint")
                            .selected_text(current)
                            .width(ui.available_width().min(300.))
                            .wrap()
                            .show_ui(ui, |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                let origin = state
                                    .symbols
                                    .symbols
                                    .iter()
                                    .find(|s| s.id == component.symbol_id)
                                    .and_then(|s| s.import.as_ref());
                                let linked = |id| {
                                    origin.is_some_and(|o| {
                                        o.footprint_id == id
                                            || o.alternate_footprint_ids.contains(&id)
                                    })
                                };
                                if origin.is_some() {
                                    for f in
                                        state.footprints.footprints.iter().filter(|f| linked(f.id))
                                    {
                                        ui.selectable_value(
                                            &mut draft.footprint_id,
                                            Some(f.id),
                                            &labels[&f.id],
                                        );
                                    }
                                    ui.separator();
                                }
                                ui.selectable_value(&mut draft.footprint_id, None, "None");
                                for f in
                                    state.footprints.footprints.iter().filter(|f| !linked(f.id))
                                {
                                    ui.selectable_value(
                                        &mut draft.footprint_id,
                                        Some(f.id),
                                        &labels[&f.id],
                                    );
                                }
                            });
                    }
                    if (name.lost_focus() || value_edit.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        self.component_draft = None;
                        return;
                    }
                    if ui.button("Apply Properties").clicked()
                        || ((name.lost_focus() || value_edit.lost_focus())
                            && !draft.conflicted
                            && (component.value != draft.value
                                || component.designator != draft.designator))
                    {
                        if component.part_options.lock_designator
                            && draft.designator != component.designator
                        {
                            self.status = "Designator locked".into();
                            return;
                        }
                        if draft.designator.trim().is_empty()
                            || draft.designator.contains(char::is_control)
                        {
                            self.status = "Enter a valid designator".into();
                            return;
                        }
                        let command = Command::SetComponent {
                            component_id: component.id,
                            designator: Some(draft.designator.clone()),
                            value: Some(draft.value.clone()),
                            footprint_id: Some(draft.footprint_id),
                        };
                        if self.execute_result(command) {
                            self.component_draft = None;
                        }
                        return;
                    }
                    ui.label("Ctrl+Arrow nudges one grid; Ctrl+Shift+Arrow nudges ten");
                    let mut rotation = component.rotation;
                    egui::ComboBox::from_label("Rotation")
                        .selected_text(format!("{}°", (360 - rotation) % 360))
                        .show_ui(ui, |ui| {
                            for degrees in [0, 90, 180, 270] {
                                ui.selectable_value(
                                    &mut rotation,
                                    (360 - degrees) % 360,
                                    format!("{degrees}°"),
                                );
                            }
                        });
                    let mut mirrored = component.mirrored;
                    if ui.checkbox(&mut mirrored, "Mirrored").changed()
                        || rotation != component.rotation
                    {
                        self.orient_part(component, rotation, mirrored);
                    }
                    if ui.button("Delete Component").clicked() {
                        self.execute(Command::DeleteSchematicComponent {
                            component_id: component.id,
                        });
                        self.selection.replace(None);
                        self.component_draft = None;
                    }
                } else if let Some(wire) = state
                    .schematic
                    .wires
                    .iter()
                    .find(|wire| Some(wire.id) == self.selection.single())
                {
                    ui.strong("Wire");
                    self.net_tooltip(ui, &state, wire.id);
                    self.primitive_color(ui, wire.id, wire.color, self.preferences.palette.wire);
                    let mut width = wire.width_um.unwrap_or(250);
                    if ui
                        .add(
                            egui::DragValue::new(&mut width)
                                .prefix("Width ")
                                .suffix(" µm")
                                .range(10..=5000),
                        )
                        .changed()
                    {
                        self.execute(Command::SetWireWidth {
                            wire_id: wire.id,
                            width_um: Some(width),
                        });
                    }
                    ui.label(format!("{} vertices", wire.vertices.len()));
                    if ui.button("Edit Vertices…").clicked() {
                        self.wire_vertices = Some(wire.into());
                    }
                    ui.label("Drag handles to reshape. Click again to select a segment.");
                    if !self.selection.segments.is_empty()
                        && ui.button("Delete selected segments").clicked()
                    {
                        self.delete_spans();
                    }
                    if self.selection.segments.is_empty() && ui.button("Delete Wire").clicked() {
                        self.execute(Command::DeleteSchematicWire { wire_id: wire.id });
                        self.selection.replace(None);
                    }
                } else if let Some(label) = state
                    .schematic
                    .labels
                    .iter()
                    .find(|l| Some(l.id) == self.selection.single())
                {
                    if label.power.as_ref().is_some_and(|p| p.custom.is_none()) {
                        self.primitive_color(
                            ui,
                            label.id,
                            label.color,
                            if label.power.is_some() {
                                self.preferences.palette.power
                            } else {
                                self.preferences.palette.label
                            },
                        );
                    }
                    self.label_properties(ui, label);
                } else if let Some(junction) = state
                    .schematic
                    .junctions
                    .iter()
                    .find(|j| Some(j.id) == self.selection.single())
                {
                    ui.strong("Manual Junction");
                    if let Some(position) = self.location_fields(ui, junction.id, junction.position)
                    {
                        self.execute(Command::MoveJunction {
                            junction_id: junction.id,
                            position,
                        });
                    }
                    if ui.button("Delete Junction").clicked()
                        && self.execute_result(Command::DeleteJunction {
                            junction_id: junction.id,
                        })
                    {
                        self.selection.replace(None);
                    }
                } else {
                    if self.tool == Tool::Component {
                        ui.strong("Placement Properties");
                        if let Some(s) = self
                            .model_place
                            .pending
                            .as_ref()
                            .map(|p| &p.symbol)
                            .filter(|s| Some(s.id) == self.symbol)
                            .or_else(|| {
                                state
                                    .symbols
                                    .symbols
                                    .iter()
                                    .find(|s| Some(s.id) == self.symbol && s.simulation_only())
                            })
                        {
                            ui.label(&s.name);
                            ui.colored_label(
                                Color32::ORANGE,
                                eda_engine::simulation::virtual_parts::WARNING,
                            );
                            if s.name == "OpAmp" {
                                ui.label("Value sets Gain · simulation overrides take priority");
                            }
                        }
                        if let Some(f) = &self.foreign {
                            ui.label(format!(
                                "{} · unbound copy from {}",
                                f.current().symbol.name,
                                f.current().basename
                            ));
                        } else if let Some((spec, symbol)) = &mut self.offline.pending
                            && self.symbol == Some(symbol.id)
                        {
                            ui.label(format!("{} · {}", symbol.name, self.offline.pending_title));
                            offline::mode(ui, spec, self.preferences.iec_symbols);
                        } else if let Some(s) = state
                            .symbols
                            .symbols
                            .iter()
                            .find(|s| Some(s.id) == self.symbol)
                        {
                            self.package_picker(ui, &state, s);
                            if eda_engine::generic::supports_modes(s) {
                                offline::mode_choice(
                                    ui,
                                    &mut self.placement_options.symbol_mode,
                                    self.preferences.iec_symbols,
                                );
                            }
                            if let Some(origin) = &s.import
                                && self.placement_package.is_none()
                            {
                                ui.label("Footprint");
                                for fp in state.footprints.footprints.iter().filter(|f| {
                                    f.id == origin.footprint_id
                                        || origin.alternate_footprint_ids.contains(&f.id)
                                }) {
                                    ui.selectable_value(
                                        &mut self.placement_footprint,
                                        Some(fp.id),
                                        &fp.name,
                                    );
                                }
                            }
                        }
                        if self.placement_paused {
                            ui.label("Placement paused while you edit these fields.");
                            if ui.button("Resume Placement").clicked() {
                                self.resume_interaction();
                            }
                        } else {
                            ui.label("Press Tab over the schematic to edit before placement.");
                        }
                        ui.label(format!(
                            "Rotation: {}° (Spacebar)",
                            (360 - self.preview_rotation) % 360
                        ));
                    }
                    if self.symbol.is_none() {
                        ui.label("Choose a part in Components.");
                    }
                    if ui.button("Components…").clicked() {
                        self.reveal(PanelTab::Components);
                    }
                    ui.label("Designator");
                    ui.add_enabled_ui(self.placement_package.is_none(), |ui| {
                        let mut edit = egui::TextEdit::singleline(&mut self.designator).show(ui);
                        if std::mem::take(&mut self.focus_designator) {
                            edit.response.request_focus();
                            edit.response.scroll_to_me(None);
                            edit.state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(0),
                                    egui::text::CCursor::new(self.designator.chars().count()),
                                )));
                            edit.state.store(ui.ctx(), edit.response.id);
                        }
                    });
                    ui.label("Value");
                    if ui
                        .add_enabled(
                            self.placement_package.is_none(),
                            egui::TextEdit::singleline(&mut self.value),
                        )
                        .changed()
                        && let Some((spec, _)) = &mut self.offline.pending
                    {
                        offline::placement_value(spec, &self.value);
                    }
                    self.offline.placement_notice(ui);
                    if self.tool == Tool::Component
                        && self.model_place.pending.is_none()
                        && !state.symbols.symbols.iter().any(|s| {
                            Some(s.id) == self.symbol
                                && (s.simulation_only()
                                    || (s.pins.is_empty() && s.display.hardware.is_none()))
                        })
                    {
                        if let Some(package) = self.placement_package
                            && let Some(c) = state
                                .schematic
                                .components
                                .iter()
                                .find(|c| c.package_id == Some(package))
                        {
                            let mut opts = c.part_options.clone();
                            opts.exclude_from_sim = self.placement_options.exclude_from_sim;
                            multipart::participation(ui, &mut opts, false, true);
                            self.placement_options.exclude_from_sim = opts.exclude_from_sim;
                        } else {
                            multipart::participation(ui, &mut self.placement_options, true, false);
                        }
                    }
                    if let Some(sym) = state
                        .symbols
                        .symbols
                        .iter()
                        .find(|s| Some(s.id) == self.symbol)
                    {
                        eda_engine::parameters::primary_visibility(
                            sym,
                            &mut self.placement_options,
                        );
                        if caption_options(ui, &mut self.placement_options) {
                            eda_engine::parameters::apply_visibility(
                                sym,
                                &mut self.placement_options,
                            );
                        }
                        symbol_fields::placement(
                            ui,
                            sym,
                            &mut self.placement_options,
                            self.pause_position,
                            (self.preview_rotation, self.preview_mirrored),
                        );
                    } else {
                        caption_options(ui, &mut self.placement_options);
                    }
                }
            }
            Tab::Pcb => {
                if board {
                    ui.separator();
                    self.text_parameters(ui, &state);
                    ui.collapsing("Board strings", |ui| self.text_children(ui, &state, None));
                }
                if self.tool == Tool::Select {
                    if let Some(hole) = state
                        .pcb
                        .board
                        .mounting_holes
                        .iter()
                        .find(|h| Some(h.id) == self.selection.single())
                    {
                        ui.strong("Nonplated Mounting Hole");
                        pad_stack::free_hole(ui, hole);
                        if ui.button("Edit Hole…").clicked() {
                            self.holes = holes::HoleEditor::edit(hole);
                        }
                        if ui.button("Delete Hole").clicked() {
                            self.execute(Command::RemoveMountingHole { hole_id: hole.id });
                        }
                    }
                    if let Some(pad) = state
                        .pcb
                        .pads
                        .iter()
                        .find(|p| Some(p.id) == self.selection.single())
                    {
                        ui.strong(format!("Pad {}", pad.number));
                        self.pad_connections(ui, &state, pad.component_id, Some(pad));
                        self.probe_pad_pins(ui, &state, pad);
                        let surface = state
                            .footprints
                            .footprints
                            .iter()
                            .flat_map(|fp| &fp.pads)
                            .find(|p| p.id == pad.footprint_pad_id)
                            .filter(|p| p.drill == 0)
                            .map(|p| p.layer_mask == 2);
                        ui.collapsing("Testpoint", |ui| {
                            self.testpoint_properties(ui, &state, pad.id)
                        });
                        ui.collapsing("Mask Expansion", |ui| {
                            pad_masks::inspect(ui, &state, pad);
                            self.pad_masks(ui, pad, surface)
                        });
                        if let Some(net) = state.pcb.nets.iter().find(|n| Some(n.id) == pad.net_id)
                        {
                            ui.label(&net.name);
                        }
                    }
                    if let Some(via) = state
                        .pcb
                        .vias
                        .iter()
                        .find(|v| Some(v.id) == self.selection.single())
                    {
                        let net = state
                            .pcb
                            .nets
                            .iter()
                            .find(|n| n.id == via.net_id)
                            .map_or("?", |n| n.name.as_str());
                        let process = if state.pcb.board.laser(via) {
                            "Laser microvia"
                        } else {
                            "Mechanical via"
                        };
                        ui.strong(format!("{process} · {net}"));
                        ui.label(format!(
                            "Diameter {:.3} mm · Drill {:.3} mm",
                            via.diameter as f32 / NATIVE_PER_MM,
                            via.drill as f32 / NATIVE_PER_MM
                        ));
                        ui.collapsing("Testpoint", |ui| {
                            self.testpoint_properties(ui, &state, via.id)
                        });
                        egui::ComboBox::from_id_salt("edit-via-net")
                            .selected_text(net)
                            .show_ui(ui, |ui| {
                                for n in std::iter::once(None)
                                    .chain(state.pcb.nets.iter().map(|n| Some(n.id)))
                                {
                                    if ui
                                        .selectable_label(
                                            n == Some(via.net_id),
                                            fixed::label(&state, n),
                                        )
                                        .clicked()
                                        && n != Some(via.net_id)
                                    {
                                        self.execute(Command::EditPrimitive {
                                            object_id: Some(via.id),
                                            item: Some(eda_model::primitive::Primitive {
                                                kind: eda_model::primitive::Kind::Via,
                                                face: eda_model::primitive::Face::Multi,
                                                net_id: n,
                                                points: vec![via.position],
                                                width: via.diameter,
                                                drill: via.drill,
                                                tented: via.tented,
                                                ..Default::default()
                                            }),
                                        });
                                    }
                                }
                            });
                        let board = &state.pcb.board;
                        egui::ComboBox::from_label("Name")
                            .selected_text(board.via_name(via.layer_mask))
                            .show_ui(ui, |ui| {
                                let masks =
                                    std::iter::once(3).chain(board.stack.iter().flat_map(|row| {
                                        row.via_types
                                            .iter()
                                            .filter_map(move |v| board.span(row.layer, v.end))
                                            .filter(|m| *m != 3)
                                    }));
                                for m in masks {
                                    if ui
                                        .selectable_label(m == via.layer_mask, board.via_name(m))
                                        .clicked()
                                        && m != via.layer_mask
                                    {
                                        self.execute(Command::EditPrimitive {
                                            object_id: Some(via.id),
                                            item: Some(eda_model::primitive::Primitive {
                                                kind: eda_model::primitive::Kind::Via,
                                                face: eda_model::primitive::Face::Multi,
                                                net_id: Some(via.net_id),
                                                points: vec![via.position],
                                                width: via.diameter,
                                                drill: via.drill,
                                                tented: via.tented,
                                                span: board.terminals(m),
                                                ..Default::default()
                                            }),
                                        });
                                    }
                                }
                            });
                        self.via_dimensions(ui, via);
                        self.via_tenting(ui, board, &[via]);
                    }
                    if let Some(track) = state
                        .pcb
                        .tracks
                        .iter()
                        .find(|track| Some(track.id) == self.selection.single())
                    {
                        let net = state
                            .pcb
                            .nets
                            .iter()
                            .find(|net| net.id == track.net_id)
                            .map_or("?", |net| &net.name);
                        ui.strong(format!("Track · {net}"));
                        ui.label(format!(
                            "{} copper · {:.3} mm",
                            state.pcb.board.title(track.layer),
                            track.width as f32 / NATIVE_PER_MM
                        ));
                        ui.label("Drag a segment to slide it. Esc cancels.");
                    }
                    if let Some(component) = state
                        .pcb
                        .components
                        .iter()
                        .find(|component| Some(component.id) == self.selection.single())
                        && self.component_details(ui, &state, &[component])
                    {
                        return;
                    }
                }
                if board
                    || state
                        .pcb
                        .components
                        .iter()
                        .any(|c| Some(c.id) == self.selection.single())
                {
                    egui::ComboBox::from_label("Comp Drag")
                        .selected_text(if self.connected_tracks {
                            "Connected Tracks"
                        } else {
                            "None (Move)"
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.connected_tracks,
                                true,
                                "Connected Tracks",
                            );
                            ui.selectable_value(&mut self.connected_tracks, false, "None (Move)");
                        });
                }
                if sliding
                    || state
                        .pcb
                        .vias
                        .iter()
                        .any(|v| Some(v.id) == self.selection.single())
                    || self.tool == Tool::Route
                    || state
                        .pcb
                        .tracks
                        .iter()
                        .any(|t| Some(t.id) == self.selection.single())
                {
                    if self.tool == Tool::Route {
                        ui.label("Route net");
                        egui::ComboBox::from_id_salt("net")
                            .selected_text(
                                self.net
                                    .and_then(|id| {
                                        state
                                            .pcb
                                            .nets
                                            .iter()
                                            .find(|net| net.id == id)
                                            .map(|net| net.name.as_str())
                                    })
                                    .unwrap_or("Select net"),
                            )
                            .show_ui(ui, |ui| {
                                for net in &state.pcb.nets {
                                    ui.add_enabled_ui(self.path.is_empty(), |ui| {
                                        ui.selectable_value(&mut self.net, Some(net.id), &net.name);
                                    });
                                }
                            });
                    }
                    egui::ComboBox::from_label("Conflict mode (Shift+R)")
                        .selected_text(self.conflict_mode().label())
                        .show_ui(ui, |ui| {
                            for &mode in ConflictMode::choices() {
                                if ui
                                    .selectable_label(self.conflict_mode() == mode, mode.label())
                                    .clicked()
                                {
                                    self.set_conflict_mode(mode);
                                }
                            }
                        });
                    self.routing_options(ui);
                    if self.conflict_mode().pushes() {
                        ui.checkbox(&mut self.push_vias, "Allow Via Pushing").on_hover_text("Move obstructing through vias and their connected tracks on both layers. Testpoints stay fixed.");
                    }
                    ui.checkbox(&mut self.zero_miter, "Allow 90° slide corners").on_hover_text("Let the two adjoining legs meet when a sliding segment runs out of length.");
                    if self.tool == Tool::Route {
                        ui.checkbox(&mut self.snap_to_copper, "Snap to routed copper and pads");
                        if ui.checkbox(&mut self.pickup_width,"Pickup From Existing Routes")
                            .on_hover_text("Start with the width of the track you click. The next pad start uses the selected source.").changed(){
                            let mut draft=self.preferences.clone();
                            draft.routing.pickup=self.pickup_width;
                            self.save_routing(draft);
                        }
                        let mut draft = self.preferences.clone();
                        if ui
                            .checkbox(
                                &mut draft.routing.terminate,
                                "Automatically Terminate Routing",
                            )
                            .changed()
                        {
                            self.save_routing(draft);
                        }
                        let mut mode = self.width_mode;
                        egui::ComboBox::from_label("Width source (3)")
                            .selected_text(if self.picked_width {
                                "Picked up"
                            } else {
                                mode.label()
                            })
                            .show_ui(ui, |ui| {
                                for choice in route_pick::WidthMode::ALL {
                                    ui.selectable_value(&mut mode, choice, choice.label());
                                }
                            });
                        if mode != self.width_mode {
                            self.set_width_mode(mode);
                        }
                        ui.label("Track width mm");

                        self.width_field(ui, &state);
                        self.routing_properties(ui, &state);
                        self.loop_properties(ui);
                    }
                }
                if board {
                    ui.separator();
                    ui.heading("Applied PCB Rules");
                    for constraint in &state.pcb.applied_constraints {
                        ui.label(format!(
                            "{}: {} {}",
                            constraint.rule_id, constraint.value, constraint.unit
                        ));
                    }
                }
            }
            Tab::Symbols
            | Tab::Footprints
            | Tab::Stackup
            | Tab::Bom
            | Tab::OutputJob(_)
            | Tab::Drawing(_) => {
                ui.label(&state.output_job.name);
                ui.label("Output settings are in the active Output Job document.");
            }
        }
    }

    fn output_job_editor(&mut self, ui: &mut egui::Ui, state: &ProjectState) {
        self.output_controls(ui, state);
        ui.horizontal(|ui| {
            ui.label("Folder");
            ui.text_edit_singleline(&mut self.output_dir);
            if ui.button("Browse…").clicked()
                && let Some(folder) = rfd::FileDialog::new()
                    .set_directory(
                        self.client
                            .record
                            .manifest_path
                            .parent()
                            .unwrap_or_else(|| std::path::Path::new(".")),
                    )
                    .pick_folder()
            {
                self.output_dir = folder.display().to_string();
            }
            if self.run_button(ui, "Generate content   F9") {
                self.generate_outputs();
            }
        });
        if let Some(result) = &self.output_result {
            ui.separator();
            ui.heading("Generated Files");
            for p in &result.populations {
                ui.label(format!("{:?} · {}", p.generator, p.name));
                if !p.warnings.is_empty() {
                    ui.label(format!("{} warnings", p.warnings.len()))
                        .on_hover_text(p.warnings.join("\n"));
                }
            }
            if let Some(c) = &result.container {
                ui.label(format!("{} / {}", c.job_name, c.name));
            }
            if let Some(destination) = &self.output_generated_dir {
                ui.label(format!("Folder: {}", destination.display()));
            }
            ui.label(format!(
                "Revision {} · validation {}",
                result.project_revision.sequence, result.validation_status
            ));
            for key in ["drc", "erc"] {
                let status = result.checks.get(key).map_or("not_checked", String::as_str);
                ui.label(format!("{} · {status}", key.to_uppercase()));
            }
            if result.validation_status != "passed" {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "For inspection only · review checks before release",
                );
            }
            if self.revision != Some(result.project_revision) {
                ui.colored_label(
                    Color32::YELLOW,
                    "Project changed since these files were generated",
                );
            }
            for file in &result.files {
                if ui
                    .link(format!("{}  ({} bytes)", file.path, file.size))
                    .clicked()
                    && let Some(dir) = &self.output_generated_dir
                {
                    self.inspected_output = Some((
                        file.path.clone(),
                        file.inspect(dir).map_err(|e| e.to_string()),
                    ));
                }
            }
        }
        if let Some((name, result)) = &mut self.inspected_output {
            let mut open = true;
            surface::tool(format!("Generated Output · {name}"))
                .id(egui::Id::unique("output_inspector"))
                .open(&mut open)
                .default_width(600.0)
                .show(ui.ctx(), |ui| {
                    if ui.button("Recheck File").clicked()
                        && let Some(dir) = &self.output_generated_dir
                        && let Some(file) = self
                            .output_result
                            .as_ref()
                            .and_then(|m| m.files.iter().find(|f| &f.path == name))
                    {
                        *result = file.inspect(dir).map_err(|e| e.to_string());
                    }
                    match result {
                        Ok(info) => {
                            if info.matches_manifest {
                                ui.label(format!(
                                    "Matches generated SHA-256 · {} bytes",
                                    info.size
                                ));
                            } else {
                                ui.colored_label(
                                    Color32::YELLOW,
                                    "File differs from the generated manifest",
                                );
                            }
                            if info.truncated {
                                ui.label("Showing first 16 KiB");
                            }
                            egui::ScrollArea::both()
                                .max_height(350.0)
                                .show(ui, |ui| ui.monospace(&info.preview));
                        }
                        Err(error) => {
                            ui.colored_label(Color32::YELLOW, format!("Cannot read file: {error}"));
                        }
                    }
                });
            if !open {
                self.inspected_output = None;
            }
        }
    }

    fn constraint_editor(&mut self, ui: &mut egui::Ui, state: &ProjectState) {
        ui.label("Save includes other project manifest edits. Source rules transfer to the board through Update PCB.");
        ui.horizontal(|ui| {
            if ui.button("Save Source Rules").clicked() {
                self.request(Operation::SaveDocument {
                    document_id: state.manifest.id,
                });
            }
            if self.documents.dirty.contains(&state.manifest.id) {
                ui.label("Unsaved project rules");
            }
        });
        ui.separator();
        let rules = eda_engine::checks::constraints(state);
        let labels = ["Minimum", "Preferred", "Maximum"];
        let previous_slot = self.net_width_slot;
        ui.horizontal(|ui| {
            ui.label("Net track width");
            for (i, title) in labels.iter().enumerate() {
                ui.selectable_value(&mut self.net_width_slot, i, *title);
            }
        });
        let rule_id = [
            "DRC_TRACK_WIDTH",
            "TRACK_WIDTH_PREFERRED",
            "DRC_TRACK_WIDTH_MAX",
        ][self.net_width_slot];
        egui::Grid::new("net_width_table")
            .striped(true)
            .show(ui, |ui| {
                for title in ["Net", "Source override", "Applied width"] {
                    ui.strong(title);
                }
                ui.end_row();
                for net in &state.pcb.nets {
                    let source = state.manifest.constraints.iter().find(|c| {
                        c.scope_kind == "net" && c.scope_id == net.id && c.rule_id == rule_id
                    });
                    let applied = eda_engine::checks::applied_widths(state, net.id, &rules)
                        [self.net_width_slot]
                        .map(selection::width_mm);
                    if ui
                        .selectable_label(self.constraint_net == Some(net.id), &net.name)
                        .clicked()
                        || (previous_slot != self.net_width_slot
                            && self.constraint_net == Some(net.id))
                    {
                        self.constraint_net = Some(net.id);
                        self.constraint_value = source
                            .and_then(|c| {
                                eda_model::units::parse_length(
                                    &c.value,
                                    if c.unit == "mm" {
                                        Unit::Millimeter
                                    } else {
                                        Unit::Mil
                                    },
                                )
                                .ok()
                            })
                            .map(selection::width_mm)
                            .unwrap_or_else(|| applied.clone().unwrap_or_default());
                    }
                    ui.label(
                        source.map_or_else(
                            || "Inherited".into(),
                            |c| format!("{} {}", c.value, c.unit),
                        ),
                    );
                    ui.label(applied.map_or_else(|| "—".to_string(), |v| format!("{v} mm")));
                    ui.end_row();
                }
            });
        ui.separator();
        if let Some(id) = self.constraint_net
            && let Some(net) = state.pcb.nets.iter().find(|n| n.id == id)
        {
            ui.strong(format!(
                "{} · {} track width",
                net.name, labels[self.net_width_slot]
            ));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.constraint_value);
                ui.label("mm");
            });
            ui.horizontal(|ui| {
                if ui.button("Set Net Width").clicked() {
                    self.execute(Command::SetConstraint {
                        scope_kind: "net".into(),
                        scope_id: id,
                        rule_id: rule_id.into(),
                        value: self.constraint_value.clone(),
                        unit: Unit::Millimeter,
                    });
                }
                if let Some(c) = state
                    .manifest
                    .constraints
                    .iter()
                    .find(|c| c.scope_kind == "net" && c.scope_id == id && c.rule_id == rule_id)
                    && ui.button("Use Inherited Width").clicked()
                {
                    self.execute(Command::RemoveConstraint {
                        constraint_id: c.id,
                    });
                }
                if ui.button("Project Rules").clicked() {
                    self.constraint_net = None;
                }
            });
            return;
        }
        ui.strong("Project Rules");
        for c in state
            .manifest
            .constraints
            .iter()
            .filter(|c| c.scope_kind == "project")
        {
            ui.label(format!("{} · {} {}", c.rule_id, c.value, c.unit));
        }
        egui::ComboBox::from_id_salt("constraint_rule")
            .selected_text(&self.constraint_rule)
            .show_ui(ui, |ui| {
                for rule in [
                    "DRC_CLEARANCE",
                    "DRC_TRACK_WIDTH",
                    "TRACK_WIDTH_PREFERRED",
                    "DRC_TRACK_WIDTH_MAX",
                    "DRC_DRILL_COPPER",
                    "DRC_ANNULAR_RING",
                    "DRC_MIN_HOLE_SIZE",
                    "DRC_MAX_HOLE_SIZE",
                    "MASK_EXPANSION_TOP",
                    "MASK_EXPANSION_BOTTOM",
                    "PASTE_EXPANSION_TOP",
                    "PASTE_EXPANSION_BOTTOM",
                    "DRC_SILK_MASK",
                    "DRC_SILK_CLEARANCE",
                    "DRC_SILK_TEXT_WIDTH",
                    "DRC_MASK_SLIVER",
                    "DRC_HOLE_CLEARANCE",
                    "DRC_NET_ANTENNAE",
                    "DRC_BOARD_EDGE",
                ]
                .into_iter()
                .chain(eda_engine::checks::via::RULES)
                {
                    ui.selectable_value(&mut self.constraint_rule, rule.into(), rule);
                }
            });
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.constraint_value);
            ui.label("mm");
        });
        if ui.button("Set Project Rule").clicked() {
            self.execute(Command::SetConstraint {
                scope_kind: "project".into(),
                scope_id: state.manifest.id,
                rule_id: self.constraint_rule.clone(),
                value: self.constraint_value.clone(),
                unit: Unit::Millimeter,
            });
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        if matches!(
            self.tab,
            Tab::Symbols | Tab::Footprints | Tab::Stackup | Tab::Bom | Tab::OutputJob(_)
        ) {
            return;
        }
        if let Some(v) = self
            .variants
            .active
            .and_then(|id| self.state.as_ref()?.manifest.variants.get(&id))
        {
            ui.horizontal(|ui| {
                ui.strong(format!("Assembly view · {}", v.name));
                if ui.button("Show Base Design").clicked() {
                    self.variants.active = None;
                }
            });
        }
        self.variant_bar(ui);
        self.tool_bar(ui);
    }

    fn place_component_at(&mut self, state: &ProjectState, point: Point) {
        if !self.can_resume() {
            self.status = "Enter a valid designator".into();
            return;
        }
        if self.placement_paused {
            return;
        }
        if let (Some(symbol_id), Some(sheet)) = (self.symbol, state.schematic.sheets.first()) {
            let Some(symbol) = state.symbols.symbols.iter().find(|s| s.id == symbol_id) else {
                return;
            };
            let generic =
                eda_engine::generic::family_of(symbol).is_some() && self.foreign.is_none();
            if generic && self.offline.pending_owner != Some((self.revision, self.tab)) {
                self.tool = Tool::Select;
                self.offline.pending = None;
                self.symbol = None;
                self.placement_paused = false;
                self.status =
                    "Placement canceled · project or sheet changed. Choose the part again.".into();
                return;
            }
            let cut = match self.insertion_at(state, point, symbol) {
                Ok(plan) => plan,
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            };
            let cmd = if let Some((draft, s)) = &self.offline.pending
                && s.id == symbol_id
            {
                let mut spec = draft.clone();
                offline::placement_value(&mut spec, &self.value);
                self.offline.command(
                    spec,
                    eda_engine::generic::Target::Place {
                        sheet_id: sheet.id,
                        position: coordinate(cut.map_or(point, |c| c.origin)),
                        cut_wire: cut.map(|c| c.wire_id),
                        mirrored: self.preview_mirrored,
                        rotation: self.preview_rotation,
                        designator: self.designator.clone(),
                    },
                )
            } else {
                Command::AddComponent {
                    catalog_part: self.placement_catalog,
                    package_id: self.placement_package,
                    mirrored: self.preview_mirrored,
                    cut_wire: cut.map(|c| c.wire_id),
                    footprint_id: self.placement_footprint,
                    sheet_id: sheet.id,
                    symbol_id,
                    position: coordinate(cut.map_or(point, |c| c.origin)),
                    rotation: self.preview_rotation,
                    designator: self.designator.clone(),
                    value: self.value.clone(),
                }
            };
            let pending = self
                .model_place
                .pending
                .as_ref()
                .filter(|p| p.symbol.id == symbol_id);
            let virtual_placement = pending.is_some();
            let cmd = if let Some(p) = pending {
                match p.command(cmd, (self.revision, self.tab), &self.value) {
                    Ok(c) => c,
                    Err(e) => {
                        self.open_feedback(format!("Cannot place · {e:#}"));
                        return;
                    }
                }
            } else {
                cmd
            };
            let cmd = match self.foreign_command(cmd) {
                Ok(c) => c,
                Err(e) => {
                    self.cancel_foreign();
                    self.open_feedback(format!("Placement cancelled · {e:#}"));
                    return;
                }
            };
            let opts = &self.placement_options;
            let cmd = if opts.jumper
                || opts.linked_hardware
                || opts.schematic_only
                || opts.exclude_from_sim
                || symbol.simulation_excluded_by_default()
                || opts.exclude_from_bom
                || opts.dnp
                || opts.exclude_from_pos_files
                || !opts.symbol_mode.is_default()
                || !opts.pin_assignments.is_empty()
                || !opts.fields.is_empty()
                || opts.hide_designator
                || opts.hide_value
                || opts.comment.is_some()
            {
                Command::PlaceWithCaptions {
                    exclude_from_pos_files: opts.exclude_from_pos_files,
                    jumper: opts.jumper,
                    pin_assignments: opts.pin_assignments.clone(),
                    schematic_only: opts.schematic_only,
                    exclude_from_sim: opts.exclude_from_sim,
                    exclude_from_bom: opts.exclude_from_bom,
                    dnp: opts.dnp,
                    placement: Box::new(cmd),
                    symbol_mode: opts.symbol_mode,
                    parameters: opts.fields.clone(),
                    hide_designator: opts.hide_designator,
                    hide_value: opts.hide_value,
                    hide_comment: opts.hide_comment,
                    comment: opts.comment.clone(),
                }
            } else {
                cmd
            };
            let previous = (self.revision, self.tab);
            let next = self.revision.map(ProjectRevision::next);
            if !self.execute_result(cmd) {
                return;
            }
            if virtual_placement && let Some(p) = &mut self.model_place.pending {
                if self
                    .open_notice
                    .as_deref()
                    .is_some_and(|s| s.starts_with("Cannot place · "))
                {
                    self.open_notice = None;
                }
                p.owner = (next, self.tab);
            }
            if generic {
                self.offline.pending_owner = Some((next, self.tab));
            }
            if self.foreign.is_some() {
                self.advance_foreign();
                return;
            }
            if symbol.unit.is_some() {
                self.advance_placement(symbol);
                if self.symbol != Some(symbol.id) {
                    self.placement_options.pin_assignments.clear();
                }
            } else if let Some(state) = &self.state {
                let sheet = self
                    .documents
                    .full_schematic
                    .as_ref()
                    .unwrap_or(&state.schematic);
                self.designator = repeat_reference(sheet, &self.designator)
                    .unwrap_or_else(|| next_designator(state, sheet, symbol_id));
            }
            self.advance_manufacturer(previous);
        }
    }

    fn drag_position(&mut self, p: Point, axis: bool) -> Point {
        let mut dest = Point::new(p.x + self.drag_offset.x, p.y + self.drag_offset.y);
        if axis
            && self.tab.is_schematic()
            && let Some(c) = self.state.as_ref().and_then(|s| {
                s.schematic
                    .components
                    .iter()
                    .find(|c| Some(c.id) == self.selection.single())
            })
        {
            net_labels::lock_axis(&mut dest, c.position, &mut self.drag_axis);
        } else {
            self.drag_axis = None;
        }
        dest
    }
    fn check_markers(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        painter: &egui::Painter,
    ) {
        if response.clicked() {
            self.diagnostics.marker = None;
        }
        self.erc_markers(ui, view, painter);
        self.drc_markers(view, painter);
        if let Some((tab, position, revision)) = self.diagnostics.marker
            && self.revision == Some(revision)
            && self.tab == tab
            && (!tab.is_schematic()
                || self.diagnostics.marker_channel == self.documents.hierarchy.compiled)
            && self.free.docks.opened(PanelTab::Messages)
        {
            let center = view.screen(position);
            if self.preferences.probe_dim && tab.is_schematic() {
                let r = painter.clip_rect();
                let p = r.clamp(center);
                for (min, max) in [
                    (r.min, egui::pos2(r.max.x, p.y - 16.)),
                    (egui::pos2(r.min.x, p.y + 16.), r.max),
                    (egui::pos2(r.min.x, p.y - 16.), p + egui::vec2(-16., 16.)),
                    (p + egui::vec2(16., -16.), egui::pos2(r.max.x, p.y + 16.)),
                ] {
                    painter.rect_filled(
                        egui::Rect::from_min_max(min, max),
                        0.,
                        Color32::from_black_alpha(
                            self.preferences.navigation_dim.saturating_mul(2),
                        ),
                    );
                }
            }
            for (radius, color) in [(10., Color32::BLACK), (8., Color32::from_rgb(255, 144, 32))] {
                painter.circle_stroke(center, radius, Stroke::new(2., color));
            }
        }
    }
    fn editor(&mut self, ui: &mut egui::Ui) {
        if self.tab == Tab::Stackup {
            return self.stack_editor(ui, false);
        }
        if let Some(i) = self.tab.library() {
            self.project_library(ui, i);
            return;
        }
        if self.tab == Tab::Bom {
            self.bom_editor(ui);
            return;
        }
        let channel = if self.tab.is_schematic() {
            self.channel_tabs(ui)
        } else {
            None
        };
        let Some(state) = self.state.as_ref() else {
            ui.label("Opening project…");
            return;
        };
        if let Some(id) = self.tab.job_id() {
            let Ok(mut state) = state.job_view(id) else {
                ui.label("Output Job unavailable");
                return;
            };
            if let Some(full) = &self.documents.full_schematic {
                state.schematic.clone_from(full);
            }
            egui::ScrollArea::both()
                .id_salt(("output_job", id))
                .show(ui, |ui| self.output_job_editor(ui, &state));
            return;
        }
        let visible_area = visible_canvas(ui.available_rect_before_wrap(), ui.clip_rect());
        let (rect, response) = ui.allocate_exact_size(visible_area.size(), Sense::click_and_drag());
        if response.hovered()
            && !self.placement_paused
            && matches!(self.tool, Tool::Wire | Tool::Label | Tool::Route)
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        // Apply in-place rotation before taking the snapshot shared by painting
        // and the revision-keyed selection cache. Cursor previews edit that snapshot only.
        if self.selection.rectangle.is_none()
            && self.tab.is_schematic()
            && self.tool == Tool::Select
            && !self.dragging
            && !self.block_editor.busy()
            && response.hovered()
            && !ui.ctx().text_edit_focused()
            && !self.selection.ids.is_empty()
            && !self.documents.hierarchy.gesture()
            && (self.selection.ids.len() > 1
                || state
                    .schematic
                    .sheets
                    .iter()
                    .flat_map(|p| &p.directives)
                    .any(|d| Some(d.id) == self.selection.single())
                || state
                    .schematic
                    .components
                    .iter()
                    .any(|c| Some(c.id) == self.selection.single()))
            && let Some(turn) = ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::SHIFT, egui::Key::Space) {
                    Some(90)
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Space) {
                    Some(270)
                } else {
                    None
                }
            })
        {
            self.rotate_selection(turn);
        }
        if self
            .pcb_ui
            .pickup
            .sequence
            .as_ref()
            .is_some_and(|q| !q.current(self))
            || (self.pcb_ui.pickup.sequence.is_some()
                && ui.input(|i| i.pointer.secondary_pressed()))
        {
            self.cancel_sequence();
        }
        let mut state = self
            .pcb_ui
            .pickup
            .sequence
            .as_ref()
            .map(|q| &q.staged)
            .or(self.state.as_ref())
            .cloned()
            .expect("open editor");
        if let Some(f) = &self.foreign
            && self.tool == Tool::Component
            && !state
                .symbols
                .symbols
                .iter()
                .any(|s| s.id == f.current().symbol.id)
        {
            state.symbols.symbols.push(f.current().symbol.clone());
        }
        if let Some(p) = &self.model_place.pending
            && self.tool == Tool::Component
            && self.symbol == Some(p.symbol.id)
            && !state.symbols.symbols.iter().any(|s| s.id == p.symbol.id)
        {
            state.symbols.symbols.push(p.symbol.clone());
        }
        if let Some((_, symbol)) = &self.offline.pending
            && self.tool == Tool::Component
            && Some(symbol.id) == self.symbol
            && !state.symbols.symbols.iter().any(|s| s.id == symbol.id)
        {
            state.symbols.symbols.push(symbol.clone());
        }
        let mut response = response;
        if self.tab.is_schematic() && response.clicked() {
            self.release_trace(false);
        }
        let (mut view, step_layer, navigating) = self.navigate_canvas(ui, &response, &state);
        if self.tab == Tab::Pcb && !navigating && !ui.input(|i| i.pointer.any_down()) {
            self.primitive.reveal_dimension(
                &mut view,
                self.feedback_canvas(ui, rect),
                self.placement_paused,
            );
            self.pcb_camera = Some(view.camera);
        }
        if self.tab == Tab::Pcb && self.body_canvas(ui, &response, &view, &state) {
            return;
        }
        let cancelled = self.primary_event(ui, &response, &view);
        if self.selection.rectangle.is_some() {
            self.area_canvas(ui, &response, &view, &state);
            return;
        }
        if navigating || cancelled {
            // A dialog or zoom gesture may consume the pickup release. Never
            // let a later drag finish the original move.
            if self.dragging && !self.pcb_ui.click_to_place {
                self.pcb_ui.click_to_place = true;
                self.status = "Click to place · Esc cancels".into();
            }
            let painter = ui.painter_at(rect);
            if self.tab == Tab::Pcb {
                painter.rect_filled(rect, 0., self.workspace_color);
                self.paint_board(&painter, &state, &view, &self.selection, self.grid, false);
                draw_pcb_components(&painter, &state, &view, &self.selection, self.pcb_options());
            } else {
                painter.rect_filled(rect, 0., Color32::from_rgb(188, 196, 201));
                self.paint_sheet(&painter, &state, &view, &self.selection);
            }
            self.navigation.preview(&painter, &response);
            return;
        }
        let component_pickup = self.tab.is_schematic()
            && self.dragging
            && self.wire_segment_drag.is_none()
            && self.wire_vertex_drag.is_none();
        let released_on_canvas = response.drag_stopped_by(egui::PointerButton::Primary)
            && response
                .interact_pointer_pos()
                .is_some_and(|p| rect.contains(p));
        if component_pickup
            && ui.input(|i| {
                !i.focused
                    || i.pointer.secondary_pressed()
                    || (!self.pcb_ui.click_to_place
                        && !i.pointer.primary_down()
                        && !released_on_canvas)
            })
        {
            self.reset_editor_interaction();
            self.status = "Canceled".into();
        }
        self.grid_override = ui.input(|i| {
            i.modifiers.ctrl
                && (i.modifiers.shift || component_pickup || self.next_drag_mode.is_some())
        });
        let mut virtual_cursor = self.virtual_cursor(ui, &view);
        if self.tab == Tab::Pcb
            && self.dragging
            && let Some((origin, anchor)) = self.pcb_ui.pickup.anchor
            && let Some(pos) = response.hover_pos()
        {
            // The chooser can be far from the package. Keep the virtual
            // pickup attached as physical motion resumes, even without OS warp.
            virtual_cursor = Some(board_move::anchored_cursor(
                view.screen(anchor),
                origin,
                pos,
            ));
        }
        if self.tab.is_schematic() && ui.input(|i| i.pointer.secondary_pressed()) {
            self.repeat_move = false;
            self.next_drag_mode = None;
        }
        if let Some(p) = self.navigation.logical_cursor() {
            virtual_cursor = Some(p);
            let overlay = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                response.id.with("center cursor"),
            ));
            overlay.circle_stroke(p, 9., Stroke::new(2., Color32::from_rgb(228, 116, 35)));
            for axis in [Vec2::X, Vec2::Y] {
                overlay.line_segment(
                    [p - axis * 14., p + axis * 14.],
                    Stroke::new(1., Color32::from_rgb(228, 116, 35)),
                );
            }
        }
        if let Some(p) = virtual_cursor
            && response.interact_pointer_pos().is_some()
        {
            response.interact_pointer_pos_or_nan = p;
        }
        if self.tab == Tab::Pcb && self.batch_canvas(ui, &response, &state, &view) {
            return;
        }
        if self.tab == Tab::Pcb && self.paint_from_to_canvas(ui, &response, &state, &view) {
            return;
        }
        if self.tab == Tab::Pcb && self.guided_canvas(ui, &response, &state, &view) {
            return;
        }
        if self.tab.is_schematic() {
            if let Tool::NetColor(color) = self.tool {
                if let Some(sheet) = channel {
                    state.schematic = sheet;
                }
                self.paint_net_tool(ui, &response, &state, &view, color);
                return;
            }
            if self.inspection_gesture(ui, &response, &view, &state, channel.as_ref()) {
                if let Some(ch) = channel {
                    state.schematic = ch;
                }
                let painter = ui.painter_at(rect);
                self.paint_sheet(&painter, &state, &view, &self.selection);
                return;
            }
            if self.documents.hierarchy.navigate && response.secondary_clicked() {
                self.documents.hierarchy.navigate = false;
                self.status = "Navigation ended".into();
                return;
            }
            if self.documents.hierarchy.compiled.is_none()
                && (self.directive_canvas(ui, &response, &view, &state, virtual_cursor)
                    || self.mask_canvas(ui, &response, &view, &state, virtual_cursor))
            {
                return;
            }
            if self.documents.hierarchy.compiled.is_none()
                && self.drawing_canvas(ui, &response, &view, &mut state)
            {
                let p = ui.painter_at(rect);
                self.paint_sheet(&p, &state, &view, &Selection::default());
                if let Some(s) = state.schematic.sheets.first() {
                    self.drawing_overlay(&p, &view, s);
                    self.inline_string(ui, &view, s, &response);
                }
                return;
            }
            if self.documents.hierarchy.compiled.is_some() {
                if let Some(compiled) = channel {
                    state.schematic = compiled;
                    if self.variation_pointer(ui, &response, &state, &view) {
                        return;
                    }
                    if response.secondary_clicked() {
                        self.selection.wire_context = response.interact_pointer_pos();
                    }
                    if !self.simulation.is_placing() && !self.simulation.source_hit(&response) {
                        response.context_menu(|ui| {
                            self.variation_context(ui, &state, &view);
                            self.hyperlink_context(ui);
                            self.clear_validated(ui);
                            self.hierarchy_context(ui, &state, &view);
                            ui.menu_button("Sheet Actions", |ui| {
                                self.automatic_references_menu(ui)
                            });
                        });
                    }
                }
                if response.clicked()
                    && (ui.input(|i| i.modifiers.ctrl) || self.documents.hierarchy.navigate)
                    && self.sheet_drag_canvas(ui, &response, &view, &state)
                {
                    return;
                }
                let hits = self.paint_sheet(&ui.painter_at(rect), &state, &view, &self.selection);
                if self.inspect_sheet(ui, &response, &view, &state, &hits) {
                    return;
                }
                if let Some((tab, p)) = self.jump_marker
                    && tab == self.tab
                {
                    ui.painter_at(rect).circle_stroke(
                        view.screen(p),
                        9.,
                        (2., Color32::from_rgb(218, 109, 24)),
                    );
                }
                if self.simulation_markers(ui, &response, &view, &state) {
                    return;
                }
                self.cross_overlay(
                    &ui.painter_at(rect),
                    &state,
                    &view,
                    self.tab,
                    &self.selection,
                );
                self.check_markers(ui, &response, &view, &ui.painter_at(rect));
                if let Some(pos) = response.hover_pos() {
                    if self.tool == Tool::Probe && response.secondary_clicked() {
                        self.tool = Tool::Select;
                        self.panes.probe = None;
                        self.focused = None;
                        return;
                    }
                    if self.tool == Tool::Probe
                        && (response.clicked()
                            || !ui.ctx().egui_wants_keyboard_input()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        self.probe_at(&state, &view, pos, ui.input(|i| i.modifiers.ctrl));
                        return;
                    }
                    if self.tool == Tool::Select && response.clicked() {
                        if self.pin_pick(&state, &view, pos, self.navigation.primary.shift) {
                            return;
                        }
                        let hit = schematic_component_at(&state, &view, pos, 8.).filter(|id| {
                            self.sch_filter.components
                                && self.allows(*id)
                                && self.admit_id(&state, *id, false)
                        });
                        if hit.is_some() || !self.keep_blank() {
                            self.selection
                                .canvas_pick(hit, self.navigation.primary.shift);
                            self.documents.cross.deliberate =
                                hit.is_some_and(|id| self.selection.contains(id));
                        }
                        self.refresh_selection();
                    }
                }

                return;
            }
            if self.tool == Tool::Select
                && !ui.ctx().egui_wants_keyboard_input()
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.input(|i| i.pointer.primary_down() && i.key_pressed(egui::Key::Insert))
                && let Some(at) = ui
                    .input(|i| i.pointer.press_origin())
                    .filter(|p| rect.contains(*p))
                && let Some(id) = self.selection.single().filter(|id| self.wire_allowed(*id))
                && let Some(span) = vertices::span_at(&state, &view, at, id)
                && let Some(w) = vertices::path(&state, id)
            {
                self.dragging = false;
                self.wire_vertex_drag = None;
                self.wire_segment_drag = None;
                self.insert_vertex(&w, span, &view, at);
                return;
            }
            if let Some(dropped) = response.dnd_release_payload::<offline::RevisionDrop>() {
                self.offline
                    .review_drop(&dropped, (self.revision, self.tab));
                return;
            }
            if let Some(dropped) = response.dnd_release_payload::<ComponentDrop>()
                && let Some(pos) = ui.input(|i| i.pointer.latest_pos())
            {
                if (dropped.0, dropped.1, Some(dropped.2), dropped.3)
                    != (self.session(), self.tab, self.symbol, self.revision)
                {
                    self.status = "Placement canceled · component or destination changed".into();
                    return;
                }
                self.placement_paused = false;
                self.place_component_at(&state, view.native(pos, self.snap_step()));
                self.tool = Tool::Select;
                return;
            }
            if self.tool == Tool::Select
                && !self.dragging
                && !self.documents.hierarchy.gesture()
                && !self.block_editor.busy()
                && self.caption_drag.is_none()
                && !self.simulation.is_placing()
                && !self.simulation.source_hit(&response)
            {
                if response.secondary_clicked() {
                    self.selection.wire_context = response.interact_pointer_pos();
                    if !self.drawing.selected()
                        && !self.sch_filter.text.active()
                        && self.selection.captions.is_empty()
                        && let Some(point) = self.selection.wire_context
                        && let Some(id) = schematic_component_at(&state, &view, point, 8.)
                        && self.sch_filter.components
                        && self.allows(id)
                        && !self.selection.contains(id)
                        && self.admit_id(&state, id, false)
                    {
                        self.documents.cross.context_single = Some(id);
                        self.selection.replace(Some(id));
                        self.documents.cross.suppress = true;
                    } else {
                        self.documents.cross.context_single = None;
                    }
                }
                response.context_menu(|ui| {
                    self.hyperlink_context(ui);
                    self.clear_validated(ui);
                    if self.sch_filter.text.active() || !self.selection.captions.is_empty() {
                        if ui.button("Properties").clicked() {
                            self.reveal(PanelTab::Properties);
                            ui.close();
                        }
                        self.extra_clip_menu(ui, !self.selection.captions.is_empty());
                        ui.menu_button("Place", |ui| self.power_menu(ui));
                        return;
                    }
                    if self.drawing.selected() {
                        if ui.button("Properties").clicked() {
                            self.reveal(PanelTab::Properties);
                            ui.close();
                        }
                        self.drawing_edit_menu(ui);
                        ui.menu_button("Place", |ui| self.drawing_menu(ui));
                        return;
                    }
                    if let Some(pos) = self.selection.wire_context
                        && let Some(id) = schematic_component_at(&state, &view, pos, 8.)
                        && self.selection.contains(id)
                    {
                        ui.menu_button("Part Actions", |ui| {
                            if ui.button("Select PCB Components").clicked() {
                                self.transfer(true, self.documents.cross.context_single);
                                ui.close();
                            }
                        });
                    }
                    self.mask_context(ui, &state, &view);
                    self.selection_context(ui, &state, &view);
                    if self.documents.hierarchy.compiled.is_none() {
                        self.schematic_edit_menu(ui);
                        self.align_menu(ui);
                    }
                    self.wire_menu(ui, &state, &view);
                    if self.documents.hierarchy.compiled.is_none()
                        && let Some(pos) = self.selection.wire_context
                        && let Some(id) = schematic_component_at(&state, &view, pos, 8.)
                        && self.sch_filter.components
                        && self.allows(id)
                    {
                        if ui.button("Supplier Links…").clicked() {
                            self.review_component(Some(id), None);
                            ui.close();
                        }
                        if ui.button("Replace Component…").clicked() {
                            self.open_updates(Some(id));
                            ui.close();
                        }
                    }
                    ui.menu_button("Snippets", |ui| self.snippet_create_button(ui));
                    if self.sch_filter.interfaces || self.sch_filter.ports {
                        self.hierarchy_context(ui, &state, &view);
                    }
                    self.refactor_menu(ui);
                    ui.menu_button("Sheet Actions", |ui| {
                        self.automatic_references_menu(ui);
                        self.instance_menu(ui)
                    });
                    ui.menu_button("Place", |ui| {
                        ui.menu_button("Directives", |ui| self.directive_menu(ui));
                        self.terminal_menu(ui);
                        self.command_button(ui, EditorAction::Part);
                        self.command_button(ui, EditorAction::Wire);
                        self.command_button(ui, EditorAction::Junction);
                        self.bus_menu(ui);
                        self.drawing_menu(ui);
                        self.power_menu(ui);
                        self.command_button(ui, EditorAction::NetLabel);
                    });
                    if let Some(component) = state
                        .schematic
                        .components
                        .iter()
                        .find(|c| Some(c.id) == self.selection.single())
                    {
                        ui.menu_button("Part Actions", |ui| {
                            if let Some(spec) =
                                eda_engine::generic::Spec::from_component(&state, component)
                                && self.configure_placed_generic(ui, component.id, spec)
                            {
                                ui.close();
                                return;
                            }
                            self.increment_part_menu(ui);
                        });
                    }
                    if let Some(pos) = self.selection.wire_context
                        && let Some(id) = schematic_component_at(&state, &view, pos, 8.)
                        && self.sch_filter.components
                        && self.allows(id)
                        && let Some(c) = state.schematic.components.iter().find(|c| c.id == id)
                    {
                        self.references_menu(ui, &state, c);
                    }
                });
            }
        }
        if self.tab.is_schematic()
            && !(self.tool == Tool::Select && self.sch_filter.text.active())
            && !self.block_editor.busy()
            && self.hierarchy_canvas(ui, &response, &view, &state)
        {
            return;
        }
        if self.tab.is_schematic() && self.block_canvas(ui, &response, &view, &mut state) {
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0., Color32::from_rgb(188, 196, 201));
            self.paint_sheet(&painter, &state, &view, &self.selection);
            if let Some(pointer) = virtual_cursor.or_else(|| response.hover_pos()) {
                connection_hint(&painter, rect, pointer, &self.status);
                if let Some(original) = &self.state {
                    self.block_editor
                        .paint_feedback(&painter, &view, original, &state, pointer);
                }
            }
            return;
        }
        if self.tab == Tab::Pcb
            && !self.placement_paused
            && !self.command_help
            && !self.bank_wheel(step_layer)
        {
            self.wheel_layers(step_layer);
        }
        if self.tab == Tab::Pcb
            && self.tool == Tool::Select
            && !self.dragging
            && !self.placement_paused
            && !self.command_help
            && !self.preferences.popup_enabled
            && !self.free.docks.has_keyboard_focus()
            && !ui.ctx().text_edit_focused()
            && let Some(pos) = response.hover_pos()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab))
        {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            self.choose_object(
                &state,
                &view,
                pos,
                true,
                self.board_choices(&state, &view, pos, true),
            );
        }
        if self.pcb_ui.cycle {
            self.pcb_ui.cycle = false;
            if let Some(pos) = self.pcb_ui.last_pick.map(|p| view.screen(p)) {
                self.choose_object(
                    &state,
                    &view,
                    pos,
                    true,
                    self.board_choices(&state, &view, pos, true),
                );
            }
        }
        let library_drag = response.dnd_hover_payload::<ComponentDrop>().is_some();
        if !self.placement_paused
            && !self.command_help
            && let Some(pointer) = virtual_cursor.or_else(|| response.hover_pos())
        {
            self.pause_position = view.native(pointer, 0.);
            if self.tab == Tab::Pcb {
                self.pcb_ui.cursor = view.native(pointer, self.snap_step());
            }
        }
        let frozen =
            (self.placement_paused || self.command_help).then(|| view.screen(self.pause_position));
        let preview_pointer = frozen
            .or(virtual_cursor)
            .or_else(|| response.hover_pos())
            .or_else(|| {
                library_drag
                    .then(|| ui.input(|i| i.pointer.latest_pos()))
                    .flatten()
            });
        let slide_pointer = frozen
            .or(virtual_cursor)
            .or_else(|| response.interact_pointer_pos())
            .or_else(|| {
                self.pcb_ui
                    .click_to_place
                    .then_some(response.hover_pos())
                    .flatten()
            });
        if self.tab.is_schematic()
            && !self.placement_paused
            && !self.command_help
            && (response.hovered() || self.dragging)
            && !ui.ctx().text_edit_focused()
            && (self.tool == Tool::Component || (self.tool == Tool::Select && self.dragging))
            && self.wire_segment_drag.is_none()
            && self.wire_vertex_drag.is_none()
        {
            if self.dragging
                && self.drag_keep_connections
                && ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Space))
            {
                self.alternate_bend = !self.alternate_bend;
                self.status = if self.alternate_bend {
                    "Drag · alternate orthogonal bend"
                } else {
                    "Drag · default orthogonal bend"
                }
                .into();
            }
            let (r, m) = (self.preview_rotation, self.preview_mirrored);
            let orientation = ui.input(|i| {
                if i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt {
                    return None;
                }
                if i.key_pressed(egui::Key::Space) {
                    Some(((r + if i.modifiers.shift { 90 } else { 270 }) % 360, m))
                } else if i.key_pressed(egui::Key::X) {
                    Some(((360 - r) % 360, !m))
                } else if i.key_pressed(egui::Key::Y) {
                    Some(((540 - r) % 360, !m))
                } else {
                    None
                }
            });
            if let Some(orientation) = orientation {
                (self.preview_rotation, self.preview_mirrored) = orientation;
            }
        }
        if self.tool == Tool::Label
            && self.power_port.is_none()
            && !self.placement_paused
            && response.hovered()
            && !ui.ctx().egui_wants_keyboard_input()
        {
            net_labels::orientation_keys(ui, &mut self.label_style);
        }
        if self.tool == Tool::Label
            && let Some(port) = &mut self.power_port
            && !self.placement_paused
            && response.hovered()
            && !ui.ctx().text_edit_focused()
            && !ui.input(|i| i.modifiers.ctrl || i.modifiers.command)
        {
            ui.input(|i| {
                if i.key_pressed(egui::Key::Space) {
                    port.rotation =
                        (port.rotation + if i.modifiers.shift { 270 } else { 90 }) % 360;
                } else if i.key_pressed(egui::Key::X) || i.key_pressed(egui::Key::Y) {
                    port.rotation = ((if i.key_pressed(egui::Key::X) {
                        360
                    } else {
                        540
                    }) - port.rotation)
                        % 360;
                    port.mirrored = !port.mirrored;
                }
            });
        }
        if (self.tab.is_schematic()
            && (matches!(self.tool, Tool::Component | Tool::Label | Tool::Wire) || self.dragging)
            || self.tab == Tab::Pcb && (self.tool == Tool::Route || self.dragging))
            && !self.placement_paused
            && !self.command_help
            && !ui.ctx().text_edit_focused()
            && response.hovered()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            self.pause_properties();
        }
        if self.dragging
            && self.route_drag.is_none()
            && self.tab == Tab::Pcb
            && !self.pcb_ui.pickup.connected
            && !self.placement_paused
            && !self.command_help
            && self.wire_vertex_drag.is_none()
            && self.wire_segment_drag.is_none()
            && ui.input(|input| input.key_pressed(egui::Key::Space))
        {
            self.set_move_rotation(
                self.pcb_ui.pickup.rotation
                    + self
                        .preferences
                        .step()
                        .reflected(ui.input(|i| i.modifiers.shift)),
            );
        }
        if self.tab == Tab::Pcb
            && self.dragging
            && self.route_drag.is_none()
            && !self.placement_paused
            && !self.command_help
        {
            self.pickup_keys(ui);
        }
        if self.dragging
            && !self.command_help
            && !self.placement_paused
            && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary))
        {
            self.dragging = false;
            self.route_drag = None;
            self.pcb_ui.clear_gesture(&mut self.status);
            self.wire_vertex_drag = None;
            self.wire_segment_drag = None;
            self.status = "Drag canceled".into();
        }
        let mut assisted = None;
        let mut displaced = Vec::new();
        let mut slide_error = None;
        let mut obstruction = None;
        let mut rejected_drag = None;
        let mut rejected_wire_drag = None;
        if self.dragging
            && let Some(pointer) = slide_pointer
        {
            let pointer = self.vertex_target(&state, &view, pointer);
            let position = self.drag_position(pointer, ui.input(|i| i.modifiers.alt));
            if self.tab.is_schematic() {
                if let Some((wire_id, vertex)) = self.wire_vertex_drag {
                    if let Some(b) = state
                        .schematic
                        .sheets
                        .iter_mut()
                        .flat_map(|s| &mut s.buses)
                        .find(|b| b.id == wire_id)
                    {
                        b.vertices[vertex] = position;
                    } else if let Some(wire) =
                        state.schematic.wires.iter().find(|wire| wire.id == wire_id)
                        && let Ok(path) = eda_engine::commands::orthogonal_wire_vertex_path(
                            &wire.vertices,
                            vertex,
                            position,
                        )
                        && let Err(error) =
                            eda_engine::schematic_selection::reshape_wire(&mut state, wire_id, path)
                    {
                        rejected_wire_drag = Some((position, error));
                    }
                } else if let Some((wire_id, segment_index)) = self.wire_segment_drag {
                    if let Err(error) = eda_engine::commands::move_schematic_wire_segment(
                        &mut state,
                        wire_id,
                        segment_index,
                        position,
                    ) {
                        rejected_wire_drag = Some((position, error));
                    }
                } else if let Some(id) = self.selection.single()
                    && let Err(error) = eda_engine::commands::transform_component_with_options(
                        &mut state,
                        id,
                        position,
                        self.preview_rotation,
                        self.preview_mirrored,
                        self.schematic_wiring(),
                        eda_engine::commands::DragOptions {
                            snap_grid_native: Some(grid_native_step(self.grid)),
                            optimize_wires: self.preferences.optimize_wires,
                        },
                    )
                {
                    rejected_drag = Some((id, position, error.to_string()));
                }
            } else if let Some((handle, origin)) = self.route_drag {
                match eda_engine::commands::edit_routed_copper(
                    &mut state,
                    &handle.command(
                        origin,
                        pointer,
                        self.slide_mode,
                        self.zero_miter,
                        self.push_vias,
                        self.drag_options(),
                    ),
                ) {
                    Ok(ids) => {
                        displaced.extend(ids);
                        self.last_legal_slide = Some(pointer);
                    }
                    Err(error) => {
                        if let eda_engine::EngineError::SlideObstruction {
                            object_id,
                            position,
                            ..
                        } = error
                        {
                            obstruction = Some((object_id, position));
                        }
                        slide_error = Some(error.to_string());
                        if self.slide_mode.pushes()
                            && let Some(last) = self.last_legal_slide
                            && let Ok(ids) = eda_engine::commands::edit_routed_copper(
                                &mut state,
                                &handle.command(
                                    origin,
                                    last,
                                    self.slide_mode,
                                    self.zero_miter,
                                    self.push_vias,
                                    self.drag_options(),
                                ),
                            )
                        {
                            displaced.extend(ids);
                        }
                    }
                }
            } else if self.pcb_ui.pickup.connected
                && let Some(id) = self.selection.single()
            {
                let position = self.assist_position(ui, position);
                assisted = Some(position);
                match eda_engine::drag_component(&mut state, id, position) {
                    Ok(ids) => displaced.extend(ids.into_iter().filter(|&changed| changed != id)),
                    Err(error) => slide_error = Some(error.to_string()),
                }
            } else if let Some(component) = state
                .pcb
                .components
                .iter_mut()
                .find(|component| Some(component.id) == self.selection.single())
            {
                let position = self.assist_position(ui, position);
                assisted = Some(position);
                if self.pcb_ui.pickup.sequence.is_some() || self.pcb_ui.pickup.collision == 0 {
                    component.position = position;
                    component.rotation = self.pcb_ui.pickup.rotation;
                    component.bottom = self.preview_mirrored;
                } else {
                    let action = self.assist_action(component.id, position);
                    match eda_engine::placement::preview(&state, &action) {
                        Ok(next) => state = next,
                        Err(err) => slide_error = Some(err.to_string()),
                    }
                }
            }
        }
        if self.tab == Tab::Pcb
            && self.dragging
            && self.route_drag.is_none()
            && let Some(before) = &self.state
        {
            eda_engine::captions::preview(&before.pcb, &mut state.pcb);
        }
        if self.tool == Tool::Route && self.tab == Tab::Pcb {
            if self.gesture.revision.is_some() && self.gesture.revision != self.revision {
                self.clear_draft();
                self.status = "Board changed · choose routing start again".into()
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair)
            }
            if self.gesture.following
                && self.gesture.contour.is_none()
                && let Some(at) = preview_pointer
            {
                self.capture_contour(&state, &view, at);
            }
        }
        let copper_target = preview_pointer
            .filter(|_| self.tab == Tab::Pcb && self.tool == Tool::Route)
            .and_then(|pointer| self.route_target(&state, &view, pointer))
            .filter(|hit| {
                !self.gesture.following
                    && (self.gesture.transition.is_none() || hit.kind == "Via" || hit.kind == "Pad")
            });
        if let Some(hit) = &copper_target {
            self.pcb_ui.cursor = hit.position;
        }
        let mut route_blocked = None;
        let mut planned_tracks = Vec::new();
        let mut live = Vec::new();
        let mut tail = None;
        let mut via_preview = None;
        if self.tab == Tab::Pcb
            && self.tool == Tool::Route
            && let Some(&last) = self.path.last()
        {
            let target = copper_target.map_or_else(
                || preview_pointer.map_or(last, |p| view.native(p, self.snap_step())),
                |t| t.position,
            );
            (live, tail) = self.live_path(last, target, copper_target.is_some());
            if self.gesture.following && self.gesture.contour.is_none() {
                route_blocked = Some("Point at a track or board edge to follow".into())
            } else if (live.len() > 1 || self.gesture.transition.is_some())
                && let Some(command) = self.route_command(&live)
            {
                if let Command::RouteStep { step } = &command
                    && let Some((_, via, _)) = &step.transition
                    && let Ok(size) = via.dimensions()
                {
                    via_preview = live.last().map(|&end| (end, size))
                }
                match eda_engine::commands::preview_route_copper(&state, command) {
                    Ok((edits, new_tracks)) => {
                        planned_tracks = new_tracks;
                        displaced.extend(edits.tracks.iter().map(|t| t.id));
                        displaced.extend(edits.vias.iter().map(|v| v.id));
                        edits.install(&mut state);
                    }
                    Err(error) => {
                        if let eda_engine::EngineError::SlideObstruction {
                            object_id,
                            position,
                            ..
                        } = error
                        {
                            obstruction = Some((object_id, position));
                        }
                        route_blocked = Some(match error {
                            eda_engine::EngineError::SlideBlocked(reason)
                            | eda_engine::EngineError::SlideObstruction { reason, .. } => {
                                reason.into()
                            }
                            other => other.to_string(),
                        });
                    }
                }
            }
        }
        let painter = ui.painter_at(rect);
        painter.rect_filled(
            rect,
            0.0,
            if self.tab == Tab::Pcb {
                self.workspace_color
            } else {
                Color32::from_rgb(188, 196, 201)
            },
        );
        let mut sheet_hits = captions::SheetHits::default();
        if self.tab.is_schematic() {
            if let Some(drag) = &mut self.caption_drag
                && let Some(pos) = response
                    .interact_pointer_pos()
                    .or_else(|| response.hover_pos())
            {
                drag.rotate(ui);
                for (id, field, point, angle) in drag.positions(ui, &view, pos, self.grid) {
                    let _ = eda_engine::commands::set_caption(
                        &mut state,
                        id,
                        field,
                        Some(point),
                        Some(angle),
                    );
                }
            }
            sheet_hits = self.paint_label_trial(
                &painter,
                &mut state,
                &view,
                if self.label_drag.is_some() {
                    response
                        .interact_pointer_pos()
                        .or_else(|| response.hover_pos())
                } else {
                    preview_pointer
                },
            );
            if self.pin_popup(ui, &response, &state, &sheet_hits.pin_names, &view) {
                return;
            }
            if self.tool == Tool::Label
                && self.power_port.is_none()
                && !self.placement_paused
                && !ui.ctx().egui_wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Insert))
                && let Some(pos) = preview_pointer
                && let Some((id, _)) = sheet_hits
                    .labels
                    .iter()
                    .rev()
                    .find(|(_, r)| r.contains(pos))
                && let Some(l) = state
                    .schematic
                    .labels
                    .iter()
                    .find(|l| l.id == *id && l.power.is_none())
            {
                self.label_style = l.style;
                self.label.clone_from(&l.name);
            }
            signal_tools::markers(&painter, &state, &view);
            self.paint_caption_selection(&painter, &sheet_hits.captions);
            if let Some((position, error)) = rejected_wire_drag {
                let cursor = view.screen(position);
                if let eda_engine::EngineError::SchematicPinConflict { position: pin, .. } = &error
                {
                    let at = view.screen(*pin);
                    let stroke = Stroke::new(2., Color32::from_rgb(185, 37, 32));
                    painter.circle_stroke(at, 8., stroke);
                    painter.line_segment([cursor, at], stroke);
                }
                let galley = painter.layout(
                    error.to_string(),
                    egui::FontId::proportional(13.),
                    Color32::WHITE,
                    (rect.width() - 16.).max(32.),
                );
                let at = (cursor + Vec2::new(12., 12.)).clamp(
                    rect.min,
                    (rect.max - galley.size() - Vec2::splat(4.)).max(rect.min),
                );
                painter.rect_filled(
                    Rect::from_min_size(at, galley.size()).expand(3.),
                    3.,
                    Color32::from_rgb(122, 40, 32),
                );
                painter.galley(at, galley, Color32::WHITE);
            } else if self.dragging
                && (self.wire_segment_drag.is_some() || self.wire_vertex_drag.is_some())
                && let Some(original) = &self.state
            {
                if let Some((id, i)) = self.wire_vertex_drag
                    && let Some(w) = vertices::path(original, id)
                    && (i == 0 || i + 1 == w.vertices.len())
                    && let Some(pos) = slide_pointer
                {
                    if let Some(at) = self.endpoint_hotspot(original, &view, pos, id) {
                        let at = view.screen(at);
                        for d in [Vec2::X * 7., Vec2::Y * 7.] {
                            painter.line_segment(
                                [at - d, at + d],
                                Stroke::new(
                                    2.,
                                    if eda_engine::bus::find(original, id).is_some() {
                                        Color32::RED
                                    } else {
                                        Color32::from_rgb(25, 90, 225)
                                    },
                                ),
                            );
                        }
                    } else {
                        connection_hint(
                            &painter,
                            view.rect,
                            pos,
                            if eda_engine::bus::find(original, id).is_some() {
                                "Free bus end · release to disconnect"
                            } else {
                                "Free wire end · release to disconnect"
                            },
                        );
                    }
                }
                let previous: std::collections::HashSet<_> =
                    eda_engine::connectivity::schematic_junctions(original)
                        .into_iter()
                        .collect();
                for junction in eda_engine::connectivity::schematic_junctions(&state) {
                    if self.preferences.wiring.dots && !previous.contains(&junction) {
                        painter.circle_stroke(
                            view.screen(junction.1),
                            7.,
                            Stroke::new(1.5, Color32::from_rgb(0, 120, 132)),
                        );
                    }
                }
            }
            if self.dragging
                && self.wire_segment_drag.is_none()
                && self.wire_vertex_drag.is_none()
                && let Some(at) = slide_pointer
            {
                let hint = if rejected_drag.is_some() {
                    "Blocked · try another position"
                } else if self.drag_keep_connections {
                    "Drag · connectivity OK"
                } else {
                    "Move · wires stay in place"
                };
                connection_hint(&painter, view.rect, at, hint);
            }
            if let Some((id, position, reason)) = rejected_drag
                && let Some(component) =
                    state.schematic.components.iter().find(|part| part.id == id)
                && let Some(symbol) = state
                    .symbols
                    .symbols
                    .iter()
                    .find(|symbol| symbol.id == component.symbol_id)
            {
                draw_symbol(
                    &painter,
                    &view,
                    symbol,
                    position,
                    (self.preview_rotation, self.preview_mirrored),
                    (
                        &symbol.shown_designator(
                            &component.designator,
                            self.preferences.numeric_unit_suffix,
                        ),
                        &component.value,
                        Some(&component.part_options),
                    ),
                    Some(Color32::from_rgb(195, 40, 40)),
                );
                painter.text(
                    view.screen(position) + Vec2::new(12.0, 12.0),
                    egui::Align2::LEFT_TOP,
                    reason,
                    egui::FontId::proportional(13.0),
                    Color32::from_rgb(160, 20, 20),
                );
            }
        } else {
            self.paint_board(
                &painter,
                &state,
                &view,
                &self.selection,
                self.grid,
                self.dragging,
            );
            self.paint_rooms(&painter, &state, &view);
            if self.manual_swap.is_some() {
                draw_pcb_components(&painter, &state, &view, &self.selection, self.pcb_options());
                self.manual_swap_canvas(ui, &response, &painter, &view);
                return;
            }
            if self.pattern_canvas(ui, &response, &painter, &state, &view) {
                return;
            }
            if self.signal_canvas(ui, &response, &painter, &state, &view) {
                return;
            }
            self.paint_unwind(&painter, &state, &view);
            if !self.primitive.placing
                && !self.fixed_busy()
                && !self.graphics.busy()
                && self.pcb_ui.pickup.command.is_none()
                && self.pcb_ui.pickup.connection.is_none()
                && !self.pcb_ui.setting_origin
                && self.physical_ui.picking.is_none()
                && self.polygon_canvas(ui, &response, &painter, &view, &state)
            {
                return;
            }
        }
        for track in state
            .pcb
            .tracks
            .iter()
            .filter(|t| displaced.contains(&t.id))
        {
            if track.layer.bit() & self.pcb_options().visible() != 0 {
                let width = (track.width as f32 / NATIVE_PER_MM * view.camera.scale).max(2.);
                for pair in track.vertices.windows(2) {
                    draw_track_segment(
                        &painter,
                        [view.screen(pair[0]), view.screen(pair[1])],
                        width,
                        Color32::from_rgb(255, 180, 80),
                    );
                }
            }
        }
        for via in state
            .pcb
            .vias
            .iter()
            .filter(|via| displaced.contains(&via.id))
        {
            let radius = via.diameter as f32 * view.camera.scale / (2. * NATIVE_PER_MM);
            painter.circle_stroke(
                view.screen(via.position),
                radius.max(2.) + 2.,
                Stroke::new(1.5, Color32::from_rgb(255, 180, 80)),
            );
        }
        let route_width = self
            .width
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0.0)
            .unwrap_or(0.25);
        let draft_width = (route_width * view.camera.scale).max(1.0);
        for track in &planned_tracks {
            if self.layer_shown(track.layer)
                && (track.layer == self.layer || self.pcb_ui.mode != LayerMode::Hide)
            {
                for pair in track.vertices.windows(2) {
                    interactive::draw_run(
                        &painter,
                        [view.screen(pair[0]), view.screen(pair[1])],
                        (track.width as f32 / NATIVE_PER_MM * view.camera.scale).max(1.),
                        false,
                    );
                }
            }
        }
        for pair in self.path.windows(2).filter(|_| planned_tracks.is_empty()) {
            let segment = [view.screen(pair[0]), view.screen(pair[1])];
            if self.tab == Tab::Pcb {
                draw_track_segment(&painter, segment, draft_width, Color32::YELLOW);
            } else {
                painter.line_segment(segment, Stroke::new(2.0, Color32::from_rgb(203, 92, 0)));
            }
        }
        if let (Some(a), Some(b)) = (live.last(), tail) {
            interactive::draw_run(
                &painter,
                [view.screen(*a), view.screen(b)],
                draft_width,
                true,
            )
        }
        if let Some((at, (d, h))) = via_preview {
            let radius = |n: i64| 0.5 * n as f32 / NATIVE_PER_MM * view.camera.scale;
            painter.circle_filled(view.screen(at), radius(d).max(2.), Color32::YELLOW);
            painter.circle_filled(view.screen(at), radius(h).max(1.), Color32::BLACK);
        }
        let mut route_warning = None;
        let paused = self.placement_paused;
        if paused {
            let anchor = if self.tab.is_schematic() {
                view.screen(self.pause_position)
            } else if self.primitive.placing {
                self.feedback_canvas(ui, rect).min + Vec2::splat(8.)
            } else {
                rect.center()
            };
            let pos = anchor.clamp(rect.min, (rect.max - Vec2::new(85., 26.)).max(rect.min));
            egui::Area::new(egui::Id::unique("paused placement"))
                .fixed_pos(pos)
                .movable(false)
                .show(ui.ctx(), |ui| {
                    if ui
                        .add_enabled(self.can_resume(), egui::Button::new("Resume"))
                        .clicked()
                    {
                        self.resume_interaction();
                    }
                });
        }
        if let Some(pointer) = preview_pointer.filter(|point| rect.contains(*point)) {
            if self.tab.is_schematic()
                && (self.tool == Tool::Component || library_drag)
                && self.symbol.is_some()
            {
                let position = view.native(pointer, self.snap_step());
                if let Some(symbol) = state
                    .symbols
                    .symbols
                    .iter()
                    .find(|symbol| Some(symbol.id) == self.symbol)
                {
                    let insertion = match self.insertion_at(&state, position, symbol) {
                        Ok(plan) => plan,
                        Err(e) => {
                            painter.text(
                                pointer + Vec2::new(12., 14.),
                                egui::Align2::LEFT_TOP,
                                e.to_string(),
                                egui::FontId::proportional(14.),
                                Color32::DARK_RED,
                            );
                            None
                        }
                    };
                    let position = insertion.map_or(position, |cut| cut.origin);
                    if let Some(cut) = insertion {
                        for p in cut.pins {
                            painter.circle_stroke(
                                view.screen(p),
                                5.,
                                Stroke::new(2., Color32::DARK_GREEN),
                            );
                        }
                    }
                    let (numbers, captions) = draw_symbol(
                        &painter,
                        &view,
                        symbol,
                        position,
                        (self.preview_rotation, self.preview_mirrored),
                        (
                            &state.symbols.displayed_reference(
                                symbol,
                                &self.designator,
                                self.preferences.numeric_unit_suffix,
                            ),
                            &self.value,
                            self.offline
                                .pending
                                .as_ref()
                                .filter(|(_, s)| s.id == symbol.id)
                                .map(|(spec, _)| eda_model::schematic::PartOptions {
                                    symbol_mode: spec.mode,
                                    generic: Some(spec.ratings.clone()),
                                    ..self.placement_options.clone()
                                })
                                .as_ref()
                                .or(Some(&self.placement_options)),
                        ),
                        None,
                    );
                    if insertion.is_some() {
                        let mut occupied = Rect::NOTHING;
                        for local in symbol_body_corners(symbol)
                            .into_iter()
                            .chain(symbol.pins.iter().map(|p| p.position))
                        {
                            occupied.extend_with(view.screen(symbol_world(
                                position,
                                local,
                                (self.preview_rotation, self.preview_mirrored),
                            )));
                        }
                        for r in numbers.into_iter().chain(captions.into_iter().flatten()) {
                            occupied = occupied.union(r);
                        }
                        let label = painter.layout_no_wrap(
                            "Insert in wire".into(),
                            egui::FontId::proportional(14.),
                            Color32::DARK_GREEN,
                        );
                        let size = label.size() + Vec2::splat(6.);
                        let bounds = view.rect.shrink(2.);
                        let origin = if occupied.bottom() + size.y + 10. < bounds.bottom() {
                            occupied.left_bottom() + Vec2::Y * 10.
                        } else {
                            occupied.left_top() - Vec2::Y * (size.y + 10.)
                        };
                        let pos = origin.clamp(bounds.min, (bounds.max - size).max(bounds.min));
                        painter.rect_filled(
                            Rect::from_min_size(pos, size),
                            3.,
                            Color32::from_rgb(222, 249, 225),
                        );
                        painter.galley(pos + Vec2::splat(3.), label, Color32::DARK_GREEN);
                    }
                }
            }
            if matches!(self.tool, Tool::Wire | Tool::Route)
                && let Some(last) = self.path.last()
            {
                let preview = if self.tab.is_schematic() {
                    self.wire_hotspot(&state, &view, pointer)
                        .unwrap_or_else(|| view.native(pointer, self.snap_step()))
                } else {
                    copper_target
                        .map_or_else(|| view.native(pointer, self.snap_step()), |t| t.position)
                };
                let mut lookahead = false;
                let bends = if self.tab.is_schematic() {
                    let path = self.planned_wire(&state, preview, true);
                    if path.is_none() {
                        connection_hint(
                            &painter,
                            view.rect,
                            pointer,
                            "Auto Wire blocked · click an intermediate point",
                        );
                    }
                    let path = path.unwrap_or_default();
                    if self.tool == Tool::Wire
                        && self.bus.is_none()
                        && self.preferences.wiring.automatic_entries
                        && !path.is_empty()
                        && let Some(text) = self.wire_entry_preview(&state, &path)
                    {
                        connection_hint(&painter, view.rect, pointer, &text);
                    }
                    lookahead = self.wire_mode.lookahead()
                        && path.len() == 2
                        && self.wire_hotspot(&state, &view, pointer).is_none();
                    path
                } else {
                    corner_path(*last, preview, self.corner_style, self.corner_forward)
                };
                let mut warning = None;
                let mut thickness = 1.5;
                if self.tab == Tab::Pcb
                    && let Ok(width) = eda_model::units::parse_length(&self.width, Unit::Millimeter)
                    && width > 0
                {
                    thickness = (width as f32 / NATIVE_PER_MM * view.camera.scale).max(1.5);
                    warning = route_blocked.as_deref();
                }
                let color = if warning.is_some() {
                    Color32::LIGHT_RED
                } else if self.harness.is_some() {
                    thickness = 3.;
                    buses::INK
                } else if self.tab.is_schematic() {
                    Color32::from_rgb(203, 92, 0)
                } else {
                    Color32::YELLOW
                };
                let mut from = *last;
                for to in bends.into_iter().filter(|_| planned_tracks.is_empty()) {
                    let segment = [view.screen(from), view.screen(to)];
                    if self.tab == Tab::Pcb {
                        draw_track_segment(&painter, segment, thickness, color);
                    } else {
                        if (lookahead && to == preview)
                            || (self.bus.is_some() && self.wire_mode == wiring::Mode::Auto)
                        {
                            painter.extend(egui::Shape::dashed_line(
                                &segment,
                                Stroke::new(thickness, color),
                                5.,
                                4.,
                            ));
                        } else {
                            painter.line_segment(segment, Stroke::new(thickness, color));
                        }
                    }
                    from = to;
                }
                if let Some(reason) = warning {
                    route_warning = Some((pointer, reason.to_owned()));
                }
            }
        }
        if self.tab == Tab::Pcb {
            let labels =
                draw_pcb_components(&painter, &state, &view, &self.selection, self.pcb_options());
            self.paint_readings(&painter, &view);
            if self.pivot_canvas(&response, &painter, &view, &state) {
                return;
            }
            if self.rule_probe(ui, &response, &state, &view) {
                return;
            }
            if self.pcb_ui.setting_origin {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                if response.clicked()
                    && let Some(pos) = response.hover_pos()
                {
                    self.pcb_ui.origin = state
                        .pcb
                        .board
                        .outline
                        .iter()
                        .copied()
                        .find(|q| view.screen(*q).distance(pos) < 9.)
                        .unwrap_or_else(|| view.native(pos, self.grid));
                    self.status = "Relative origin set".into();
                    self.pcb_ui.setting_origin = false;
                }
                if response.secondary_clicked() {
                    self.pcb_ui.setting_origin = false;
                }
                return;
            }
            if self.pcb_ui.pickup.command.is_none()
                && self.pcb_ui.pickup.connection.is_none()
                && !self.graphics.busy()
                && !self.fixed_busy()
                && self.legend_canvas(&response, &painter, &view, &state, &labels)
            {
                return;
            }
            if self.shortcut_idle()
                && !self.primitive.placing
                && !self.primitive.detached
                && self.pcb_ui.pickup.command.is_none()
                && response.clicked()
                && !ui.input(|i| i.modifiers.alt)
                && let Some(pos) = response.interact_pointer_pos()
            {
                if let Some(rev) = self.revision {
                    self.object_list.update(&state, rev, self.tab);
                }
                let choices = self.board_choices(&state, &view, pos, false);
                if choices.len() > 1 || (self.navigation.primary.shift && !choices.is_empty()) {
                    self.prepare_selection(&painter, &state, &view, &sheet_hits, &response);
                    self.choose_object(&state, &view, pos, false, choices);
                    return;
                }
            }
            if self.primitive_canvas(ui, &response, &painter, &view, &state) {
                return;
            }
            if self.fixed_canvas(ui, &response, &painter, &view, &state) {
                return;
            }
            if self.graphic_canvas(ui, &response, &painter, &view, &state) {
                return;
            }
            if self.polygon_pick(ui, &response, &view, &state) {
                return;
            }
            self.show_connection(&painter, &view, preview_pointer);
            if let Some(target) = copper_target {
                let center = view.screen(target.position);
                let color = if self.path.is_empty() || Some(target.net) == self.net {
                    Color32::LIGHT_GREEN
                } else {
                    Color32::LIGHT_RED
                };
                painter.circle_stroke(center, 7., Stroke::new(1.5, color));
                let net = state
                    .pcb
                    .nets
                    .iter()
                    .find(|n| n.id == target.net)
                    .map_or("?", |n| n.name.as_str());
                painter.text(
                    center + Vec2::new(9., -6.),
                    egui::Align2::LEFT_BOTTOM,
                    format!(
                        "{} · {} · {}",
                        target.kind,
                        net,
                        self.layer_title(target.layer)
                    ),
                    egui::FontId::proportional(12.),
                    color,
                );
            }
        }
        if let Some(pos) = preview_pointer.filter(|p| rect.contains(*p))
            && self.tab.is_schematic()
            && matches!(
                self.tool,
                Tool::Wire | Tool::Component | Tool::Label | Tool::Junction
            )
        {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            if self.tool == Tool::Wire
                && let Some(d) = self.bus.filter(|b| b.entry)
            {
                let q = self
                    .wire_hotspot(&state, &view, pos)
                    .unwrap_or_else(|| view.native(pos, self.snap_step()));
                let ink = if d.harness_entry {
                    if let Some((_, h)) = eda_engine::bus::harness_at(
                        &state.schematic,
                        state.schematic.sheets[0].id,
                        q,
                    ) {
                        connection_hint(&painter, view.rect, pos, &h.caption());
                        buses::INK
                    } else {
                        connection_hint(
                            &painter,
                            view.rect,
                            pos,
                            "Choose a declared signal harness",
                        );
                        Color32::RED
                    }
                } else {
                    Color32::from_rgb(201, 88, 0)
                };
                painter.line_segment(
                    [view.screen(q), view.screen(d.end(q, self.grid))],
                    Stroke::new(2., ink),
                );
            }
            if let Some(h) = &self.harness {
                let q = self
                    .path
                    .first()
                    .copied()
                    .or_else(|| self.wire_hotspot(&state, &view, pos))
                    .unwrap_or_else(|| view.native(pos, self.snap_step()));
                buses::connector(&painter, view.screen(q), buses::INK);
                connection_hint(&painter, view.rect, pos, &h.caption());
            }
            if (self.tool == Tool::Wire || self.tool == Tool::Label && self.power_port.is_some())
                && let Some(p) = self.wire_hotspot(&state, &view, pos)
            {
                let at = view.screen(p);
                for delta in [Vec2::X * 7., Vec2::Y * 7.] {
                    painter.line_segment(
                        [at - delta, at + delta],
                        Stroke::new(
                            2.,
                            if self.harness.is_some() || self.bus.is_some_and(|d| d.harness_entry) {
                                buses::INK
                            } else if self.bus.is_some() {
                                Color32::RED
                            } else {
                                Color32::from_rgb(25, 90, 225)
                            },
                        ),
                    );
                }
            }
            if self.tool == Tool::Wire
                && let Some(last) = self.path.last()
            {
                painter.circle_filled(view.screen(*last), 3., Color32::from_rgb(201, 88, 0));
            }
        }
        if self.tab.is_schematic() && self.simulation_markers(ui, &response, &view, &state) {
            return;
        }
        if self.tab.is_schematic()
            && self.documents.hierarchy.compiled.is_none()
            && let Some(s) = state.schematic.sheets.first()
        {
            self.drawing_overlay(&painter, &view, s);
        }
        if self.inspect_sheet(ui, &response, &view, &state, &sheet_hits) {
            return;
        }
        self.prepare_selection(&painter, &state, &view, &sheet_hits, &response);
        self.cross_overlay(&painter, &state, &view, self.tab, &self.selection);
        if self.caption_inline(ui, &response, &state, &sheet_hits.captions)
            || self.inline_editor(ui, &response, &state, &sheet_hits)
        {
            return;
        }
        self.canvas_prompt(&painter, &state, &view);
        if self.similar.picking {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            if response.secondary_clicked() {
                self.similar.picking = false;
            } else if response.clicked()
                && let Some(pos) = response.interact_pointer_pos()
            {
                if let Some(rev) = self.revision {
                    self.object_list.update(&state, rev, self.tab);
                }
                let items = self.context_candidates(&state, &view, pos);
                match items.as_slice() {
                    [(id, _)] => self.similar_reference(*id),
                    [] => self.status = "Choose a visible selectable reference".into(),
                    _ => self.pcb_ui.picker = Some((pos, items)),
                }
            }
            return;
        }
        if self.tool == Tool::Probe {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            let enter = !ui.ctx().egui_wants_keyboard_input()
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (response.clicked() || enter)
                && let Some(pos) = response
                    .interact_pointer_pos()
                    .or(preview_pointer)
                    .or_else(|| response.hover_pos())
            {
                let jump = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                self.probe_at(&state, &view, pos, jump);
            }
            if response.secondary_clicked() {
                self.tool = Tool::Select;
                self.panes.probe = None;
                self.focused = None;
            }
            return;
        }
        if self.tab == Tab::Pcb
            && self.tool == Tool::Select
            && let Some(pos) = response.hover_pos()
        {
            if !self.dragging
                && let Some(track) = state.pcb.tracks.iter().find(|t| {
                    Some(t.id) == self.selection.single()
                        && !t.locked
                        && self.pick_layer(t.layer)
                        && state.pcb.pattern(t.id).is_none()
                })
            {
                for edge in track.vertices.windows(2) {
                    let a = view.screen(edge[0]);
                    let b = view.screen(edge[1]);
                    if a.distance(b) > 20. {
                        let center = a.lerp(b, 0.5);
                        painter.rect_filled(
                            Rect::from_center_size(center, Vec2::splat(6.)),
                            0.,
                            Color32::YELLOW,
                        );
                        if center.distance(pos) < 4. {
                            connection_hint(&painter, rect, pos, "Drag center to break segment")
                        }
                    }
                }
            }
            let handle = self.route_drag.map(|(handle, _)| handle).or_else(|| {
                route_handle_at(
                    &state,
                    &view,
                    pos,
                    self.pick_layer(Layer::TopCopper),
                    self.pick_layer(Layer::BottomCopper),
                    PcbPick {
                        active: self.layer,
                        filter: self.pcb_ui.filter,
                        protect_locked: self.preferences.routing.protect_locked,
                        selected: self.selection.single(),
                    },
                )
            });
            if let Some(handle) = handle.filter(|h| state.pcb.pattern(h.id()).is_none()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                if self.route_drag.is_none() && !matches!(handle, RouteHandle::Segment(..)) {
                    painter.text(
                        pos + Vec2::new(10., 10.),
                        egui::Align2::LEFT_TOP,
                        handle.name(),
                        egui::FontId::proportional(13.),
                        Color32::WHITE,
                    );
                }
            }
            if !self.dragging
                && !self.pcb_ui.click_to_place
                && let Some(c) = self.component_hits(&state, &view, pos).first()
                && (handle.is_none() || self.selection.single() == Some(c.id))
            {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                response
                    .clone()
                    .on_hover_text(format!("{} · drag to move component", c.designator));
            }
            if let Some(error) = &slide_error {
                self.blocked_feedback(&painter, &state, &view, pos, error, obstruction);
            }
        }
        if let Some(id) = self.selection.single()
            && !(self.tab == Tab::Pcb && state.pcb.tracks.iter().any(|t| t.id == id))
            && !(self.tab.is_schematic()
                && state
                    .schematic
                    .labels
                    .iter()
                    .any(|l| l.id == id && l.power.is_some()))
            && let Some(position) = object_position(&state, self.tab, id)
        {
            painter.circle_stroke(
                view.screen(position),
                16.0,
                Stroke::new(
                    2.0,
                    if self.tab.is_schematic() {
                        Color32::from_rgb(203, 92, 0)
                    } else {
                        Color32::YELLOW
                    },
                ),
            );
        }
        if let Some((pointer, reason)) = route_warning {
            self.blocked_feedback(&painter, &state, &view, pointer, &reason, obstruction);
        }
        if self.tab.is_schematic()
            && self.tool == Tool::Select
            && self.navigation.primary.double
            && response.clicked()
            && let Some(sheet) = state.schematic.sheets.first()
            && let Some(pos) = response.interact_pointer_pos()
            && sheet_page::on_border(&view, sheet, pos)
        {
            self.show_sheet_options();
            return;
        }
        if let Some((tab, p)) = self.jump_marker
            && tab == self.tab
        {
            let at = view.screen(p);
            painter.circle_stroke(at, 9., Stroke::new(1.5, Color32::from_rgb(218, 109, 24)));
        }
        self.check_markers(ui, &response, &view, &painter);
        if matches!(self.tool, Tool::MoveOutline | Tool::MoveBoard) {
            self.move_board_shape(ui, &response, &painter, &view);
            return;
        }
        if self.tool == Tool::RedefineOutline {
            self.redefine_board_shape(ui, &response, &painter, &view);
            return;
        }
        if self.tool == Tool::EditOutline {
            self.edit_board_shape(ui, &response, &painter, &view, &state);
            return;
        }
        if self.tool == Tool::BreakWire {
            self.cutter_canvas(&response, &painter, &state, &view, preview_pointer);
            return;
        }
        if self.tool == Tool::SelectConnection {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            if response.secondary_clicked() {
                self.reset_editor_interaction();
                self.status = "Select Connection canceled".into();
            } else if response.clicked()
                && let Some(p) = response.interact_pointer_pos()
            {
                self.connection_at(&state, &view, p);
            }
            return;
        }
        if matches!(
            self.tool,
            Tool::ConnectedCopper
                | Tool::SelectNet
                | Tool::SelectComponentNets
                | Tool::SelectPhysical
                | Tool::SelectPhysicalLayer
                | Tool::SelectComponentConnections
        ) {
            self.pick_copper_selection(&response, &view, &state);
            return;
        }
        if self.tool == Tool::MeasurePrimitives {
            self.measure_primitives(&response, &painter, &view, &state);
            return;
        }
        if self.tool == Tool::Measure {
            self.measure_canvas(&response, &painter, &view, &state);
            return;
        }
        if matches!(self.tool, Tool::Unroute | Tool::CleanNet) {
            self.net_tool_canvas(&response, &painter, &view, &state);
            return;
        }
        if matches!(self.tool, Tool::UnrouteConnection | Tool::UnrouteComponent) {
            self.unroute_canvas(&response, &painter, &view, &state);
            return;
        }
        if paused || self.command_help || self.via_list || self.size_picker.is_some() {
            return;
        }
        if self.tab == Tab::Pcb
            && self.tool == Tool::Select
            && response.clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            let mut front = route_edit::Front {
                revision: self.revision,
                edges: track_hits(
                    &state,
                    &view,
                    at,
                    self.pick_layer(Layer::TopCopper),
                    self.pick_layer(Layer::BottomCopper),
                    self.layer,
                )
                .into_iter()
                .filter(|(t, _, _)| !(self.preferences.routing.protect_locked && t.locked))
                .map(|(t, index, _)| eda_engine::unwind::Pick {
                    object_id: t.id,
                    segment_index: index,
                })
                .collect(),
            };
            if ui.input(|i| i.modifiers.shift) && self.unwind.revision == self.revision {
                front
                    .edges
                    .retain(|p| !self.selection.contains(p.object_id));
                front.edges.extend(
                    self.unwind
                        .edges
                        .iter()
                        .filter(|p| self.selection.contains(p.object_id))
                        .copied(),
                );
            }
            self.unwind = front;
        }
        if self.tab == Tab::Pcb
            && self.tool == Tool::Select
            && !self.dragging
            && !self.primitive.placing
            && (self.jumper_canvas(&response, &state, &view)
                || self.pickup_canvas(&response, &state, &view))
        {
            return;
        }
        if self.caption_canvas(ui, &response, &view, &sheet_hits.captions)
            || (!self.sch_filter.text.active() || self.tool != Tool::Select)
                && self.label_canvas(ui, &response, &painter, &state, &view, &sheet_hits.labels)
            || self.selection_gesture(ui, &response, &painter, &state, &view, &sheet_hits)
        {
            return;
        }
        if self.tab.is_schematic() && self.tool == Tool::Select && self.sch_filter.text.active() {
            if response.clicked() && !self.keep_blank() {
                self.selection.replace(None);
            }
            return;
        }
        if self.tab.is_schematic()
            && self.tool == Tool::Select
            && !self.dragging
            && self.sch_filter.wires
        {
            self.wire_feedback(&painter, &response, &state, &view);
        }
        let wire_enter = !self.command_help
            && !self.closing()
            && (matches!(self.tool, Tool::Wire | Tool::Component | Tool::Label)
                || self.pcb_ui.click_to_place
                || self.next_drag_mode.is_some())
            && !self.placement_paused
            && self.tab.is_schematic()
            && preview_pointer.is_some()
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    || (self.tool == Tool::Wire
                        && i.consume_key(egui::Modifiers::NONE, egui::Key::Insert))
            });
        let wire_enter = wire_enter
            || self.tab == Tab::Pcb
                && self.tool == Tool::Route
                && preview_pointer.is_some()
                && !ui.ctx().egui_wants_keyboard_input()
                && !egui::Popup::is_any_open(ui.ctx())
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
            || self.tab == Tab::Pcb
                && self.dragging
                && self.route_drag.is_none()
                && !self.placement_paused
                && !ui.ctx().text_edit_focused()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if let Some(pointer) = response
            .interact_pointer_pos()
            .or_else(|| wire_enter.then_some(preview_pointer).flatten())
        {
            let point = if self.tab.is_schematic()
                && matches!(self.tool, Tool::Wire | Tool::Junction | Tool::Label)
            {
                self.wire_hotspot(&state, &view, pointer)
                    .unwrap_or_else(|| view.native(pointer, self.snap_step()))
            } else {
                self.vertex_target(&state, &view, pointer)
            };
            if matches!(self.tab, Tab::Schematic | Tab::Child(_) | Tab::Pcb)
                && self.tool == Tool::Select
                && !self.pcb_ui.click_to_place
                && response.drag_started_by(egui::PointerButton::Primary)
            {
                let origin = ui
                    .input(|input| input.pointer.press_origin())
                    .unwrap_or(pointer);
                let body = if self.tab == Tab::Pcb {
                    self.component_hits(&state, &view, origin)
                        .into_iter()
                        .find(|c| self.admit("Component", self.selection.contains(c.id)))
                } else {
                    None
                };
                let pad_pickup = body
                    .filter(|_| self.smart_component_snap && !self.pcb_ui.pickup.center)
                    .and_then(|part| {
                        let fp = state
                            .footprints
                            .footprints
                            .iter()
                            .find(|f| f.id == part.footprint_id)?;
                        component_pad_pickup(part, fp, &view, origin)
                    });
                if self.tab.is_schematic() {
                    self.wire_vertex_drag = self
                        .selection
                        .single()
                        .filter(|id| self.wire_allowed(*id))
                        .and_then(|id| wire_vertex_at(&state, &view, origin, id));
                    self.wire_segment_drag = if self.wire_vertex_drag.is_none() {
                        self.selection
                            .single()
                            .filter(|id| self.wire_allowed(*id))
                            .filter(|id| eda_engine::bus::find(&state, *id).is_none())
                            .and_then(|id| wire_segment_at(&state, &view, origin, id))
                    } else {
                        None
                    };
                }
                if self.wire_vertex_drag.is_some() || self.wire_segment_drag.is_some() {
                    self.selection.segments.clear();
                    self.dragging = true;
                    self.drag_offset = Point::new(0, 0);
                    if let Some((wire_id, segment_index)) = self.wire_segment_drag
                        && let Some(wire) = state.schematic.wires.iter().find(|w| w.id == wire_id)
                    {
                        let a = wire.vertices[segment_index];
                        let b = wire.vertices[segment_index + 1];
                        let pointer = view.native(origin, self.grid);
                        self.drag_offset = if a.x == b.x {
                            Point::new(a.x - pointer.x, 0)
                        } else {
                            Point::new(0, a.y - pointer.y)
                        };
                    }
                } else if let Some(c) = body.filter(|c| {
                    Some(c.id) == self.selection.single()
                        || pad_pickup.is_some_and(|(_, distance)| distance < 12.0)
                }) {
                    self.selection.replace(Some(c.id));
                } else if self.tab == Tab::Pcb
                    && let Some(handle) = route_handle_at(
                        &state,
                        &view,
                        origin,
                        self.pick_layer(Layer::TopCopper),
                        self.pick_layer(Layer::BottomCopper),
                        PcbPick {
                            active: self.layer,
                            filter: self.drag_filter(&state),
                            protect_locked: self.preferences.routing.protect_locked,
                            selected: self.selection.single(),
                        },
                    )
                {
                    if !self.allows(handle.id()) || !self.admit_id(&state, handle.id(), true) {
                        return;
                    }
                    self.middle = if let RouteHandle::Segment(id, index, ..) = handle
                        && self.selection.single() == Some(id)
                        && let Some(edge) = state
                            .pcb
                            .tracks
                            .iter()
                            .find(|t| t.id == id)
                            .and_then(|t| t.vertices.windows(2).nth(index))
                    {
                        view.screen(edge[0])
                            .lerp(view.screen(edge[1]), 0.5)
                            .distance(origin)
                            < 4.
                    } else {
                        false
                    };
                    self.selection.replace(Some(handle.id()));
                    if self.confirm_locked_drag(&state, handle.id()) {
                        return;
                    }
                    self.dragging = true;
                    self.last_legal_slide = None;
                    self.drag_free =
                        self.preferences.routing.move_free ^ ui.input(|i| i.modifiers.ctrl);
                    self.vertex_action = 0;
                    self.route_drag = Some((handle, view.native(origin, self.grid)));
                    self.drag_offset = Point::default();
                    self.status = format!(
                        "Dragging {} · release to place · Esc to cancel",
                        handle.name()
                    );
                } else {
                    let hit = if self.tab.is_schematic() && self.sch_filter.components {
                        schematic_component_at(&state, &view, origin, 8.)
                            .filter(|id| self.allows(*id) && self.admit_id(&state, *id, true))
                    } else {
                        body.map(|c| c.id)
                    };
                    if hit.is_none() {
                        return;
                    }
                    self.selection.replace(hit);
                }
                let component = match self.tab {
                    Tab::Schematic | Tab::Child(_) => state
                        .schematic
                        .components
                        .iter()
                        .find(|item| Some(item.id) == self.selection.single())
                        .map(|item| (item.position, item.rotation.into())),
                    Tab::Pcb => state
                        .pcb
                        .components
                        .iter()
                        .find(|item| Some(item.id) == self.selection.single())
                        .map(|item| (item.position, item.rotation)),
                    Tab::Symbols
                    | Tab::Footprints
                    | Tab::Stackup
                    | Tab::Bom
                    | Tab::OutputJob(_)
                    | Tab::Drawing(_) => None,
                };
                if let Some((position, rotation)) = component {
                    if self.tab.is_schematic() {
                        self.preview_rotation = rotation.degrees() as u16;
                    } else {
                        self.pcb_ui.pickup.rotation = rotation;
                    }
                    self.alternate_bend = false;
                    if self.tab.is_schematic() {
                        self.preview_mirrored = state
                            .schematic
                            .components
                            .iter()
                            .find(|c| Some(c.id) == self.selection.single())
                            .is_some_and(|c| c.mirrored);
                        self.drag_axis = None;
                        self.drag_keep_connections = self.next_drag_mode.take().unwrap_or(
                            self.preferences.always_drag ^ ui.input(|i| i.modifiers.ctrl),
                        );
                        self.status = if self.drag_keep_connections {
                            "Drag · attached wires follow"
                        } else {
                            "Move · wires stay in place"
                        }
                        .into();
                    }
                    let pointer = if self.tab.is_schematic() {
                        view.native(
                            origin,
                            if ui.input(|i| i.modifiers.ctrl) {
                                0.
                            } else {
                                self.snap_step()
                            },
                        )
                    } else {
                        view.native(origin, self.grid)
                    };
                    if self.tab == Tab::Pcb {
                        self.preview_mirrored = body.is_some_and(|c| c.bottom);
                        let pick = &mut self.pcb_ui.pickup;
                        pick.connected = self.connected_tracks && !state.pcb.tracks.is_empty();

                        self.status = if pick.connected {
                            "Dragging component with connected tracks · Esc cancels"
                        } else {
                            "Moving component · routed copper stays in place"
                        }
                        .into();
                    }
                    self.drag_offset = if self.tab == Tab::Pcb {
                        if let Some(c) = body
                            && board_move::locked(&state, c.id)
                        {
                            self.status = "Unlock the component before moving".into();
                            return;
                        }
                        self.pcb_ui.pickup.local = pad_pickup.map(|v| v.0).unwrap_or_default();
                        rotation.rotate(self.pcb_ui.pickup.local, self.preview_mirrored)
                    } else {
                        if self.preferences.center_pickup {
                            Point::default()
                        } else {
                            Point::new(position.x - pointer.x, position.y - pointer.y)
                        }
                    };
                    self.dragging = true;
                }
            }
            if self.tab.is_schematic()
                && (response.clicked() || wire_enter)
                && let Some(keep) = self.next_drag_mode
            {
                if let Some(id) = schematic_component_at(&state, &view, pointer, 8.)
                    .filter(|id| self.sch_filter.components && self.allows(*id))
                    && let Some(c) = state.schematic.components.iter().find(|c| c.id == id)
                {
                    self.next_drag_mode = None;
                    self.repeat_move = true;
                    self.selection.replace(Some(id));
                    self.drag_offset = if self.preferences.center_pickup {
                        Point::default()
                    } else {
                        Point::new(c.position.x - point.x, c.position.y - point.y)
                    };
                    self.preview_rotation = c.rotation;
                    self.preview_mirrored = c.mirrored;
                    self.drag_keep_connections = keep;
                    self.drag_axis = None;
                    self.alternate_bend = false;
                    self.dragging = true;
                    self.pcb_ui.click_to_place = true;
                    self.status =
                        "Click to place · Space rotates · X/Y mirror · Esc cancels".into();
                }
                return;
            }
            if (response.clicked() || wire_enter) && !self.pcb_ui.click_to_place {
                match (self.tab, self.tool) {
                    (Tab::Schematic | Tab::Child(_), Tool::Component) => {
                        self.place_component_at(&state, point);
                    }
                    (Tab::Schematic | Tab::Child(_), Tool::Label) => {
                        if !self.placement_paused
                            && eda_model::schematic::valid_signal(
                                &self.label,
                                state.manifest.exact_names(),
                            )
                            && let Some(sheet) = state.schematic.sheets.first()
                        {
                            if let Some(port) = self.power_port.clone() {
                                let mut point = point;
                                if let Some((origin, axis)) = &mut self.power_axis
                                    && ui.input(|i| i.modifiers.alt)
                                {
                                    net_labels::lock_axis(&mut point, *origin, axis);
                                }
                                if self.execute_result(Command::PlacePowerPort {
                                    mirrored: port.mirrored,
                                    hide_name: port.hide_name,
                                    sheet_id: sheet.id,
                                    position: coordinate(point),
                                    style: port.style,
                                    rotation: port.rotation,
                                    name: Some(self.label.clone()),
                                }) && !self.preferences.wiring.permanent
                                    && port.style != eda_model::schematic::PowerStyle::Flag
                                {
                                    let mut settings = self.preferences.wiring.clone();
                                    settings.power_default = Some((self.label.clone(), port));
                                    self.save_wiring(settings);
                                }
                            } else {
                                if self.execute_result(Command::PlaceStyledLabel {
                                    sheet_id: sheet.id,
                                    position: coordinate(point),
                                    name: self.label.clone(),
                                    style: self.label_style,
                                }) {
                                    net_labels::increment(
                                        &mut self.label,
                                        self.preferences.wiring.increment,
                                    );
                                }
                            }
                        }
                    }
                    (Tab::Schematic | Tab::Child(_), Tool::Wire) => {
                        if let Some(d) = self.bus.filter(|d| d.entry) {
                            if d.harness_entry
                                && eda_engine::bus::harness_at(
                                    &state.schematic,
                                    state.schematic.sheets[0].id,
                                    point,
                                )
                                .is_none()
                            {
                                self.status =
                                    "Harness Entry · choose a declared signal harness".into();
                                return;
                            }
                            if let Some(sheet) = state.schematic.sheets.first()
                                && self.execute_result(d.command(
                                    sheet.id,
                                    &[point, d.end(point, self.grid)],
                                    false,
                                ))
                            {
                                self.remember_bus();
                            }
                            return;
                        }
                        let finish = !self.path.is_empty()
                            && self.path.last() != Some(&point)
                            && self.wire_hotspot(&state, &view, pointer).is_some();
                        let Some(leg) = self.planned_wire(&state, point, finish) else {
                            self.status = "Auto Wire blocked · choose another waypoint".into();
                            return;
                        };
                        let anchored = self.path.len();
                        self.path.extend(leg);
                        if finish {
                            self.commit_path();
                            if self.preferences.wiring.automatic_entries && self.bus.is_none() {
                                self.path.truncate(anchored);
                            }
                        }
                    }
                    (Tab::Schematic | Tab::Child(_), Tool::Junction) => {
                        if let Some(sheet) = state.schematic.sheets.first() {
                            self.execute(Command::PlaceJunction {
                                sheet_id: sheet.id,
                                position: coordinate(point),
                            });
                        }
                    }
                    (Tab::Pcb, Tool::Route) => {
                        if !self.path.is_empty() && ui.input(|i| i.modifiers.ctrl) {
                            self.complete_connection(point);
                            return;
                        }
                        if let Some(error) = &route_blocked {
                            self.status = error.clone();
                            return;
                        }
                        if self.path.is_empty() {
                            if let Some(target) = copper_target {
                                if self.route_overlap(&state, &view, pointer, target) {
                                    self.status =
                                        "Several nets under cursor · choose an unambiguous start"
                                            .into()
                                } else {
                                    self.start_route_at(target)
                                }
                            } else {
                                self.net = None;
                                self.selection.replace(None);
                                self.path.push(view.native(pointer, self.snap_step()));
                                self.gesture.revision = self.revision;
                                self.set_width_mode(self.width_mode);
                                self.status = "No Net · single-layer copper".into()
                            }
                        } else if copper_target.is_some_and(|t| Some(t.net) != self.net) {
                            self.status = "Copper belongs to a different net".into()
                        } else {
                            self.place_run(
                                &live,
                                self.preferences.routing.terminate
                                    && copper_target.is_some()
                                    && self.gesture.transition.is_none(),
                            );
                        }
                    }
                    (Tab::Schematic | Tab::Child(_), Tool::Select) => {
                        if self.pin_pick(&state, &view, pointer, self.navigation.primary.shift) {
                            return;
                        }
                        let hit = self
                            .sch_filter
                            .components
                            .then(|| schematic_component_at(&state, &view, pointer, 8.))
                            .flatten()
                            .or_else(|| {
                                self.sch_filter
                                    .junctions
                                    .then(|| {
                                        state
                                            .schematic
                                            .junctions
                                            .iter()
                                            .find(|j| {
                                                view.screen(j.position).distance(pointer) <= 4.
                                            })
                                            .map(|j| j.id)
                                    })
                                    .flatten()
                            })
                            .or_else(|| {
                                (self.sch_filter.labels || self.sch_filter.power)
                                    .then(|| {
                                        sheet_hits
                                            .labels
                                            .iter()
                                            .find(|(id, r)| {
                                                r.contains(pointer)
                                                    && self.label_allowed(&state, *id)
                                            })
                                            .map(|(id, _)| *id)
                                    })
                                    .flatten()
                            })
                            .or_else(|| {
                                self.sch_filter
                                    .wires
                                    .then(|| {
                                        wire_at(&state, &view, pointer)
                                            .filter(|id| self.wire_allowed(*id))
                                    })
                                    .flatten()
                            });
                        let shift = self.navigation.primary.shift;
                        let mut candidates = self.primary_candidates(&state, &view, pointer);
                        let hit = hit
                            .filter(|id| self.allows(*id) && self.admit_id(&state, *id, false))
                            .or_else(|| candidates.first().map(|r| r.0));
                        if hit.is_none() {
                            if self.navigation.primary.blocked.get()
                                && self.selection.single().is_some_and(|id| {
                                    self.context_candidates(&state, &view, pointer)
                                        .iter()
                                        .any(|r| r.0 == id)
                                })
                            {
                                self.selection.replace(None);
                            }
                            if self.keep_blank() || shift {
                                return;
                            }
                        }
                        if candidates.len() > 1
                            && !self.navigation.primary.double
                            && !hit.is_some_and(|id| {
                                self.selection.contains(id)
                                    && vertices::span_at(&state, &view, pointer, id).is_some()
                            })
                        {
                            if let Some(rev) = self.revision {
                                self.object_list.update(&state, rev, self.tab);
                                candidates = self.primary_candidates(&state, &view, pointer);
                            }
                            self.pcb_ui.picker_toggle = shift;
                            self.pcb_ui.picker = Some((pointer, candidates));
                            return;
                        }
                        if self.navigation.primary.double {
                            self.selection.replace(hit);
                        } else if let Some(id) = hit
                            && self.selection.contains(id)
                            // Shift toggles owners until a plain click enters span editing.
                            && (!shift || !self.selection.segments.is_empty())
                            && let Some(span) = vertices::span_at(&state, &view, pointer, id)
                        {
                            if !shift {
                                self.selection.replace(Some(id));
                            }
                            if let Some(i) = self.selection.segments.iter().position(|s| *s == span)
                            {
                                self.selection.segments.remove(i);
                            } else {
                                self.selection.segments.push(span);
                            }
                            self.status = format!(
                                "{} wire segment(s) · Delete removes highlighted spans · Esc clears",
                                self.selection.segments.len()
                            );
                        } else {
                            self.selection.canvas_pick(hit, shift);
                            let ids = &self.selection.ids;
                            self.selection.segments.retain(|s| ids.contains(&s.wire));
                        }
                        self.documents.cross.deliberate = hit.is_some_and(|id| {
                            self.selection.contains(id)
                                && state.schematic.components.iter().any(|c| c.id == id)
                        });
                        if hit.is_some()
                            && (self.navigation.primary.double || self.selection.single() == hit)
                        {
                            self.reveal(PanelTab::Properties);
                        }
                    }
                    (Tab::Pcb, Tool::Select) => {
                        let mut candidates = self.pick_candidates(&state, &view, pointer);
                        let selected_hit = self
                            .selection
                            .single()
                            .is_some_and(|id| candidates.iter().any(|r| r.0 == id));
                        candidates.retain(|r| self.admit_id(&state, r.0, false));
                        if (self.navigation.primary.double || candidates.is_empty())
                            && self.layer_shown(self.layer)
                            && let Some(net) = eda_engine::pours::plane_at(
                                &state,
                                self.layer,
                                view.native(pointer, 0.),
                            )
                            && self.admit("Split Plane", false)
                            && let Some(revision) = self.revision
                        {
                            self.pcb_ui.picker = None;
                            self.selection.replace(Some(eda_engine::pours::plane_id(
                                state.pcb.board.id,
                                self.layer.bit(),
                            )));
                            self.status =
                                "Parent plane selected · Double-click to assign net".into();
                            if self.navigation.primary.double {
                                self.pcb_ui.plane = Some((self.layer, net, revision));
                            }
                            return;
                        }
                        if candidates.is_empty() {
                            if selected_hit {
                                self.selection.replace(None);
                            }
                            if self.keep_blank() || self.navigation.primary.shift {
                                return;
                            }
                        }
                        if !candidates.is_empty() {
                            self.fixed = Default::default();
                            self.primitive = Default::default();
                            self.graphics = Default::default();
                        }
                        let first = candidates.first().map(|r| r.0);
                        self.choose_object(&state, &view, pointer, false, candidates);
                        if self.navigation.primary.double {
                            if self.pcb_ui.picker.is_none()
                                && self.selected_patterns(&state).is_none()
                            {
                                self.selection.replace(first);
                            }
                            self.reveal(PanelTab::Properties);
                        }
                    }
                    _ => {}
                }
            }
            if self.tool == Tool::Select
                && self.dragging
                && (wire_enter
                    || (!self.pcb_ui.click_to_place
                        && response.drag_stopped_by(egui::PointerButton::Primary))
                    || (self.pcb_ui.click_to_place && (response.clicked() || wire_enter)))
            {
                if self.pcb_ui.pickup.sequence.is_some() {
                    let dest = assisted.unwrap_or_else(|| {
                        self.drag_position(point, ui.input(|i| i.modifiers.alt))
                    });
                    self.place_sequence(dest);
                    return;
                }
                // The subsequent snapshot refresh is our own commit, not an interrupted drag.
                self.dragging = false;
                let position = assisted
                    .unwrap_or_else(|| self.drag_position(point, ui.input(|i| i.modifiers.alt)));
                if self.tab.is_schematic() {
                    if let Some((wire_id, vertex)) = self.wire_vertex_drag {
                        if let Some(b) = self
                            .state
                            .as_ref()
                            .and_then(|s| eda_engine::bus::find(s, wire_id))
                        {
                            let mut points = b.vertices.clone();
                            points[vertex] = position;
                            self.execute(vertices::replace(
                                Some(b),
                                wire_id,
                                points.into_iter().map(coordinate).collect(),
                            ));
                        } else if let Some(wire) = self
                            .state
                            .as_ref()
                            .expect("open schematic state")
                            .schematic
                            .wires
                            .iter()
                            .find(|wire| wire.id == wire_id)
                        {
                            match eda_engine::commands::orthogonal_wire_vertex_path(
                                &wire.vertices,
                                vertex,
                                position,
                            ) {
                                Ok(path) => self.execute(Command::SetWireVertices {
                                    wire_id,
                                    vertices: path.into_iter().map(coordinate).collect(),
                                }),
                                Err(error) => self.status = format!("Wire drag rejected: {error}"),
                            }
                        }
                    } else if let Some((wire_id, segment_index)) = self.wire_segment_drag {
                        let mut candidate = self.state.clone().expect("open schematic state");
                        match eda_engine::commands::move_schematic_wire_segment(
                            &mut candidate,
                            wire_id,
                            segment_index,
                            position,
                        ) {
                            Ok(()) => self.execute(Command::MoveSchematicWireSegment {
                                wire_id,
                                segment_index,
                                target: coordinate(position),
                            }),
                            Err(error) => self.status = format!("Wire drag rejected: {error}"),
                        }
                    } else if let Some(component_id) = self.selection.single() {
                        let mut candidate = self.state.clone().expect("open schematic state");
                        match eda_engine::commands::transform_component_with_options(
                            &mut candidate,
                            component_id,
                            position,
                            self.preview_rotation,
                            self.preview_mirrored,
                            self.schematic_wiring(),
                            eda_engine::commands::DragOptions {
                                snap_grid_native: Some(grid_native_step(self.grid)),
                                optimize_wires: self.preferences.optimize_wires,
                            },
                        ) {
                            Ok(_) => self.execute(Command::TransformSchematicComponent {
                                mirrored: self.preview_mirrored,
                                wiring: self.schematic_wiring(),
                                component_id,
                                position: coordinate(position),
                                rotation: self.preview_rotation,
                                snap_grid_native: grid_native_step(self.grid),
                            }),
                            Err(error) => self.status = format!("Drag rejected: {error}"),
                        }
                    }
                } else if let Some((handle, origin)) = self.route_drag.take() {
                    if let Some(reason) = slide_error {
                        if self.slide_mode.pushes()
                            && let Some(last) = self.last_legal_slide
                            && last != origin
                            && self.execute_result(handle.command(
                                origin,
                                last,
                                self.slide_mode,
                                self.zero_miter,
                                self.push_vias,
                                self.drag_options(),
                            ))
                        {
                            self.status = format!("Placed at last clear position · {reason}");
                        } else {
                            self.status = reason;
                        }
                    } else if self.execute_result(handle.command(
                        origin,
                        point,
                        self.slide_mode,
                        self.zero_miter,
                        self.push_vias,
                        self.drag_options(),
                    )) {
                        self.status = format!("{} placed", handle.name());
                    }
                } else if self.pcb_ui.pickup.connected
                    && let Some(component_id) = self.selection.single()
                {
                    if let Some(error) = slide_error {
                        self.status = error;
                    } else if self.execute_result(Command::DragPcbComponent {
                        component_id,
                        position: coordinate(position),
                    }) {
                        self.status = "Component placed with connected tracks".into();
                    }
                } else if let Some(reason) = slide_error {
                    self.status = reason;
                } else if self.pcb_ui.pickup.collision != 0
                    && let Some(id) = self.selection.single()
                {
                    self.execute(Command::BoardTools {
                        spec: self.assist_action(id, position),
                    });
                } else if let Some(component) = state
                    .pcb
                    .components
                    .iter()
                    .find(|component| Some(component.id) == self.selection.single())
                    && self.execute_result(Command::MovePcbComponent {
                        component_id: component.id,
                        position: coordinate(position),
                        rotation: self.pcb_ui.pickup.rotation,
                        bottom: self.preview_mirrored,
                    })
                {
                    self.status = format!("Placed {}", component.designator);
                }
                if self.tab.is_schematic() && std::mem::take(&mut self.repeat_move) {
                    self.next_drag_mode = Some(self.drag_keep_connections);
                }
                self.pcb_ui.pickup.anchor = None;
                self.pcb_ui.click_to_place = false;
                self.wire_vertex_drag = None;
                self.wire_segment_drag = None;
                self.route_drag = None;
            }
            if response.clicked_by(egui::PointerButton::Secondary) {
                if self.finish_connection_stage() {
                    return;
                }
                if self.tool != Tool::Select {
                    self.reset_mode_choice();
                    self.end_tool_prompt();
                    self.tool = Tool::Select;
                    self.placement_paused = false;
                    self.clear_draft();
                }
            }
        }
    }

    fn open_feedback(&mut self, message: String) {
        self.open_notice = Some(message);
    }

    fn create_project_files(&mut self, reviewed: ProjectRevision) {
        // A client may have edited the old project since close review.
        let Some(revision) = self.document_status() else {
            return;
        };
        if reviewed != revision || self.revision != Some(revision) {
            self.new_project.error =
                "Current project changed. Review changes and try again.".into();
            self.new_project_open = true;
            self.refresh();
            return;
        }
        match self.new_project.create(&self.preferences.new_sheet) {
            Ok(path) => {
                // Loading takes over the window. Keep this form for recovery
                // until startup confirms the switch.
                self.new_project_open = true;
                self.open_requested = Some(path);
            }
            Err(error) => {
                self.new_project.error = format!("{error:#}");
                self.new_project_open = true;
            }
        }
    }

    fn new_project_dialog(&mut self, ui: &mut egui::Ui) {
        if !self.new_project_open {
            return;
        }
        if self
            .new_project
            .dialog(ui.ctx(), &mut self.new_project_open)
            && let Some(rev) = self.revision
        {
            self.create_project_files(rev);
        }
    }
}

impl DesktopApp {
    fn cycle_conflict_mode(&mut self) {
        let modes = ConflictMode::choices();
        let index = modes
            .iter()
            .position(|&m| m == self.conflict_mode())
            .unwrap_or(0);
        if let Some(mode) = (1..=modes.len())
            .map(|n| modes[(index + n) % modes.len()])
            .find(|m| self.preferences.routing.enabled[*m as usize])
        {
            self.set_conflict_mode(mode);
        }
        self.last_legal_slide = None;
        self.status = self.conflict_mode().label().into();
    }
    fn cycle_corner_style(&mut self) {
        let styles = CornerStyle::ROUTING;
        let i = styles
            .iter()
            .position(|style| *style == self.corner_style)
            .unwrap_or_default();
        self.corner_style = styles[(i + 1) % styles.len()];
        self.status = self.corner_style.label().into();
    }
    fn retract_route_point(&mut self) {
        if self.tool == Tool::Route {
            self.retract_run()
        } else {
            self.path.pop();
            if self.path.is_empty() {
                self.route_line = None;
                self.picked_width = false;
            }
        }
    }
    fn pause_properties(&mut self) {
        self.placement_paused = true;
        self.focus_designator = self.tool == Tool::Component;
        self.focus_label_name = self.tool == Tool::Label;
        if self.dragging {
            self.pcb_ui.click_to_place = true;
        }
        self.reveal(PanelTab::Properties);
        self.status = "Paused · edit Properties, then resume".into();
    }

    fn can_resume(&self) -> bool {
        (self.tool != Tool::Label
            || (eda_model::schematic::valid_signal(
                &self.label,
                self.state
                    .as_ref()
                    .is_some_and(|s| s.manifest.exact_names()),
            ) && (self.power_port.is_none()
                || net_labels::valid_name(
                    &self.label,
                    self.state
                        .as_ref()
                        .is_some_and(|s| s.manifest.exact_names()),
                ))))
            && (self.tool != Tool::Component
                || (!self.designator.trim().is_empty()
                    && !self.designator.contains(char::is_control)))
    }

    fn resume_interaction(&mut self) {
        if !self.can_resume() {
            self.status = "Enter a valid name before resuming placement".into();
            return;
        }
        self.placement_paused = false;
        self.status = if self.dragging {
            "Click to place · Esc cancels"
        } else {
            "Resumed"
        }
        .into();
    }

    // Esc, right-click and the Active Bar act on the current stage first.
    fn finish_connection_stage(&mut self) -> bool {
        if self.path.is_empty() || !matches!(self.tool, Tool::Wire | Tool::Route) {
            return false;
        }
        if self.tool == Tool::Wire {
            self.commit_path();
        } else {
            self.save_sources();
            self.clear_draft();
            self.status = "Placed copper kept · choose another start point".into();
        }
        true
    }

    fn sync_connected_drag(&mut self, rotation: eda_model::Angle, bottom: bool) {
        if self.pcb_ui.pickup.connected {
            self.preview_mirrored = bottom;
            self.pcb_ui.pickup.draft = None;
            self.set_move_rotation(rotation);
        }
    }

    fn set_move_rotation(&mut self, rotation: eda_model::Angle) {
        self.drag_offset = rotation.rotate(self.pcb_ui.pickup.local, self.preview_mirrored);
        self.pcb_ui.pickup.rotation = rotation;
    }

    fn editor_keys(&mut self, ui: &mut egui::Ui) {
        if self.offline.batch.is_some() {
            return;
        }
        if self.body_keys(ui) {
            return;
        }
        if self.inline_label.is_some() {
            return;
        }
        if self.pcb_ui.picker.is_some() {
            if free::exact_key(ui, egui::Key::Escape, |m| m.is_none()) {
                self.pcb_ui.picker = None;
                self.status = "Selection canceled".into();
            }
            return;
        }
        if self.cancel_inspection(ui) {
            return;
        }
        if self.selection.rectangle.is_some() {
            if !ui.ctx().text_edit_focused() {
                self.page_zoom_keys(ui);
            }
            return;
        }
        if self.interrupt_primary(ui) {
            return;
        }
        if self.jumper_keys(ui) {
            return;
        }
        if self.label_drag.is_some() {
            if ui.input(|i| {
                i.key_pressed(egui::Key::Escape) || i.pointer.secondary_pressed() || !i.focused
            }) {
                self.label_drag = None;
                self.selection.origin = None;
                self.status = "Net label move canceled".into();
            } else if let Some(d) = &mut self.label_drag {
                net_labels::orientation_keys(ui, &mut d.style);
            }
            return;
        }
        if self.tab.is_schematic() && self.simulation.drive_keys(ui) {
            return;
        }
        if self.measurement.result.is_some() {
            return;
        }
        if self.links.is_some() || self.eco.is_some() {
            return;
        }
        if self.manual_swap.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.secondary_pressed()) {
                self.manual_swap = None;
                self.status = "Part swapping canceled".into();
            }
            return;
        }
        self.refresh_selection();
        if self.tab == Tab::Stackup {
            return self.stack_keys(ui);
        }
        if self.pcb_ui.plane.is_some() {
            return;
        }
        if self.pcb_ui.layer_list {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.pcb_ui.layer_list = false
            }
            return;
        }
        if self.size_picker.is_some()
            || self.via_list
            || self.copper_edit.is_some()
            || self.preflight.is_some()
            || self.speed.is_some()
            || self.tuning.active()
            || self.signal_edit.is_some()
            || self.layout_tools.is_some()
            || self.room_pick.is_some()
            || self.bom_creation.is_some()
            || self.bom.is_some()
            || self.library_updates.is_some()
            || self.footprint_manager.is_some()
            || self.footprint_batch.is_some()
            || self.package_wizard.is_some()
            || self.route_edit.is_some()
            || self.edit_loops.is_some()
            || self.unlock_copper.is_some()
            || self.room_boundary.is_some()
            || self.unroute_pending.is_some()
            || self.net_name_query.is_some()
        {
            return;
        }
        if self.tab == Tab::Bom {
            if !ui.ctx().egui_wants_keyboard_input() {
                for (key, redo) in [(egui::Key::Z, false), (egui::Key::Y, true)] {
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                        self.change_history(redo);
                    }
                }
            }
            return;
        }
        if self.batch.is_some() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.batch = None
            }
            return;
        }
        if self.from_to.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.from_to = None;
            }
            return;
        }
        if self.memory_keys(ui) {
            return;
        }
        if self.tab.is_schematic() && !self.block_editor.busy() && self.sheet_paste_keys(ui) {
            return;
        }
        if self.tab.is_schematic() && !self.block_editor.busy() && self.decoration_keys(ui) {
            return;
        }
        if self.guided_keys(ui) {
            return;
        }
        if self.tab.is_schematic()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::E))
        {
            self.toggle_electrical();
            self.status = if self.preferences.wiring.electrical {
                "Electrical snap enabled"
            } else {
                "Electrical snap disabled"
            }
            .into();
            return;
        }
        if self.tool == Tool::Wire && !ui.ctx().egui_wants_keyboard_input() && self.entry_keys(ui) {
            return;
        }
        if self.tab == Tab::Pcb && self.pattern_keys(ui) {
            return;
        }
        if self.unwind_keys(ui) {
            return;
        }
        if self.polygon_delete(ui) {
            return;
        }
        if self.tab == Tab::Pcb
            && !self.mechanical.active
            && !self.dragging
            && !ui.ctx().text_edit_focused()
            && !egui::Popup::is_any_open(ui.ctx())
            && self.keypad_layer(ui)
        {
            return;
        }
        if self.primitive_keys(ui) || self.fixed_keys(ui) {
            return;
        }
        if self.wire_edit_keys(ui) {
            return;
        }
        if !self.block_editor.busy() && self.port_keys(ui) {
            return;
        }
        if !self.polygon_active() && self.mechanical_keys(ui) {
            return;
        }
        if self.graphic_keys(ui) {
            return;
        }
        if self.drc_dialog || self.net_status_open {
            return;
        }
        let menu = egui::Id::unique("schematic options menu");
        if !self.command_help
            && self.tab.is_schematic()
            && self.tool == Tool::Select
            && !self.dragging
            && !self.jump.open
            && !self.zoom_open
            && self.similar.seed.is_none()
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::O))
        {
            let position = ui
                .ctx()
                .pointer_latest_pos()
                .unwrap_or(ui.ctx().content_rect().center());
            ui.ctx().data_mut(|d| d.insert_temp(menu, position));
            egui::Popup::open_id(ui.ctx(), menu);
        }
        if egui::Popup::is_id_open(ui.ctx(), menu) {
            egui::Popup::new(
                menu,
                ui.ctx().clone(),
                ui.ctx()
                    .data(|d| d.get_temp::<Pos2>(menu))
                    .unwrap_or(ui.ctx().content_rect().center()),
                ui.layer_id(),
            )
            .open_memory(None)
            .show(|ui| {
                if ui.button("Preferences…").clicked() {
                    self.open_preferences();
                    ui.close();
                }
                if ui.button("Project Options…").clicked() {
                    self.show_project_options = true;
                    ui.close();
                }
            });
            return;
        }
        let area = egui::Id::unique("area_selection");
        if self.tab.is_design()
            && self.tool == Tool::Select
            && !self.dragging
            && !self.command_help
            && !self.jump.open
            && !self.zoom_open
            && !self.block_editor.busy()
            && self.similar.seed.is_none()
            && (!ui.ctx().egui_wants_keyboard_input()
                || self.sch_nets.keyboard_focus(ui) && ui.input(|i| i.key_pressed(egui::Key::X)))
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
        {
            for (key, select) in [(egui::Key::S, true), (egui::Key::X, false)] {
                if free::exact_key(ui, key, |m| m.is_none()) {
                    self.selection.menu = Some((
                        select,
                        ui.ctx()
                            .pointer_latest_pos()
                            .unwrap_or(ui.ctx().content_rect().center()),
                    ));
                    egui::Popup::open_id(ui.ctx(), area);
                    break;
                }
            }
        }
        if let Some((select, pos)) = self.selection.menu
            && egui::Popup::is_id_open(ui.ctx(), area)
        {
            egui::Popup::new(area, ui.ctx().clone(), pos, ui.layer_id())
                .open_memory(None)
                .show(|ui| {
                    ui.strong(if select { "Select" } else { "Deselect" });
                    self.selection_choices(ui, select);
                });
            return;
        }
        if self.tab.is_design() && (self.shortcut_popup(ui) || self.navigation_keys_active(ui)) {
            return;
        }
        if self.tab.is_design()
            && !ui.ctx().text_edit_focused()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F1))
        {
            self.command_help = !self.command_help;
            if self.command_help && self.tab == Tab::Pcb && self.dragging {
                self.pcb_ui.click_to_place = true;
            }
            return;
        }
        if self.command_help {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.command_help = false;
            }
            return;
        }
        if self.tab.is_design()
            && !self.jump.open
            && !self.zoom_open
            && self.similar.seed.is_none()
            && !ui.ctx().text_edit_focused()
            && !self.free.docks.has_keyboard_focus()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
        {
            self.page_zoom_keys(ui);
        }
        if self.polygon_active() {
            return;
        }
        if self.placement_paused {
            if !egui::Popup::is_any_open(ui.ctx())
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                if self.tab == Tab::Pcb && self.dragging {
                    self.reset_editor_interaction();
                    self.status = "Move canceled".into();
                } else if self.can_resume() && self.tool != Tool::Component {
                    self.resume_interaction();
                } else {
                    self.bar_tool(Tool::Select);
                    self.status = "Placement canceled".into();
                }
                ui.memory_mut(|m| m.stop_text_input());
            }
            return;
        }
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            if self.tab == Tab::Pcb && self.pcb_ui.layer_list {
                self.pcb_ui.layer_list = false;
                ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                return;
            }
            // The directive canvas closes an unfinished polygon on the first
            // Escape and clears the entire placement on the next.
            if matches!(self.tool, Tool::ParameterSet | Tool::Blanket) {
                return;
            }
            if self.physical_ui.picking.take().is_some() {
                self.status = "Rule inspection canceled".into();
                return;
            }
            self.release_trace(false);
            if self.simulation.is_placing() {
                self.simulation.cancel_probe();
                self.status = "Probe placement canceled".into();
                return;
            }
            if self.selection.rectangle.take().is_some() {
                self.status = "Area selection canceled".into();
            }
            self.panes.probe = None;
            self.focused = None;
            self.similar.picking = false;
            if !ui.ctx().text_edit_focused() && self.finish_connection_stage() {
                return;
            }
            if self.tool == Tool::RedefineOutline {
                if self.pcb_ui.outline.modify {
                    self.reset_editor_interaction();
                } else {
                    self.finish_outline();
                }
                return;
            }
            self.next_drag_mode = None;
            self.repeat_move = false;
            if self.block_editor.busy() || self.tool == Tool::SelectConnection {
                self.status = "Selection operation canceled".into();
            }
            self.block_editor.cancel();
            self.board_edge = None;
            if self.caption_drag.take().is_none() {
                self.clear_caption_edit();
                if self.tab.is_schematic()
                    && self.tool == Tool::Select
                    && self.selection.origin.is_none()
                {
                    self.sch_filter.text = Default::default();
                }
            }
            self.selection.origin = None;
            self.label_drag = None;
            self.jump_marker = None;
            self.diagnostics.marker = None;
            self.pcb_ui.clear_gesture(&mut self.status);
            self.clear_draft();
            self.dragging = false;
            self.wire_vertex_drag = None;
            self.wire_segment_drag = None;
            self.route_drag = None;
            self.reset_mode_choice();
            self.end_tool_prompt();
            self.tool = Tool::Select;
            self.placement_paused = false;
        }
        if self.jump.open || self.zoom_open || self.similar.seed.is_some() {
            return;
        }
        if self.general_keys(ui) {
            return;
        }
        let editor_shortcuts = !ui.ctx().egui_wants_keyboard_input() && self.tab.is_design();
        if editor_shortcuts
            && self.tab == Tab::Pcb
            && matches!(self.tool, Tool::Measure | Tool::MeasurePrimitives)
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::C))
        {
            self.clear_filter();
            self.primitive_pair.clear();
            return;
        }
        if editor_shortcuts
            && self.tab.is_schematic()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input(|i| !i.modifiers.ctrl && i.key_pressed(egui::Key::G))
        {
            self.grid = self
                .preferences
                .wiring
                .cycle(self.grid, ui.input(|i| i.modifiers.shift));
            if !self.dragging && !self.block_editor.busy() {
                self.commit_schematic_grid();
            }
            self.status = if self.preferences.wiring.mils {
                format!("Snap grid {:.2} mil", self.grid / MM_PER_MIL)
            } else {
                format!("Snap grid {} mm", self.grid)
            };
        }
        if editor_shortcuts
            && self.tool == Tool::Select
            && !self.dragging
            && !self.block_editor.busy()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            if self.similar.picking
                && let Some(id) = self.selection.single()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
            {
                self.similar_reference(id);
                return;
            }
            if self.tab == Tab::Pcb
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A))
            {
                if let (Some(s), Some(rev)) = (&self.state, self.revision) {
                    self.object_list.update(s, rev, self.tab);
                    self.selection.replace(None);
                    self.selection.ids = self.object_list.rows.iter().map(|r| r.id).collect();
                    self.selection.ids.sort_unstable();
                    self.refresh_selection();
                }
                return;
            }
        }
        if editor_shortcuts
            && !self.git.dialog_open()
            && !self.free.docks.owns_refresh(ui.ctx().viewport_id())
            && (self.tab.is_schematic() || self.tab == Tab::Pcb)
            && free::exact_key(ui, egui::Key::F5, |m| m.is_none())
        {
            self.toggle_net_colors();
        }
        if editor_shortcuts && self.tab.is_schematic() && !egui::Popup::is_any_open(ui.ctx()) {
            self.block_keys(ui);
        }
        if editor_shortcuts
            && self.tab == Tab::Pcb
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::M))
        {
            self.start_measurement();
            return;
        }
        if editor_shortcuts
            && self.tab == Tab::Pcb
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::SHIFT, egui::Key::R))
        {
            if self.tool == Tool::Select
                && self.dragging
                && self.route_drag.is_none()
                && let Some(id) = self.selection.single()
                && let Some(c) = self
                    .state
                    .as_ref()
                    .and_then(|s| s.pcb.components.iter().find(|c| c.id == id))
            {
                if self.pcb_ui.pickup.sequence.is_some() {
                    return;
                }
                self.pcb_ui.pickup.connected ^= true;
                self.sync_connected_drag(c.rotation, c.bottom);
            } else {
                self.cycle_conflict_mode();
            }
        }
        if editor_shortcuts
            && self.tool == Tool::Select
            && free::exact_key(ui, egui::Key::Y, |m| {
                m.ctrl && !m.shift && !m.alt && !m.mac_cmd
            })
        {
            self.change_history(true);
        }
        if editor_shortcuts
            && self.tool == Tool::Select
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::Z))
        {
            self.change_history(false);
        }
        if self.tab.is_schematic()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|input| {
                input.modifiers.ctrl && input.modifiers.shift && input.key_pressed(egui::Key::G)
            })
        {
            self.show_schematic_grid = !self.show_schematic_grid;
            self.commit_schematic_grid();
        }
        if (self.tab.is_schematic() || self.tab == Tab::Pcb)
            && !ui.ctx().egui_wants_keyboard_input()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            let nudge = ui.input(|input| {
                if !input.modifiers.ctrl {
                    return None;
                }
                let stride = if input.modifiers.shift { 10 } else { 1 };
                let step = grid_native_step(self.grid) * stride;
                if input.key_pressed(egui::Key::ArrowLeft) {
                    Some((-step, 0))
                } else if input.key_pressed(egui::Key::ArrowRight) {
                    Some((step, 0))
                } else if input.key_pressed(egui::Key::ArrowUp) {
                    Some((0, -step))
                } else if input.key_pressed(egui::Key::ArrowDown) {
                    Some((0, step))
                } else {
                    None
                }
            });
            if let Some((dx, dy)) = nudge
                && self.tab.is_schematic()
                && self.tool == Tool::Select
                && !self.selection.captions.is_empty()
                && self.caption_drag.is_none()
            {
                self.nudge_captions(dx, dy);
                return;
            }
            if let Some((dx, dy)) = nudge
                && self.tool == Tool::Select
                && !self.dragging
                && !self.block_editor.busy()
                && !self.selection.ids.is_empty()
            {
                if self.tab == Tab::Pcb {
                    self.execute(Command::BoardTools {
                        spec: eda_engine::placement::Action::Transform {
                            members: self.selection.ids.clone(),
                            origin: Point::default(),
                            delta: Point::new(dx, -dy),
                            rotation: 0.into(),
                            flip: false,
                            room: None,
                        },
                    });
                } else if let Some(c) = self.state.as_ref().and_then(|s| {
                    s.schematic
                        .components
                        .iter()
                        .find(|c| Some(c.id) == self.selection.single())
                }) {
                    if let (Some(x), Some(y)) =
                        (c.position.x.checked_add(dx), c.position.y.checked_add(dy))
                    {
                        self.execute(Command::TransformSchematicComponent {
                            component_id: c.id,
                            position: coordinate(Point::new(x, y)),
                            rotation: c.rotation,
                            mirrored: c.mirrored,
                            wiring: if self.preferences.always_drag {
                                eda_engine::commands::SchematicWiring::Drag
                            } else {
                                eda_engine::commands::SchematicWiring::Move
                            },
                            snap_grid_native: grid_native_step(self.grid),
                        });
                    }
                } else {
                    self.execute(Command::RepositionSchematicSelection {
                        object_ids: self.selection.ids.clone(),
                        transform: eda_engine::schematic_selection::Transform {
                            anchor: Point::default(),
                            destination: Point::new(dx, dy),
                            rotation: 0,
                        },
                        keep_connections: self.preferences.always_drag,
                    });
                }
            }
        }
        if self.tab == Tab::Pcb
            && !ui.ctx().text_edit_focused()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            self.pcb_shortcuts(ui);
        }
        if !ui.ctx().egui_wants_keyboard_input()
            && matches!(self.tool, Tool::Wire | Tool::Route)
            && ui.input(|input| input.key_pressed(egui::Key::Space))
        {
            if self.tool == Tool::Wire && ui.input(|i| i.modifiers.shift) {
                self.wire_mode = self.wire_mode.next();

                self.status = "Wire mode changed · Tab opens Properties".into();
            } else if self.tool == Tool::Wire {
                if self.wire_mode.lookahead() {
                    self.wire_forward = !self.wire_forward;
                }
            } else if self.tab == Tab::Pcb && ui.input(|input| input.modifiers.shift) {
                self.cycle_corner_style();
            } else {
                self.corner_forward = !self.corner_forward;
            }
        }
        if !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Backspace)
                    || (self.tool == Tool::Wire && input.key_pressed(egui::Key::Delete))
            })
        {
            self.retract_route_point();
        }
        if self.tab == Tab::Pcb
            && editor_shortcuts
            && self.tool == Tool::Select
            && !self.selection.ids.is_empty()
            && ui.input(|i| i.key_pressed(egui::Key::Delete))
            && self.delete_routing_selection()
        {
            self.selection.replace(None);
        }
        if self.tab.is_schematic()
            && editor_shortcuts
            && self.tool == Tool::Select
            && self.caption_drag.is_none()
            && self.documents.hierarchy.compiled.is_none()
            && !self.selection.captions.is_empty()
            && ui.input(|i| i.key_pressed(egui::Key::Delete))
        {
            self.hide_selected_field();
            return;
        }
        if self.tab.is_schematic()
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|input| input.key_pressed(egui::Key::Delete))
            && self.tool == Tool::Select
            && !self.block_editor.busy()
            && !self.dragging
            && !self.selection.ids.is_empty()
            && self.execute_result(Command::DeleteSchematicSelection {
                object_ids: self.selection.ids.clone(),
            })
        {
            self.selection.replace(None);
            self.component_draft = None;
        }
    }
}

fn needs_pour(state: &ProjectState) -> bool {
    !state.pcb.board.pours.polygons.is_empty()
        || state
            .pcb
            .board
            .stack
            .iter()
            .any(|layer| layer.plane.is_some())
}

fn prepare_board(state: ProjectState) -> std::thread::JoinHandle<eda_engine::pours::PreparedFill> {
    std::thread::spawn(move || eda_engine::pours::PreparedFill::compute(state))
}

impl DesktopApp {
    fn board_progress(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.4).max(0.));
            if self.board_failed {
                ui.heading("PCB preparation failed");
                if ui.button("Retry").clicked()
                    && let Some(s) = &self.state
                {
                    self.board_failed = false;
                    self.status = "Retrying PCB preparation".into();
                    self.preparing = Some(prepare_board(s.clone()));
                }
            } else {
                ui.spinner();
                ui.heading("Preparing PCB copper…");
            }
        });
    }

    fn poll_board(&mut self) {
        if !self.preparing.as_ref().is_some_and(|job| job.is_finished()) {
            return;
        }
        let result = self.preparing.take().unwrap().join();
        let Some(state) = &self.state else { return };
        match result {
            Ok(fill) => {
                if !fill.install(state) && needs_pour(state) {
                    // Coalesce edits while working. Only one job per open board.
                    self.preparing = Some(prepare_board(state.clone()));
                    return;
                }
                self.ratsnest = ratsnest(state);
            }
            Err(_) => {
                self.status = "PCB preparation failed. Select the board to retry.".into();
                self.board_failed = true;
            }
        }
    }
}

impl eframe::App for DesktopApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        crate::desktop::ui::gestures::ordered_input(ctx, input);
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.production_dialog(ui.ctx()) {
            return;
        }
        if self.tool != Tool::Component
            || self.manufacturer.placing.is_some()
            || self.offline.pending.is_some()
        {
            self.model_filter.placing = None;
        }
        if self
            .model_place
            .pending
            .as_ref()
            .is_some_and(|p| self.tool != Tool::Component || self.symbol != Some(p.symbol.id))
        {
            self.model_place.pending = None;
        }
        if self.tool != Tool::Component && self.foreign.take().is_some() {
            self.placement_package = None;
            self.symbol = None;
        }
        self.preferences.palette.install(ui.ctx());
        let customizing = self.customization_window(ui);
        if self.dimension_prompt.is_some() {
            // Render the pre-edit board without dispatching any raw editor
            // keys, pointer gestures or background commands under the modal.
            if let Some(state) = &self.state {
                let rect = ui.available_rect_before_wrap();
                let camera = self
                    .pcb_camera
                    .unwrap_or_else(|| Camera::fit(rect, bounds(state, Tab::Pcb)));
                self.paint_static_board(
                    ui.painter(),
                    state,
                    &View {
                        pcb_origin: Some(self.pcb_ui.origin),
                        rect,
                        camera,
                    },
                    &self.selection,
                );
            }
            let mut decision = None;
            surface::dialog(ui.ctx(), "dimension-choice").show(ui.ctx(), |ui| {
                ui.heading("Delete attached dimensions?");
                ui.label("Deleting these objects removes references used by linear dimensions.");
                if ui.button("Delete dimensions").clicked() {
                    decision = Some(true)
                }
                if ui.button("Keep detached").clicked() {
                    decision = Some(false)
                }
                if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.dimension_prompt = None
                }
            });
            if let Some(delete) = decision
                && let Some((revision, command)) = self.dimension_prompt.take()
            {
                if Some(revision) != self.revision {
                    self.status = "Board changed · restart deletion".into()
                } else if self.execute_result(Command::ResolveDimensions { delete, command }) {
                    self.reset_editor_interaction()
                }
            }
            return;
        }
        if self.documents.exiting {
            return;
        }
        if self.missing_panel(ui) {
            return;
        }
        if self.picker.is_some() || self.resolve.is_some() {
            self.open_notice = None;
            let ctx = ui.ctx();
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.picker = None;
                self.resolve = None;
                return;
            }
            let open = self.open_paths();
            if let Some(p) = &mut self.picker {
                p.exclude = open;
            }
            if let Some(path) = project_picker::show(ctx, &mut self.picker) {
                self.resolve = Some(project_picker::Resolve::new(path));
            }
            if let Some(result) = project_picker::resolve(ctx, &mut self.resolve) {
                match result {
                    Ok(dest) if dest.path == self.client.record.manifest_path => {
                        self.free.requests = std::mem::take(&mut self.free.pending);
                        self.open_feedback(format!("Already open: {}", dest.path.display()));
                    }
                    Ok(dest) => self.switch_requested = Some(dest),
                    Err(e) => self.open_feedback(e),
                }
            }
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
            ui.disable();
        }
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("IEC symbols"),
                self.preferences.iec_symbols,
            )
        });
        if self.mechanical.gpu.is_none() && std::env::var_os("COPPERFOLD_3D_SOFTWARE").is_none() {
            self.mechanical.gpu = frame.wgpu_render_state().cloned();
        }
        // Keep the displayed transaction pinned through a press/release
        // or shortcut. An intervening change must fail the revision guard.
        if self.refreshed.elapsed() > Duration::from_millis(500)
            && !ui.input(|i| {
                i.pointer.any_down()
                    || i.pointer.any_released()
                    || i.key_pressed(egui::Key::Z)
                    || i.key_pressed(egui::Key::Y)
            })
        {
            self.refresh();
        }
        let before = (
            self.session(),
            self.tab,
            self.revision,
            self.selection.ids.clone(),
            self.selection.pins.clone(),
        );
        let placing = self.pcb_ui.pickup.sequence.is_some();
        self.documents.cross.deliberate = false;
        self.documents.cross.requested = false;
        self.documents.cross.suppress = false;
        self.list_keys(ui);
        let stack_decision = self.stack_decision(ui, self.free.windows.destination());
        self.poll_board();
        self.ensure_drawing();
        if self.membership_dialog(ui.ctx()) || self.navigation_dialog(ui.ctx()) {
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
            ui.disable();
        }
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        // Give the modal first access to text and keys. Editor shortcuts also
        // inspect raw key events independently of widget focus.
        let importing = self.import_wizard.open;
        if importing {
            if let Some(dest) = self.import_wizard.show(ui.ctx()) {
                self.switch_requested = Some(dest);
            }
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
            ui.disable();
        }
        if self.new_project_open && !self.closing() {
            self.new_project_dialog(ui);
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
            ui.disable();
        }
        self.sync_stack();
        self.polygon_window(ui.ctx());
        self.finish_label_name_on_click(ui.ctx());
        if stack_decision || importing {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        } else if self.new_project_open {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.new_project_open = false;
                self.new_project.error.clear();
            }
        } else if customizing {
            if ui.input(|i| i.viewport().close_requested()) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        } else if self.component_editor.is_none() && !self.library_busy() {
            self.window_close(ui.ctx());
        } else if ui.ctx().input(|i| i.viewport().close_requested()) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_library_discard();
            if let Some(e) = &mut self.component_editor {
                e.request_discard();
            }
        }
        self.free
            .docks
            .load_layouts(self.preferences.panels.autosave);
        if self.variants.open {
            if free::exact_key(ui, egui::Key::S, |m| m.ctrl && !m.shift && !m.alt)
                && let Some(s) = &self.state
            {
                self.request(Operation::SaveDocument {
                    document_id: s.manifest.id,
                });
            }
            if !ui.ctx().text_edit_focused() {
                for (key, redo) in [(egui::Key::Z, false), (egui::Key::Y, true)] {
                    if free::exact_key(ui, key, |m| m.ctrl && !m.shift && !m.alt) {
                        self.change_history(redo);
                    }
                }
            }
        }
        let menu_input = self.releaser.as_ref().is_some_and(|d| !d.hidden)
            || self.variants.open
            || self.inline_label.is_some()
            || self.free.windows.main_editor_input(ui)
                && !self.free.windows.main_full()
                && self.menu_keys(ui);
        if !menu_input
            && self.label_drag.is_none()
            && !self.closing()
            && self.preferences_dialog.draft.is_none()
            && self.component_editor.is_none()
            && !self.library_busy()
            && !self.show_project_options
        {
            self.window_keys(ui);
            self.free.docks.keys(ui, self.panel_editor());
        }
        if !menu_input
            && self.label_drag.is_none()
            && self.component_editor.is_none()
            && !self.free.docks.projects_floating()
        {
            self.panel_keys(ui)
        }
        if self.free.active.is_some() {
            self.free_ui(ui);
            return;
        }
        let waiting_for_board =
            self.tab == Tab::Pcb && (self.preparing.is_some() || self.board_failed);
        if self.label_drag.is_some() {
            if self.free.windows.main_editor_input(ui) {
                self.editor_keys(ui);
            }
        } else if !menu_input
            && self.component_editor.is_none()
            && !self.library_busy()
            && self.styles.is_none()
            && !self.closing()
            && self.preferences_dialog.draft.is_none()
            && !self.show_project_options
            && ui.is_enabled()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && !self.simulation.data.active
            && !self.navigation_keys(ui)
            && self.free.windows.main_editor_input(ui)
        {
            if let Some(i) = self.flow.active {
                self.requirement_keys(ui, i);
            } else {
                if !waiting_for_board
                    && !self.documents.tabs.is_empty()
                    && self.tab != Tab::Bom
                    && self.tab != Tab::Stackup
                    && self.tab.library().is_none()
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::P))
                {
                    self.print_active();
                }
                self.query_keys(ui);
                self.document_keys(ui);
                if !waiting_for_board && !self.documents.tabs.is_empty() && !self.closing() {
                    if matches!(self.tab, Tab::Drawing(_)) {
                        self.drawing_keys(ui);
                    } else {
                        if self.tab.library().is_none() {
                            self.editor_keys(ui);
                        } else if !ui.ctx().text_edit_focused() {
                            for (key, redo) in [(egui::Key::Z, false), (egui::Key::Y, true)] {
                                if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                                    self.change_history(redo);
                                }
                            }
                        }
                    }
                }
            }
        }
        if self.free.active.is_some() {
            ui.ctx().request_repaint();
            return;
        }
        if !self.free.windows.main_full() {
            egui::Panel::top("menu").show(ui, |ui| {
                if self.simulation.data.active {
                    self.simulation.data.menu(ui);
                    return;
                }
                if let Some(i) = self.flow.active {
                    self.requirement_toolbar(ui, i);
                    return;
                }
                if waiting_for_board {
                    ui.disable();
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.;
                    ui.spacing_mut().button_padding.x = 3.;
                    if surface::quick(
                        ui,
                        "Save",
                        if self.tab == Tab::Stackup {
                            "Save to PCB (Ctrl+S)"
                        } else {
                            "Save active document (Ctrl+S)"
                        },
                        !self.documents.tabs.is_empty(),
                    ) {
                        self.save_tab(self.tab);
                    }
                    if surface::quick(ui, "Save All", "Save All Documents", true) {
                        self.request(Operation::SaveAll);
                    }
                    self.quick_open(ui);
                    self.history_controls(ui, true);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if preferences::preferences_button(ui).clicked() {
                            self.open_preferences();
                        }
                        self.bar_space(ui);
                    });
                });
                self.menu(ui);
            });
            if self.free.active.is_some() {
                ui.ctx().request_repaint();
                return;
            }
            if let Some(message) = &self.open_notice {
                let mut dismiss = false;
                egui::Panel::bottom("project_feedback").show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        dismiss = ui.button("Dismiss").clicked();
                        startup::notice(ui, message);
                    });
                });
                if dismiss {
                    self.open_notice = None;
                }
            }
            if self.command_status_visible() {
                egui::Panel::bottom("command_status").show(ui, |ui| self.command_status(ui));
            }
            if self.free.docks.layout.status {
                egui::Panel::bottom("status_bar").show(ui, |ui| self.status_bar(ui));
            }
        }
        self.history_dialog(ui.ctx());
        self.simulation_window(ui.ctx());
        self.panel_frame(ui);
        if self.free.active.is_some() {
            ui.ctx().request_repaint();
            return;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if !self.data_workspace(ui) {
                self.design_space(ui);
            }
        });
        if self.free.active.is_some() {
            ui.ctx().request_repaint();
            return;
        }
        if self.tab.is_schematic()
            || (self.tab == Tab::Pcb && self.preparing.is_none() && !self.board_failed)
        {
            self.workspace_dialogs(ui.ctx());
            self.body_windows(ui.ctx());
            self.rule_window(ui.ctx());
        }
        self.design_rule_checker(ui.ctx());
        self.health_windows(ui.ctx());
        self.shortcut_window(ui.ctx());
        self.constraint_manager(ui);
        self.requirement_prompts(ui.ctx());

        self.preferences_window(ui.ctx());
        self.sheet_recovery(ui.ctx());
        self.template_review(ui.ctx());
        self.styles_dialog(ui.ctx());
        self.recovery_dialog(ui.ctx());
        self.drawing_frame(ui.ctx());
        self.publication_window(ui.ctx());

        self.harness_dialog(ui.ctx());
        self.offset_dialog(ui.ctx());
        self.smart_dialog(ui.ctx());
        self.snippet_dialog(ui.ctx());
        self.review_part_change(ui.ctx());
        self.edit_library_units(ui.ctx());
        self.review_gate_swap(ui.ctx());
        self.back_annotation_dialog(ui.ctx());
        self.supplier_dialog(ui.ctx());
        self.bom_creation(ui.ctx());
        self.bom_dialog(ui.ctx());
        if let Some(editor) = &mut self.cam
            && editor.show(ui.ctx(), &self.preferences.wheel)
        {
            self.cam = None;
        }
        self.library_update_dialog(ui.ctx());
        self.offline.batch_dialog(ui.ctx());
        self.generic_dialog(ui.ctx());
        if self.library_browser.open
            && let Some((part, chosen, symbol_id)) =
                self.library_browser.show(ui.ctx(), self.revision)
            && self.acquire_model(part, chosen, symbol_id)
        {
            self.library_browser.open = false;
        }
        if self.links.is_some() {
            self.link_dialog(ui.ctx());
        } else {
            self.eco_dialog(ui);
        }
        self.plot_dialog(ui.ctx());
        self.report_dialog(ui.ctx());
        self.exchange_dialog(ui.ctx());
        self.hierarchy_dialog(ui.ctx());
        if (self.tab.is_schematic() || self.simulation.open) && self.simulation_key(ui) {
            self.reveal(PanelTab::Simulation);
            self.simulation.open = true;
            self.simulation.run = true;
        }

        self.rename_dialog(ui.ctx());

        self.naming_dialog(ui.ctx());
        self.free.docks.save_layout_dialog(ui.ctx());
        self.copper_dialog(ui.ctx());
        self.planning_dialog(ui.ctx());
        self.show_from_to_window(ui.ctx());
        self.guided_window(ui.ctx());
        self.batch_window(ui.ctx());
        self.timing_dialog(ui.ctx());
        self.signal_dialog(ui.ctx());
        self.layout_dialog(ui.ctx());
        if self.model_wizard.is_none() {
            self.library_dialog(ui.ctx());
        }
        self.package_dialog(ui.ctx());
        self.manager_dialog(ui.ctx());
        self.footprint_batch_dialog(ui.ctx());
        self.route_edit_dialog(ui.ctx());
        self.via_types_dialog(ui.ctx());
        self.size_dialog(ui.ctx());
        self.edit_loop_dialog(ui.ctx());
        self.unlock_dialog(ui.ctx());
        self.drill_group_dialog(ui.ctx());
        self.graphic_dialog(ui.ctx());
        self.hole_dialog(ui.ctx());
        self.distance_dialog(ui.ctx());
        self.board_report_dialog(ui.ctx());
        self.net_status_dialog(ui.ctx());
        self.selected_length_dialog(ui.ctx());
        self.vertex_dialog(ui.ctx());
        self.annotation_dialog(ui.ctx());
        self.number_dialog(ui.ctx());
        self.project_library_dialog(ui.ctx());
        if self.model_wizard.is_none() {
            self.component_editor_dialog(ui.ctx());
        }
        self.model_wizard_dialog(ui.ctx());

        self.git_dialog(ui.ctx());
        self.release_panel(ui.ctx());
        self.duplicate_via_dialog(ui.ctx());
        self.project_options(ui.ctx());
        self.jump_dialog(ui.ctx());
        self.jumper_dialog(ui.ctx());
        self.zoom_dialog(ui.ctx());
        self.similar_dialog(ui.ctx());
        self.query_dialogs(ui.ctx());
        self.memory_dialog(ui.ctx());
        self.variant_manager(ui.ctx());
        self.testpoint_manager(ui.ctx());
        self.probe_rule_window(ui.ctx());
        self.probe_report_window(ui.ctx());
        self.align_dialog(ui.ctx());
        self.drill_preview_window(ui.ctx());
        self.designator_dialog(ui.ctx());
        self.net_name_dialog(ui.ctx());
        self.unroute_dialog(ui.ctx());
        if !placing
            && !self.documents.cross.suppress
            && !self.flow.editing()
            && self.free.active.is_none()
            && self.tool == Tool::Select
            && self.tab.is_design()
            && self.session() == before.0
            && self.tab == before.1
            && self.revision == before.2
            && (before.3 != self.selection.ids
                || before.4 != self.selection.pins
                || self.documents.cross.deliberate
                || self.documents.cross.requested)
        {
            if self.tab.is_schematic() {
                // Chronology spans open sheets, including picks made before enabling the mode.
                let prior: HashSet<_> = before.3.iter().copied().collect();
                let order = &mut self.documents.cross.order;
                order.retain(|id| !prior.contains(id) || self.selection.contains(*id));
                for id in self.selection.in_pick_order() {
                    if !prior.contains(&id) {
                        order.push(id);
                    }
                }
            }
            if self.preferences.cross_select {
                self.transfer(false, None);
                ui.ctx().request_repaint();
            }
        }
    }
}

fn file_name(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

// Saved placements can have different geometry under identical library names.
fn component_identity(state: &ProjectState, symbol: &eda_model::Symbol) -> (String, String) {
    let origin = symbol.import.as_ref();
    let id = origin
        .and_then(|o| o.device_key.parse::<Id>().ok())
        .unwrap_or(symbol.id);
    // Source UUIDs can have a common prefix (including project-owned
    // fixtures). Use the stable native family key for these collisions.
    let prefix = id.as_u128() >> 96;
    let key = if state
        .symbols
        .symbols
        .iter()
        .filter(|s| s.name == symbol.name && s.unit.is_none_or(|u| s.id == u.family))
        .filter(|s| {
            let other = s
                .import
                .as_ref()
                .and_then(|o| o.device_key.parse::<Id>().ok())
                .unwrap_or(s.id);
            other.as_u128() >> 96 == prefix
        })
        .nth(1)
        .is_some()
    {
        symbol.unit.map_or(symbol.id, |u| u.family)
    } else {
        id
    };
    let label = format!("{} · {}", symbol.name, &key.to_string()[..8]);
    let mut lines = vec![symbol.name.clone()];
    if let Some(origin) = origin {
        lines.push(format!("{} · {}", origin.provider, origin.device_key));
        if let Some(fp) = state
            .footprints
            .footprints
            .iter()
            .find(|fp| fp.id == origin.footprint_id)
        {
            lines.push(format!("{} · {} pads", fp.name, fp.pads.len()));
            for p in fp.pads.iter().take(6) {
                let mm = |v: i64| v as f64 / f64::from(NATIVE_PER_MM);
                lines.push(format!(
                    "Pad {} · {:.3} × {:.3} mm",
                    p.number,
                    mm(p.width),
                    mm(p.height)
                ));
            }
        }
    } else {
        lines.push(symbol.id.to_string());
    }
    (label, lines.join("\n"))
}

fn repeat_reference(sheet: &eda_model::Schematic, current: &str) -> Option<String> {
    if current.ends_with('?') {
        return Some(current.to_owned());
    }
    let prefix = current.trim_end_matches(|c: char| c.is_ascii_digit());
    let mut n = current[prefix.len()..].parse::<u64>().ok()?;
    let reserved: HashSet<_> = eda_engine::channels::occurrences(sheet)
        .map(|(_, _, name)| name.trim().to_lowercase())
        .collect();
    loop {
        n = n.checked_add(1)?;
        let candidate = format!("{prefix}{n}");
        if !reserved.contains(&candidate.to_lowercase()) {
            return Some(candidate);
        }
    }
}

fn next_designator(state: &ProjectState, sheet: &eda_model::Schematic, symbol_id: Id) -> String {
    let prefix: String = sheet
        .components
        .iter()
        .find(|component| component.symbol_id == symbol_id)
        .map(|component| {
            component
                .designator
                .chars()
                .take_while(char::is_ascii_alphabetic)
                .collect()
        })
        .filter(|prefix: &String| !prefix.is_empty())
        .or_else(|| {
            state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == symbol_id)?
                .import
                .as_ref()
                .map(|o| o.prefix.clone())
                .filter(|p| !p.is_empty())
        })
        .or_else(|| {
            serde_json::from_str(
                state
                    .manifest
                    .extensions
                    .get("extension.kicad_prefixes")?
                    .get(&symbol_id.to_string())?,
            )
            .ok()
        })
        .unwrap_or_else(|| "U".into());
    designator_with_prefix(sheet, prefix)
}
fn designator_with_prefix(sheet: &eda_model::Schematic, prefix: String) -> String {
    let folded = prefix.to_lowercase();
    let next = eda_engine::channels::occurrences(sheet)
        .filter_map(|(_, _, name)| {
            name.trim()
                .to_lowercase()
                .strip_prefix(&folded)?
                .parse::<u32>()
                .ok()
        })
        .max()
        .map_or(1, |n| u64::from(n) + 1);
    format!("{prefix}{next}")
}

fn coordinate(point: Point) -> Coordinate {
    Coordinate {
        x: point.x.to_string(),
        y: point.y.to_string(),
        unit: Unit::Native,
    }
}
#[derive(Clone, Copy, PartialEq)]
struct Camera {
    vertical: f32,
    center: Vec2,
    scale: f32,
}
impl Camera {
    fn fit(rect: Rect, (min, max): (Point, Point)) -> Self {
        let width = ((max.x - min.x) as f32 / NATIVE_PER_MM).max(1.0);
        let height = ((max.y - min.y) as f32 / NATIVE_PER_MM).max(1.0);
        Self {
            vertical: 1.,
            center: Vec2::new(
                (min.x as f32 + max.x as f32) / (2.0 * NATIVE_PER_MM),
                (min.y as f32 + max.y as f32) / (2.0 * NATIVE_PER_MM),
            ),
            scale: ((rect.width() / width).min(rect.height() / height) * 0.9).clamp(0.05, 1000.0),
        }
    }
    fn pan(&mut self, delta: Vec2) {
        self.center -= delta * Vec2::new(1., self.vertical) / self.scale;
    }
    fn zoom_at(&mut self, rect: Rect, pointer: Pos2, factor: f32) {
        let scale = (self.scale * factor).clamp(0.00005, 4000.0);
        if self.scale == scale {
            return;
        }
        let before =
            self.center + (pointer - rect.center()) * Vec2::new(1., self.vertical) / self.scale;
        self.scale = scale;
        self.center =
            before - (pointer - rect.center()) * Vec2::new(1., self.vertical) / self.scale;
    }
    fn center_on(&mut self, point: Point) {
        self.center = Vec2::new(
            point.x as f32 / NATIVE_PER_MM,
            point.y as f32 / NATIVE_PER_MM,
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
struct View {
    pcb_origin: Option<Point>,
    rect: Rect,
    camera: Camera,
}

fn visible_canvas(available: Rect, clip: Rect) -> Rect {
    available.intersect(clip)
}

// PCB pitches are entered with four decimal places. Recover the metric
// value before multiplying so neither native rounding nor f32 pitch
// error accumulates. Fractional mil choices use their native step.
fn pcb_pitch(grid: f32) -> f64 {
    let metric = (f64::from(grid) * 10_000.).round() / 10_000.;
    if metric as f32 == grid {
        metric * 50_000_000. / 127.
    } else {
        grid_native_step(grid) as f64
    }
}

fn grid_coordinate(origin: i64, pitch: f64, index: i64) -> i64 {
    origin.saturating_add((pitch * index as f64).round() as i64)
}

impl View {
    fn screen(&self, point: Point) -> Pos2 {
        self.rect.center()
            + (Vec2::new(
                point.x as f32 / NATIVE_PER_MM,
                point.y as f32 / NATIVE_PER_MM,
            ) - self.camera.center)
                * Vec2::new(1., self.camera.vertical)
                * self.camera.scale
    }
    fn world_mm(&self, point: Pos2) -> Vec2 {
        self.camera.center
            + (point - self.rect.center()) * Vec2::new(1., self.camera.vertical) / self.camera.scale
    }
    fn native(&self, point: Pos2, grid: f32) -> Point {
        if let Some(origin) = self.pcb_origin
            && grid > 0.
        {
            let world = self.world_mm(point);
            let pitch = pcb_pitch(grid);
            let snap = |mm: f32, offset: i64| {
                let index = ((f64::from(mm) * 50_000_000. / 127. - offset as f64) / pitch).round();
                grid_coordinate(offset, pitch, index as i64)
            };
            return Point::new(snap(world.x, origin.x), snap(world.y, origin.y));
        }
        self.native_at_step(point, grid_native_step(grid))
    }
    fn native_at_step(&self, point: Pos2, step: i64) -> Point {
        let native = self.world_mm(point);
        let snap = |millimeters: f32| {
            (f64::from(millimeters) * f64::from(NATIVE_PER_MM) / step as f64).round() as i64 * step
        };
        Point::new(snap(native.x), snap(native.y))
    }
}

#[derive(Clone, Copy)]
enum FitTarget {
    Lettering((Point, Point)),
    Filtered,
    Selected,
    Document,
    Objects,
    Board,
}

fn schematic_object_bounds(state: &ProjectState) -> Option<(Point, Point)> {
    let mut points = Vec::new();
    for d in state.schematic.sheets.iter().flat_map(|p| &p.directives) {
        points.push(d.origin());
        match &d.kind {
            eda_model::directives::Kind::Blanket(b) => points.extend(&b.vertices),
            eda_model::directives::Kind::Set(p) => {
                points.extend(eda_engine::directives::marker(p));
                for (_, label) in eda_engine::directives::labels(p, d.color) {
                    points.extend(
                        label
                            .native_bounds()
                            .map(|x| Point::new(x.x + p.position.x, x.y + p.position.y)),
                    )
                }
            }
        }
    }
    for m in state.schematic.sheets.iter().flat_map(|p| &p.masks) {
        points.push(m.start);
        if !m.collapsed {
            points.push(m.end);
        }
    }
    for part in &state.schematic.components {
        points.push(part.position);
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == part.symbol_id)
        {
            points.extend(
                symbol_body_corners(symbol)
                    .into_iter()
                    .chain(symbol.pins.iter().map(|p| p.position))
                    .map(|p| symbol_world(part.position, p, (part.rotation, part.mirrored))),
            );
        }
    }
    points.extend(
        state
            .schematic
            .wires
            .iter()
            .flat_map(|w| w.vertices.iter().copied()),
    );
    for sheet in &state.schematic.sheets {
        points.extend(
            sheet
                .graphics
                .iter()
                .flat_map(eda_engine::sheet_art::bounds),
        );
        points.extend(sheet.buses.iter().flat_map(|b| b.vertices.iter().copied()));
        points.extend(sheet.ports.iter().map(|t| t.position));
        for sym in &sheet.symbols {
            points.push(sym.position);
            let size = sym.dimensions();
            points.push(Point::new(
                sym.position.x.saturating_add(size.x),
                sym.position.y.saturating_add(size.y),
            ));
        }
    }
    points.extend(state.schematic.labels.iter().map(|l| l.position));
    points.extend(state.schematic.junctions.iter().map(|j| j.position));
    let mut min = *points.first()?;
    let mut max = min;
    for p in points {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    let pad = grid_native_step(5.);
    Some((
        Point::new(min.x.saturating_sub(pad), min.y.saturating_sub(pad)),
        Point::new(max.x.saturating_add(pad), max.y.saturating_add(pad)),
    ))
}

fn bounds(state: &ProjectState, tab: Tab) -> (Point, Point) {
    let mut points = Vec::new();
    match tab {
        Tab::Schematic | Tab::Child(_) => {
            if let Some(sheet) = state.schematic.sheets.first() {
                return (Point::default(), Point::new(sheet.width, sheet.height));
            }
        }
        Tab::Pcb => {
            points.extend(state.pcb.board.outline.iter().copied());
            let outlines: std::collections::HashMap<_, _> = state
                .footprints
                .footprints
                .iter()
                .map(|fp| (fp.id, eda_engine::geometry::footprint_bounds(fp)))
                .collect();
            for c in &state.pcb.components {
                points.extend(eda_engine::geometry::placed_footprint_corners(
                    c,
                    outlines.get(&c.footprint_id).copied().unwrap_or_default(),
                ));
            }
            points.extend(state.pcb.vias.iter().map(|via| via.position));
            points.extend(
                state
                    .pcb
                    .tracks
                    .iter()
                    .flat_map(|item| item.vertices.iter().copied()),
            );
        }
        Tab::Symbols
        | Tab::Footprints
        | Tab::Stackup
        | Tab::Bom
        | Tab::OutputJob(_)
        | Tab::Drawing(_) => {}
    }
    let margin = (5.0 * NATIVE_PER_MM) as i64;
    let x0 = points.iter().map(|p| p.x).min().unwrap_or(0) - margin;
    let y0 = points.iter().map(|p| p.y).min().unwrap_or(0) - margin;
    let x1 = points
        .iter()
        .map(|p| p.x)
        .max()
        .unwrap_or((50.0 * NATIVE_PER_MM) as i64)
        + margin;
    let y1 = points
        .iter()
        .map(|p| p.y)
        .max()
        .unwrap_or((40.0 * NATIVE_PER_MM) as i64)
        + margin;
    (Point::new(x0, y0), Point::new(x1, y1))
}

fn object_position(state: &ProjectState, tab: Tab, id: Id) -> Option<Point> {
    match tab {
        Tab::Schematic | Tab::Child(_) => state
            .schematic
            .components
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.position)
            .or_else(|| {
                state
                    .schematic
                    .sheets
                    .iter()
                    .flat_map(|p| &p.directives)
                    .find(|v| v.id == id)
                    .map(|d| d.origin())
            })
            .or_else(|| {
                state
                    .schematic
                    .sheets
                    .iter()
                    .flat_map(|p| &p.masks)
                    .find(|m| m.id == id)
                    .map(|m| m.start)
            })
            .or_else(|| {
                buses::lines(state)
                    .find(|b| b.id == id)
                    .and_then(|b| b.vertices.first().copied())
            })
            .or_else(|| {
                state
                    .schematic
                    .wires
                    .iter()
                    .find(|item| item.id == id)
                    .and_then(|item| item.vertices.first().copied())
            })
            .or_else(|| {
                state
                    .schematic
                    .junctions
                    .iter()
                    .find(|item| item.id == id)
                    .map(|item| item.position)
            })
            .or_else(|| {
                state
                    .schematic
                    .labels
                    .iter()
                    .find(|item| item.id == id)
                    .map(|item| item.position)
            }),
        Tab::Pcb => state
            .pcb
            .components
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.position)
            .or_else(|| {
                state
                    .pcb
                    .tracks
                    .iter()
                    .find(|item| item.id == id)
                    .and_then(|item| item.vertices.first().copied())
            })
            .or_else(|| {
                state
                    .pcb
                    .vias
                    .iter()
                    .find(|item| item.id == id)
                    .map(|item| item.position)
            })
            .or_else(|| {
                state
                    .pcb
                    .board
                    .mounting_holes
                    .iter()
                    .find(|hole| hole.id == id)
                    .map(|hole| hole.position)
            })
            .or_else(|| {
                eda_engine::geometry::copper(state)
                    .into_iter()
                    .find(|shape| shape.object_id == id)
                    .map(|item| item.shape.center())
            }),
        Tab::Symbols
        | Tab::Footprints
        | Tab::Stackup
        | Tab::Bom
        | Tab::OutputJob(_)
        | Tab::Drawing(_) => None,
    }
}

// Choose an anchor after picking the footprint so a nearby package cannot steal it.
fn component_pad_pickup(
    part: &eda_model::BoardComponent,
    fp: &eda_model::Footprint,
    view: &View,
    pointer: Pos2,
) -> Option<(Point, f32)> {
    fp.pads
        .iter()
        .map(|pad| {
            let offset = eda_engine::geometry::rotate(pad.position, part.rotation, part.bottom);
            let center = Point::new(part.position.x + offset.x, part.position.y + offset.y);
            let distance = view.screen(center).distance(pointer);
            (Point::new(-pad.position.x, -pad.position.y), distance)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn schematic_component_at(
    state: &ProjectState,
    view: &View,
    pointer: Pos2,
    radius: f32,
) -> Option<Id> {
    let schematic = state.schematic.components.iter().map(|component| {
        let mut gap = view.screen(component.position).distance_sq(pointer);
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|symbol| symbol.id == component.symbol_id)
        {
            let corners: Vec<_> = symbol_body_corners(symbol)
                .into_iter()
                .map(|local| {
                    view.screen(symbol_world(
                        component.position,
                        local,
                        (component.rotation, component.mirrored),
                    ))
                })
                .collect();
            if Rect::from_points(&corners).expand(8.0).contains(pointer) {
                gap = 0.0;
            }
            for pin in symbol.pins.iter().filter(|p| !p.hidden) {
                let at = view.screen(symbol_world(
                    component.position,
                    pin.position,
                    (component.rotation, component.mirrored),
                ));
                gap = gap.min(at.distance_sq(pointer));
            }
        }
        (component.id, gap)
    });
    schematic
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .filter(|(_, gap)| *gap <= radius.powi(2))
        .map(|(id, _)| id)
}

#[derive(Clone, Copy)]
struct PcbPick {
    protect_locked: bool,
    active: Layer,
    filter: SelectionFilter,
    selected: Option<Id>,
}
fn route_handle_at(
    state: &ProjectState,
    view: &View,
    pos: Pos2,
    top: bool,
    bottom: bool,
    pick: PcbPick,
) -> Option<RouteHandle> {
    let mask = u64::from(top) | (u64::from(bottom) << 1) | (pick.active.bit() & !3);
    let mut best = 36_f32;
    let mut handle = None;
    // An explicit copper selection wins at a footprint origin.
    let at_component = pick.filter.components
        && state.pcb.components.iter().any(|c| {
            (if c.bottom { bottom } else { top }) && view.screen(c.position).distance_sq(pos) <= 16.
        });
    for via in &state.pcb.vias {
        let gap = view.screen(via.position).distance_sq(pos);
        if pick.filter.vias
            && !(pick.protect_locked && via.locked)
            && state.pcb.board.expand(via.layer_mask) & mask != 0
            && gap < best
        {
            best = gap;
            handle = Some(RouteHandle::Via(via.id, via.position));
        }
    }
    for track in state.pcb.tracks.iter().filter(|t| {
        pick.filter.tracks
            && !(pick.protect_locked && t.locked)
            && (Some(t.id) == pick.selected || t.layer == pick.active)
            && ((t.layer == pick.active && t.layer.bit() > 2)
                || (top && t.layer == Layer::TopCopper)
                || (bottom && t.layer == Layer::BottomCopper))
    }) {
        for (index, &p) in track.vertices.iter().enumerate() {
            let gap = view.screen(p).distance_sq(pos);
            if gap < best
                && eda_engine::route_nodes::is_route_junction(state, track.net_id, track.layer, p)
            {
                best = gap;
                handle = Some(RouteHandle::Junction(track.id, p));
            } else if gap < best
                && gap < 16.
                && eda_engine::route_nodes::is_square_corner(track, index)
            {
                best = gap;
                handle = Some(RouteHandle::Corner(track.id, index));
            }
        }
    }
    if handle.is_some() && (!at_component || handle.map(RouteHandle::id) == pick.selected) {
        return handle;
    }
    if !pick.filter.tracks {
        return None;
    }
    let mut hits = track_hits(state, view, pos, top, bottom, pick.active);
    hits.retain(|(t, _, _)| !(pick.protect_locked && t.locked));
    hits.iter()
        .find(|(track, _, _)| Some(track.id) == pick.selected)
        .or_else(|| hits.first().filter(|_| !at_component))
        .map(|(track, i, _)| {
            let mm = view.world_mm(pos);
            let pickup = Point::new(
                (mm.x * NATIVE_PER_MM).round() as i64,
                (mm.y * NATIVE_PER_MM).round() as i64,
            );
            RouteHandle::Segment(track.id, *i, pickup)
        })
}

fn track_hits<'a>(
    state: &'a ProjectState,
    view: &View,
    pos: Pos2,
    top: bool,
    bottom: bool,
    active: Layer,
) -> Vec<(&'a eda_model::Track, usize, f32)> {
    let mut hits = Vec::new();
    for track in &state.pcb.tracks {
        if !(track.layer == active && active.bit() > 2
            || top && track.layer == Layer::TopCopper
            || bottom && track.layer == Layer::BottomCopper)
        {
            continue;
        }
        let tolerance = 4. + track.width as f32 * view.camera.scale / (2. * NATIVE_PER_MM);
        if let Some((i, gap)) = track
            .vertices
            .windows(2)
            .enumerate()
            .filter_map(|(i, p)| {
                let a = view.screen(p[0]);
                let ab = view.screen(p[1]) - a;
                // Bound the actual f32 projection, including cancellation at t=1.
                // Leave a point of slack for rounding at the tolerance boundary.
                let end = a + ab;
                let margin = tolerance * 1.000_001 + 1.;
                let delta = pos - a;
                if (delta.x > margin && pos.x - end.x > margin)
                    || (delta.x < -margin && end.x - pos.x > margin)
                    || (delta.y > margin && pos.y - end.y > margin)
                    || (delta.y < -margin && end.y - pos.y > margin)
                {
                    return None;
                }
                let t = (delta.dot(ab) / ab.length_sq().max(f32::EPSILON)).clamp(0., 1.);
                Some((i, (pos - (a + ab * t)).length()))
            })
            .filter(|(_, gap)| *gap <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
        {
            hits.push((track, i, gap));
        }
    }
    hits.sort_by(|a, b| {
        a.2.total_cmp(&b.2)
            .then((a.0.layer != active).cmp(&(b.0.layer != active)))
    });
    hits
}

fn wire_at(state: &ProjectState, view: &View, pointer: Pos2) -> Option<Id> {
    if let Some((id, _)) = buses::lines(state)
        .flat_map(|b| {
            b.vertices.windows(2).filter_map(move |w| {
                segment_snap(view, pointer, 0., w).map(|(d, _)| (b.id, (d, b.entry)))
            })
        })
        .min_by(|(_, (d, entry)), (_, (other, other_entry))| {
            d.total_cmp(other).then_with(|| other_entry.cmp(entry))
        })
    {
        return Some(id);
    }
    state
        .schematic
        .wires
        .iter()
        .flat_map(|wire| {
            wire.vertices.windows(2).map(move |pair| {
                let start = view.screen(pair[0]);
                let end = view.screen(pair[1]);
                let delta = end - start;
                let length_sq = delta.length_sq();
                let fraction = if length_sq > 0.0 {
                    ((pointer - start).dot(delta) / length_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (wire.id, (start + delta * fraction).distance_sq(pointer))
            })
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .filter(|(_, distance_sq)| *distance_sq <= 8.0_f32.powi(2))
        .map(|(id, _)| id)
}

fn wire_vertex_at(
    state: &ProjectState,
    view: &View,
    pointer: Pos2,
    wire_id: Id,
) -> Option<(Id, usize)> {
    let w = vertices::path(state, wire_id)?;
    if eda_engine::bus::find(state, wire_id).is_some_and(|b| b.entry) {
        return None;
    }
    let points = &w.vertices;
    points
        .iter()
        .enumerate()
        .min_by(|left, right| {
            view.screen(*left.1)
                .distance_sq(pointer)
                .total_cmp(&view.screen(*right.1).distance_sq(pointer))
        })
        .filter(|(index, point)| {
            let at = view.screen(**point);
            let radius = [index.checked_sub(1), Some(index + 1)]
                .into_iter()
                .flatten()
                .filter_map(|i| points.get(i))
                .map(|p| at.distance(view.screen(*p)) * 0.32)
                .fold(7., f32::min)
                .max(2.);
            at.distance(pointer) <= radius
        })
        .map(|(index, _)| (wire_id, index))
}

fn wire_segment_at(
    state: &ProjectState,
    view: &View,
    pointer: Pos2,
    wire_id: Id,
) -> Option<(Id, usize)> {
    vertices::path(state, wire_id)?
        .vertices
        .windows(2)
        .enumerate()
        .map(|(index, pair)| {
            let start = view.screen(pair[0]);
            let end = view.screen(pair[1]);
            let delta = end - start;
            let length_sq = delta.length_sq();
            let fraction = if length_sq > 0.0 {
                ((pointer - start).dot(delta) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (index, (start + delta * fraction).distance_sq(pointer))
        })
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .filter(|(_, distance_sq)| *distance_sq <= 8.0_f32.powi(2))
        .map(|(index, _)| (wire_id, index))
}

fn symbol_world(
    position: Point,
    local: Point,
    orientation: (impl Into<eda_model::Angle>, bool),
) -> Point {
    let rotated = eda_engine::geometry::rotate(local, orientation.0, orientation.1);
    Point::new(position.x + rotated.x, position.y + rotated.y)
}

/// Paint-only feedback. Prefer the pointer's lower right quadrant, then
/// the other quadrants or a clear strip at the edge of the visible editor.
fn feedback_rect(canvas: Rect, pointer: Pos2, size: Vec2, avoid: &[Rect]) -> Rect {
    let clamp = |pos: Pos2| {
        Rect::from_min_size(
            pos.clamp(canvas.min, (canvas.max - size).max(canvas.min)),
            size,
        )
    };
    let mut best = Rect::NOTHING;
    let mut cost = f32::INFINITY;
    let gap = 15.;
    for y in [
        pointer.y + gap,
        pointer.y - size.y - gap,
        canvas.top(),
        canvas.bottom() - size.y,
    ] {
        for x in [
            pointer.x + gap,
            pointer.x - size.x - gap,
            canvas.left(),
            canvas.right() - size.x,
        ] {
            let r = clamp(Pos2::new(x, y));
            let overlap = |a: Rect| r.intersect(a).size().max(Vec2::ZERO);
            let mut score = if r.expand(10.).contains(pointer) {
                r.area()
            } else {
                0.
            };
            for &other in avoid {
                let d = overlap(other.expand(3.));
                score += d.x * d.y;
            }
            if score == 0. {
                return r;
            }
            if score < cost {
                cost = score;
                best = r;
            }
        }
    }
    best
}
fn canvas_feedback(p: &egui::Painter, canvas: Rect, pointer: Pos2, text: &str, avoid: &[Rect]) {
    let canvas = canvas.shrink(4.);
    if !canvas.is_positive() {
        return;
    }
    let color = Color32::YELLOW;
    let label = p.layout(
        text.into(),
        egui::FontId::proportional(13.),
        color,
        (canvas.width() - 10.).max(1.),
    );
    let rect = feedback_rect(canvas, pointer, label.size() + Vec2::splat(10.), avoid);
    p.rect_filled(rect, 3., Color32::from_black_alpha(225));
    p.galley(rect.min + Vec2::splat(5.), label, color);
}

fn connection_hint(painter: &egui::Painter, canvas: Rect, pointer: Pos2, text: &str) {
    let label = painter.layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(14.),
        Color32::YELLOW,
    );
    let padding = Vec2::splat(4.);
    let size = label.size() + 2. * padding;
    let max = (canvas.max - size).max(canvas.min);
    let pos = (pointer + Vec2::splat(12.)).clamp(canvas.min, max);
    painter.rect_filled(
        Rect::from_min_size(pos, size),
        3.,
        Color32::from_black_alpha(220),
    );
    painter.galley(pos + padding, label, Color32::YELLOW);
}

fn segment_snap(view: &View, pointer: Pos2, grid: f32, edge: &[Point]) -> Option<(f32, Point)> {
    segment_snap_radius(view, pointer, grid, edge, 5.)
}
fn segment_snap_radius(
    view: &View,
    pointer: Pos2,
    grid: f32,
    edge: &[Point],
    radius: f32,
) -> Option<(f32, Point)> {
    let (a, b) = (edge[0], edge[1]);
    let line = view.screen(b) - view.screen(a);
    let fraction =
        ((pointer - view.screen(a)).dot(line) / line.length_sq().max(f32::EPSILON)).clamp(0., 1.);
    let distance = (view.screen(a) + line * fraction).distance_sq(pointer);
    if distance > radius * radius {
        return None;
    }
    let grid_point = view.native(pointer, grid);
    let dx = (b.x - a.x) as f64;
    let dy = (b.y - a.y) as f64;
    let t = (((grid_point.x - a.x) as f64 * dx + (grid_point.y - a.y) as f64 * dy)
        / (dx * dx + dy * dy).max(1.))
    .clamp(0., 1.);
    let at = wiring::project(a, b, t);
    if a.x != b.x && a.y != b.y && view.screen(at).distance(pointer) > 8. {
        return None;
    }
    Some((distance, at))
}

fn schematic_hotspot_radius(
    state: &ProjectState,
    view: &View,
    pointer: Pos2,
    grid: f32,
    exclude: Option<Id>,
    radius: f32,
) -> Option<Point> {
    let mut nearest: Option<(f32, Point)> = None;
    for label in state
        .schematic
        .labels
        .iter()
        .filter(|l| l.power.is_some() && Some(l.id) != exclude)
    {
        let gap = view.screen(label.position).distance_sq(pointer);
        if gap <= radius * radius && nearest.is_none_or(|(best, _)| gap < best) {
            nearest = Some((gap, label.position));
        }
    }
    for component in &state.schematic.components {
        let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|symbol| symbol.id == component.symbol_id)
        else {
            continue;
        };
        for pin in symbol.pins.iter().filter(|p| !p.hidden) {
            let position = symbol_world(
                component.position,
                pin.position,
                (component.rotation, component.mirrored),
            );
            let gap = view.screen(position).distance_sq(pointer);
            if gap <= radius * radius && nearest.is_none_or(|(best, _)| gap < best) {
                nearest = Some((gap, position));
            }
        }
    }
    for terminal in state.schematic.sheets.iter().flat_map(|s| {
        s.ports
            .iter()
            .chain(s.symbols.iter().flat_map(|sym| &sym.entries))
    }) {
        let gap = view.screen(terminal.position).distance_sq(pointer);
        if gap <= radius * radius && nearest.is_none_or(|(best, _)| gap < best) {
            nearest = Some((gap, terminal.position));
        }
    }
    for wire in state
        .schematic
        .wires
        .iter()
        .filter(|w| Some(w.id) != exclude)
    {
        for position in &wire.vertices {
            let gap = view.screen(*position).distance_sq(pointer);
            if gap <= radius * radius && nearest.is_none_or(|(best, _)| gap < best) {
                nearest = Some((gap, *position));
            }
        }
    }
    for b in buses::lines(state).filter(|b| Some(b.id) != exclude) {
        for &q in &b.vertices {
            let gap = view.screen(q).distance_sq(pointer);
            if gap <= 36. && nearest.is_none_or(|(d, _)| gap < d) {
                nearest = Some((gap, q));
            }
        }
    }
    nearest
        .map(|(_, position)| position)
        .or_else(|| buses::snap_except(state, view, pointer, grid, exclude))
        .or_else(|| {
            state
                .schematic
                .wires
                .iter()
                .filter(|w| Some(w.id) != exclude)
                .flat_map(|wire| wire.vertices.windows(2))
                .filter_map(|edge| segment_snap_radius(view, pointer, grid, edge, radius))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, point)| point)
        })
}

/// Anchor the body-side end of the text just outside the shoulder. All vertical
/// designators read bottom-to-top, independent of which end is the hotspot.
fn pin_number_layout(shoulder: Pos2, hotspot: Pos2, size: Vec2, margin: f32) -> (Pos2, f32, Rect) {
    let outward = (hotspot - shoulder).normalized();
    let vertical = outward.y.abs() > outward.x.abs();
    let along = if vertical {
        Vec2::new(0., -1.)
    } else {
        Vec2::X
    };
    let above = if vertical { -Vec2::X } else { -Vec2::Y };
    let mut origin = shoulder + outward * margin + above * (size.y + margin);
    if outward.dot(along) < 0. {
        origin -= along * size.x;
    }
    let bounds = Rect::from_two_pos(origin, origin + along * size.x - above * size.y);
    let angle = if vertical {
        -std::f32::consts::FRAC_PI_2
    } else {
        0.
    };
    (origin, angle, bounds)
}

/// Measure at a fixed em so pixel rounding never affects sheet layout.
/// Rasterize near the display size to preserve fine strokes at page fit.
struct SheetText {
    bars: Vec<[f32; 2]>,
    color: Color32,
    size: Vec2,
    shape: egui::epaint::TextShape,
}

fn sheet_text(painter: &egui::Painter, text: &str, height: f32, color: Color32) -> SheetText {
    const EM: f32 = 32.;
    let layout = |em| painter.layout_no_wrap(text.into(), egui::FontId::proportional(em), color);
    let size = layout(EM).size() * (height / EM);
    let raster = height.round().clamp(4., 96.);
    let mut shape = egui::epaint::TextShape::new(Pos2::ZERO, layout(raster), color);
    // Keep long strings within their sheet width even when glyph advances
    // round up at small sizes. Short labels need only pixel-level accuracy.
    let width = shape.galley.size().x;
    let factor = if width > raster * 2.0 {
        size.x / width
    } else {
        height / raster
    };
    if (factor - 1.).abs() * width.max(raster) > 0.5 {
        shape.transform(egui::emath::TSTransform::from_scaling(factor));
    }
    SheetText {
        size,
        shape,
        bars: vec![],
        color,
    }
}

impl SheetText {
    fn signal(p: &egui::Painter, name: &str, height: f32, color: Color32, exact: bool) -> Self {
        if !exact {
            return sheet_text(p, name, height, color);
        }
        let caption = eda_engine::publishing::LabelCaption::signal(name);
        let mut text = sheet_text(p, &caption.text, height, color);
        text.bars = caption
            .bars
            .into_iter()
            .map(|b| b.map(|x| x as f32 * height))
            .collect();
        text
    }
    fn paint(mut self, painter: &egui::Painter, origin: Pos2, angle: f32) {
        for bar in self.bars {
            painter.line_segment(
                bar.map(|x| origin + egui::emath::Rot2::from_angle(angle) * Vec2::X * x),
                Stroke::new((self.size.y * 0.065).max(1.), self.color),
            );
        }
        let delta = (self.size - self.shape.galley.size()) * 0.5;
        self.shape.pos = origin + egui::emath::Rot2::from_angle(angle) * delta;
        painter.add(self.shape.with_angle(angle));
    }
}

fn draw_pin_number(
    painter: &egui::Painter,
    view: &View,
    shoulder: Pos2,
    hotspot: Pos2,
    number: &str,
    color: Color32,
) -> Option<Rect> {
    if shoulder == hotspot || number.is_empty() {
        return None;
    }
    let scale = view.camera.scale;
    let text = sheet_text(painter, number, 1.8 * scale, color);
    // Leave room for sloped bodies, contact blades and polarity marks.
    let outward = hotspot - shoulder;
    let shift = (outward.length() - text.size.x - 0.65 * scale).max(0.);
    let (origin, angle, bounds) = pin_number_layout(
        shoulder + outward.normalized() * shift,
        hotspot,
        text.size,
        0.22 * scale,
    );
    text.paint(painter, origin, angle);
    Some(bounds)
}

fn resistor_body(a: Pos2, b: Pos2, iec: bool) -> Vec<Pos2> {
    let axis = b - a;
    let offset = axis.rot90() * 0.16;
    if iec {
        return vec![a - offset, b - offset, b + offset, a + offset, a - offset];
    }
    let mut path = vec![a];
    for i in 0..6 {
        path.push(
            a + axis * ((2 * i + 1) as f32 / 12.) + if i % 2 == 0 { offset } else { -offset },
        );
    }
    path.push(b);
    path
}

fn draw_symbol(
    painter: &egui::Painter,
    view: &View,
    symbol: &eda_model::Symbol,
    position: Point,
    rotation: (u16, bool),
    labels: (&str, &str, Option<&eda_model::schematic::PartOptions>),
    highlight: Option<Color32>,
) -> (Vec<Rect>, [Option<Rect>; 2]) {
    let (mut numbers, captions, hits, _) = draw_symbol_with_leads(
        painter,
        view,
        symbol,
        position,
        rotation,
        labels,
        (highlight, None),
    );
    numbers.extend(hits.into_iter().map(|h| h.rect));
    (numbers, captions)
}

type SymbolHits = (
    Vec<Rect>,
    [Option<Rect>; 2],
    Vec<captions::Hit>,
    Vec<(Id, Rect)>,
);
fn draw_symbol_with_leads(
    painter: &egui::Painter,
    view: &View,
    symbol: &eda_model::Symbol,
    position: Point,
    rotation: (u16, bool),
    labels: (&str, &str, Option<&eda_model::schematic::PartOptions>),
    (highlight, leads): (
        Option<Color32>,
        Option<(Id, &eda_engine::alignment::PinLeads)>,
    ),
) -> SymbolHits {
    let mut pin_names = Vec::new();
    let mut numbers = Vec::new();
    let mut captions = [None; 2];
    let (designator, value, options) = labels;
    let designator = if options.is_some_and(|o| o.hide_designator) {
        ""
    } else {
        designator
    };
    let value = if options.is_some_and(|o| o.hide_value) {
        ""
    } else {
        value
    };
    let iec = options.map(|o| o.symbol_mode).unwrap_or_default().iec(
        painter
            .ctx()
            .data(|d| d.get_temp(egui::Id::unique("IEC symbols")))
            .unwrap_or(false),
    );
    let display = eda_engine::generic::display_symbol(symbol, iec);
    let placed = eda_engine::pin_functions::placed(&display, options);
    let symbol = placed.as_ref();
    let palette = Palette::get(painter);
    let highlight = highlight.or_else(|| {
        options
            .and_then(|o| o.generic.as_ref())
            .filter(|g| !g.reviewed)
            .map(|_| Color32::from_rgb(210, 43, 43))
    });
    let ink = palette::Ink {
        palette,
        local: options.and_then(|o| o.local_colors),
        highlight,
    };
    let color = ink.pin();
    let corners = symbol_body_corners(&display);
    let generated = display.artwork.is_empty() && display.annotations.is_empty();
    if let [a, b] = symbol.pins.as_slice()
        && (symbol.id == eda_engine::sourcing::FIXED_SYMBOL_ID
            || generated
                && (eda_engine::appearance::resistor(symbol)
                    || eda_engine::appearance::resistor_reference(designator)))
        && !a.hidden
        && !b.hidden
        && a.position != b.position
    {
        let [start, end] =
            [a, b].map(|pin| view.screen(symbol_world(position, pin.position, rotation)));
        let left = start.lerp(end, 0.25);
        let right = start.lerp(end, 0.75);
        painter.line(
            resistor_body(left, right, iec),
            Stroke::new((view.camera.scale * 0.16).max(1.), ink.lines()),
        );
        for (pin, at, shoulder) in [(a, start, left), (b, end, right)] {
            if !symbol.artwork.iter().any(|g| g.id == pin.id) {
                painter.line_segment([at, shoulder], Stroke::new(1.2, color));
            }
            painter.circle_filled(at, 3., color);
            if !symbol.display.pin_text.contains_key(&pin.id)
                && let Some(bounds) = draw_pin_number(
                    painter,
                    view,
                    shoulder,
                    at,
                    &pin.number,
                    ink.color(palette.number),
                )
            {
                numbers.push(bounds);
            }
        }
    } else if generated {
        painter.add(egui::Shape::convex_polygon(
            corners
                .into_iter()
                .map(|point| view.screen(symbol_world(position, point, rotation)))
                .collect(),
            if eda_engine::appearance::resistor(symbol)
                || eda_engine::appearance::resistor_reference(designator)
            {
                Color32::TRANSPARENT
            } else {
                ink.body()
            },
            Stroke::new(1.5, ink.lines()),
        ));
        for pin in symbol.pins.iter().filter(|p| !p.hidden) {
            let hotspot = view.screen(symbol_world(position, pin.position, rotation));
            let shoulder_local = Point::new(
                pin.position.x.clamp(corners[0].x, corners[2].x),
                pin.position.y.clamp(corners[0].y, corners[2].y),
            );
            let shoulder = view.screen(symbol_world(position, shoulder_local, rotation));
            if !symbol.artwork.iter().any(|g| g.id == pin.id) {
                painter.line_segment([hotspot, shoulder], Stroke::new(1.2, color));
            }
            painter.circle_filled(hotspot, 3.0, color);
            if !symbol.display.pin_text.contains_key(&pin.id)
                && let Some(bounds) = draw_pin_number(
                    painter,
                    view,
                    shoulder,
                    hotspot,
                    &pin.number,
                    ink.color(palette.number),
                )
            {
                numbers.push(bounds);
            }
        }
    }
    if !generated || !symbol.display.pin_text.is_empty() || !symbol.artwork.is_empty() {
        super::symbol_art::artwork(
            painter,
            symbol,
            |p| view.screen(symbol_world(position, p, rotation)),
            view.camera.scale / NATIVE_PER_MM,
            &ink,
        );
        for text in &symbol.annotations {
            super::symbol_art::draw_symbol_text(
                painter,
                text,
                view.screen(symbol_world(position, text.position, rotation)),
                text.height as f32 / NATIVE_PER_MM * view.camera.scale,
                rotation,
                color,
            );
        }
        for pin in symbol
            .pins
            .iter()
            .filter(|p| !p.hidden && (!generated || symbol.display.pin_text.contains_key(&p.id)))
        {
            let at = view.screen(symbol_world(position, pin.position, rotation));
            if let Some(bubble) = &pin.inversion {
                let center = view.screen(symbol_world(position, bubble.center, rotation));
                painter.circle_stroke(
                    center,
                    bubble.radius as f32 / NATIVE_PER_MM * view.camera.scale,
                    Stroke::new((0.15 * view.camera.scale).max(0.8), color),
                );
            }
            if let Some(labels) = eda_engine::parameters::pin_labels(symbol, pin, rotation) {
                if let Some(end) = pin.shoulder() {
                    painter.line_segment(
                        [at, view.screen(symbol_world(position, end, rotation))],
                        Stroke::new((0.15 * view.camera.scale).max(0.8), color),
                    );
                }
                for (name, label) in labels {
                    let color = ink.color(label.font.color.unwrap_or(if name {
                        palette.name
                    } else {
                        palette.number
                    }));
                    let point =
                        Point::new(position.x + label.offset.x, position.y + label.offset.y);
                    let rect = symbol_fields::paint(
                        painter,
                        view.screen(point),
                        view.camera.scale,
                        &label,
                        color,
                    );
                    numbers.push(rect);
                    if name && !symbol.functions(pin).is_empty() {
                        painter.rect_stroke(
                            rect.expand(1.),
                            3.,
                            Stroke::new(1., Color32::from_rgb(0, 172, 208)),
                            egui::StrokeKind::Outside,
                        );
                        pin_names.push((pin.id, rect));
                    }
                }
                painter.circle_filled(at, 2., color);
                continue;
            }
            // Imported pin leads are stored as two-point artwork strokes
            // beginning at the electrical hotspot.
            if let Some(end) =
                pin.shoulder().or_else(|| {
                    symbol.artwork.iter().rev().find_map(|stroke| {
                        match stroke.vertices.as_slice() {
                            [start, end]
                                if !stroke.filled && *start == pin.position && start != end =>
                            {
                                Some(*end)
                            }
                            _ => None,
                        }
                    })
                })
            {
                let lead_end = view.screen(symbol_world(position, end, rotation));
                if pin.lead.is_some() {
                    painter.line_segment(
                        [at, lead_end],
                        Stroke::new((0.15 * view.camera.scale).max(0.8), color),
                    );
                }
                let shoulder = if let Some(bubble) = &pin.inversion {
                    let center = view.screen(symbol_world(position, bubble.center, rotation));
                    center + (center - lead_end)
                } else {
                    lead_end
                };
                if let Some(bounds) = draw_pin_number(
                    painter,
                    view,
                    lead_end,
                    at,
                    &pin.number,
                    ink.color(palette.number),
                ) {
                    numbers.push(bounds);
                }
                if let Some(offset) = symbol.pin_name_offset.or(pin.lead.map(|_| 200_000))
                    && !pin.name.is_empty()
                    && pin.name != "~"
                {
                    let inward = (shoulder - at).normalized();
                    let vertical = inward.y.abs() > inward.x.abs();
                    let along = if vertical { -Vec2::Y } else { Vec2::X };
                    let negated = pin
                        .name
                        .strip_prefix("~{")
                        .and_then(|s| s.strip_suffix('}'))
                        .filter(|s| !s.contains(['{', '}']));
                    let text = sheet_text(
                        painter,
                        negated.unwrap_or(&pin.name),
                        1.27 * view.camera.scale,
                        ink.color(palette.name),
                    );
                    let size = text.size;
                    let mut origin = shoulder
                        + inward * (offset as f32 / NATIVE_PER_MM * view.camera.scale)
                        - if vertical { Vec2::X } else { Vec2::Y } * (size.y * 0.5);
                    if inward.dot(along) < 0. {
                        origin -= along * size.x;
                    }
                    let angle = if vertical {
                        -std::f32::consts::FRAC_PI_2
                    } else {
                        0.
                    };
                    if negated.is_some() {
                        painter.line_segment(
                            [origin, origin + along * size.x],
                            Stroke::new(1., ink.color(palette.name)),
                        );
                    }
                    text.paint(painter, origin, angle);
                }
            }
            painter.circle_filled(at, 2.0, color);
        }
    }
    let (styled, mut hits) =
        symbol_fields::draw_fields(painter, view, symbol, position, rotation, labels, &ink);
    let label_bounds =
        Rect::from_points(&corners.map(|p| view.screen(symbol_world(position, p, rotation))));
    let scale = view.camera.scale;
    let extent = |r: Rect| [r.left(), r.top(), r.right(), r.bottom()].map(f64::from);
    let mut obstacles = numbers.iter().copied().map(extent).collect::<Vec<_>>();
    for pin in symbol.pins.iter().filter(|p| !p.hidden) {
        let point = symbol_world(position, pin.position, rotation);
        let at = view.screen(point);
        obstacles.push(extent(Rect::from_center_size(
            at,
            Vec2::splat(if generated { 6. } else { 4. }),
        )));
        if let Some((sheet, index)) = leads {
            for (end, radius) in index.at(sheet, point) {
                obstacles.push(extent(
                    Rect::from_two_pos(at, view.screen(end)).expand(radius as f32 * scale),
                ));
            }
        }
    }
    let mut fields = [
        (
            designator,
            2.25,
            ink.color(palette.designator),
            options.and_then(|o| o.designator_offset),
        ),
        (
            value,
            2.,
            ink.color(palette.value),
            options.and_then(|o| o.value_offset),
        ),
    ]
    .into_iter()
    .enumerate()
    .collect::<Vec<_>>();
    fields.sort_by_key(|(_, (_, _, _, offset))| offset.is_none());
    for (idx, (text, height, ink, offset)) in fields {
        if styled[idx] || text.is_empty() {
            continue;
        }
        let shape = sheet_text(painter, text, height * scale, ink);
        let size = shape.size;
        let rect = if let Some(offset) = offset {
            Rect::from_center_size(view.screen(symbol_world(position, offset, rotation)), size)
        } else {
            // Keep automatic captions clear of vertical pin numbers.
            let gap = 0.5 * scale;
            let mut origin = if idx == 0 {
                label_bounds.left_top() - Vec2::new(0., gap + size.y)
            } else {
                label_bounds.left_bottom() + Vec2::new(0., gap)
            };
            let bounds = Rect::from_min_size(origin, size);
            origin.x = eda_engine::alignment::caption_left(
                extent(bounds),
                &obstacles,
                f64::from(scale * 0.45),
            ) as f32;
            Rect::from_min_size(origin, size)
        };
        let local = options.and_then(|o| {
            if idx == 0 {
                o.designator_rotation
            } else {
                o.value_rotation
            }
        });
        let painted = captions::paint(
            painter,
            shape,
            rect,
            eda_engine::commands::caption_rotation(local, rotation.0, rotation.1),
        );
        obstacles.push(extent(painted));
        captions[idx] = Some(painted);
    }
    if let Some(comment) = options.and_then(|o| o.visible_comment()) {
        let shape = sheet_text(painter, comment, 2. * scale, ink.color(palette.value));
        let mut origin = label_bounds.left_bottom() + Vec2::Y * scale * 0.5;
        if let Some(value) = captions[1]
            && options.is_none_or(|o| o.value_offset.is_none())
        {
            origin.y = value.bottom() + scale * 0.5;
        }
        origin.x = eda_engine::alignment::caption_left(
            extent(Rect::from_min_size(origin, shape.size)),
            &obstacles,
            f64::from(scale * 0.45),
        ) as f32;
        hits.push(captions::Hit::new(
            view,
            (Id::nil(), captions::CaptionField::Comment),
            Rect::from_min_size(origin, shape.size),
            position,
            rotation,
            None,
            None,
        ));
        shape.paint(painter, origin, 0.);
    }
    (numbers, captions, hits, pin_names)
}
fn caption_options(ui: &mut egui::Ui, o: &mut eda_model::schematic::PartOptions) -> bool {
    let mut designator = !o.hide_designator;
    let mut value = !o.hide_value;
    let mut comment = o.visible_comment().is_some();
    let mut changed = ui.checkbox(&mut designator, "Show Designator").changed();
    changed |= ui.checkbox(&mut value, "Show Value").changed();
    changed |= ui.checkbox(&mut comment, "Show Comment").changed();
    o.hide_designator = !designator;
    o.hide_value = !value;
    if comment {
        let edit = ui.text_edit_singleline(o.comment.get_or_insert_with(|| "Comment".to_owned()));
        changed |= edit.changed();
    }
    o.hide_comment = o.comment.is_some() && !comment;
    changed
}

// Split the simple board outline at its vertex heights. Within each band the
// paired boundary edges form trapezoids, including on boards with inward notches.
fn board_fill(outline: &[Pos2], color: Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    let mut heights: Vec<_> = outline.iter().map(|p| p.y).collect();
    heights.sort_by(f32::total_cmp);
    heights.dedup();
    for band in heights.windows(2) {
        let (top, bottom) = (band[0], band[1]);
        let mut edges: Vec<_> = outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .filter_map(|(&a, &b)| {
                if a.y == b.y || a.y.min(b.y) > top || a.y.max(b.y) < bottom {
                    return None;
                }
                let x = |y| a.x + (b.x - a.x) * ((y - a.y) / (b.y - a.y));
                Some((x(top), x(bottom)))
            })
            .collect();
        edges.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        for pair in edges.as_chunks::<2>().0 {
            let base = mesh.vertices.len() as u32;
            for p in [
                Pos2::new(pair[0].0, top),
                Pos2::new(pair[1].0, top),
                Pos2::new(pair[1].1, bottom),
                Pos2::new(pair[0].1, bottom),
            ] {
                mesh.colored_vertex(p, color);
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
    }
    mesh
}

fn draw_grid(painter: &egui::Painter, view: &View, grid_mm: f32, fine: Color32, coarse: Color32) {
    let step = pcb_pitch(grid_mm);
    let origin = view.pcb_origin.unwrap_or_default();
    let snap_pixels = step as f32 / NATIVE_PER_MM * view.camera.scale;
    let stride = grid_display_stride(snap_pixels);
    let dot_step = step * stride as f64;
    let dot_pixels = snap_pixels * stride as f32;
    let radius = (0.75 + (dot_pixels - 16.0) / 80.0).clamp(0.75, 1.35);
    let world = Rect::from_two_pos(
        view.world_mm(view.rect.min).to_pos2(),
        view.world_mm(view.rect.max).to_pos2(),
    );
    let upper_left = world.min;
    let lower_right = world.max;
    let range = |min: f32, max: f32, offset: i64| {
        let index = |mm: f32| {
            ((f64::from(mm) * 50_000_000. / 127. - offset as f64) / dot_step).floor() as i64
        };
        index(min)..=index(max) + 1
    };
    for ix in range(upper_left.x, lower_right.x, origin.x) {
        for iy in range(upper_left.y, lower_right.y, origin.y) {
            let point = view.screen(Point::new(
                grid_coordinate(origin.x, dot_step, ix),
                grid_coordinate(origin.y, dot_step, iy),
            ));
            if view.rect.contains(point) {
                let major = ix.rem_euclid(5) == 0 && iy.rem_euclid(5) == 0;
                painter.circle_filled(
                    point,
                    if major { radius + 0.35 } else { radius },
                    if major { coarse } else { fine },
                );
            }
        }
    }
}

/// Show fewer snap-grid points at overview scale without changing placement snap.
fn grid_display_stride(snap_pixels: f32) -> i64 {
    if !snap_pixels.is_finite() || snap_pixels <= 0.0 {
        return 1;
    }
    let mut decade = 1_i64;
    for _ in 0..17 {
        for multiplier in [1_i64, 2, 5] {
            let stride = decade * multiplier;
            if snap_pixels * stride as f32 >= 18.0 {
                return stride;
            }
        }
        decade *= 10;
    }
    decade
}

fn label_ink_penalty(
    rect: Rect,
    state: &ProjectState,
    view: &View,
    placed_labels: &[Rect],
) -> usize {
    let mut penalty = placed_labels
        .iter()
        .filter(|other| rect.intersects(**other))
        .count()
        * 3;
    // Panning or zooming past the canvas edge must not flip a label.
    let scale = view.camera.scale;
    let inner = rect.shrink(0.12 * scale);
    for wire in &state.schematic.wires {
        for pair in wire.vertices.windows(2) {
            let a = view.screen(pair[0]);
            let b = view.screen(pair[1]);
            if (a.x - b.x).abs() < 0.01 * scale {
                if a.x > inner.left()
                    && a.x < inner.right()
                    && a.y.max(b.y) > inner.top()
                    && a.y.min(b.y) < inner.bottom()
                {
                    penalty += 2;
                }
            } else if (a.y - b.y).abs() < 0.01 * scale
                && a.y > inner.top()
                && a.y < inner.bottom()
                && a.x.max(b.x) > inner.left()
                && a.x.min(b.x) < inner.right()
            {
                penalty += 2;
            }
        }
    }
    for component in &state.schematic.components {
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|symbol| symbol.id == component.symbol_id)
        {
            let corners: Vec<_> = symbol_body_corners(symbol)
                .into_iter()
                .map(|local| {
                    view.screen(symbol_world(
                        component.position,
                        local,
                        (component.rotation, component.mirrored),
                    ))
                })
                .collect();
            if inner.intersects(Rect::from_points(&corners).expand(0.25 * scale)) {
                penalty += 5;
            }
        }
    }
    penalty
}

fn draw_schematic(
    painter: &egui::Painter,
    state: &ProjectState,
    view: &View,
    selected: &Selection,
    variant_id: Option<Id>,
    display: (bool, &wire_settings::Settings),
    net_color: impl Fn(Id) -> Option<[u8; 3]>,
) -> captions::SheetHits {
    let (numeric_suffix, settings) = display;
    let mut captions = Vec::new();
    let mut pin_names = Vec::new();
    let palette = Palette::get(painter);
    if let Some(sheet) = state.schematic.sheets.first() {
        drawing::paint(painter, view, sheet);
        for note in &sheet.notes {
            drawing::render::note(painter, view, sheet, note, rgb(palette.value), true);
        }
    }
    buses::paint(painter, state, view, selected, &net_color, settings.dots);
    let mut tinted = HashMap::new();
    for wire in &state.schematic.wires {
        let tint = net_color(wire.id);
        if let Some(c) = tint {
            tinted.extend(wire.vertices.iter().map(|p| ((wire.sheet_id, *p), c)));
        }
        let selected_wire = selected.contains(wire.id);
        for pair in wire.vertices.windows(2) {
            painter.line_segment(
                [view.screen(pair[0]), view.screen(pair[1])],
                Stroke::new(
                    wire.width_um
                        .map_or(2., |w| (f32::from(w) * view.camera.scale / 1000.).max(1.)),
                    if selected_wire {
                        Color32::from_rgb(203, 92, 0)
                    } else {
                        rgb(tint.or(wire.color).unwrap_or(palette.wire))
                    },
                ),
            );
        }
        if selected_wire {
            for vertex in &wire.vertices {
                painter.circle_filled(view.screen(*vertex), 3.5, Color32::from_rgb(203, 92, 0));
            }
        }
    }
    if settings.crossover {
        wire_settings::crossovers(
            painter,
            state,
            view,
            palette.wire,
            state
                .schematic
                .sheets
                .first()
                .and_then(|s| s.page.appearance.paper)
                .unwrap_or(palette.paper),
        );
    }
    for junction in &state.schematic.junctions {
        painter.circle_filled(
            view.screen(junction.position),
            4.0,
            rgb(net_color(junction.id).unwrap_or(palette.junction)),
        );
    }
    let leads = eda_engine::alignment::PinLeads::new(&state.schematic);
    let mut placed_labels = Vec::new();
    let variant = variant_id.and_then(|id| state.manifest.variants.get(&id));
    for component in &state.schematic.components {
        let color = selected
            .contains(component.id)
            .then_some(Color32::from_rgb(203, 92, 0));
        if let Some(symbol) = state
            .symbols
            .symbols
            .iter()
            .find(|symbol| symbol.id == component.symbol_id)
        {
            let (numbers, fields, styled, names) = draw_symbol_with_leads(
                painter,
                view,
                symbol,
                component.position,
                (component.rotation, component.mirrored),
                (
                    &state.symbols.displayed_reference(
                        symbol,
                        &component.designator,
                        numeric_suffix,
                    ),
                    eda_engine::variants::effective(
                        variant,
                        component.physical_id(),
                        &component.value,
                    )
                    .1,
                    Some(&component.part_options),
                ),
                (color, Some((component.sheet_id, &leads))),
            );
            pin_names.extend(names.into_iter().map(|(pin, r)| (component.id, pin, r)));
            placed_labels.extend(numbers);
            for mut h in styled {
                h.id = component.id;
                placed_labels.push(h.rect);
                captions.push(h);
            }
            for (field, bounds) in [
                captions::CaptionField::Designator,
                captions::CaptionField::Value,
            ]
            .into_iter()
            .zip(fields)
            {
                if let Some(rect) = bounds {
                    let o = &component.part_options;
                    let (offset, angle) = if field == captions::CaptionField::Designator {
                        (o.designator_offset, o.designator_rotation)
                    } else {
                        (o.value_offset, o.value_rotation)
                    };
                    captions.push(captions::Hit::new(
                        view,
                        (component.id, field),
                        rect,
                        component.position,
                        (component.rotation, component.mirrored),
                        offset,
                        angle,
                    ));
                    placed_labels.push(rect);
                }
            }
            if !eda_engine::variants::population(
                variant,
                component.physical_id(),
                &component.value,
                component.part_options.dnp,
            )
            .0
            {
                let points = symbol_body_corners(symbol).map(|at| {
                    view.screen(symbol_world(
                        component.position,
                        at,
                        (component.rotation, component.mirrored),
                    ))
                });
                variants::mark_absent(painter, Rect::from_points(&points));
            }
        }
    }
    if settings.dots {
        for (sheet, point) in eda_engine::connectivity::schematic_junctions(state) {
            let override_color = tinted.get(&(sheet, point)).copied();
            painter.circle_filled(
                view.screen(point),
                4.,
                rgb(override_color.unwrap_or(palette.junction)),
            );
        }
    }
    let mut layout = eda_engine::publishing::LabelLayout::default();
    let mut hit_rects = Vec::with_capacity(state.schematic.labels.len());
    for label in &state.schematic.labels {
        let anchor = view.screen(label.position);
        let label_color =
            rgb(net_color(label.id)
                .or(label.color)
                .unwrap_or(if label.power.is_some() {
                    palette.power
                } else {
                    palette.label
                }));
        if let Some(port) = &label.power {
            let (rect, caption) = net_labels::power_glyph(
                painter,
                anchor,
                view.camera.scale,
                port,
                &label.name,
                label_color,
                state.manifest.exact_names(),
            );
            if selected.contains(label.id) {
                for d in [Vec2::new(3.5, 3.5), Vec2::new(3.5, -3.5)] {
                    painter.line_segment([anchor - d, anchor + d], Stroke::new(1.25, Color32::RED));
                }
            }
            if port.hide_name || !caption.is_positive() {
                placed_labels.push(rect);
                hit_rects.push((label.id, rect));
                continue;
            }
            placed_labels.extend([rect, caption]);
            captions.push(captions::Hit::new(
                view,
                (label.id, captions::CaptionField::Power),
                caption,
                label.position,
                ((360 - port.rotation % 360) % 360, port.mirrored),
                port.caption_offset.or_else(|| {
                    port.custom
                        .as_ref()?
                        .symbol
                        .display
                        .fields
                        .iter()
                        .find(|f| f.key == "Value")
                        .map(|f| f.offset)
                }),
                port.caption_rotation.or_else(|| {
                    port.custom
                        .as_ref()?
                        .symbol
                        .display
                        .fields
                        .iter()
                        .find(|f| f.key == "Value")
                        .map(|f| f.rotation)
                }),
            ));
            hit_rects.push((label.id, rect));
            continue;
        }
        let harness = eda_engine::bus::Harness::fields(&label.name)
            .filter(|_| eda_engine::bus::label(state, label))
            .map(|h| h.caption());
        let label_color = if harness.is_some() {
            let c = if selected.contains(label.id) {
                Color32::from_rgb(203, 92, 0)
            } else {
                buses::INK
            };
            buses::connector(painter, anchor, c);
            hit_rects.push((
                label.id,
                Rect::from_center_size(anchor, Vec2::new(18., 14.)),
            ));
            c
        } else {
            label_color
        };
        let caption = eda_engine::publishing::LabelCaption::new(state, label);
        let name = &caption.text;
        let placement = layout.place(state, label, name);
        let text = sheet_text(
            painter,
            name,
            placement.height as f32 * view.camera.scale,
            label_color,
        );
        let gap = placement.gap as f32 * view.camera.scale;
        let rect = if harness.is_some() && label.style == Default::default() {
            let origin = buses::caption_origin(state, view, &placed_labels, anchor, text.size, gap);
            let rect = Rect::from_min_size(origin, text.size);
            text.paint(painter, origin, 0.);
            rect
        } else {
            net_labels::paint(
                painter,
                (text, &caption.bars),
                anchor,
                label.style,
                placement,
                label_color,
                view.camera.scale,
            )
        };
        placed_labels.push(rect);
        hit_rects.push((label.id, rect));
    }
    captions::SheetHits {
        pin_names,
        labels: hit_rects,
        captions,
    }
}

#[derive(Clone, Copy)]
struct PcbViewOptions<'a> {
    swatches: &'a HashMap<u64, Color32>,
    inner: u64,
    colors: &'a HashMap<Id, Color32>,
    hide_colors: bool,
    dim: u8,
    probes: Option<eda_engine::testpoints::Stage>,
    variant: Option<Id>,
    annotations: [bool; 3],
    mask: [bool; 2],
    paste: [bool; 2],
    designators: bool,
    plotted: bool,
    assembly_overlay: bool,
    comments: bool,
    top: bool,
    bottom: bool,
    connections: bool,
    highlight: Option<Id>,
    active: Layer,
    mode: LayerMode,
}

impl PcbViewOptions<'_> {
    fn visible(self) -> u64 {
        self.inner | u64::from(self.top) | (u64::from(self.bottom) << 1)
    }
    fn override_color(self, net: Id) -> Option<Color32> {
        if self.hide_colors {
            return None;
        }
        self.colors.get(&net).copied()
    }
    fn net_color(self, layer: Layer, net: Option<Id>) -> Color32 {
        let normal = net
            .and_then(|id| self.override_color(id))
            .unwrap_or_else(|| {
                self.swatches
                    .get(&layer.bit())
                    .copied()
                    .unwrap_or_else(|| pcb_copper_color(layer))
            });
        if self.highlight.is_some() && self.highlight != net {
            normal.gamma_multiply(1. - f32::from(self.dim) / 100.)
        } else {
            normal
        }
    }
    fn color(self, layer: Layer, c: Color32) -> Color32 {
        if layer != self.active {
            self.mode.color(c)
        } else {
            c
        }
    }
}
// A circular Gerber aperture sweeps a disk along each segment, including its ends.
fn draw_track_segment(painter: &egui::Painter, segment: [Pos2; 2], width: f32, color: Color32) {
    painter.line_segment(segment, Stroke::new(width, color));
    for end in segment {
        painter.circle_filled(end, width * 0.5, color);
    }
}

fn draw_pcb(
    painter: &egui::Painter,
    state: &ProjectState,
    view: &View,
    selected: &Selection,
    ratsnest: &[(Id, Point, Point)],
    options: PcbViewOptions,
) {
    if options.connections {
        for (net, start, end) in ratsnest {
            painter.line_segment(
                [view.screen(*start), view.screen(*end)],
                Stroke::new(
                    1.0,
                    options
                        .colors
                        .get(net)
                        .copied()
                        .unwrap_or(Color32::from_rgb(180, 180, 90)),
                ),
            );
        }
    }
    for pair in state.pcb.board.outline.windows(2) {
        painter.line_segment(
            [view.screen(pair[0]), view.screen(pair[1])],
            Stroke::new(2.0, Color32::WHITE),
        );
    }
    if let (Some(first), Some(last)) = (
        state.pcb.board.outline.first(),
        state.pcb.board.outline.last(),
    ) {
        painter.line_segment(
            [view.screen(*last), view.screen(*first)],
            Stroke::new(2.0, Color32::WHITE),
        );
    }
    primitive::draw(painter, state, view, options);
    // Painter clips can be smaller than the viewport, e.g. in a split pane.
    // Preserve two physical pixels for antialiasing and pixel alignment.
    let clip = painter
        .clip_rect()
        .expand(2. / painter.ctx().pixels_per_point());
    for layer in stack::paint_order(state, options) {
        for track in state.pcb.tracks.iter().filter(|track| track.layer == layer) {
            let color = if selected.contains(track.id) {
                Color32::YELLOW
            } else {
                options.color(layer, options.net_color(layer, Some(track.net_id)))
            };
            let width = (track.width as f32 / NATIVE_PER_MM * view.camera.scale).max(1.0);
            let bounds = clip.expand(width * 0.5);
            for pair in track.vertices.windows(2) {
                let segment = [view.screen(pair[0]), view.screen(pair[1])];
                if bounds.intersects(Rect::from_two_pos(segment[0], segment[1])) {
                    draw_track_segment(painter, segment, width, color);
                }
            }
        }
    }
}

fn draw_pcb_components(
    painter: &egui::Painter,
    state: &ProjectState,
    view: &View,
    selected: &Selection,
    options: PcbViewOptions,
) -> Vec<(Id, Rect)> {
    let shapes = eda_engine::geometry::copper(state);
    let mut by_id: HashMap<_, _> = shapes
        .iter()
        .copied()
        .map(|shape| (shape.object_id, shape))
        .collect();
    for id in state.pcb.board.placement.inner.keys() {
        if let Some(c) = by_id.get_mut(id)
            && let Some(active) = shapes
                .iter()
                .find(|x| x.object_id == *id && x.layers & options.active.bit() != 0)
        {
            c.shape = active.shape;
        }
    }
    for o in &state.pcb.board.primitives {
        if let Some((_, diameter)) = o.lands_um.iter().find(|(l, _)| *l == options.active)
            && let Some(c) = by_id.get_mut(&o.id)
        {
            c.shape = eda_engine::geometry::Shape::Circle(
                o.points[0].into(),
                eda_model::stack::native_um(*diameter) as f64 / 2.,
            );
        } else if !o.lands_um.is_empty()
            && let Some(c) = by_id.get_mut(&o.id)
        {
            c.shape = eda_engine::geometry::Shape::Circle(o.points[0].into(), o.width as f64 / 2.);
        }
    }
    let pads = || {
        state
            .pcb
            .pads
            .iter()
            .filter_map(|pad| by_id.get(&pad.id))
            .chain(
                state
                    .pcb
                    .board
                    .primitives
                    .iter()
                    .filter(|p| p.land())
                    .filter_map(|p| by_id.get(&p.id)),
            )
    };
    draw_pcb_pads(
        state,
        painter,
        view,
        options,
        pads().filter(|pad| pad.layers & 3 != 3),
    );
    draw_footprint_details(painter, state, view, options, false);
    let labels = draw_pcb_overlay(painter, state, view, selected, &by_id, options);
    primitive::drawings(painter, state, view, options.annotations);
    draw_pcb_pads(
        state,
        painter,
        view,
        options,
        pads().filter(|pad| pad.layers & 3 == 3),
    );
    draw_footprint_details(painter, state, view, options, true);
    if options.visible() != 0 {
        for via in &state.pcb.vias {
            if state.pcb.board.expand(via.layer_mask) & options.visible() == 0 {
                continue;
            }
            let center = view.screen(via.position);
            if let Some(land) = by_id.get(&via.id)
                && land.layers & options.visible() == 0
            {
                painter.circle_filled(
                    center,
                    (via.drill as f32 / NATIVE_PER_MM * view.camera.scale / 2.).max(1.),
                    Color32::from_rgb(25, 47, 42),
                );
                continue;
            }
            let via_color = options
                .override_color(via.net_id)
                .unwrap_or(Color32::from_rgb(235, 190, 90));
            let color = if options.highlight.is_some_and(|id| id != via.net_id) {
                via_color.gamma_multiply(1. - f32::from(options.dim) / 100.)
            } else {
                via_color
            };
            painter.circle_filled(
                center,
                (state
                    .pcb
                    .board
                    .via_type(via.layer_mask)
                    .map_or(via.diameter, |v| v.diameter(options.active, via.diameter))
                    as f32
                    / NATIVE_PER_MM
                    * view.camera.scale
                    / 2.0)
                    .max(2.0),
                color,
            );
            painter.circle_filled(
                center,
                (via.drill as f32 / NATIVE_PER_MM * view.camera.scale / 2.0).max(1.0),
                Color32::from_rgb(25, 47, 42),
            );
        }
    }
    if options.mask.iter().chain(&options.paste).any(|v| *v) {
        let rules = eda_engine::checks::constraints(state);
        for (i, visible, expansion, paste, color) in [
            (
                1,
                options.mask[1],
                rules.bottom_mask_expansion,
                false,
                Color32::from_rgb(107, 181, 255),
            ),
            (
                0,
                options.mask[0],
                rules.top_mask_expansion,
                false,
                Color32::from_rgb(210, 105, 230),
            ),
            (
                1,
                options.paste[1],
                rules.bottom_paste_expansion,
                true,
                Color32::from_rgb(120, 213, 183),
            ),
            (
                0,
                options.paste[0],
                rules.top_paste_expansion,
                true,
                Color32::from_rgb(220, 220, 210),
            ),
        ] {
            if !visible || (options.mode == LayerMode::Hide && COPPER_LAYERS[i] != options.active) {
                continue;
            }
            let expansion = expansion.unwrap_or_default();
            let openings = if paste {
                let variant = options
                    .variant
                    .and_then(|id| state.manifest.variants.get(&id));
                eda_engine::solder_mask::variant_paste_openings(
                    state,
                    &shapes,
                    1 << i,
                    expansion,
                    variant,
                )
            } else {
                eda_engine::solder_mask::openings(state, &shapes, 1 << i, expansion)
            };
            {
                let variant = options
                    .variant
                    .and_then(|id| state.manifest.variants.get(&id));
                for path in eda_engine::solder_mask::process_artwork(state, 1 << i, paste, variant)
                {
                    let points = path.vertices.iter().map(|&p| view.screen(p)).collect();
                    super::symbol_art::draw_stroke(
                        painter,
                        &path,
                        points,
                        Stroke::new(
                            path.width as f32 / NATIVE_PER_MM * view.camera.scale,
                            color.gamma_multiply(0.5),
                        ),
                    );
                }
            }
            for land in openings {
                draw_land(
                    painter,
                    view,
                    land.shape,
                    color.gamma_multiply(0.22),
                    Stroke::new(1., color),
                    0.,
                );
            }
        }
    }
    for area in eda_engine::keepout::placed(state) {
        if area.layers & options.visible() != 0 {
            painter.add(egui::Shape::closed_line(
                area.contour.into_iter().map(|p| view.screen(p)).collect(),
                Stroke::new(1., Color32::from_rgb(205, 112, 190)),
            ));
        }
    }
    for hole in eda_engine::geometry::nonplated_holes(state) {
        let radius = hole.diameter as f32 * view.camera.scale / (2.0 * NATIVE_PER_MM);
        painter.circle(
            view.screen(hole.position),
            radius.max(1.0),
            Color32::from_rgb(25, 47, 42),
            Stroke::new(
                1.0,
                if selected.contains(hole.id) {
                    Color32::YELLOW
                } else {
                    Color32::LIGHT_GRAY
                },
            ),
        );
    }
    if let Some(stage) = options.probes {
        let bottom = options.active == Layer::BottomCopper;
        if (bottom && options.bottom) || (!bottom && options.top) {
            let i = stage.index(bottom);
            let stroke = Stroke::new(1.5, Color32::from_rgb(108, 242, 222));
            for id in state
                .pcb
                .pads
                .iter()
                .filter(|p| p.testpoints[i])
                .map(|p| p.id)
                .chain(
                    state
                        .pcb
                        .vias
                        .iter()
                        .filter(|p| p.testpoints[i])
                        .map(|p| p.id),
                )
            {
                if let Some(shape) = by_id.get(&id) {
                    let at = view.screen(shape.shape.center());
                    painter.circle_stroke(at, 7., stroke);
                    painter.line_segment([at - Vec2::X * 10., at + Vec2::X * 10.], stroke);
                    painter.line_segment([at - Vec2::Y * 10., at + Vec2::Y * 10.], stroke);
                }
            }
        }
    }
    labels
}

fn draw_land(
    painter: &egui::Painter,
    view: &View,
    shape: eda_engine::geometry::Shape,
    color: Color32,
    stroke: Stroke,
    min_radius: f32,
) {
    match shape {
        eda_engine::geometry::Shape::Oriented(..) => {
            let path = shape
                .outline(16)
                .into_iter()
                .map(|q| view.screen(Point::new(q.x.round() as i64, q.y.round() as i64)))
                .collect();
            painter.add(egui::Shape::convex_polygon(path, color, stroke));
        }
        eda_engine::geometry::Shape::Circle(center, radius) => {
            painter.circle(
                view.screen(Point::new(center.x as i64, center.y as i64)),
                (radius as f32 / NATIVE_PER_MM * view.camera.scale).max(min_radius),
                color,
                stroke,
            );
        }
        eda_engine::geometry::Shape::Rect(min, max)
        | eda_engine::geometry::Shape::RoundedRect(min, max, _) => {
            let rect = Rect::from_two_pos(
                view.screen(Point::new(min.x as i64, min.y as i64)),
                view.screen(Point::new(max.x as i64, max.y as i64)),
            );
            if let eda_engine::geometry::Shape::RoundedRect(_, _, radius) = shape {
                let radius = radius as f32 / NATIVE_PER_MM * view.camera.scale;
                let mut points = Vec::new();
                egui::epaint::tessellator::path::rounded_rectangle(
                    &mut points,
                    egui::epaint::RoundedRect::new(rect, radius),
                );
                painter.add(egui::Shape::convex_polygon(points, color, stroke));
            } else {
                painter.rect(rect, 0.0, color, stroke, egui::StrokeKind::Middle);
            }
        }
        eda_engine::geometry::Shape::Capsule(..) => {}
    }
}

fn draw_pcb_pads<'a>(
    state: &ProjectState,
    painter: &egui::Painter,
    view: &View,
    options: PcbViewOptions,
    pads: impl Iterator<Item = &'a eda_engine::geometry::Copper>,
) {
    for shape in pads {
        let Some(layer) = stack::visible_land(shape.layers, options.visible(), options.active)
        else {
            if shape.physical_layers(state) & options.visible() != 0
                && let Some((center, radius)) = shape.drill
            {
                painter.circle_filled(
                    view.screen(Point::new(center.x as i64, center.y as i64)),
                    (radius as f32 / NATIVE_PER_MM * view.camera.scale).max(1.),
                    Color32::from_rgb(25, 47, 42),
                );
            }
            continue;
        };
        let color = if shape.layers & 3 == 3 {
            options.net_color(options.active, shape.net_id)
        } else {
            options.color(layer, options.net_color(layer, shape.net_id))
        };
        draw_land(painter, view, shape.shape, color, Stroke::NONE, 2.);
        if let Some((center, radius)) = shape.drill {
            painter.circle_filled(
                view.screen(Point::new(center.x as i64, center.y as i64)),
                (radius as f32 / NATIVE_PER_MM * view.camera.scale).max(1.0),
                Color32::from_rgb(25, 47, 42),
            );
        }
    }
}

fn draw_footprint_details(
    painter: &egui::Painter,
    state: &ProjectState,
    view: &View,
    options: PcbViewOptions,
    slots: bool,
) {
    let scale = view.camera.scale / NATIVE_PER_MM;
    for c in &state.pcb.components {
        let Some(fp) = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id && !f.details.is_empty())
        else {
            continue;
        };
        let screen = |p| {
            let q = eda_engine::geometry::rotate(p, c.rotation, c.bottom);
            view.screen(Point::new(c.position.x + q.x, c.position.y + q.y))
        };
        if slots {
            if options.visible() != 0 && !fp.details.slots.is_empty() {
                for pad in &fp.pads {
                    super::library::draw_slot(painter, fp, pad, screen, scale);
                }
            }
            continue;
        }
        let side = if c.bottom {
            Layer::BottomCopper
        } else {
            Layer::TopCopper
        };
        if options.visible() & side.bit() == 0 {
            continue;
        }
        let visible = if c.bottom {
            options.bottom
        } else {
            options.top
        };
        super::library::draw_details(
            painter,
            fp,
            screen,
            scale,
            visible.then(|| options.color(side, options.net_color(side, None))),
            Some(options.color(side, Color32::from_rgb(230, 170, 80))),
        );
    }
}

fn draw_pcb_overlay(
    painter: &egui::Painter,
    state: &ProjectState,
    view: &View,
    selected: &Selection,
    by_id: &HashMap<Id, eda_engine::geometry::Copper>,
    options: PcbViewOptions,
) -> Vec<(Id, Rect)> {
    let mut labels = Vec::new();
    jumpers::draw(painter, state, view, options);
    let variant = options
        .variant
        .and_then(|id| state.manifest.variants.get(&id));
    let absent = if options.assembly_overlay && !options.plotted {
        eda_engine::variants::absent(state, variant)
    } else {
        Default::default()
    };
    let values: HashMap<_, _> = if options.comments {
        state
            .schematic
            .components
            .iter()
            .map(|c| (c.physical_id(), c.value.as_str()))
            .collect()
    } else {
        HashMap::new()
    };
    for g in &state.pcb.board.graphics {
        graphics::draw(painter, g, view, options);
    }
    for line in &state.pcb.board.legend {
        let side = if line.bottom {
            Layer::BottomCopper
        } else {
            Layer::TopCopper
        };
        if options.visible() & side.bit() == 0 {
            continue;
        }
        let color = options.color(side, Color32::from_rgb(230, 170, 80));
        painter.add(egui::Shape::line(
            line.vertices.iter().map(|&p| view.screen(p)).collect(),
            Stroke::new(
                (line.width as f32 / NATIVE_PER_MM * view.camera.scale).max(0.5),
                color,
            ),
        ));
    }
    for component in &state.pcb.components {
        let side = if component.bottom {
            Layer::BottomCopper
        } else {
            Layer::TopCopper
        };
        if options.visible() & side.bit() == 0 {
            continue;
        }
        let mut bounds: Option<(f64, f64, f64, f64)> = None;
        for pad in state
            .pcb
            .pads
            .iter()
            .filter(|pad| pad.component_id == component.id)
        {
            if let Some(shape) = by_id.get(&pad.id) {
                let (a, b) = shape.shape.bounds();
                let (left, top, right, bottom) = (a.x, a.y, b.x, b.y);
                bounds = Some(match bounds {
                    Some((x0, y0, x1, y1)) => {
                        (x0.min(left), y0.min(top), x1.max(right), y1.max(bottom))
                    }
                    None => (left, top, right, bottom),
                });
            }
        }
        let origin = component.position;
        let (left, top, right, bottom) = bounds.unwrap_or((
            origin.x as f64,
            origin.y as f64,
            origin.x as f64,
            origin.y as f64,
        ));
        let margin = NATIVE_PER_MM as f64 * 0.45;
        let rect = Rect::from_two_pos(
            view.screen(Point::new((left - margin) as i64, (top - margin) as i64)),
            view.screen(Point::new(
                (right + margin) as i64,
                (bottom + margin) as i64,
            )),
        );
        let color = if selected.contains(component.id) {
            if !options.plotted {
                let r = rect.expand(3.);
                painter.rect_filled(r, 0., Color32::from_rgba_unmultiplied(95, 180, 255, 45));
                let length = (r.width().min(r.height()) * 0.3).clamp(3., 11.);
                for corner in [
                    r.left_top(),
                    r.right_top(),
                    r.left_bottom(),
                    r.right_bottom(),
                ] {
                    let dir = r.center() - corner;
                    let d = Vec2::new(dir.x.signum(), dir.y.signum()) * length;
                    let path = vec![corner + Vec2::X * d.x, corner, corner + Vec2::Y * d.y];
                    painter.add(egui::Shape::line(
                        path.clone(),
                        Stroke::new(4., Color32::BLACK),
                    ));
                    painter.add(egui::Shape::line(path, Stroke::new(2., Color32::WHITE)));
                }
            }
            Color32::YELLOW
        } else {
            options.color(side, Color32::from_rgb(230, 170, 80))
        };
        if let Some(fp) = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == component.footprint_id)
            && !fp.legend.is_empty()
        {
            for line in &fp.legend {
                let vertices = line
                    .vertices
                    .iter()
                    .map(|&p| {
                        let q =
                            eda_engine::geometry::rotate(p, component.rotation, component.bottom);
                        view.screen(Point::new(origin.x + q.x, origin.y + q.y))
                    })
                    .collect();
                painter.add(egui::Shape::line(
                    vertices,
                    Stroke::new(
                        (line.width as f32 / NATIVE_PER_MM * view.camera.scale).max(1.),
                        color,
                    ),
                ));
            }
        } else if !options.plotted
            && let Some(fp) = state
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == component.footprint_id)
        {
            let outline = FootprintBody::from_model(fp)
                .shape(component, view)
                .outline(1)
                .iter()
                .map(|q| Pos2::new(q.x as f32, q.y as f32))
                .collect();
            painter.add(egui::Shape::closed_line(outline, Stroke::new(1., color)));
        }
        if options.designators && (component.legend.is_some() || options.plotted) {
            let screen = |p: eda_engine::geometry::P| {
                view.screen(Point::new(p.x.round() as i64, p.y.round() as i64))
            };
            let mut bounds = Rect::NOTHING;
            for stroke in eda_engine::legend::designator(component) {
                let ends = [screen(stroke.from), screen(stroke.to)];
                let width = (stroke.width as f32 / NATIVE_PER_MM * view.camera.scale).max(0.5);
                if !options.plotted {
                    painter.line_segment(ends, Stroke::new(width + 1.5, Color32::BLACK));
                }
                painter.line_segment(ends, Stroke::new(width, color));
                for end in ends {
                    bounds.extend_with(end);
                    painter.circle_filled(end, width / 2., color);
                }
            }
            if bounds.is_positive() {
                labels.push((component.id, bounds));
            }
        } else if options.designators {
            let hit = painter.text(
                rect.left_top() + Vec2::new(1.0, -7.0),
                egui::Align2::LEFT_BOTTOM,
                &component.designator,
                egui::FontId::proportional(11.0),
                color,
            );
            labels.push((component.id, hit));
        }
        if absent.contains(&component.source_component_id) {
            variants::mark_absent(painter, rect);
        }
        if let Some(value) = values.get(&component.source_component_id) {
            let (_, value) =
                eda_engine::variants::effective(variant, component.source_component_id, value);
            painter.text(
                rect.left_bottom() + Vec2::new(1., 2.),
                egui::Align2::LEFT_TOP,
                value,
                egui::FontId::proportional(11.),
                color,
            );
        }
    }
    labels
}

fn pcb_copper_color(layer: Layer) -> Color32 {
    if let Layer::Inner(n) = layer {
        return [
            Color32::from_rgb(218, 115, 220),
            Color32::from_rgb(235, 184, 60),
            Color32::from_rgb(60, 194, 130),
            Color32::from_rgb(80, 200, 222),
        ][n as usize % 4];
    }
    if layer == Layer::TopCopper {
        Color32::from_rgb(230, 90, 70)
    } else {
        Color32::from_rgb(75, 115, 230)
    }
}

use eda_engine::planning::ratsnest;

#[cfg(test)]
mod dense_copper;

#[cfg(test)]
mod workspace_tests {
    use super::{
        Camera, ComponentDraft, CornerStyle, Tab, View, bounds, corner_path, grid_display_stride,
        grid_native_step, label_ink_penalty, next_designator, object_position, ratsnest,
        schematic_component_at, schematic_hotspot_radius, symbol_body_corners, symbol_world,
        sync_component_draft, visible_canvas, wire_segment_at, wire_vertex_at,
    };
    use eda_model::Point;
    use eframe::egui::{Pos2, Rect, Vec2};

    #[test]
    fn pin_number_baselines_follow_the_lead_and_stay_outside_the_body() {
        let shoulder = Pos2::new(60., 60.);
        let size = Vec2::new(14., 10.);
        for direction in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            let (_, angle, bounds) =
                super::pin_number_layout(shoulder, shoulder + 30. * direction, size, 2.);
            if direction.x != 0. {
                assert_eq!(angle, 0.);
                assert_eq!(bounds.bottom(), shoulder.y - 2.);
                assert_eq!(bounds.size(), size);
                if direction.x > 0. {
                    assert_eq!(bounds.left(), shoulder.x + 2.);
                } else {
                    assert_eq!(bounds.right(), shoulder.x - 2.);
                }
            } else {
                assert_eq!(angle, -std::f32::consts::FRAC_PI_2);
                assert_eq!(bounds.right(), shoulder.x - 2.);
                assert_eq!(bounds.size(), Vec2::new(size.y, size.x));
                if direction.y > 0. {
                    assert_eq!(bounds.top(), shoulder.y + 2.);
                } else {
                    assert_eq!(bounds.bottom(), shoulder.y - 2.);
                }
            }
        }
    }

    #[test]
    fn schematic_and_pcb_corner_paths_use_only_the_selected_angles() {
        let start = Point::new(0, 0);
        let end = Point::new(7_000, 3_000);
        for direction in [true, false] {
            let mut previous = start;
            assert_eq!(
                corner_path(start, end, CornerStyle::AnyAngle, direction),
                vec![end]
            );
            for next in corner_path(start, end, CornerStyle::Orthogonal, direction) {
                assert!(previous.x == next.x || previous.y == next.y);
                previous = next;
            }
            let mut previous = start;
            for next in corner_path(start, end, CornerStyle::Track45, direction) {
                let dx = (next.x - previous.x).abs();
                let dy = (next.y - previous.y).abs();
                assert!(dx == 0 || dy == 0 || dx == dy);
                previous = next;
            }
        }
        assert_eq!(
            corner_path(start, Point::new(5, 5), CornerStyle::Track45, true),
            vec![Point::new(5, 5)]
        );
    }

    #[test]
    fn recovered_part_placement_and_repeat_reserve_physical_references() {
        use eda_engine::{Command, Engine, eco, kicad_project, library::open_source};
        let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/kicad_rules/Dual.kicad_pro");
        let (state, _) = kicad_project::convert_project(&project).unwrap();
        let root = state.schematic.sheets[0].id;
        let source = open_source("kicad", project.to_str().unwrap()).unwrap();
        let key = source
            .search("D2")
            .unwrap()
            .into_iter()
            .find(|e| e.name.starts_with("D2 "))
            .unwrap()
            .key;
        let part = source.resolve(&key).unwrap();
        let symbol_id = part.symbol.id;
        let mut engine = Engine::new(state);
        engine
            .execute(
                engine.revision(),
                Command::ImportLibraryPart {
                    part: Box::new(part),
                },
            )
            .unwrap();
        let state = engine.snapshot();
        let rows: Vec<_> = state
            .symbols
            .symbols
            .iter()
            .filter(|s| s.name == "CF-D2")
            .map(|s| super::component_identity(state, s))
            .collect();
        assert_eq!(rows.len(), 2);
        assert_ne!(rows[0].0, rows[1].0);
        assert!(
            rows.iter().any(|(_, details)| details.contains(&key)
                && details.contains("Pad A · 2.000 × 1.000 mm"))
        );
        let first = next_designator(state, &state.schematic, symbol_id);
        assert_eq!(first, "D3");
        assert_eq!(
            super::repeat_reference(&state.schematic, "D1"),
            Some(first.clone())
        );
        let place = |designator: String, x| Command::AddComponent {
            catalog_part: None,
            package_id: None,
            mirrored: false,
            cut_wire: None,
            footprint_id: None,
            sheet_id: root,
            symbol_id,
            position: super::coordinate(Point::new(x, 30_000_000)),
            rotation: 0,
            designator,
            value: "LED".into(),
        };
        let revision = engine.revision();
        let error = engine
            .execute(revision, place("D2".into(), 40_000_000))
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Duplicate physical designator D2")
        );
        assert_eq!(engine.revision(), revision);
        engine
            .execute(revision, place(first.clone(), 40_000_000))
            .unwrap();

        // Legacy snapshots can already contain the collision now rejected at placement.
        let mut legacy = engine.snapshot().clone();
        legacy
            .schematic
            .components
            .iter_mut()
            .find(|c| c.sheet_id == root && c.designator == first)
            .unwrap()
            .designator = "D2".into();
        let duplicate = Engine::new(legacy);
        let proposal = eco::propose(duplicate.snapshot(), duplicate.revision());
        assert!(proposal.rows.iter().any(|r| {
            !r.valid
                && r.reason
                    .as_deref()
                    .is_some_and(|r| r.contains("Duplicate physical designator D2"))
        }));

        let repeat = super::repeat_reference(&engine.snapshot().schematic, &first).unwrap();
        assert_eq!(repeat, "D4");
        engine
            .execute(engine.revision(), place(repeat, 50_000_000))
            .unwrap();
        let proposal = eco::propose(engine.snapshot(), engine.revision());
        assert!(proposal.rows.iter().all(|r| r.valid));
        let enabled_row_ids: Vec<_> = proposal.rows.iter().map(|r| r.id).collect();
        engine.check_eco(&proposal, &enabled_row_ids).unwrap();
        engine
            .execute(
                engine.revision(),
                Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )
            .unwrap();
        let mut names: Vec<_> = engine
            .snapshot()
            .pcb
            .components
            .iter()
            .map(|c| c.designator.as_str())
            .collect();
        names.sort();
        assert_eq!(names, ["D1", "D2", "D3", "D4"]);
        assert!(
            eco::propose(engine.snapshot(), engine.revision())
                .rows
                .is_empty()
        );
    }

    #[test]
    fn repeated_component_placement_advances_prefix_number() {
        let state = eda_engine::fixture::power_io();
        assert_eq!(
            super::repeat_reference(&state.schematic, "Q1").as_deref(),
            Some("Q2")
        );
        assert_eq!(
            super::repeat_reference(&state.schematic, "J1").as_deref(),
            Some("J4")
        );
        assert_eq!(
            super::repeat_reference(&state.schematic, "U?").as_deref(),
            Some("U?")
        );
        let connector = state
            .schematic
            .components
            .iter()
            .find(|component| component.designator == "J1")
            .expect("reference connector");
        let test_point = state
            .schematic
            .components
            .iter()
            .find(|component| component.designator == "TP1")
            .expect("reference test point");
        assert_eq!(
            next_designator(&state, &state.schematic, connector.symbol_id),
            "J4"
        );
        assert_eq!(
            next_designator(&state, &state.schematic, test_point.symbol_id),
            "TP6"
        );
    }

    #[test]
    fn viewport_keeps_cursor_position_during_zoom_and_pan() {
        let state = eda_engine::fixture::power_io();
        let rect = Rect::from_min_size(Pos2::new(30.0, 20.0), Vec2::new(900.0, 600.0));
        let mut camera = Camera::fit(rect, bounds(&state, Tab::Schematic));
        let anchor = Pos2::new(220.0, 310.0);
        let before = View {
            pcb_origin: None,
            rect,
            camera,
        }
        .native(anchor, 0.001);
        camera.zoom_at(rect, anchor, 2.0);
        let after = View {
            pcb_origin: None,
            rect,
            camera,
        }
        .native(anchor, 0.001);
        assert!((before.x - after.x).abs() < 1000);
        assert!((before.y - after.y).abs() < 1000);

        let component = state
            .schematic
            .components
            .first()
            .expect("fixture component");
        let original = View {
            pcb_origin: None,
            rect,
            camera,
        }
        .screen(component.position);
        assert_eq!(
            schematic_component_at(
                &state,
                &View {
                    pcb_origin: None,
                    rect,
                    camera
                },
                original,
                8.
            ),
            Some(component.id)
        );
        let pan = Vec2::new(40.0, -25.0);
        camera.pan(pan);
        let moved = View {
            pcb_origin: None,
            rect,
            camera,
        }
        .screen(component.position);
        assert!((moved.x - original.x - pan.x).abs() < 0.01);
        assert!((moved.y - original.y - pan.y).abs() < 0.01);
    }

    #[test]
    fn zoom_controls_return_to_the_same_view_and_grid_thins_without_changing_snap() {
        let rect = Rect::from_min_size(Pos2::new(30.0, 20.0), Vec2::new(900.0, 600.0));
        let mut camera = Camera {
            vertical: 1.,
            center: Vec2::new(12.0, 8.0),
            scale: 10.0,
        };
        let original = camera;
        let anchor = Pos2::new(220.0, 310.0);
        camera.zoom_at(rect, anchor, 1.5);
        camera.zoom_at(rect, anchor, 1.0 / 1.5);
        assert!((camera.scale - original.scale).abs() < 0.0001);
        assert!((camera.center - original.center).length() < 0.0001);

        let snap = grid_native_step(0.5);
        assert_eq!(grid_display_stride(20.0), 1);
        assert_eq!(grid_display_stride(9.0), 2);
        assert_eq!(grid_display_stride(4.0), 5);
        assert_eq!(grid_display_stride(0.9), 20);
        assert_eq!(grid_native_step(0.5), snap);
    }

    #[test]
    fn dip_body_covers_both_pin_rows_and_the_space_between_after_rotation_and_flip() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/libraries/kicad-74hc02");
        let part = eda_engine::library::open_source("kicad", folder.to_str().unwrap())
            .unwrap()
            .resolve("74HC02")
            .unwrap();
        let fp = &part.footprint;
        let pin = |n: &str| fp.pads.iter().find(|p| p.number == n).unwrap().position;
        let (first, last) = (pin("1"), pin("8"));
        let middle = Point::new((first.x + last.x) / 2, (first.y + last.y) / 2);
        let mut placed = eda_model::BoardComponent {
            placement: None,
            standalone: None,
            hardware: None,
            kicad_id: None,
            fab_references: None,
            connections: Default::default(),
            condensed: false,
            id: eda_model::Id::new_v4(),
            source_component_id: eda_model::Id::new_v4(),
            swap_enabled: None,
            pending_gate_swap: None,
            legend: None,
            footprint_id: fp.id,
            position: Point::new(24_000_000, 2_000_000),
            rotation: 0.into(),
            bottom: false,
            designator: "U1".into(),
        };
        let body = super::FootprintBody::from_model(fp);
        for scale in [8., 32.] {
            let view = View {
                pcb_origin: None,
                rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.)),
                camera: Camera {
                    center: Vec2::ZERO,
                    scale,
                    vertical: -1.,
                },
            };
            for rotation in [0, 90, 180, 270] {
                for bottom in [true, false] {
                    placed.rotation = rotation.into();
                    placed.bottom = bottom;
                    let screen = |local| {
                        view.screen(symbol_world(placed.position, local, (rotation, bottom)))
                    };
                    let rect = body.screen(&placed, &view);
                    assert!(screen(middle).distance(screen(first)) > 24.);
                    for p in [middle, first, last, pin("7"), pin("14")] {
                        assert!(rect.contains(screen(p)));
                    }
                    assert!(!rect.contains(screen(Point::new(last.x + 10_000_000, middle.y))));
                }
            }
        }
    }

    #[test]
    fn precise_placement_connected_drag_restores_anchor_after_rotate_and_flip() {
        use super::{Client, DesktopApp, Host, SessionMode};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drag.cfproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("Drag"))
            .unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let initial = eda_model::Angle::from(37);
        let local = Point::new(344_488, 73_000);
        app.pcb_ui.pickup.local = local;
        for bottom in [false, true] {
            for flip in [false, true] {
                app.preview_mirrored = bottom ^ flip;
                app.set_move_rotation(127.into());
                app.pcb_ui.pickup.connected = true;
                app.sync_connected_drag(initial, bottom);
                assert_eq!(app.preview_mirrored, bottom);
                assert_eq!(app.pcb_ui.pickup.rotation, initial);
                assert_eq!(app.drag_offset, initial.rotate(local, bottom));
            }
        }
    }

    #[test]
    fn smart_component_pickup_selects_nearest_local_pad_even_at_origin() {
        let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/catalog_power_io/design.edaproj");
        let mut state = eda_format::project_io::load_project(&project).unwrap();
        let part = state
            .pcb
            .components
            .iter_mut()
            .find(|c| c.designator == "R1")
            .unwrap();
        part.rotation = 90.into();
        part.bottom = true;
        let origin = part.position;
        let fp = state
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == part.footprint_id)
            .unwrap();
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.)),
            camera: Camera {
                center: Vec2::ZERO,
                scale: 25.,
                vertical: -1.,
            },
        };
        assert!(super::component_pad_pickup(part, fp, &view, view.screen(origin)).is_some());
        let pad = Point::new(origin.x, origin.y - 344_488);
        assert_eq!(
            super::component_pad_pickup(part, fp, &view, view.screen(pad)),
            Some((Point::new(-344_488, 0), 0.))
        );
    }

    #[test]
    fn pcb_grid_uses_the_snap_origin_in_metric_and_imperial_units() {
        for origin in [Point::default(), Point::new(-10087, 44439)] {
            let view = View {
                pcb_origin: Some(origin),
                rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.)),
                camera: Camera {
                    vertical: -1.,
                    center: Vec2::new(-3., 7.),
                    scale: 20.,
                },
            };
            for mm in ["55", "500", "-55", "-500"] {
                let n = eda_model::units::parse_length(mm, eda_model::Unit::Millimeter).unwrap();
                let p = Point::new(n + origin.x, origin.y - n);
                for grid in [0.1, 0.5] {
                    assert_eq!(view.native(view.screen(p), grid), p);
                }
            }
            let p = Point::new(origin.x + 12345 * 100_000, origin.y - 12345 * 100_000);
            assert_eq!(view.native(view.screen(p), 10. * super::MM_PER_MIL), p);
        }
    }

    #[test]
    fn concave_board_fill_leaves_the_notch_in_the_workspace() {
        let mut outline = [
            (0., 0.),
            (10., 0.),
            (10., 10.),
            (6., 10.),
            (6., 4.),
            (4., 4.),
            (4., 10.),
            (0., 10.),
        ]
        .map(|(x, y)| Pos2::new(x, y));
        for _ in 0..2 {
            let mesh = super::board_fill(&outline, eframe::egui::Color32::BLACK);
            let mut area = 0.;
            for tri in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize].pos);
                area += ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.;
                if a.y.max(b.y).max(c.y) > 4. {
                    assert!(a.x.max(b.x).max(c.x) <= 4. || a.x.min(b.x).min(c.x) >= 6.);
                }
            }
            assert_eq!(area, 88.);
            outline.reverse();
        }
    }

    #[test]
    fn schematic_pointer_uses_the_same_lattice_as_grid_dots_and_fanout() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera {
                vertical: 1.,
                center: Vec2::new(173.21, 61.47),
                scale: 12.0,
            },
        };
        for (grid_mm, step) in [(0.5, 196_850), (1.0, 393_701)] {
            let point = view.native(Pos2::new(227.0, 143.0), grid_mm);
            assert_eq!(point.x.rem_euclid(step), 0);
            assert_eq!(point.y.rem_euclid(step), 0);
        }
    }

    #[test]
    fn moved_j3_label_favors_the_side_without_fanout_wires() {
        let mut state = eda_engine::fixture::power_io();
        let j3 = state
            .schematic
            .components
            .iter()
            .find(|component| component.designator == "J3")
            .expect("J3");
        let id = j3.id;
        let moved = Point::new(j3.position.x, j3.position.y - 8_000_000);
        eda_engine::commands::move_schematic_component_with_grid(&mut state, id, moved, 0, 196_850)
            .expect("drag J3");
        let label = state
            .schematic
            .labels
            .iter()
            .find(|label| label.name == "IO_IN" && label.position.x > 60_000_000)
            .expect("J3 IO_IN label");
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(850.0, 680.0));
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera::fit(rect, bounds(&state, Tab::Schematic)),
        };
        let anchor = view.screen(label.position);
        let size = Vec2::new(30.0, 9.0);
        let left = Rect::from_min_size(Pos2::new(anchor.x, anchor.y - size.y), size);
        let right = Rect::from_min_size(Pos2::new(anchor.x - size.x, anchor.y - size.y), size);
        assert!(
            label_ink_penalty(right, &state, &view, &[])
                < label_ink_penalty(left, &state, &view, &[])
        );
    }

    #[test]
    fn generated_resistor_stays_centered_in_both_axes() {
        use eframe::egui;
        for end in [egui::pos2(12., 0.), egui::pos2(0., -12.)] {
            let start = egui::Pos2::ZERO;
            let z = super::resistor_body(start, end, false);
            assert_eq!((z[0], z[7]), (start, end));
            for pair in z[1..7].windows(2) {
                assert!(
                    (pair[0] - start).dot((end - start).rot90())
                        * (pair[1] - start).dot((end - start).rot90())
                        < 0.
                );
            }
            let r = super::resistor_body(start, end, true);
            assert_eq!(r[0], r[4]);
            assert_eq!(r[0].lerp(r[3], 0.5), start);
            assert_eq!(r[1].lerp(r[2], 0.5), end);
        }
    }
    #[test]
    fn selected_wire_segment_hit_is_distinct_from_its_vertices() {
        let state = eda_engine::fixture::power_io();
        let wire = state
            .schematic
            .wires
            .iter()
            .find(|wire| {
                wire.vertices.len() == 2
                    && wire.vertices[0].y == wire.vertices[1].y
                    && (wire.vertices[0].x - wire.vertices[1].x).abs() > 2_000_000
                    && (wire.vertices[0].x - wire.vertices[1].x).abs() < 4_000_000
                    && wire.vertices[0].y > 45_000_000
            })
            .expect("fixture wire");
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(850.0, 680.0));
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera::fit(rect, bounds(&state, Tab::Schematic)),
        };
        let midpoint = view.screen(Point::new(
            (wire.vertices[0].x + wire.vertices[1].x) / 2,
            wire.vertices[0].y,
        ));
        assert_eq!(wire_vertex_at(&state, &view, midpoint, wire.id), None);
        assert_eq!(
            wire_segment_at(&state, &view, midpoint, wire.id),
            Some((wire.id, 0))
        );
    }

    #[test]
    fn fit_document_places_fixture_parts_inside_visible_canvas() {
        let state = eda_engine::fixture::power_io();
        let available = Rect::from_min_max(Pos2::new(208.0, 79.0), Pos2::new(955.8, 567.0));
        let clip = Rect::from_min_max(Pos2::new(200.0, 25.0), Pos2::new(550.0, 575.0));
        let rect = visible_canvas(available, clip);
        assert_eq!(rect.width(), 342.0);
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera::fit(rect, bounds(&state, Tab::Schematic)),
        };
        for component in &state.schematic.components {
            assert!(
                rect.contains(view.screen(component.position)),
                "{} is outside fit view",
                component.designator
            );
        }
    }

    #[test]
    fn finding_lookup_locates_fixture_pads_and_components() {
        let state = eda_engine::fixture::power_io();
        let component = state
            .schematic
            .components
            .first()
            .expect("fixture component");
        assert_eq!(
            object_position(&state, Tab::Schematic, component.id),
            Some(component.position)
        );
        let mut engine = eda_engine::Engine::new(state.clone());
        let proposal = eda_engine::eco::propose(engine.snapshot(), engine.revision());
        let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
        engine
            .execute(
                engine.revision(),
                eda_engine::Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )
            .expect("apply fixture ECO");
        let board = engine.snapshot();
        let pad = board.pcb.pads.first().expect("fixture pad");
        assert_ne!(object_position(board, Tab::Pcb, pad.id), None);
        assert_eq!(
            object_position(board, Tab::OutputJob(eda_model::Id::nil()), pad.id),
            None
        );
        let mut camera = Camera::fit(
            Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 300.0)),
            (Point::new(0, 0), Point::new(10_000_000, 10_000_000)),
        );
        camera.center_on(component.position);
        assert_eq!(
            View {
                pcb_origin: None,
                rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 300.0)),
                camera,
            }
            .screen(component.position),
            Pos2::new(250.0, 150.0)
        );
    }

    #[test]
    fn long_save_keeps_panels_and_grid_in_view() {
        use super::{Client, DesktopApp, Host, SessionMode, Tab, egui};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Filter.cfproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("Filter"))
            .unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        for tab in [Tab::Schematic, Tab::Pcb] {
            app.select_tab(tab);
            for message in [
                "Ready".to_owned(),
                "Saved /projects/Filter/Filter.cfsch ".repeat(20),
            ] {
                app.status = message.clone();
                let mut frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 720.))),
                        ..Default::default()
                    },
                    |ui| {
                        egui::Panel::bottom("status_bar").show(ui, |ui| app.status_bar(ui));
                    },
                );
                frame.textures_delta.clear();
                let label = |prefix: &str| {
                    frame
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text().starts_with(prefix) => Some(t),
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("missing {prefix}"))
                };
                let panels = label("Panels");
                assert!(panels.pos.x > 1150. && panels.pos.x + panels.galley.size().x <= 1280.);
                assert!(label("Revision").pos.x < panels.pos.x);
                let status = label(&message);
                assert_eq!(status.galley.elided, message != "Ready");
                assert!(status.pos.x + status.galley.size().x <= label("Grid").pos.x);
            }
        }
    }

    #[test]
    fn escape_and_right_click_keep_the_same_enter_anchored_stub() {
        use super::{Client, DesktopApp, Host, SessionMode, Tool, egui};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wire.edaproj");
        let state = eda_engine::fixture::empty_project("Wire");
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.editor_keys(ui);
                    app.editor(ui);
                },
            )
            .textures_delta
            .clear();
        };
        let key = |key, pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let end = Pos2::new(800., 600.);
        let mut expected = None;
        for keyboard in [true, false] {
            app.bar_tool(Tool::Wire);
            for pos in [Pos2::new(740., 600.), end] {
                frame(&mut app, vec![egui::Event::PointerMoved(pos)]);
                frame(&mut app, vec![key(egui::Key::Enter, true)]);
                frame(&mut app, vec![key(egui::Key::Enter, false)]);
            }
            assert_eq!(app.path.len(), 2);
            let finish = |app: &mut DesktopApp| {
                for pressed in [true, false] {
                    let event = if keyboard {
                        key(egui::Key::Escape, pressed)
                    } else {
                        egui::Event::PointerButton {
                            pos: end,
                            button: egui::PointerButton::Secondary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        }
                    };
                    frame(app, vec![event]);
                }
            };
            finish(&mut app);
            assert!(matches!(app.tool, Tool::Wire));
            assert!(app.path.is_empty());
            let wires = app.client.snapshot().unwrap().schematic.wires;
            assert_eq!(wires.len(), state.schematic.wires.len() + 1);
            let vertices = wires.last().unwrap().vertices.clone();
            if let Some(old) = expected.replace(vertices.clone()) {
                assert_eq!(old, vertices);
            }
            finish(&mut app);
            assert!(matches!(app.tool, Tool::Select));
            app.change_history(false);
            assert_eq!(
                app.client.snapshot().unwrap().schematic.wires,
                state.schematic.wires
            );
        }
    }

    #[test]
    fn paused_gestures_keep_anchors_and_do_not_commit_from_the_canvas() {
        use super::{Client, DesktopApp, Host, SessionMode, Tool, egui};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gesture.edaproj");
        let initial = eda_engine::fixture::empty_project("Gesture");
        eda_format::project_io::save_all(&path, &initial).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let ctx = egui::Context::default();
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.editor_keys(ui);
                    app.editor(ui);
                },
            )
            .textures_delta
            .clear();
        };
        let key = |key, pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let pos = Pos2::new(520., 480.);
        for (tab, tool) in [(Tab::Schematic, Tool::Wire), (Tab::Pcb, Tool::Route)] {
            app.tab = tab;
            app.bar_tool(tool);
            frame(&mut app, vec![egui::Event::PointerMoved(pos)]);
            let anchors = vec![Point::new(0, 0), Point::new(1_000_000, 0)];
            app.path.clone_from(&anchors);
            for pressed in [true, false] {
                frame(&mut app, vec![key(egui::Key::Tab, pressed)]);
            }
            assert!(app.placement_paused);
            let anchor = app.pause_position;
            let next = pos + Vec2::new(180., 120.);
            frame(&mut app, vec![egui::Event::PointerMoved(next)]);
            for pressed in [true, false] {
                frame(
                    &mut app,
                    vec![egui::Event::PointerButton {
                        pos: next,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
            for k in [egui::Key::Backspace, egui::Key::Enter, egui::Key::Space] {
                for pressed in [true, false] {
                    frame(&mut app, vec![key(k, pressed)]);
                }
            }
            assert_eq!(app.pause_position, anchor);
            assert_eq!(app.path, anchors);
            assert_eq!(
                app.client.snapshot().unwrap().schematic.wires,
                initial.schematic.wires
            );
            for pressed in [true, false] {
                frame(&mut app, vec![key(egui::Key::Escape, pressed)]);
            }
            assert!(!app.placement_paused);
            assert_eq!(app.path, anchors);
            for pressed in [true, false] {
                frame(&mut app, vec![key(egui::Key::Escape, pressed)]);
            }
            assert!(app.path.is_empty());
            assert!(app.tool == tool);
            if tab.is_schematic() {
                app.change_history(false);
            }
        }
    }

    #[test]
    fn wire_tool_snaps_to_off_grid_power_ports_and_flags() {
        use eda_model::Id;
        use eda_model::schematic::{PowerPort, PowerStyle};
        let mut state = eda_engine::fixture::empty_project("Hotspot");
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.));
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera::fit(rect, bounds(&state, Tab::Schematic)),
        };
        let position = Point::new(8_223_211, 3_256_032);
        for style in [PowerStyle::Flag, PowerStyle::Ground, PowerStyle::Positive] {
            let id = Id::new_v4();
            state.schematic.labels = vec![eda_model::NetLabel {
                style: Default::default(),
                color: Default::default(),
                id,
                sheet_id: state.schematic.sheets[0].id,
                position,
                name: style.default_name().into(),
                power: Some(PowerPort {
                    custom: None,
                    mirrored: false,
                    hide_name: false,
                    caption_rotation: None,
                    caption_offset: None,
                    style,
                    rotation: 90,
                }),
                global: style != PowerStyle::Flag,
            }];
            let pointer = view.screen(position) + Vec2::new(3., -2.);
            assert_eq!(
                schematic_hotspot_radius(&state, &view, pointer, 0.5, None, 12.),
                Some(position)
            );
            assert_eq!(
                schematic_hotspot_radius(&state, &view, pointer, 0.5, Some(id), 12.),
                None
            );
        }
    }

    #[test]
    fn wire_tool_snaps_to_rotated_pin_hotspots() {
        let mut state = eda_engine::fixture::power_io();
        let component = state
            .schematic
            .components
            .first_mut()
            .expect("fixture part");
        component.rotation = 90;
        let component = component.clone();
        let symbol = state
            .symbols
            .symbols
            .iter()
            .find(|symbol| symbol.id == component.symbol_id)
            .expect("fixture symbol");
        let pin = symbol.pins.get(1).expect("second pin");
        let hotspot = symbol_world(
            component.position,
            pin.position,
            (component.rotation, component.mirrored),
        );
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0));
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera::fit(rect, bounds(&state, Tab::Schematic)),
        };
        let pointer = view.screen(hotspot) + Vec2::new(3.0, -2.0);
        assert_eq!(
            schematic_hotspot_radius(&state, &view, pointer, 0.5, None, 12.),
            Some(hotspot)
        );
        assert_ne!(view.native(pointer, 0.5), hotspot);
    }

    #[test]
    fn schematic_body_can_be_selected_away_from_its_pin_origin() {
        let mut state = eda_engine::fixture::power_io();
        state.schematic.components.truncate(1);
        let component = &state.schematic.components[0];
        let symbol = state
            .symbols
            .symbols
            .iter()
            .find(|symbol| symbol.id == component.symbol_id)
            .expect("fixture symbol");
        let corners = symbol_body_corners(symbol);
        let center = Point::new(
            (corners[0].x + corners[2].x) / 2,
            (corners[0].y + corners[2].y) / 2,
        );
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0));
        let view = View {
            pcb_origin: None,
            rect,
            camera: Camera::fit(rect, bounds(&state, Tab::Schematic)),
        };
        let pointer = view.screen(symbol_world(
            component.position,
            center,
            (component.rotation, component.mirrored),
        ));
        assert_eq!(
            schematic_component_at(&state, &view, pointer, 8.),
            Some(component.id)
        );
    }

    #[test]
    fn disconnecting_one_branch_restores_one_connection_line() {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj");
        let mut state = eda_format::project_io::load_project(&manifest).unwrap();
        assert!(ratsnest(&state).is_empty());
        let power = state
            .pcb
            .nets
            .iter()
            .find(|net| net.name == "+5V")
            .unwrap()
            .id;
        let branch = state
            .pcb
            .tracks
            .iter()
            .position(|track| track.net_id == power)
            .unwrap();
        state.pcb.tracks.remove(branch);
        assert_eq!(ratsnest(&state).len(), 1);
    }

    #[test]
    fn live_board_move_updates_connection_lines_before_commit() {
        let mut engine = eda_engine::Engine::new(eda_engine::fixture::power_io());
        let proposal = eda_engine::eco::propose(engine.snapshot(), engine.revision());
        let enabled_row_ids = proposal.rows.iter().map(|row| row.id).collect();
        engine
            .execute(
                engine.revision(),
                eda_engine::Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )
            .expect("apply fixture ECO");
        let mut preview = engine.snapshot().clone();
        let before = ratsnest(&preview);
        assert!(!before.is_empty());
        preview.pcb.components[0].position.x += 2_000_000;
        assert_ne!(ratsnest(&preview), before);
    }

    #[test]
    fn r14_conflict_keeps_text_focus() {
        use eda_model::Id;
        use eframe::egui;
        for value in [false, true] {
            let mut draft = ComponentDraft {
                id: Id::new_v4(),
                designator: "J1".into(),
                value: "Part".into(),
                footprint_id: None,
                conflicted: false,
            };
            let ctx = egui::Context::default();
            let session = Id::new_v4();
            for frame in 0..3 {
                draft.conflicted = frame > 0;
                let events = if frame == 2 {
                    vec![egui::Event::Text("x".into())]
                } else {
                    vec![]
                };
                ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let (name, field, _) = draft.fields(ui, session, &mut Default::default());
                        let editing = if value { field } else { name };
                        if frame == 0 {
                            editing.request_focus()
                        } else {
                            assert!(editing.has_focus())
                        }
                    },
                )
                .textures_delta
                .clear();
            }
            assert_eq!(draft.designator.contains('x'), !value);
            assert_eq!(draft.value.contains('x'), value);
        }
    }

    #[test]
    fn selected_component_draft_tracks_external_edits_without_losing_local_text() {
        let before = eda_engine::fixture::power_io();
        let component = &before.schematic.components[0];
        let mut draft = ComponentDraft {
            id: component.id,
            designator: component.designator.clone(),
            value: component.value.clone(),
            footprint_id: component.footprint_id,
            conflicted: false,
        };
        let mut current = before.clone();
        current.schematic.components[0].value = "AGENT VALUE".into();
        sync_component_draft(Some(&mut draft), Some(&before), &current);
        assert_eq!(draft.value, "AGENT VALUE");
        assert!(!draft.conflicted);

        draft.value = "LOCAL VALUE".into();
        let mut later = current.clone();
        later.schematic.components[0].value = "NEW AGENT VALUE".into();
        sync_component_draft(Some(&mut draft), Some(&current), &later);
        assert_eq!(draft.value, "LOCAL VALUE");
        assert!(draft.conflicted);
    }
}

//! Docked panel groups and their auto-hide edge strips. A pop-out overlays
//! the canvas so hovering a tab never pans or refits the board underneath it.
use super::*;
use crate::desktop::surface;

// Floating panels on compositors without native window coordinates live
// in main-viewport areas. Remember which one draws a panel-owned modal so
// its body remains mounted while all underlying input is suspended.
pub(super) fn own_dialog(ui: &egui::Ui, modal: &egui::Response) {
    ui.ctx().data_mut(|data| {
        data.insert_temp(
            modal.layer_id.id.with("panel dialog owner"),
            ui.layer_id().id,
        )
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(super) enum PanelTab {
    Projects,
    PcbFilter,
    SchFilter,
    PcbList,
    SchList,
    Navigator,
    Violations,
    Pcb,
    Properties,
    Components,
    Manufacturer,
    Reuse,
    View,
    Messages,
    Storage,
    Differences,
    Simulation,
    SchLibrary,
    PcbLibrary,
}
impl PanelTab {
    fn label(self) -> &'static str {
        match self {
            Self::Violations => "PCB Rules and Violations",
            Self::PcbFilter => "PCB Filter",
            Self::SchFilter => "SCH Filter",
            Self::PcbList => "PCB List",
            Self::SchList => "SCH List",
            Self::Projects => "Projects",
            Self::Navigator => "Navigator",
            Self::Pcb => "PCB",
            Self::Properties => "Properties",
            Self::Reuse => "Design Reuse",
            Self::Manufacturer => "Manufacturer Part Search",
            Self::Components => "Components",
            Self::Messages => "Messages",
            Self::Storage => "Storage Manager",
            Self::Differences => "Differences",
            Self::Simulation => "Simulation Dashboard",
            Self::SchLibrary => "SCH Library",
            Self::PcbLibrary => "PCB Library",
            Self::View => "View Configuration",
        }
    }
}

pub(super) fn default_groups() -> [Vec<PanelTab>; 2] {
    use PanelTab::*;
    [
        vec![
            Projects, Navigator, SchFilter, PcbFilter, SchList, PcbList, Pcb, Violations,
        ],
        vec![Properties, Components, Reuse, View],
    ]
}

/// Leave the full scrollbar hit target outside the label row, even during
/// scrollbar animation. Set the containing strip's cross-axis size to this
/// extent plus any frame margins.
pub(super) const STRIP_EXTENT: f32 = 28.;
pub(super) fn tab_strip<R>(
    ui: &mut egui::Ui,
    vertical: bool,
    buttons: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let previous = ui.spacing().scroll;
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    ui.spacing_mut().scroll.bar_width = 6.;
    let result = egui::ScrollArea::new([!vertical, vertical])
        .id_salt("tab strip")
        .min_scrolled_width(0.)
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(1.);
            if vertical {
                buttons(ui)
            } else {
                ui.horizontal(buttons).inner
            }
        });
    ui.spacing_mut().scroll = previous;
    result
}
fn tab_button(ui: &mut egui::Ui, tab: PanelTab, active: bool) -> egui::Response {
    panel_tab(ui, tab, active, false)
}

fn edge_tab(ui: &mut egui::Ui, tab: PanelTab, active: bool) -> egui::Response {
    panel_tab(ui, tab, active, true)
}

fn panel_tab(ui: &mut egui::Ui, tab: PanelTab, active: bool, vertical: bool) -> egui::Response {
    let color = ui.visuals().text_color();
    let text =
        ui.painter()
            .layout_no_wrap(tab.label().into(), egui::FontId::proportional(12.), color);
    let length = text.size().x + 12.;
    let size = if vertical {
        Vec2::new(19., length)
    } else {
        Vec2::new(length, 19.)
    };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, response.enabled(), active, tab.label())
    });
    if active || response.hovered() || response.has_focus() {
        let fill = if response.hovered() {
            ui.visuals().widgets.hovered.bg_fill
        } else if ui.visuals().dark_mode {
            Color32::from_gray(85)
        } else {
            Color32::from_gray(210)
        };
        ui.painter().rect_filled(rect, 0., fill);
    }
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, 0., Stroke::new(1., color), egui::StrokeKind::Inside);
    }
    if !vertical {
        ui.painter()
            .galley(rect.center() - text.size() * 0.5, text, color);
        return response;
    }
    let origin = rect.center() + Vec2::new(-text.size().y * 0.5, text.size().x * 0.5);
    ui.painter().add(
        egui::epaint::TextShape::new(origin, text, color).with_angle(-std::f32::consts::FRAC_PI_2),
    );
    response
}

mod render;
pub(super) mod tree;
use PanelTab::*;
use preferences::PanelSettings;
use tree::{Goal, Layout, Tree};

const ALL: [PanelTab; 19] = [
    Projects,
    Messages,
    Storage,
    Differences,
    Properties,
    Components,
    Manufacturer,
    Reuse,
    Navigator,
    SchFilter,
    SchList,
    Simulation,
    Pcb,
    PcbFilter,
    PcbList,
    Violations,
    PanelTab::View,
    SchLibrary,
    PcbLibrary,
];
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Editor {
    #[default]
    Free,
    Project(Option<Tab>),
}
impl Editor {
    fn available(self, t: PanelTab) -> bool {
        if matches!(t, Projects | Storage | Differences) {
            return true;
        }
        if matches!(t, Messages | Manufacturer | Simulation) {
            return self != Self::Free;
        }
        let Self::Project(Some(tab)) = self else {
            return false;
        };
        match t {
            PcbFilter | PcbList | Violations | PanelTab::View | Pcb => tab == Tab::Pcb,
            Navigator | Reuse | Components => tab.is_design(),
            SchFilter | SchList => tab.is_schematic(),
            SchLibrary => tab == Tab::Symbols,
            PcbLibrary => tab == Tab::Footprints,
            Properties => {
                tab.is_design()
                    || tab.library().is_some()
                    || matches!(tab, Tab::Drawing(_) | Tab::Stackup | Tab::Bom)
            }
            _ => true,
        }
    }
}
#[derive(Default)]
struct Popup {
    area: Option<Rect>,
    open: bool,
    latched: bool,
    hover: Option<(PanelTab, f64)>,
    hold: f64,
}
struct Drag {
    moving: Tree,
    source: egui::ViewportId,
    position: Pos2,
    ctrl: bool,
    released: bool,
    offset: Vec2,
}
// Native IDs can be duplicated by copying a project. A host session or a
// free snapshot key also scopes transient egui state (including text undo).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub(super) struct BodyOwner {
    session: Option<Id>,
    document: Option<Id>,
}
impl BodyOwner {
    pub(super) fn free(snapshot: Option<Id>) -> Self {
        Self {
            session: None,
            document: snapshot,
        }
    }
}
#[derive(Default)]
pub(super) struct DockState {
    pub owner: BodyOwner,
    pub layout: Layout,
    pub library: layouts::LayoutLibrary,
    pub loaded: bool,
    pub restore: bool,
    settings: PanelSettings,
    editor: Editor,
    previous: Editor,
    popups: [Popup; 4],
    last: Option<PanelTab>,
    focused: bool,
    focus: Option<PanelTab>,
    drag: Option<Drag>,
    pending: Option<(Tree, Goal)>,
    targets: Vec<render::Target>,
    counter: u64,
    restore_window: bool,
    hidden: bool,
    // Some(false) is the cursor tool, Some(true) is source Properties.
    source_interaction: Option<bool>,
    allow_edit: bool,
    pub close_document: bool,
    pub tile_document: bool,
    pub full_document: bool,
    pub message_step: Option<diagnostics::MessageStep>,
    pub document_window: Option<egui::ViewportId>,
    pub full: bool,
}
impl DockState {
    pub fn install(&mut self, layout: Layout) {
        self.layout = layout;
        for h in &mut self.layout.hosts {
            h.id = 0;
            h.launch = None;
            h.hidden = false
        }
        self.restore = true;
        self.restore_window = true;
        self.popups = Default::default();
        self.last = None;
        self.focus = None;
        self.focused = false;
        self.drag = None;
        self.pending = None;
    }
    pub(super) fn has_keyboard_focus(&self) -> bool {
        self.focused && !self.full && self.last.is_some_and(|t| self.showing(t))
    }
    pub fn owns_refresh(&self, viewport: egui::ViewportId) -> bool {
        let Some(t @ (Storage | Reuse)) = self.last else {
            return false;
        };
        let i = self.layout.index(t);
        let host = &self.layout.hosts[i];
        let window = if i < 4 || host.local.is_some() {
            egui::ViewportId::ROOT
        } else {
            surface::panel_id(host.id)
        };
        self.focused && self.showing(t) && window == viewport
    }
    pub(super) fn local_frames(&self) -> impl Iterator<Item = Rect> + '_ {
        self.layout
            .hosts
            .iter()
            .skip(4)
            .filter(|h| !self.hidden && !h.hidden && !h.passthrough)
            .filter_map(|h| h.local)
    }
    fn overlays(&self) -> impl Iterator<Item = Rect> + '_ {
        self.local_frames()
            .chain(self.popups.iter().enumerate().filter_map(|(i, popup)| {
                if !self.full && popup.open && !self.layout.hosts[i].pinned {
                    popup.area
                } else {
                    None
                }
            }))
    }
    pub(super) fn covers(&self, pos: Pos2) -> bool {
        self.overlays().any(|area| area.contains(pos))
    }
    /// Fit explicit navigation targets beside open panel flyouts. Continue
    /// using the original canvas rect for hit testing and manual navigation.
    pub(super) fn unobscured(&self, mut rect: Rect) -> Rect {
        for area in self.overlays() {
            let crop = rect.intersect(area);
            if !crop.is_positive() {
                continue;
            }
            let options = [
                Rect::from_min_max(rect.min, Pos2::new(crop.left(), rect.bottom())),
                Rect::from_min_max(Pos2::new(crop.right(), rect.top()), rect.max),
                Rect::from_min_max(rect.min, Pos2::new(rect.right(), crop.top())),
                Rect::from_min_max(Pos2::new(rect.left(), crop.bottom()), rect.max),
            ];
            if let Some(best) = options
                .into_iter()
                .filter(|r| r.is_positive())
                .max_by(|a, b| a.area().total_cmp(&b.area()))
            {
                rect = best;
            }
        }
        rect
    }
    pub fn projects_floating(&self) -> bool {
        self.layout.index(Projects) >= 4
    }
    pub fn opened(&self, t: PanelTab) -> bool {
        self.layout.open.contains(&t)
    }
    fn visible(&self, i: usize) -> Option<Tree> {
        let allowed: Vec<_> = self
            .layout
            .open
            .iter()
            .copied()
            .filter(|&t| self.editor.available(t))
            .collect();
        self.layout.hosts[i].tree.as_ref()?.visible(&allowed)
    }
    fn showing(&self, t: PanelTab) -> bool {
        let i = self.layout.index(t);
        let h = &self.layout.hosts[i];
        if h.hidden || i < 4 && !h.pinned && !self.popups[i].open {
            return false;
        }
        self.visible(i)
            .is_some_and(|mut n| matches!(n.stack_mut(t),Tree::Tabs{active,..}if *active==t))
    }
    pub fn reveal_import(&mut self) {
        // Only enlarge an untouched bottom host once at Finish. A
        // resized or relocated Messages group retains its chosen geometry.
        let index = self.layout.index(Messages);
        let h = &mut self.layout.hosts[index];
        if index == 3 && h.size == Layout::default().hosts[index].size {
            h.size = 254.;
        }
        self.reveal(Messages);
    }
    pub fn reveal(&mut self, t: PanelTab) {
        self.layout.set_open(t, true);
        let i = self.layout.index(t);
        let h = &mut self.layout.hosts[i];
        h.hidden = false;
        h.tree.as_mut().unwrap().activate(t);
        if i < 4 && !h.pinned {
            self.popups[i].open = true;
            self.popups[i].latched = true;
        }
        self.last = Some(t);
        self.focused = true;
        self.focus = Some(t);
    }
    pub fn entries(&mut self, ui: &mut egui::Ui, editor: Editor) {
        self.editor = editor;
        for t in ALL {
            if t == Simulation && !matches!(editor,Editor::Project(Some(tab)) if tab.is_schematic())
            {
                ui.add_enabled(false, egui::Button::new(t.label()))
                    .on_disabled_hover_text("Open a project schematic first");
                continue;
            }
            if !editor.available(t) {
                continue;
            }
            if ui.selectable_label(self.showing(t), t.label()).clicked() {
                self.reveal(t);
                ui.close()
            }
        }
    }
    fn document(&mut self, ctx: &egui::Context) {
        self.focused = false;
        self.focus = None;
        ctx.memory_mut(|m| m.stop_text_input());
        let target = self.document_window.unwrap_or(egui::ViewportId::ROOT);
        if ctx.viewport_id() != target {
            ctx.send_viewport_cmd_to(target, egui::ViewportCommand::Focus)
        }
    }
    fn close(&mut self, ctx: &egui::Context, i: usize) {
        for t in self.layout.hosts[i].tabs() {
            self.layout.set_open(t, false)
        }
        if i < 4 {
            self.popups[i] = Default::default()
        }
        self.document(ctx)
    }
    fn toggle(&mut self, ctx: &egui::Context, t: PanelTab) {
        if !self.editor.available(t) {
            return;
        }
        if self.showing(t) {
            self.layout.set_open(t, false);
            let i = self.layout.index(t);
            if i < 4 {
                self.popups[i] = Default::default()
            }
            self.document(ctx)
        } else {
            self.reveal(t)
        }
    }
    pub fn keys(&mut self, ui: &egui::Ui, editor: Editor) {
        self.editor = editor;
        if self.drag.is_some() && free::exact_key(ui, egui::Key::Escape, |m| m.is_none()) {
            self.drag = None;
            return;
        }
        if !ui.is_enabled()
            || ui.ctx().text_edit_focused()
            || ui.memory(|m| m.top_modal_layer().is_some())
            || egui::Popup::is_any_open(ui.ctx())
        {
            return;
        }
        use egui::Key::*;
        let plain = |k| free::exact_key(ui, k, |m| m.is_none());
        let shift = |k| free::exact_key(ui, k, |m| m.shift && !m.ctrl && !m.alt);

        if ui.ctx().viewport_id() != egui::ViewportId::ROOT
            && free::exact_key(ui, F4, |m| m.ctrl && !m.alt && !m.shift)
        {
            self.close_document = true;
            self.document(ui.ctx());
            return;
        }
        if ui.ctx().viewport_id() != egui::ViewportId::ROOT {
            if shift(F4) {
                self.tile_document = true;
                return;
            }
            if free::exact_key(ui, F5, |m| m.alt && !m.shift && !m.ctrl) {
                self.full_document = true;
                return;
            }
            if let Some(step) = diagnostics::message_key(ui) {
                self.message_step = Some(step);
                return;
            }
        }
        if plain(F4) {
            let hide = (4..self.layout.hosts.len())
                .any(|i| !self.layout.hosts[i].hidden && self.visible(i).is_some());
            for h in self.layout.hosts.iter_mut().skip(4) {
                h.hidden = hide
            }
            if hide {
                self.document(ui.ctx())
            }
        } else if shift(F5) {
            if self.focused
                && self
                    .last
                    .is_some_and(|t| editor.available(t) && self.showing(t))
            {
                self.document(ui.ctx())
            } else if let Some(t) = self
                .last
                .filter(|&t| self.opened(t) && editor.available(t))
                .or_else(|| {
                    ALL.into_iter()
                        .find(|&t| editor.available(t) && self.opened(t))
                })
            {
                self.reveal(t);
                if self.layout.index(t) < 4 {
                    ui.ctx()
                        .send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus)
                }
            }
        } else if plain(F11) {
            self.toggle(ui.ctx(), Properties)
        } else if plain(F12) {
            self.toggle(
                ui.ctx(),
                if editor.available(PcbFilter) {
                    PcbFilter
                } else {
                    SchFilter
                },
            )
        } else if shift(F12) {
            self.toggle(
                ui.ctx(),
                if editor.available(PcbList) {
                    PcbList
                } else {
                    SchList
                },
            )
        }
    }
}
impl DesktopApp {
    pub(super) fn reveal(&mut self, t: PanelTab) {
        self.free.docks.reveal(t)
    }
    pub(super) fn panel_editor(&self) -> Editor {
        if self.free.active.is_some() {
            Editor::Free
        } else {
            Editor::Project(self.documents.tabs.contains(&self.tab).then_some(self.tab))
        }
    }
    pub(super) fn panel_entries(&mut self, ui: &mut egui::Ui) {
        if self.tab == Tab::Pcb
            && self.free.active.is_none()
            && ui.button("PCB ActiveRoute").clicked()
        {
            ui.close();
            self.open_guided(false)
        }
        let editor = self.panel_editor();
        self.free.docks.entries(ui, editor)
    }
    pub(super) fn panel_frame(&mut self, ui: &mut egui::Ui) {
        let editor = self.panel_editor();
        let mut docks = std::mem::take(&mut self.free.docks);
        docks.owner = if editor == Editor::Free {
            BodyOwner::free(self.free.active)
        } else {
            BodyOwner {
                session: Some(self.session()),
                document: self.document_id(self.tab),
            }
        };
        if self.tab.library().is_some()
            && editor != docks.previous
            && let Some(t) = [SchLibrary, PcbLibrary]
                .into_iter()
                .find(|&t| editor.available(t) && docks.opened(t))
        {
            docks.reveal(t)
        }
        if docks.previous != editor {
            docks.drag = None
        }
        docks.previous = editor;
        docks.document_window = Some(self.free.windows.destination());
        docks.full = self.free.windows.main_full();
        let interactive =
            self.tool != Tool::Select && !self.placement_paused && editor != Editor::Free;
        // The source editor and its two-terminal cursor use the main canvas.
        // Suspend detached panels without changing their saved layout.
        let source = if self.tab.is_schematic() && self.free.active.is_none() {
            self.simulation.source_interaction()
        } else {
            None
        };
        if source != docks.source_interaction {
            if source.is_some() {
                docks.focused = false;
                docks.focus = None;
                for popup in &mut docks.popups {
                    *popup = Default::default();
                }
                ui.ctx().memory_mut(|m| m.stop_text_input());
                ui.ctx()
                    .send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
                ui.ctx().request_repaint();
            } else if self.tab.is_schematic() {
                self.status = "Source interaction finished".into();
            }
            docks.source_interaction = source;
        }
        let focus_projects = docks.focus == Some(Projects);
        let paused = self.placement_paused;
        docks.show(
            ui,
            &self.preferences.panels.clone(),
            editor,
            interactive,
            |ui, t, refresh| {
                if self.panel_editor().available(t) {
                    self.panel_body(ui, t, refresh)
                }
            },
        );
        // Producers inside a panel can request another tool during this pass.
        if let Some(t) = self.free.docks.last {
            docks.reveal(t)
        }
        if paused && !self.placement_paused {
            ui.ctx().send_viewport_cmd_to(
                self.free.windows.destination(),
                egui::ViewportCommand::Focus,
            )
        }
        // Projects draws with the dock state temporarily moved out of the app.
        // Release panel ownership after the row finishes handling the click.
        let mut activated = std::mem::take(&mut self.documents.nav.panel.activated_design);
        for owner in self.group.parked.values_mut() {
            activated |= std::mem::take(&mut owner.documents.nav.panel.activated_design);
        }
        if activated && docks.last == Some(Projects) {
            docks.document(ui.ctx());
        }
        if !docks.focused || docks.last != Some(Projects) {
            self.documents.nav.panel.set_focus(false)
        } else if focus_projects {
            self.documents.nav.panel.set_focus(true)
        }
        if !docks.opened(Messages) {
            self.diagnostics.marker = None;
            for app in self.group.parked.values_mut() {
                app.diagnostics.marker = None;
            }
        }
        self.sync_manufacturer(docks.opened(Manufacturer) && editor != Editor::Free);
        self.free.docks = docks;
        if let Some(step) = self.free.docks.message_step.take() {
            self.step_message(step)
        }
        if std::mem::take(&mut self.free.docks.close_document)
            && let Some(v) = self.active_view()
        {
            self.close_view(ui.ctx(), v)
        }
    }
    fn panel_body(&mut self, ui: &mut egui::Ui, t: PanelTab, refresh: bool) {
        if ui.ctx().viewport_id() != egui::ViewportId::ROOT
            && t == Properties
            && self.placement_paused
            && !egui::Popup::is_any_open(ui.ctx())
            && free::exact_key(ui, egui::Key::Escape, |m| m.is_none())
        {
            if self.can_resume() {
                self.resume_interaction()
            } else {
                self.bar_tool(Tool::Select)
            }
            ui.memory_mut(|m| m.stop_text_input())
        }
        match t {
            Messages => self.messages_panel(ui),
            Storage | Differences => self.history_body(ui, t, refresh),
            Simulation => {
                if ui.ctx().viewport_id() != egui::ViewportId::ROOT && self.simulation_key(ui) {
                    self.simulation.run = true;
                }
                self.simulation.contents(ui);
            }
            SchLibrary | PcbLibrary => self.library_list(ui, usize::from(t == PcbLibrary)),
            SchFilter | PcbFilter => self.filter_panel(ui),
            SchList | PcbList => self.list_panel(ui),
            Projects => {
                if ui.ctx().viewport_id() != egui::ViewportId::ROOT {
                    self.panel_keys(ui)
                }
                self.projects(ui)
            }
            Violations => self.violations_panel(ui),
            Properties => self.properties(ui),
            PanelTab::View => self.view_settings(ui),
            Components if self.tab == Tab::Pcb => {
                ui.label("Activate a schematic to place components or design reuse blocks.");
            }
            Reuse => self.reuse_panel(ui, refresh),
            Components => self.component_browser(ui),
            Manufacturer => self.manufacturer_panel(ui),
            Pcb => self.board_panel_modes(ui),
            Navigator => {
                if self.tab.is_schematic() {
                    self.schematic_nets_panel(ui)
                }
                if let Some(state) = &self.state {
                    ui.strong("Components");
                    let sch = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&state.schematic);
                    let mut chosen = None;
                    for (c, _, channel, name) in eda_engine::channels::physical_occurrences(sch)
                        .filter(|(c, _, tab, _)| {
                            self.sch_nets.page.is_none_or(|p| p == c.sheet_id)
                                && self.sch_nets.channel.is_none_or(|id| *tab == Some(id))
                        })
                    {
                        if ui
                            .selectable_label(
                                self.selection.ids.contains(&c.id)
                                    && self.documents.hierarchy.compiled == channel,
                                name,
                            )
                            .clicked()
                        {
                            chosen = Some((c.id, c.position, channel))
                        }
                    }
                    if let Some((id, p, channel)) = chosen {
                        let tab = self.tab_for_object(id);
                        self.select_tab(tab);
                        if self.tab != tab {
                            return;
                        }
                        self.documents.hierarchy.compiled = channel;
                        self.selection.replace(Some(id));
                        self.focused = Some((tab, p))
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn import_opens_several_rows_and_respects_resize() {
        let mut dock = DockState {
            editor: Editor::Project(Some(Tab::Schematic)),
            ..Default::default()
        };
        dock.reveal_import();
        assert!(dock.showing(Messages) && dock.layout.hosts[3].size > 235.);
        dock.layout.hosts[3].size = 150.;
        dock.reveal_import();
        assert_eq!(dock.layout.hosts[3].size, 150.);
    }
    #[test]
    fn direct_pad_jump_centers_only_when_an_overlay_covers_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.edaproj");
        let state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Pcb);
        let pad = state.pcb.pads[0].id;
        let point = object_position(&state, Tab::Pcb, pad).unwrap();
        let mut camera = Camera {
            scale: 10.,
            vertical: -1.,
            center: Vec2::ZERO,
        };
        camera.center_on(point);
        camera.center.x -= 50.;
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let docks = &mut app.free.docks;
        docks.layout.hosts[1].pinned = false;
        docks.popups[1].area = Some(Rect::from_min_max(Pos2::new(980., 0.), rect.max));
        let ctx = egui::Context::default();
        for open in [false, true] {
            app.free.docks.popups[1].open = open;
            app.pcb_camera = Some(camera);
            app.selection.replace(Some(pad));
            app.focused = Some((Tab::Pcb, point));
            app.jump_marker = app.focused;
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(rect, Sense::hover());
                    let (view, _, _) = app.navigate_canvas(ui, &response, &state);
                    let expected = if open {
                        rect.center()
                    } else {
                        rect.center() + Vec2::new(500., 0.)
                    };
                    assert!(view.screen(point).distance(expected) < 1.);
                },
            )
            .textures_delta
            .clear();
            assert_eq!(app.selection.single(), Some(pad));
        }
    }
    #[test]
    fn overflow_separates_label_click_and_drag_from_scrollbar_on_both_axes() {
        use egui::{Event, PointerButton};
        for vertical in [false, true] {
            let ctx = egui::Context::default();
            let axis = usize::from(vertical);
            let mut size = Vec2::splat(STRIP_EXTENT);
            size[axis] = 155.;
            let frame = |events| {
                let mut hit = None;
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let out = tab_strip(ui, vertical, |ui| {
                            let mut first = None;
                            for t in [SchFilter, Projects, Navigator, SchList, Messages] {
                                let r = if vertical {
                                    edge_tab(ui, t, false)
                                } else {
                                    tab_button(ui, t, false)
                                };
                                if t == SchFilter {
                                    first = Some(r)
                                }
                            }
                            first.unwrap()
                        });
                        let r = out.inner;
                        let bar = ctx.read_response(out.id.with(axis)).map(|r| r.rect);
                        hit = Some((
                            r.rect,
                            r.clicked(),
                            r.dragged(),
                            bar,
                            out.state.clamped_offset()[axis],
                        ));
                    },
                )
                .textures_delta
                .clear();
                hit.unwrap()
            };
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            for _ in 0..15 {
                frame(vec![]);
            }
            let (rect, _, _, bar, _) = frame(vec![]);
            let bar = bar.expect("overflow should have a draggable scrollbar");
            assert!(rect.max[1 - axis] < bar.min[1 - axis]);
            let mut p = rect.center();
            p[1 - axis] = rect.max[1 - axis] - 1.;
            frame(vec![Event::PointerMoved(p)]);
            frame(vec![button(p, true)]);
            let (_, clicked, _, _, offset) = frame(vec![button(p, false)]);
            assert!(clicked);
            assert_eq!(offset, 0.);
            frame(vec![button(p, true)]);
            let mut end = p;
            end[axis] += 18.;
            let (_, _, dragged, _, offset) = frame(vec![Event::PointerMoved(end)]);
            assert!(dragged);
            assert_eq!(offset, 0.);
            frame(vec![button(end, false)]);
            let mut start = bar.center();
            start[axis] = bar.min[axis] + 8.;
            frame(vec![Event::PointerMoved(start)]);
            frame(vec![button(start, true)]);
            let mut end = start;
            end[axis] += 38.;
            frame(vec![Event::PointerMoved(end)]);
            let (_, clicked, dragged, _, offset) = frame(vec![button(end, false)]);
            assert!(offset > 0. && !clicked && !dragged);
        }
    }
    #[test]
    fn properties_eligibility_matches_editors_and_f11_reveals_active_bom() {
        for tab in [
            Tab::Bom,
            Tab::Schematic,
            Tab::Child(Id::new_v4()),
            Tab::Pcb,
            Tab::Symbols,
            Tab::Footprints,
            Tab::Drawing(Id::new_v4()),
        ] {
            assert!(Editor::Project(Some(tab)).available(Properties))
        }
        for editor in [
            Editor::Project(None),
            Editor::Project(Some(Tab::OutputJob)),
            Editor::Free,
        ] {
            assert!(!editor.available(Properties))
        }
        let ctx = egui::Context::default();
        let mut d = DockState {
            editor: Editor::Project(Some(Tab::Bom)),
            ..Default::default()
        };
        d.toggle(&ctx, Properties);
        assert!(d.showing(Properties));
        d.toggle(&ctx, Properties);
        assert!(!d.opened(Properties));
    }
    #[test]
    fn storage_refresh_requires_active_visible_body_in_the_receiving_window() {
        let mut d = DockState {
            editor: Editor::Project(Some(Tab::Schematic)),
            ..Default::default()
        };
        let root = egui::ViewportId::ROOT;
        d.reveal(Storage);
        let i = d.layout.index(Storage);
        let float = surface::panel_id(d.layout.hosts[i].id);
        assert!(d.owns_refresh(float));
        assert!(!d.owns_refresh(root));
        d.layout.hosts[i].hidden = true;
        assert!(!d.owns_refresh(float));
        d.reveal(Storage);
        d.document(&egui::Context::default());
        assert!(!d.owns_refresh(float));
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Storage]), Goal::Join(Projects, true))
        );
        d.reveal(Storage);
        assert!(d.owns_refresh(root));
        d.layout.hosts[0].tree.as_mut().unwrap().activate(Projects);
        assert!(!d.owns_refresh(root));
        d.layout.hosts[0].pinned = false;
        d.reveal(Storage);
        assert!(d.owns_refresh(root));
        d.popups[0].open = false;
        assert!(!d.owns_refresh(root));
    }
    #[test]
    fn panel_text_undo_is_scoped_to_live_owner_even_with_identical_native_ids() {
        let ctx = egui::Context::default();
        let mut d = DockState::default();
        let document = Some(Id::new_v4());
        let first = BodyOwner {
            session: Some(Id::new_v4()),
            document,
        };
        let copy = BodyOwner {
            session: Some(Id::new_v4()),
            document,
        };
        for (editor, tab, a, b) in [
            (
                Editor::Project(Some(Tab::Schematic)),
                SchFilter,
                first,
                copy,
            ),
            (Editor::Project(Some(Tab::Schematic)), Projects, first, copy),
            (
                Editor::Free,
                Projects,
                BodyOwner::free(Some(Id::new_v4())),
                BodyOwner::free(Some(Id::new_v4())),
            ),
        ] {
            d.reveal(tab);
            let mut draw = |owner, text: &mut String, events| {
                d.owner = owner;
                let mut id = None;
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        d.show(ui, &PanelSettings::default(), editor, false, |ui, t, _| {
                            if t == tab {
                                let r = ui.text_edit_multiline(text);
                                r.request_focus();
                                id = Some(r.id);
                            }
                        })
                    },
                )
                .textures_delta
                .clear();
                id.unwrap()
            };
            let mut text = String::new();
            let original = draw(a, &mut text, vec![]);
            draw(a, &mut text, vec![egui::Event::Text("abc".into())]);
            assert_eq!(text, "abc");
            let mut other = String::new();
            assert_ne!(original, draw(b, &mut other, vec![]));
            draw(
                b,
                &mut other,
                vec![egui::Event::Key {
                    key: egui::Key::Z,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                }],
            );
            assert!(other.is_empty());
            assert_eq!(original, draw(a, &mut text, vec![]));
            assert_eq!(text, "abc");
        }
    }
    #[test]
    fn splitting_a_frame_keeps_its_tabs_together_across_activation_and_reopen() {
        for side in 0..4 {
            let mut d = DockState {
                editor: Editor::Project(Some(Tab::Pcb)),
                ..Default::default()
            };
            d.reveal(Messages);
            d.reveal(Navigator);
            let original = d.layout.hosts[0].tree.clone().unwrap();
            assert!(
                d.layout
                    .relocate(Tree::stack(vec![Messages]), Goal::Split(Projects, side))
            );
            let incoming = side % 2;
            let Tree::Split { children, .. } = d.layout.hosts[0].tree.as_ref().unwrap() else {
                panic!("expected a split frame")
            };
            assert_eq!(children[1 - incoming], original);
            assert_eq!(children[incoming], Tree::stack(vec![Messages]));
            for tab in [Projects, Pcb, Navigator] {
                d.reveal(tab);
                assert!(d.showing(tab) && d.showing(Messages));
            }
            d.layout = serde_json::from_slice(&serde_json::to_vec(&d.layout).unwrap()).unwrap();
            d.layout.validate().unwrap();
            assert!(d.showing(Navigator) && d.showing(Messages));
            assert!(
                d.layout
                    .relocate(Tree::stack(vec![Messages]), Goal::Join(Pcb, true))
            );
            let Tree::Tabs { tabs, active } = d.visible(0).unwrap() else {
                panic!("expected a single frame")
            };
            assert_eq!(tabs, [Projects, Navigator, Pcb, Messages]);
            assert_eq!(active, Messages);
        }
    }
    #[test]
    fn bottom_frame_accepts_a_peer_beside_messages() {
        let mut d = DockState {
            editor: Editor::Project(Some(Tab::Pcb)),
            ..Default::default()
        };
        d.reveal(Messages);
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Projects]), Goal::Join(Messages, true))
        );
        assert_eq!(
            d.visible(3),
            Some(Tree::Tabs {
                tabs: vec![Messages, Projects],
                active: Projects
            })
        );
        d.reveal(Messages);
        assert!(!d.showing(Projects));
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Projects]), Goal::Split(Messages, 1))
        );
        assert!(d.showing(Messages) && d.showing(Projects));
        d.layout.validate().unwrap();
    }
    #[test]
    fn split_retab_close_and_reverse_reopen_preserve_latent_members() {
        let mut d = DockState {
            editor: Editor::Project(Some(Tab::Schematic)),
            ..Default::default()
        };
        let l = &mut d.layout;
        assert!(l.relocate(Tree::stack(vec![Components]), Goal::Join(Projects, false)));
        assert!(l.relocate(Tree::stack(vec![Properties]), Goal::Split(Projects, 1)));
        l.set_open(Messages, true);
        assert!(l.relocate(Tree::stack(vec![Messages]), Goal::Split(Properties, 3)));
        l.validate().unwrap();
        let tabs = l.hosts[0].tabs();
        assert!(matches!(l.hosts[0].tree, Some(Tree::Split { .. })));
        d.close(&egui::Context::default(), 0);
        assert!(d.visible(0).is_none());
        d.reveal(Messages);
        d.reveal(Projects);
        d.reveal(Components);
        assert!(!d.opened(Properties));
        assert_eq!(d.layout.hosts[0].tabs(), tabs);
        assert!(
            d.layout
                .relocate(Tree::stack(vec![Properties]), Goal::Join(Messages, true))
        );
        assert!(d.layout.relocate(
            Tree::stack(vec![Messages, Properties]),
            Goal::Float([40., 30.])
        ));
        assert!(matches!(d.layout.hosts[0].tree, Some(Tree::Tabs { .. })));
        d.layout.validate().unwrap()
    }
    #[test]
    fn editor_eligibility_preserves_active_tabs_and_blocks_wrong_axis() {
        let mut d = DockState {
            editor: Editor::Project(Some(Tab::Schematic)),
            ..Default::default()
        };
        d.reveal(SchFilter);
        assert!(d.showing(SchFilter));
        d.editor = Editor::Project(Some(Tab::Pcb));
        assert!(d.showing(Projects));
        assert!(!d.showing(SchFilter));
        assert!(d.editor.available(Navigator));
        d.editor = Editor::Project(Some(Tab::Schematic));
        assert!(d.showing(SchFilter));
        d.layout.blocked[1].push(SchFilter);
        let before = d.layout.clone();
        let moving = d.layout.hosts[0].tree.clone().unwrap();
        assert!(!d.layout.relocate(moving, Goal::Edge(2)));
        assert_eq!(d.layout, before);
        d.layout.hosts.push(d.layout.hosts[1].clone());
        assert!(d.layout.validate().is_err());
    }
    #[test]
    fn source_cursor_and_properties_suspend_and_restore_floating_dashboard() {
        let ctx = egui::Context::default();
        let mut docks = DockState::default();
        docks.reveal(Simulation);
        assert!(docks.layout.index(Simulation) >= 4);
        for state in [None, Some(false), Some(true), Some(false), None] {
            docks.source_interaction = state;
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400., 800.))),
                    ..Default::default()
                },
                |ui| {
                    let mut count = 0;
                    docks.show(
                        ui,
                        &PanelSettings::default(),
                        Editor::Project(Some(Tab::Schematic)),
                        false,
                        |_, t, _| {
                            if t == Simulation {
                                count += 1
                            }
                        },
                    );
                    assert_eq!(count, usize::from(state.is_none()));
                },
            )
            .textures_delta
            .clear();
            assert!(docks.opened(Simulation));
        }
    }
    #[test]
    fn one_projects_body_per_pass_across_float_and_dock() {
        let ctx = egui::Context::default();
        let mut d = DockState::default();
        for goal in [
            Goal::Float([30., 30.]),
            Goal::Edge(0),
            Goal::Float([30., 30.]),
            Goal::Edge(0),
        ] {
            d.pending = Some((Tree::stack(vec![Projects]), goal));
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1400., 800.))),
                    ..Default::default()
                },
                |ui| {
                    let mut count = 0;
                    d.show(
                        ui,
                        &PanelSettings::default(),
                        Editor::Project(Some(Tab::Schematic)),
                        false,
                        |_, t, _| {
                            if t == Projects {
                                count += 1
                            }
                        },
                    );
                    assert_eq!(count, 1);
                },
            )
            .textures_delta
            .clear();
            d.layout.validate().unwrap()
        }
    }
    #[test]
    fn exact_chords_reveal_hide_and_preserve_other_floats() {
        use egui::{
            Key::{F4, F11, F12},
            Modifiers as M,
        };
        let ctx = egui::Context::default();
        let mut d = DockState::default();
        d.reveal(Storage);
        d.reveal(Differences);
        let press = |d: &mut DockState, key, modifiers| {
            ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        repeat: false,
                        physical_key: None,
                    }],
                    ..Default::default()
                },
                |ui| d.keys(ui, Editor::Project(Some(Tab::Pcb))),
            )
            .textures_delta
            .clear();
        };
        press(&mut d, F4, M::CTRL | M::SHIFT);
        assert!(d.showing(Storage));
        press(&mut d, F4, M::NONE);
        assert!(!d.showing(Storage));
        assert!(d.showing(Projects));
        d.reveal(Differences);
        assert!(!d.showing(Storage));
        press(&mut d, F12, M::SHIFT);
        assert!(d.showing(PcbList));
        press(&mut d, F12, M::NONE);
        assert!(d.showing(PcbFilter));
        press(&mut d, F12, M::NONE);
        assert!(!d.opened(PcbFilter));
        assert!(d.opened(PcbList));
        press(&mut d, F11, M::NONE);
        assert!(d.showing(Properties));
        press(&mut d, F11, M::NONE);
        assert!(!d.opened(Properties));
        assert!(!d.popups[1].open && !d.popups[1].latched);
    }
}

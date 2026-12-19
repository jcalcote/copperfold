//! Docked panel groups and their auto-hide edge strips. A pop-out overlays
//! the canvas so hovering a tab never pans or refits the board underneath it.
use super::*;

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
    Reuse,
    View,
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
            Self::Components => "Components",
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

pub(super) struct DockState {
    pub(super) groups: [Vec<PanelTab>; 2],
    pub(super) active: [PanelTab; 2],
    pub(super) pinned: [bool; 2],
    peek: [bool; 2],
    latched: [bool; 2],
    hold_until: [f64; 2],
    pub(super) width: [f32; 2],
    pub reuse: bool,
    pub violations: bool,
    pub filters: [bool; 2],
    pub lists: [bool; 2],
    pub navigator: bool,
    pub pcb: bool,
    pub(super) float: Option<PanelTab>,
}
impl Default for DockState {
    fn default() -> Self {
        Self {
            groups: default_groups(),
            active: [PanelTab::Projects, PanelTab::Properties],
            pinned: [true, false],
            peek: [false; 2],
            latched: [false; 2],
            hold_until: [0.; 2],
            width: [220., 260.],
            reuse: false,
            violations: false,
            filters: [false; 2],
            lists: [false; 2],
            navigator: true,
            pcb: true,
            float: None,
        }
    }
}

fn edge_tab(ui: &mut egui::Ui, tab: PanelTab, active: bool) -> egui::Response {
    let color = ui.visuals().text_color();
    let text =
        ui.painter()
            .layout_no_wrap(tab.label().into(), egui::FontId::proportional(12.), color);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(19., text.size().x + 12.), Sense::click_and_drag());
    if active || response.hovered() {
        ui.painter()
            .rect_filled(rect, 3., ui.visuals().selection.bg_fill);
    }
    let origin = rect.center() + Vec2::new(-text.size().y * 0.5, text.size().x * 0.5);
    ui.painter().add(
        egui::epaint::TextShape::new(origin, text, color).with_angle(-std::f32::consts::FRAC_PI_2),
    );
    response
}

impl DesktopApp {
    fn tabs(&self, side: usize) -> Vec<PanelTab> {
        self.docks.groups[side]
            .iter()
            .copied()
            .filter(|&t| {
                self.panel_available(t) && self.panel_open(t) && self.docks.float != Some(t)
            })
            .collect()
    }
    fn panel_available(&self, t: PanelTab) -> bool {
        if self.documents.tabs.is_empty() {
            return matches!(t, PanelTab::Projects | PanelTab::Properties);
        }
        match t {
            PanelTab::PcbFilter
            | PanelTab::PcbList
            | PanelTab::Violations
            | PanelTab::View
            | PanelTab::Pcb => self.tab == Tab::Pcb,
            PanelTab::Reuse | PanelTab::SchFilter | PanelTab::SchList | PanelTab::Navigator => {
                self.tab.is_schematic()
            }
            _ => true,
        }
    }
    pub(super) fn panel_open(&self, t: PanelTab) -> bool {
        match t {
            PanelTab::SchFilter => self.docks.filters[0],
            PanelTab::PcbFilter => self.docks.filters[1],
            PanelTab::SchList => self.docks.lists[0],
            PanelTab::PcbList => self.docks.lists[1],
            PanelTab::Projects => self.show_projects,
            PanelTab::Navigator => self.docks.navigator,
            PanelTab::Pcb => self.docks.pcb,
            PanelTab::Violations => self.docks.violations,
            PanelTab::Properties => self.show_properties,
            PanelTab::Reuse => self.docks.reuse,
            PanelTab::Components => self.show_components,
            PanelTab::View => self.show_view_configuration,
        }
    }
    fn set_panel_open(&mut self, t: PanelTab, open: bool) {
        match t {
            PanelTab::SchFilter => self.docks.filters[0] = open,
            PanelTab::PcbFilter => self.docks.filters[1] = open,
            PanelTab::SchList => self.docks.lists[0] = open,
            PanelTab::PcbList => self.docks.lists[1] = open,
            PanelTab::Projects => self.show_projects = open,
            PanelTab::Navigator => self.docks.navigator = open,
            PanelTab::Pcb => self.docks.pcb = open,
            PanelTab::Violations => self.docks.violations = open,
            PanelTab::Properties => self.show_properties = open,
            PanelTab::Reuse => self.docks.reuse = open,
            PanelTab::Components => self.show_components = open,
            PanelTab::View => self.show_view_configuration = open,
        }
    }
    pub(super) fn reveal(&mut self, t: PanelTab) {
        self.set_panel_open(t, true);
        let side = usize::from(self.docks.groups[1].contains(&t));
        self.docks.active[side] = t;
        self.docks.peek[side] = true;
        self.docks.latched[side] = true;
    }
    pub(super) fn panel_entries(&mut self, ui: &mut egui::Ui) {
        for t in [
            PanelTab::Projects,
            PanelTab::Navigator,
            PanelTab::SchFilter,
            PanelTab::PcbFilter,
            PanelTab::SchList,
            PanelTab::PcbList,
            PanelTab::Pcb,
            PanelTab::Violations,
            PanelTab::Properties,
            PanelTab::Components,
            PanelTab::Reuse,
            PanelTab::View,
        ] {
            if self.panel_available(t)
                && ui.selectable_label(self.panel_open(t), t.label()).clicked()
            {
                self.reveal(t);
                ui.close();
            }
        }
    }
    fn panel_body(&mut self, ui: &mut egui::Ui, t: PanelTab) {
        match t {
            PanelTab::SchFilter | PanelTab::PcbFilter => self.filter_panel(ui),
            PanelTab::SchList | PanelTab::PcbList => self.list_panel(ui),
            PanelTab::Projects => self.projects(ui),
            PanelTab::Violations => self.violations_panel(ui),
            PanelTab::Properties => self.properties(ui),
            PanelTab::View => self.view_settings(ui),
            PanelTab::Reuse => self.reuse_panel(ui),
            PanelTab::Components => self.component_browser(ui),
            PanelTab::Navigator | PanelTab::Pcb => {
                if t == PanelTab::Pcb {
                    self.board_panel_modes(ui);
                    return;
                } else {
                    self.schematic_nets_panel(ui);
                }
                if let Some(state) = &self.state {
                    ui.strong("Components");
                    let parts = state
                        .schematic
                        .components
                        .iter()
                        .map(|c| (&c.designator, c.id, c.position));
                    for (name, id, p) in parts {
                        if ui
                            .selectable_label(self.selection.ids.contains(&id), name)
                            .clicked()
                        {
                            self.selection.replace(Some(id));
                            self.focused = Some((self.tab, p));
                        }
                    }
                }
            }
        }
    }
    fn panel_header(&mut self, ui: &mut egui::Ui, t: PanelTab, side: usize) {
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(egui::RichText::new(t.label()).strong()).sense(Sense::drag()))
                .dnd_set_drag_payload(t);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Close panel").clicked() {
                    self.set_panel_open(t, false);
                }
                let label = if self.docks.pinned[side] {
                    "Unpin"
                } else {
                    "Pin"
                };
                if ui.small_button(label).clicked() {
                    self.docks.pinned[side] = !self.docks.pinned[side];
                    self.docks.peek[side] = false;
                }
                if ui.small_button("Float").clicked() {
                    self.docks.float = Some(t);
                    self.docks.peek[side] = false;
                }
            });
        });
        ui.separator();
    }
    fn move_panel(&mut self, t: PanelTab, side: usize, beside: Option<(PanelTab, bool)>) {
        if beside.is_some_and(|(anchor, _)| anchor == t) {
            return;
        }
        for group in &mut self.docks.groups {
            group.retain(|item| *item != t);
        }
        let group = &mut self.docks.groups[side];
        let at = beside
            .and_then(|(anchor, after)| {
                group
                    .iter()
                    .position(|x| *x == anchor)
                    .map(|i| i + usize::from(after))
            })
            .unwrap_or(group.len());
        group.insert(at, t);
        let other = 1 - side;
        if self.docks.active[other] == t
            && let Some(&first) = self.docks.groups[other].first()
        {
            self.docks.active[other] = first;
            self.docks.peek[other] = false;
            self.docks.latched[other] = false;
        }
        self.docks.active[side] = t;
        if self.docks.float == Some(t) {
            self.docks.float = None;
        }
    }
    fn tab_target(&mut self, ui: &egui::Ui, r: &egui::Response, side: usize, tab: PanelTab) {
        if r.dnd_hover_payload::<PanelTab>().is_some()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
        {
            let after = if self.docks.pinned[side] {
                p.x >= r.rect.center().x
            } else {
                p.y >= r.rect.center().y
            };
            let stroke = Stroke::new(3., ui.visuals().selection.stroke.color);
            if self.docks.pinned[side] {
                ui.painter().vline(
                    if after { r.rect.right() } else { r.rect.left() },
                    r.rect.y_range(),
                    stroke,
                );
            } else {
                ui.painter().hline(
                    r.rect.x_range(),
                    if after { r.rect.bottom() } else { r.rect.top() },
                    stroke,
                );
            }
            if let Some(t) = r.dnd_release_payload::<PanelTab>() {
                self.move_panel(*t, side, Some((tab, after)));
            }
        }
    }
    fn group_target(&mut self, ui: &egui::Ui, rect: Rect, side: usize) {
        if egui::DragAndDrop::payload::<PanelTab>(ui.ctx()).is_some()
            && ui.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p)))
        {
            ui.painter()
                .rect_filled(rect, 0., Color32::from_rgba_unmultiplied(58, 142, 230, 40));
            if ui.input(|i| i.pointer.any_released())
                && let Some(t) = egui::DragAndDrop::take_payload::<PanelTab>(ui.ctx())
            {
                self.move_panel(*t, side, None);
            }
        }
    }
    pub(super) fn side_group(&mut self, ui: &mut egui::Ui, side: usize) {
        let tabs = self.tabs(side);
        if tabs.is_empty() {
            if egui::DragAndDrop::payload::<PanelTab>(ui.ctx()).is_some() {
                let mut target = ui.available_rect_before_wrap();
                if side == 0 {
                    target.max.x = target.min.x + 28.;
                } else {
                    target.min.x = target.max.x - 28.;
                }
                self.group_target(ui, target, side);
            }
            return;
        }
        let mut active = self.docks.active[side];
        if !tabs.contains(&active) {
            active = tabs[0];
        }
        let panel = |id| {
            if side == 0 {
                egui::Panel::left(id)
            } else {
                egui::Panel::right(id)
            }
        };
        if self.docks.pinned[side] {
            let r = panel((["left_dock", "right_dock"][side], self.layouts.generation))
                .resizable(true)
                .default_size(self.docks.width[side])
                .min_size(175.)
                .show(ui, |ui| {
                    self.panel_header(ui, active, side);
                    egui::Panel::bottom(egui::Id::unique(("dock_tabs", side))).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for t in tabs {
                                let response = ui.add(
                                    egui::Button::selectable(active == t, t.label())
                                        .sense(Sense::click_and_drag()),
                                );
                                response.dnd_set_drag_payload(t);
                                self.tab_target(ui, &response, side, t);
                                if response.clicked() {
                                    self.docks.active[side] = t;
                                }
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .id_salt(("dock_body", active))
                        .show(ui, |ui| self.panel_body(ui, active));
                });
            self.group_target(ui, r.response.rect, side);
            self.docks.width[side] = r.response.rect.width();
            return;
        }
        let now = ui.input(|i| i.time);
        let rail = panel((["left_edge", "right_edge"][side], self.layouts.generation))
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(2))
            .resizable(false)
            .exact_size(24.)
            .show(ui, |ui| {
                for tab in tabs {
                    let r = edge_tab(
                        ui,
                        tab,
                        self.docks.peek[side] && self.docks.active[side] == tab,
                    );
                    r.dnd_set_drag_payload(tab);
                    self.tab_target(ui, &r, side, tab);
                    if r.hovered() || r.clicked() {
                        if self.docks.active[side] != tab || !self.docks.peek[side] {
                            self.docks.latched[side] = false;
                        }
                        self.docks.latched[side] |= r.clicked();
                        self.docks.active[side] = tab;
                        self.docks.peek[side] = true;
                        self.docks.hold_until[side] = now + 0.30;
                    }
                }
            })
            .response
            .rect;
        self.group_target(ui, rail, side);
        if !self.docks.peek[side] {
            return;
        }
        let active = self.docks.active[side];
        let width = self.docks.width[side];
        let pos = Pos2::new(
            if side == 0 {
                rail.right()
            } else {
                rail.left() - width
            },
            rail.top(),
        );
        let fly = egui::Area::new(egui::Id::unique(("dock_popout", side)))
            .order(egui::Order::Foreground)
            .movable(false)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::window(ui.style()).show(ui, |ui| {
                    ui.set_width((width - 16.).max(170.));
                    ui.set_min_height((rail.height() - 20.).max(100.));
                    self.panel_header(ui, active, side);
                    egui::ScrollArea::vertical()
                        .id_salt(("fly_body", active))
                        .max_height((rail.height() - 60.).max(80.))
                        .show(ui, |ui| self.panel_body(ui, active));
                });
            });
        let inside = ui.input(|i| {
            i.pointer
                .hover_pos()
                .is_some_and(|p| fly.response.rect.contains(p) || rail.contains(p))
        });
        if inside || egui::Popup::is_any_open(ui.ctx()) {
            self.docks.hold_until[side] = now + 0.30;
        } else if (!self.docks.latched[side] && now > self.docks.hold_until[side])
            || (ui.input(|i| i.pointer.any_pressed()) && !self.placement_paused)
        {
            self.docks.peek[side] = false;
        }
        if self.docks.peek[side] && !self.docks.latched[side] && !inside {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
    }
    pub(super) fn floating_panel(&mut self, ctx: &egui::Context) {
        let Some(t) = self.docks.float else {
            return;
        };
        if !self.panel_available(t) {
            return;
        }
        if !self.panel_open(t) {
            self.docks.float = None;
            return;
        }
        let mut open = true;
        egui::Window::new(t.label())
            .open(&mut open)
            .show(ctx, |ui| {
                if ui.small_button("Dock").clicked() {
                    self.docks.float = None;
                    let side = usize::from(self.docks.groups[1].contains(&t));
                    self.docks.pinned[side] = true;
                    self.reveal(t);
                }
                self.panel_body(ui, t);
            });
        if !open {
            self.set_panel_open(t, false);
            self.docks.float = None;
        }
    }
}

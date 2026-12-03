//! Docked panel groups and their auto-hide edge strips. A pop-out overlays
//! the canvas so hovering a tab never pans or refits the board underneath it.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum PanelTab {
    Projects,
    Navigator,
    Pcb,
    Properties,
    Components,
    View,
}
impl PanelTab {
    fn label(self) -> &'static str {
        match self {
            Self::Projects => "Projects",
            Self::Navigator => "Navigator",
            Self::Pcb => "PCB",
            Self::Properties => "Properties",
            Self::Components => "Components",
            Self::View => "View Configuration",
        }
    }
    fn side(self) -> usize {
        usize::from(matches!(
            self,
            Self::Properties | Self::Components | Self::View
        ))
    }
}
pub(super) struct DockState {
    active: [PanelTab; 2],
    pinned: [bool; 2],
    peek: [bool; 2],
    latched: [bool; 2],
    hold_until: [f64; 2],
    width: [f32; 2],
    pub navigator: bool,
    pub pcb: bool,
    float: Option<PanelTab>,
}
impl Default for DockState {
    fn default() -> Self {
        Self {
            active: [PanelTab::Projects, PanelTab::Properties],
            pinned: [true, false],
            peek: [false; 2],
            latched: [false; 2],
            hold_until: [0.; 2],
            width: [220., 260.],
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
        ui.allocate_exact_size(Vec2::new(19., text.size().x + 12.), Sense::click());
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
        [
            PanelTab::Projects,
            PanelTab::Navigator,
            PanelTab::Pcb,
            PanelTab::Properties,
            PanelTab::Components,
            PanelTab::View,
        ]
        .into_iter()
        .filter(|&t| {
            t.side() == side
                && self.panel_available(t)
                && self.panel_open(t)
                && self.docks.float != Some(t)
        })
        .collect()
    }
    fn panel_available(&self, t: PanelTab) -> bool {
        if self.documents.tabs.is_empty() {
            return matches!(t, PanelTab::Projects | PanelTab::Properties);
        }
        match t {
            PanelTab::View | PanelTab::Pcb => self.tab == Tab::Pcb,
            PanelTab::Navigator => self.tab == Tab::Schematic,
            _ => true,
        }
    }
    pub(super) fn panel_open(&self, t: PanelTab) -> bool {
        match t {
            PanelTab::Projects => self.show_projects,
            PanelTab::Navigator => self.docks.navigator,
            PanelTab::Pcb => self.docks.pcb,
            PanelTab::Properties => self.show_properties,
            PanelTab::Components => self.show_components,
            PanelTab::View => self.show_view_configuration,
        }
    }
    fn set_panel_open(&mut self, t: PanelTab, open: bool) {
        match t {
            PanelTab::Projects => self.show_projects = open,
            PanelTab::Navigator => self.docks.navigator = open,
            PanelTab::Pcb => self.docks.pcb = open,
            PanelTab::Properties => self.show_properties = open,
            PanelTab::Components => self.show_components = open,
            PanelTab::View => self.show_view_configuration = open,
        }
    }
    pub(super) fn reveal(&mut self, t: PanelTab) {
        self.set_panel_open(t, true);
        self.docks.active[t.side()] = t;
        self.docks.peek[t.side()] = true;
        self.docks.latched[t.side()] = true;
    }
    pub(super) fn panel_entries(&mut self, ui: &mut egui::Ui) {
        for t in [
            PanelTab::Projects,
            PanelTab::Navigator,
            PanelTab::Pcb,
            PanelTab::Properties,
            PanelTab::Components,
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
            PanelTab::Projects => self.projects(ui),
            PanelTab::Properties => self.properties(ui),
            PanelTab::View => self.view_settings(ui),
            PanelTab::Components => self.component_browser(ui),
            PanelTab::Navigator | PanelTab::Pcb => {
                if let Some(state) = &self.state {
                    if t == PanelTab::Pcb {
                        ui.strong("Nets");
                        if ui
                            .selectable_label(self.highlight_net.is_none(), "All nets")
                            .clicked()
                        {
                            self.highlight_net = None;
                        }
                        for n in &state.pcb.nets {
                            if ui
                                .selectable_label(self.highlight_net == Some(n.id), &n.name)
                                .clicked()
                            {
                                self.highlight_net = Some(n.id);
                            }
                        }
                    }
                    ui.strong("Components");
                    let parts: Vec<_> = if t == PanelTab::Pcb {
                        state
                            .pcb
                            .components
                            .iter()
                            .map(|c| (&c.designator, c.id, c.position))
                            .collect()
                    } else {
                        state
                            .schematic
                            .components
                            .iter()
                            .map(|c| (&c.designator, c.id, c.position))
                            .collect()
                    };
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
            ui.strong(t.label());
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
    pub(super) fn side_group(&mut self, ui: &mut egui::Ui, side: usize) {
        let tabs = self.tabs(side);
        if tabs.is_empty() {
            return;
        }
        let mut active = self.docks.active[side];
        if !tabs.contains(&active) {
            active = tabs[0];
            self.docks.active[side] = active;
        }
        let panel = |id| {
            if side == 0 {
                egui::Panel::left(id)
            } else {
                egui::Panel::right(id)
            }
        };
        if self.docks.pinned[side] {
            let r = panel(["left_dock", "right_dock"][side])
                .resizable(true)
                .default_size(self.docks.width[side])
                .min_size(175.)
                .show(ui, |ui| {
                    self.panel_header(ui, active, side);
                    egui::Panel::bottom(egui::Id::unique(("dock_tabs", side))).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for t in tabs {
                                if ui.selectable_label(active == t, t.label()).clicked() {
                                    self.docks.active[side] = t;
                                }
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .id_salt(("dock_body", active))
                        .show(ui, |ui| self.panel_body(ui, active));
                });
            self.docks.width[side] = r.response.rect.width();
            return;
        }
        let now = ui.input(|i| i.time);
        let rail = panel(["left_edge", "right_edge"][side])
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
            || (ui.input(|i| i.pointer.any_pressed()) && self.pcb_ui.paused.is_none())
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
        if !self.panel_open(t) || !self.panel_available(t) {
            self.docks.float = None;
            return;
        }
        let mut open = true;
        egui::Window::new(t.label())
            .open(&mut open)
            .show(ctx, |ui| {
                if ui.small_button("Dock").clicked() {
                    self.docks.float = None;
                    self.docks.pinned[t.side()] = true;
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

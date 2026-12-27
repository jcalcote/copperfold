use super::*;

// Original editor glyphs on a 20-unit canvas.
#[derive(Clone, Copy)]
pub(super) enum Icon {
    Directives,
    String,
    Frame,
    Figures,
    Selection,
    Connection,
    Sheets,
    Move,
    Filter,
    Power,
    Ground,
    Fill,
    Region,
    Pointer,
    Part,
    Pad,
    Via,
    Wire,
    Junction,
    Label,
    Route,
    Remove,
    Probe,
    Layer,
    Accept,
    Cancel,
    Resume,
}

pub(super) fn icon(
    ui: &mut egui::Ui,
    kind: Icon,
    title: &str,
    active: bool,
    group: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::new(29., 27.), Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, title)
    });
    let visuals = ui.style().interact_selectable(&r, active);
    if active || r.hovered() {
        ui.painter()
            .rect_filled(rect.shrink(1.), 3., visuals.bg_fill);
    }
    let p = ui.painter();
    paint_icon(p, rect, kind, visuals.fg_stroke.color);
    if group {
        let q = rect.right_bottom() - Vec2::splat(2.);
        p.add(egui::Shape::convex_polygon(
            vec![q, q - Vec2::new(5., 0.), q - Vec2::new(0., 5.)],
            Color32::WHITE,
            Stroke::NONE,
        ));
    }
    r.on_hover_text(title)
}

pub(super) fn paint_icon(p: &egui::Painter, rect: Rect, kind: Icon, foreground: Color32) {
    let origin = rect.center() - Vec2::splat(10.);
    let at = |x: f32, y: f32| origin + Vec2::new(x, y);
    let color = match kind {
        Icon::Part | Icon::Route => Color32::from_rgb(248, 212, 120),
        Icon::String
        | Icon::Frame
        | Icon::Figures
        | Icon::Filter
        | Icon::Wire
        | Icon::Label
        | Icon::Sheets => Color32::from_rgb(147, 205, 241),
        Icon::Power | Icon::Ground | Icon::Cancel => Color32::from_rgb(240, 144, 147),
        _ => foreground,
    };
    let stroke = Stroke::new(1.55, color);
    let line = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ))
    };
    let pad = |x, y| p.circle_stroke(at(x, y), 2.35, stroke);
    match kind {
        Icon::Directives => {
            let red = Color32::from_rgb(224, 68, 58);
            p.rect_stroke(
                Rect::from_two_pos(at(1., 3.), at(18., 16.)),
                0.,
                Stroke::new(1., red),
                egui::StrokeKind::Middle,
            );
            p.add(egui::Shape::convex_polygon(
                vec![at(3., 5.), at(10., 5.), at(6.5, 10.)],
                red,
                Stroke::NONE,
            ));
        }
        Icon::Frame => super::drawing::frame_icon(p, rect.center(), color),
        Icon::String => {
            line(&[(3., 17.), (10., 3.), (17., 17.)]);
            line(&[(6., 12.), (14., 12.)]);
        }
        Icon::Figures => {
            p.add(egui::Shape::ellipse_stroke(
                at(10., 10.),
                Vec2::new(8., 6.),
                stroke,
            ));
        }
        Icon::Connection => {
            line(&[(4., 14.), (10., 14.), (10., 5.), (16., 5.)]);
            for (x, y) in [(4., 14.), (16., 5.)] {
                p.rect_filled(
                    Rect::from_center_size(at(x, y), Vec2::splat(5.)),
                    0.,
                    Color32::from_rgb(111, 220, 145),
                );
            }
        }
        Icon::Selection => {
            for i in [2., 8., 14.] {
                for edge in [2., 18.] {
                    line(&[(i, edge), (i + 4., edge)]);
                    line(&[(edge, i), (edge, i + 4.)]);
                }
            }
        }
        Icon::Sheets => {
            p.rect_filled(
                Rect::from_two_pos(at(4., 3.), at(16., 17.)),
                1.,
                Color32::from_rgb(64, 144, 125),
            );
            line(&[(1., 8.), (7., 8.)]);
            line(&[(13., 12.), (19., 12.)]);
        }
        Icon::Filter => {
            line(&[
                (2., 4.),
                (18., 4.),
                (11., 11.),
                (11., 17.),
                (9., 16.),
                (9., 11.),
                (2., 4.),
            ]);
        }
        Icon::Move => {
            for d in [-1., 1.] {
                let a = 10. + 8. * d;
                let b = 10. + 5. * d;
                line(&[(10., 10.), (10., a)]);
                line(&[(10., 10.), (a, 10.)]);
                line(&[(7., b), (10., a), (13., b)]);
                line(&[(b, 7.), (a, 10.), (b, 13.)]);
            }
        }
        Icon::Power => {
            line(&[(3., 5.), (17., 5.)]);
            line(&[(10., 5.), (10., 18.)]);
        }
        Icon::Ground => {
            line(&[(10., 2.), (10., 11.)]);
            for n in [0., 1., 2.] {
                line(&[(3. + n * 2., 11. + n * 3.), (17. - n * 2., 11. + n * 3.)]);
            }
        }
        Icon::Fill => {
            p.rect_filled(
                Rect::from_two_pos(at(2., 4.), at(18., 16.)),
                0.,
                stroke.color,
            );
        }
        Icon::Region => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    at(2., 5.),
                    at(12., 2.),
                    at(18., 8.),
                    at(15., 17.),
                    at(2., 17.),
                ],
                stroke.color,
                Stroke::NONE,
            ));
        }
        Icon::Pointer => {
            line(&[
                (3., 2.),
                (16., 11.),
                (10., 12.),
                (13., 18.),
                (10., 19.),
                (7., 13.),
                (3., 17.),
                (3., 2.),
            ]);
        }
        Icon::Pad => {
            p.rect_filled(
                Rect::from_two_pos(at(3., 5.), at(17., 15.)),
                2.,
                Color32::from_rgb(239, 184, 86),
            );
            p.circle_filled(at(10., 10.), 2., Color32::DARK_GRAY);
        }
        Icon::Via => {
            p.circle_filled(at(10., 10.), 6., Color32::from_rgb(113, 194, 221));
            p.circle_filled(at(10., 10.), 3., Color32::DARK_GRAY);
        }
        Icon::Part => {
            p.rect_stroke(
                Rect::from_two_pos(at(5., 4.), at(15., 16.)),
                1.,
                stroke,
                egui::StrokeKind::Middle,
            );
            for y in [6., 10., 14.] {
                line(&[(1., y), (5., y)]);
                line(&[(15., y), (19., y)]);
            }
        }
        Icon::Wire | Icon::Route | Icon::Remove => {
            pad(3., 15.);
            pad(17., 4.);
            if matches!(kind, Icon::Wire) {
                line(&[(5., 15.), (10., 15.), (10., 4.), (15., 4.)]);
            } else {
                line(&[(5., 15.), (8., 15.), (16., 7.), (17., 6.)]);
            }
            if matches!(kind, Icon::Remove) {
                line(&[(3., 2.), (8., 7.)]);
                line(&[(8., 2.), (3., 7.)]);
            }
        }
        Icon::Junction => {
            line(&[(1., 11.), (18., 11.)]);
            line(&[(10., 2.), (10., 11.)]);
            p.circle_filled(at(10., 11.), 3., stroke.color);
        }
        Icon::Label => {
            line(&[
                (1., 10.),
                (6., 4.),
                (18., 4.),
                (18., 16.),
                (6., 16.),
                (1., 10.),
            ]);
            line(&[(9., 12.), (11., 7.), (13., 12.)]);
        }
        Icon::Probe => {
            pad(7., 13.);
            line(&[(7., 13.), (16., 4.)]);
            line(&[(13., 3.), (17., 7.)]);
        }
        Icon::Layer => {
            line(&[(2., 7.), (10., 3.), (18., 7.), (10., 11.), (2., 7.)]);
            line(&[(2., 11.), (10., 15.), (18., 11.)]);
            line(&[(2., 15.), (10., 19.), (18., 15.)]);
        }
        Icon::Accept => {
            line(&[(2., 10.), (8., 16.), (18., 4.)]);
        }
        Icon::Cancel => {
            line(&[(4., 4.), (16., 16.)]);
            line(&[(16., 4.), (4., 16.)]);
        }
        Icon::Resume => {
            p.add(egui::Shape::convex_polygon(
                vec![at(5., 3.), at(17., 10.), at(5., 17.)],
                stroke.color,
                Stroke::NONE,
            ));
        }
    }
}

pub(super) fn power_icon(ui: &mut egui::Ui, name: &str) -> egui::Response {
    icon(
        ui,
        if name == "GND" {
            Icon::Ground
        } else {
            Icon::Power
        },
        &format!("Place Power Port · {name} · right-click for presets"),
        false,
        false,
    )
}

impl DesktopApp {
    pub(super) fn bar_tool(&mut self, tool: Tool) {
        if self.finish_directive_first() {
            return;
        }
        let prior = (tool == Tool::Probe).then(|| self.selection.ids.clone());
        self.reset_editor_interaction();
        if let Some(ids) = prior {
            self.selection.ids = ids;
            self.set_tool_prompt("Cross Probe · click or Enter · Ctrl jumps · Esc finishes");
        }
        self.tool = tool;
        match tool {
            Tool::SelectConnection => {
                self.status =
                    "Select Connection · click a wire, label, junction or terminal · Esc cancels"
                        .into()
            }
            Tool::Component => self.reveal(PanelTab::Components),
            Tool::Label => self.start_label(),
            Tool::Wire => self.set_tool_prompt(self.wire_status()),
            Tool::Route => self.set_tool_prompt(
                "Interactive Routing · pick copper or a connection line · Esc to finish",
            ),
            Tool::Junction => {
                self.set_tool_prompt("Manual Junction · click to place · Esc to finish")
            }
            _ => {}
        }
    }
    pub(super) fn tool_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            egui::Popup::menu(&icon(ui, Icon::Filter, "Selection Filter", false, true)).show(
                |ui| {
                    ui.set_width(278.);
                    self.type_controls(ui)
                },
            );
            ui.separator();
            if icon(
                ui,
                Icon::Pointer,
                "Select",
                self.tool == Tool::Select && !self.drawing.busy(),
                false,
            )
            .clicked()
            {
                self.bar_tool(Tool::Select);
            }
            let sheet = self.tab.is_schematic();
            {
                egui::Popup::menu(&icon(
                    ui,
                    Icon::Selection,
                    "Select and Deselect",
                    false,
                    true,
                ))
                .show(|ui| {
                    self.selection_choices(ui, true);
                    ui.menu_button("Deselect", |ui| self.selection_choices(ui, false));
                });
            }
            if sheet {
                if icon(
                    ui,
                    Icon::Connection,
                    "Select Connection",
                    self.tool == Tool::SelectConnection,
                    false,
                )
                .clicked()
                {
                    self.bar_tool(Tool::SelectConnection);
                }
                self.power_bar(ui);
                self.simulation.source_bar(ui);
                egui::Popup::menu(&icon(ui, Icon::Sheets, "Sheets", false, true))
                    .show(|ui| self.terminal_menu(ui));
                egui::Popup::menu(&icon(ui, Icon::Move, "Move and Drag", false, true)).show(|ui| {
                    for (name, keep) in [("Move", false), ("Drag", true)] {
                        if ui.button(name).clicked() {
                            self.arm_pickup(name, keep);
                            ui.close();
                        }
                    }
                    self.block_move_menu(ui);
                });
            }
            ui.separator();
            self.active_items(ui);
            ui.separator();
            if sheet && self.drawing_target().is_some() {
                let label = match self.last_directive {
                    Some(Tool::ParameterSet) => "Parameter Set",
                    Some(Tool::Blanket) => "Blanket",
                    _ => "Directives",
                };
                let response = icon(
                    ui,
                    Icon::Directives,
                    &format!("{label} · right-click for Directives"),
                    matches!(
                        self.tool,
                        Tool::CompileMask | Tool::ParameterSet | Tool::Blanket
                    ),
                    true,
                );
                if let Some(last) = self.last_directive {
                    let id = response.id.with("directive menu");
                    if response.secondary_clicked()
                        || response.is_pointer_button_down_on()
                            && ui.input(|i| {
                                i.pointer
                                    .press_start_time()
                                    .is_some_and(|t| i.time - t > 0.6)
                            })
                    {
                        egui::Popup::open_id(ui.ctx(), id);
                    }
                    if response.clicked() && !egui::Popup::is_id_open(ui.ctx(), id) {
                        self.start_directive(last)
                    }
                    egui::Popup::from_response(&response)
                        .id(id)
                        .open_memory(None)
                        .show(|ui| self.directive_menu(ui));
                } else {
                    egui::Popup::menu(&response).show(|ui| self.directive_menu(ui));
                }
                if icon(
                    ui,
                    Icon::String,
                    "Text String",
                    self.drawing.tool() == Some("Text String"),
                    false,
                )
                .clicked()
                {
                    self.place_string();
                }
                if icon(
                    ui,
                    Icon::Frame,
                    "Text Frame",
                    self.drawing.tool() == Some("Text Frame"),
                    false,
                )
                .clicked()
                {
                    self.place_frame();
                }
                egui::Popup::menu(&icon(
                    ui,
                    Icon::Figures,
                    "Drawing Tools",
                    self.drawing
                        .tool()
                        .is_some_and(|t| !matches!(t, "Text String" | "Text Frame")),
                    true,
                ))
                .show(|ui| self.figure_menu(ui));
            }
            if self.tab == Tab::Pcb {
                if icon(ui, Icon::Connection, "ActiveRoute    Shift+A", false, false).clicked() {
                    self.open_guided(true)
                }
                egui::Popup::menu(&icon(ui, Icon::Move, "Move", false, true))
                    .show(|ui| self.move_menu(ui));
                for (name, k) in [
                    ("Pad", eda_model::primitive::Kind::Pad),
                    ("Via", eda_model::primitive::Kind::Via),
                ] {
                    if icon(
                        ui,
                        if name == "Pad" { Icon::Pad } else { Icon::Via },
                        name,
                        false,
                        false,
                    )
                    .clicked()
                    {
                        self.start_primitive(k);
                    }
                }
                if icon(
                    ui,
                    Icon::Fill,
                    "Place Fill",
                    self.placement_kind() == Some(eda_model::pcb::CopperKind::Fill),
                    false,
                )
                .clicked()
                {
                    self.start_fixed(eda_model::pcb::CopperKind::Fill);
                }
                if icon(
                    ui,
                    Icon::Region,
                    "Place Solid Region",
                    self.placement_kind() == Some(eda_model::pcb::CopperKind::Region),
                    false,
                )
                .clicked()
                {
                    self.start_fixed(eda_model::pcb::CopperKind::Region);
                }
            }
            if self.tool == Tool::Route
                && !self.placement_paused
                && icon(ui, Icon::Layer, "Change routing layer", false, false).clicked()
            {
                self.activate_layer(self.next_layer());
            }
            if self.placement_paused
                && icon(ui, Icon::Resume, "Resume placement", false, false).clicked()
            {
                self.resume_interaction();
            }
            if !self.placement_paused
                && !self.path.is_empty()
                && icon(ui, Icon::Accept, "Finish", false, false).clicked()
            {
                self.commit_path();
            }
            if self.tool != Tool::Select && !self.placement_paused {
                let label = match self.tool {
                    Tool::Wire if self.path.len() >= 2 => "Finish this wire (Esc)",
                    Tool::Wire | Tool::Route if !self.path.is_empty() => {
                        "Drop pending connection (Esc)"
                    }
                    _ => "Leave tool (Esc)",
                };
                if icon(ui, Icon::Cancel, label, false, false).clicked()
                    && !self.finish_connection_stage()
                {
                    self.bar_tool(Tool::Select);
                }
            }
            self.unused_bar_space(ui, 26.);
        });
    }
    pub(super) fn placement_group(&mut self, ui: &mut egui::Ui) {
        let sheet = self.tab.is_schematic();
        let tools: &[_] = if sheet {
            &[
                (Tool::Wire, EditorAction::Wire),
                (Tool::Junction, EditorAction::Junction),
                (Tool::Label, EditorAction::NetLabel),
            ]
        } else {
            &[
                (Tool::Route, EditorAction::Route),
                (Tool::Unroute, EditorAction::Unroute),
            ]
        };
        let group = usize::from(!sheet);
        let index = self.bar_choice[group];
        let (tool, action) = tools[index];
        let name = self.command_tip(action);
        let r = icon(
            ui,
            self.command_info(action).image.definition().icon,
            &format!("{name}\nHold or right-click for more tools"),
            self.tool == tool,
            true,
        );
        let id = r.id.with("group menu");
        let held = r.contains_pointer()
            && ui.input(|i| {
                i.pointer.primary_down()
                    && i.pointer.press_origin().is_some_and(|p| r.rect.contains(p))
                    && i.pointer
                        .press_start_time()
                        .is_some_and(|t| i.time - t >= 1.)
            });
        if r.is_pointer_button_down_on() && !held {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(25));
        }
        if held || r.secondary_clicked() {
            egui::Popup::open_id(ui.ctx(), id);
        }
        if r.clicked() && !egui::Popup::is_id_open(ui.ctx(), id) {
            self.command_click(ui, action);
        }
        egui::Popup::from_response(&r)
            .id(id)
            .open_memory(None)
            .show(|ui| {
                if sheet {
                    self.bus_menu(ui);
                } else if self.tab == Tab::Pcb {
                    self.tune_buttons(ui, None);
                    self.signal_button(
                        ui,
                        signal_tools::Page::PairRoute,
                        "Interactive Differential Pair Routing",
                    );
                    self.signal_button(ui, signal_tools::Page::Bus, "Interactive Multi-Routing");
                }
                for (i, &(_, action)) in tools.iter().enumerate() {
                    if ui
                        .add(
                            egui::Button::new((
                                self.command_info(action).image.glyph(),
                                self.command_info(action).title(),
                            ))
                            .shortcut_text(self.command_hint(action))
                            .selected(i == index),
                        )
                        .clicked()
                    {
                        if !Self::customize_click(ui) {
                            self.bar_choice[group] = i;
                        }
                        self.command_click(ui, action);
                        ui.close();
                    }
                }
            });
    }
}

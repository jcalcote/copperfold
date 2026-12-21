use super::*;

#[derive(Default)]
pub(super) struct Panes {
    pub(super) vertical: Option<bool>,
    pub(super) fraction: f32,
    pub(super) probe: Option<(Tab, Id, Point)>,
}
impl DesktopApp {
    pub(super) fn pcb_options(&self) -> PcbViewOptions<'_> {
        PcbViewOptions {
            inner: self.state.as_ref().map_or(0, |s| s.pcb.board.mask())
                & !3
                & !self.stack_ui.hidden
                & if self.pcb_ui.mode == LayerMode::Hide {
                    self.layer.bit()
                } else {
                    u64::MAX
                },
            colors: (!self.colors.hide_board).then_some(&self.colors.board),
            dim: self.views.dim,
            variant: self.variants.active,
            mask: self.mask_visible,
            paste: self.paste_visible,
            top: self.view_top_copper
                && (self.pcb_ui.mode != LayerMode::Hide || self.layer == Layer::TopCopper),
            bottom: self.view_bottom_copper
                && (self.pcb_ui.mode != LayerMode::Hide || self.layer == Layer::BottomCopper),
            active: self.layer,
            mode: self.pcb_ui.mode,
            connections: self.view_connections,
            designators: self.view_designators,
            probes: self.testpoints.overlay,
            plotted: self.plotted_legend,
            assembly_overlay: self.assembly_overlay,
            comments: self.view_comments,
            highlight: self.highlight_net,
        }
    }
    pub(super) fn paint_sheet(
        &self,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        selection: &Selection,
    ) -> captions::SheetHits {
        if let Some(sheet) = state.schematic.sheets.first() {
            sheet_page::draw(
                &state.manifest,
                painter,
                view,
                sheet,
                &self.document_name(sheet.file.map_or(Tab::Schematic, |f| Tab::Child(f.0))),
                self.documents.full_schematic.as_ref().map_or(
                    (1, state.schematic.sheets.len()),
                    |s| {
                        (
                            s.sheets.iter().position(|p| p.id == sheet.id).unwrap_or(0) + 1,
                            s.sheets.len(),
                        )
                    },
                ),
                sheet
                    .visible_grid
                    .then_some(sheet.snap_grid_native as f32 / NATIVE_PER_MM),
            );
        }
        let channel = self.color_channel();
        let rects = draw_schematic(
            painter,
            state,
            view,
            selection,
            self.variants.active,
            self.preferences.numeric_unit_suffix,
            |id| {
                if self.colors.hide_sheet || self.colors.wires.is_empty() {
                    None
                } else {
                    let physical = channel.map_or(id, |c| eda_engine::channels::scoped(c, id));
                    self.colors.wires.get(&physical).copied()
                }
            },
        );
        for part in state
            .schematic
            .components
            .iter()
            .filter(|c| !c.part_options.no_connect.is_empty())
        {
            if let Some(symbol) = state
                .symbols
                .symbols
                .iter()
                .find(|s| s.id == part.symbol_id)
            {
                for pin in symbol
                    .pins
                    .iter()
                    .filter(|pin| part.part_options.no_connect.contains(&pin.number))
                {
                    let at =
                        view.screen(eda_engine::connectivity::pin_position(part, pin.position));
                    for delta in [Vec2::new(4., 4.), Vec2::new(4., -4.)] {
                        painter.line_segment(
                            [at - delta, at + delta],
                            Stroke::new(1.3, Color32::DARK_BLUE),
                        );
                    }
                }
            }
        }
        self.draw_sheet_interfaces(painter, state, view);
        rects
    }
    pub(super) fn paint_board(
        &self,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        selection: &Selection,
        grid: f32,
        dragging: bool,
    ) {
        let outline: Vec<_> = state
            .pcb
            .board
            .outline
            .iter()
            .map(|&p| view.screen(p))
            .collect();
        painter.add(egui::Shape::mesh(board_fill(&outline, self.board_color)));
        self.paint_pours(painter, state, view);
        if self.show_pcb_grid {
            draw_grid(
                painter,
                view,
                grid,
                Color32::from_rgba_unmultiplied(132, 139, 147, 120),
                Color32::from_rgba_unmultiplied(125, 134, 144, 200),
            );
        }
        self.clearance_shading(painter, state, view);
        let mut preview_ratsnest = if dragging {
            ratsnest(state)
        } else {
            self.ratsnest.clone()
        };
        preview_ratsnest.retain(|(id, _, _)| !self.hidden_connections.contains(id));
        draw_pcb(
            painter,
            state,
            view,
            selection,
            &preview_ratsnest,
            self.pcb_options(),
        );
    }
    fn active_canvas(&mut self, ui: &mut egui::Ui) {
        if matches!(self.tab, Tab::Drawing(_)) {
            self.draftsman_canvas(ui);
            return;
        }
        if self.tab.is_design() {
            let canvas = ui.available_rect_before_wrap();
            egui::Area::new(egui::Id::unique("active_bar"))
                .order(egui::Order::Middle)
                .movable(false)
                .pivot(egui::Align2::CENTER_TOP)
                .fixed_pos(canvas.center_top() + Vec2::new(0., 4.))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(3)
                        .show(ui, |ui| self.toolbar(ui));
                });
        }
        self.editor(ui);
    }
}

impl DesktopApp {
    pub(super) fn split_menu(&mut self, ui: &mut egui::Ui, tab: Tab) {
        if self.free.active.is_none() && ui.button("Save").clicked() {
            self.save_tab(tab);
            ui.close();
        }
        if self.free.active.is_none() && ui.button("Save All").clicked() {
            self.request(Operation::SaveAll);
            ui.close();
        }
        if ui
            .button(format!("Close {}", self.document_name(tab)))
            .clicked()
        {
            self.start_close(ui.ctx(), tab);
            ui.close();
        }
        if self.free.active.is_none()
            && tab.is_design()
            && self.document_id(Tab::Schematic).is_some()
            && self.document_id(Tab::Pcb).is_some()
        {
            for (name, vertical) in [("Split Vertical", true), ("Split Horizontal", false)] {
                if ui.button(name).clicked() {
                    for doc in [Tab::Schematic, Tab::Pcb] {
                        if !self.documents.tabs.contains(&doc) {
                            self.documents.tabs.push(doc);
                        }
                    }
                    self.select_tab(tab);
                    if self.panes.vertical.is_none() {
                        self.panes.fraction = 0.5;
                        self.schematic_camera = None;
                        self.pcb_camera = None;
                    }
                    self.panes.vertical = Some(vertical);
                    ui.close();
                }
            }
        }
        if ui
            .add_enabled(
                self.panes.vertical.is_some(),
                egui::Button::new("Merge All"),
            )
            .clicked()
        {
            self.panes.vertical = None;
            ui.close();
        }
    }

    pub(super) fn split_visible(&self) -> bool {
        self.panes.vertical.is_some()
            && self.tab.is_design()
            && [self.sheet_pane_tab(), Tab::Pcb]
                .iter()
                .all(|t| self.documents.tabs.contains(t))
    }
    pub(super) fn design_space(&mut self, ui: &mut egui::Ui) {
        if !self.split_visible() {
            self.document_strip(ui, None);
            if self.free.active.is_none()
                && !self.split_visible()
                && !self.documents.tabs.is_empty()
            {
                self.pane_content(ui, self.tab, true);
            }

            return;
        }
        let rect = ui.available_rect_before_wrap();
        let vertical = self.panes.vertical == Some(true);
        let start = if vertical { rect.left() } else { rect.top() };
        let size = if vertical {
            rect.width()
        } else {
            rect.height()
        };
        let middle = start + size * self.panes.fraction;
        let mut first = rect;
        let mut second = rect;
        if vertical {
            first.max.x = middle - 3.;
            second.min.x = middle + 3.;
        } else {
            first.max.y = middle - 3.;
            second.min.y = middle + 3.;
        }
        let divider = if vertical {
            Rect::from_min_max(first.right_top(), second.left_bottom())
        } else {
            Rect::from_min_max(first.left_bottom(), second.right_top())
        };
        let handle = ui.interact(divider, ui.scope_id().with("pane divider"), Sense::drag());
        handle.clone().on_hover_cursor(if vertical {
            egui::CursorIcon::ResizeHorizontal
        } else {
            egui::CursorIcon::ResizeVertical
        });
        ui.painter()
            .rect_filled(divider, 0., ui.visuals().widgets.inactive.bg_fill);
        if handle.dragged()
            && let Some(p) = handle.interact_pointer_pos()
        {
            let pos = if vertical { p.x } else { p.y };
            self.panes.fraction = ((pos - start) / size.max(1.)).clamp(0.18, 0.82);
        }
        let sheet_tab = self.sheet_pane_tab();
        let panes = [(sheet_tab, first), (Tab::Pcb, second)];
        if ui.input(|i| i.pointer.any_pressed()) {
            for (tab, area) in panes {
                if tab != self.tab && ui.rect_contains_pointer(area) {
                    self.select_tab(tab);
                }
            }
        }
        // Draw the focused pane first so a selection made this frame is visible in its peer.
        let active = self.tab;
        for (tab, area) in panes
            .into_iter()
            .filter(|(t, _)| *t == active)
            .chain(panes.into_iter().filter(|(t, _)| *t != active))
        {
            let mut child = ui.new_child(egui::UiBuilder::new().id_salt(tab).max_rect(area));
            child.set_clip_rect(area.intersect(ui.clip_rect()));
            self.document_strip(&mut child, Some(tab));
            if self.free.active.is_some() || self.tab != active || !self.split_visible() {
                ui.ctx().request_repaint();
                return;
            }
            self.pane_content(&mut child, tab, tab == active);
            if tab == active {
                ui.painter().hline(
                    area.x_range(),
                    area.top(),
                    Stroke::new(2., ui.visuals().selection.stroke.color),
                );
            }
        }
    }

    fn peer_canvas(&mut self, ui: &mut egui::Ui, tab: Tab) {
        let Some(s) = &self.state else { return };
        let mut projected;
        let s = if tab.is_schematic()
            && let Some(full) = &self.documents.full_schematic
            && let Some(doc) = self.document_id(tab).and_then(|id| full.document(id))
        {
            projected = s.clone();
            projected.schematic = doc;
            &projected
        } else {
            s
        };
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::hover());
        let slot = if tab == Tab::Pcb {
            &mut self.pcb_camera
        } else {
            &mut self.schematic_camera
        };
        let camera = slot.get_or_insert_with(|| Camera::fit(rect, bounds(s, tab)));
        camera.vertical = if tab == Tab::Pcb { -1. } else { 1. };
        if let Some(p) = response.hover_pos() {
            ui.input(|i| self.preferences.wheel.navigate(camera, rect, p, &i.events));
        }
        if let Some((t, p)) = self.focused
            && t == tab
        {
            camera.scale = camera.scale.max(if tab == Tab::Pcb { 35. } else { 10. });
            camera.center_on(p);
            self.focused = None;
        }
        let view = View {
            rect,
            camera: *camera,
        };
        let mut selection = Selection::default();
        selection.ids = if self.cross_select {
            self.matching_components()
        } else {
            self.documents
                .selections
                .get(&tab)
                .cloned()
                .unwrap_or_default()
        };
        let painter = ui.painter_at(rect);
        if tab == Tab::Pcb {
            painter.rect_filled(rect, 0., self.workspace_color);
            self.paint_board(&painter, s, &view, &selection, self.pcb_grid, false);
            draw_pcb_components(&painter, s, &view, &selection, self.pcb_options());
        } else {
            painter.rect_filled(rect, 0., Color32::from_rgb(188, 196, 201));
            self.paint_sheet(&painter, s, &view, &selection);
        }
        if let Some((target, _, at)) = self.panes.probe
            && target == tab
        {
            let c = view.screen(at);
            painter.circle_stroke(c, 10., Stroke::new(2., Color32::from_rgb(40, 205, 200)));
            painter.circle_stroke(c, 14., Stroke::new(1., Color32::from_rgb(40, 205, 200)));
        }
    }
}

impl DesktopApp {
    fn pane_content(&mut self, ui: &mut egui::Ui, tab: Tab, active: bool) {
        if tab == Tab::Pcb && (self.preparing.is_some() || self.board_failed) {
            self.board_progress(ui);
            return;
        }
        if tab == Tab::Pcb && self.mechanical.active && active {
            self.mechanical_view(ui);
            return;
        }
        let mut body = ui.available_rect_before_wrap();
        if tab == Tab::Pcb {
            let mut strip = body;
            strip.min.y = strip.max.y - 24.;
            body.max.y = strip.min.y - 2.;
            let mut tabs = ui.new_child(egui::UiBuilder::new().id_salt("layers").max_rect(strip));
            self.layer_tabs(&mut tabs);
        }
        let mut canvas = ui.new_child(egui::UiBuilder::new().id_salt("drawing").max_rect(body));
        canvas.set_clip_rect(body.intersect(ui.clip_rect()));
        if active {
            self.active_canvas(&mut canvas);
        } else {
            self.peer_canvas(&mut canvas, tab);
        }
    }
    pub(super) fn document_strip(&mut self, ui: &mut egui::Ui, pane: Option<Tab>) {
        self.sync_navigation();
        let zoom = self.free.active.is_none()
            && !self.flow.editing()
            && self.tab.is_design()
            && pane.is_none_or(|p| p == self.tab)
            && ui.available_width() > 185.;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - if zoom { 105. } else { 0. }).max(50.);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(egui::vec2(width, 22.), layout, |ui| {
                ui.set_width(width);
                let reveal =
                    free::reveal_active(ui, self.active_view().map(|v| v.owned(self.session())));
                egui::ScrollArea::horizontal()
                    .id_salt(("project_tabs", pane))
                    .max_width(width)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for v in self.documents.nav.order.clone() {
                                if let Some(p) = pane
                                    && !(v == EditorView::Document(p)
                                        || p.is_schematic() && v != EditorView::Document(Tab::Pcb))
                                {
                                    continue;
                                }
                                let label = if let EditorView::Free(id) = v {
                                    self.free.short_label(id)
                                } else {
                                    self.short_group_label(v)
                                };
                                let font = egui::TextStyle::Button.resolve(ui.style());
                                let text = ui.painter().layout_no_wrap(
                                    label.clone(),
                                    font,
                                    ui.visuals().text_color(),
                                );
                                let size = egui::vec2((text.size().x + 42.).min(width), 20.);
                                ui.allocate_ui_with_layout(size, layout, |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.;
                                    let response = ui
                                        .push_id(v.owned(self.session()), |ui| {
                                            ui.add(
                                                egui::Button::selectable(
                                                    self.active_view() == Some(v),
                                                    &label,
                                                )
                                                .truncate(),
                                            )
                                        })
                                        .inner
                                        .on_hover_text(self.group_label(v));
                                    if reveal && self.active_view() == Some(v) {
                                        response.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if response.clicked() {
                                        self.activate(v);
                                    }
                                    response.context_menu(|ui| {
                                        if ui.button("Close All of Same Editor").clicked() {
                                            self.group.close =
                                                Some(group::Scope::Same(self.editor_kind(v)));
                                            ui.close();
                                        }
                                        match v {
                                            EditorView::Other(id, _) => {
                                                if ui.button("Close").clicked() {
                                                    self.close_view(ui.ctx(), v);
                                                    ui.close();
                                                }
                                                if let Some(a) = self.group.parked.get_mut(&id)
                                                    && ui.button("Save").clicked()
                                                {
                                                    match v.local() {
                                                        EditorView::Document(t) => a.save_tab(t),
                                                        EditorView::Constraint(i) => {
                                                            a.save_requirement(i);
                                                        }
                                                        _ => {}
                                                    }
                                                    ui.close();
                                                }
                                                self.group_save_button(ui);
                                            }
                                            EditorView::Free(id) => {
                                                if self.free.design(id)
                                                    && let Some(a) = free::save_menu(ui)
                                                {
                                                    self.free_action(id, a);
                                                }
                                                if ui.button("Close").clicked() {
                                                    self.close_view(ui.ctx(), v);
                                                    ui.close();
                                                }
                                            }
                                            EditorView::Document(t) => self.split_menu(ui, t),
                                            EditorView::Constraint(i) => {
                                                if ui.button("Close").clicked() {
                                                    self.review_requirement(i, true);
                                                    ui.close();
                                                }
                                            }
                                        }
                                    });
                                    if ui
                                        .small_button("×")
                                        .on_hover_text("Close document")
                                        .clicked()
                                        || self.preferences.middle_close
                                            && response.middle_clicked()
                                    {
                                        self.close_view(ui.ctx(), v);
                                    }
                                });
                            }
                        })
                    });
            });
            if zoom {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Fit").on_hover_text("Fit Document").clicked() {
                        self.fit_view = Some(FitTarget::Document);
                    }
                    if ui.button("+").on_hover_text("Zoom In").clicked() {
                        self.zoom_request = Some(1.5);
                    }
                    if ui.button("−").on_hover_text("Zoom Out").clicked() {
                        self.zoom_request = Some(1.0 / 1.5);
                    }
                });
            }
        });
    }
}

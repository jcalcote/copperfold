use super::*;

#[derive(Default)]
pub(super) struct Panes {
    pub(super) live: Vec<Tab>,
    pub(super) drawings: HashMap<Id, publishing::Editor>,
    pub(super) probe: Option<(Tab, Id, Point)>,
}
impl DesktopApp {
    pub(super) fn pcb_options(&self) -> PcbViewOptions<'_> {
        PcbViewOptions {
            swatches: &self.pcb_ui.swatches,
            inner: self.state.as_ref().map_or(0, |s| s.pcb.board.mask())
                & !3
                & !self.stack_ui.hidden
                & if self.pcb_ui.mode == LayerMode::Hide {
                    self.layer.bit()
                } else {
                    u64::MAX
                },
            colors: &self.colors.board,
            hide_colors: self.colors.hide_board,
            dim: self.views.dim,
            variant: self.variants.active,
            annotations: self.annotation_visible,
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
            highlight: if self.tool == Tool::Route && !self.path.is_empty() {
                self.net
            } else {
                self.highlight_net
            },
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
            let title = eda_engine::numbering::title(
                &state.manifest,
                self.documents
                    .full_schematic
                    .as_ref()
                    .unwrap_or(&state.schematic),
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
                self.documents.hierarchy.compiled,
            );
            sheet_page::draw(title, painter, view, sheet, &self.preferences.wiring);
        }
        let channel = self.color_channel();
        let exact = state.manifest.exact_names();
        if exact {
            self.draw_sheet_interfaces(painter, state, view);
        }
        let rects = draw_schematic(
            painter,
            state,
            view,
            selection,
            self.variants.active.filter(|_| {
                self.documents.hierarchy.compiled.is_some()
                    || !self.documents.full_schematic.as_ref().is_some_and(|full| {
                        state
                            .schematic
                            .sheets
                            .first()
                            .is_some_and(|p| full.repeated(p.id))
                    })
            }),
            (
                self.preferences.numeric_unit_suffix,
                &self.preferences.wiring,
            ),
            |id| {
                if self.preferences.hide_sheet_colors || self.colors.wires.is_empty() {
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
        if !exact {
            self.draw_sheet_interfaces(painter, state, view);
        }
        directives::paint(painter, view, state, selection);
        compile_mask::paint(painter, view, state, selection);
        self.paint_navigation(painter, view, state);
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
        if dragging && self.route_drag.is_none() {
            match self.pcb_ui.pickup.lines {
                2 => preview_ratsnest.clear(),
                1 => {
                    let lands = eda_engine::geometry::lands(state);
                    let centers: HashMap<_, _> =
                        lands.iter().map(|c| (c.object_id, c.anchor())).collect();
                    preview_ratsnest.clear();
                    for net in &state.pcb.nets {
                        let mut points = net
                            .member_pad_ids
                            .iter()
                            .filter_map(|id| centers.get(id).copied())
                            .collect::<Vec<_>>();
                        let Some(first) = points.pop() else {
                            continue;
                        };
                        let mut current = first;
                        let mut nearest = vec![(f64::INFINITY, first); points.len()];
                        while !points.is_empty() {
                            for (best, b) in nearest.iter_mut().zip(&points) {
                                let distance = (current.x.abs_diff(b.x) as f64)
                                    .hypot(current.y.abs_diff(b.y) as f64);
                                if distance < best.0 {
                                    *best = (distance, current);
                                }
                            }
                            let i = nearest
                                .iter()
                                .enumerate()
                                .min_by(|(_, a), (_, b)| a.0.total_cmp(&b.0))
                                .unwrap()
                                .0;
                            let (_, a) = nearest.swap_remove(i);
                            current = points.swap_remove(i);
                            preview_ratsnest.push((net.id, a, current));
                        }
                    }
                }
                _ => {}
            }
        }
        if self.pcb_ui.mode != LayerMode::Normal
            && !self.pcb_ui.pickup.all_lines
            && !preview_ratsnest.is_empty()
        {
            let mut visible = HashSet::new();
            for c in eda_engine::geometry::copper(state)
                .iter()
                .filter(|c| c.layers & self.layer.bit() != 0)
            {
                let mut add = |at: Point| {
                    visible.insert((c.net_id, at.x, at.y));
                };
                add(c.anchor());
                if let eda_engine::geometry::Shape::Capsule(a, b, _) = c.shape {
                    for q in [a, b] {
                        add(Point::new(q.x as i64, q.y as i64));
                    }
                }
            }
            preview_ratsnest.retain(|(id, a, b)| {
                [a, b]
                    .into_iter()
                    .all(|p| visible.contains(&(Some(*id), p.x, p.y)))
            });
        }
        if self.from_to.is_some() {
            preview_ratsnest.clear()
        }
        preview_ratsnest.retain(|(id, _, _)| !self.hidden_connections.contains(id));
        draw_pcb(
            painter,
            state,
            view,
            selection,
            &preview_ratsnest,
            self.pcb_options(),
        );
        mechanical::bodies::paint(painter, view, state, selection);
    }
    pub(super) fn paint_static_board(
        &self,
        painter: &egui::Painter,
        state: &ProjectState,
        view: &View,
        selection: &Selection,
    ) {
        painter.rect_filled(view.rect, 0., self.workspace_color);
        self.paint_board(painter, state, view, selection, self.pcb_grid, false);
        draw_pcb_components(painter, state, view, selection, self.pcb_options());
    }
    /// The active bar floats over the viewport. Reserve its height in
    /// addition to flyout bounds for paint-only prompts and measurement grips.
    pub(super) fn feedback_canvas(&self, ui: &egui::Ui, rect: Rect) -> Rect {
        let mut safe = self.free.docks.unobscured(rect);
        if self.active_visible()
            && self.customization.is_none()
            && let Some(bar) = ui.memory(|m| m.area_rect(egui::Id::unique("active_bar")))
            && safe.intersects(bar)
            && bar.bottom() < safe.center().y
        {
            safe.min.y = bar.bottom() + 3.;
        }
        safe
    }

    fn active_canvas(&mut self, ui: &mut egui::Ui) {
        if matches!(self.tab, Tab::Drawing(_)) {
            self.draftsman_canvas(ui);
            return;
        }
        if self.tab.is_design() && self.active_visible() && self.customization.is_none() {
            let canvas = ui.available_rect_before_wrap();
            egui::Area::new(egui::Id::unique("active_bar"))
                .order(egui::Order::Middle)
                .movable(false)
                .constrain_to(canvas)
                .pivot(egui::Align2::CENTER_TOP)
                .fixed_pos(canvas.center_top() + Vec2::new(0., 4.))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(2)
                        .fill(Color32::from_gray(66))
                        .show(ui, |ui| {
                            ui.set_max_width((canvas.width() - 8.).max(1.));
                            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                            egui::ScrollArea::horizontal()
                                .min_scrolled_width(0.)
                                .show(ui, |ui| self.toolbar(ui));
                        });
                });
        }
        self.editor(ui);
    }
}

impl DesktopApp {
    #[cfg(test)]
    pub(super) fn split_visible(&self) -> bool {
        self.tab.is_design()
            && self.panes.live.contains(&Tab::Pcb)
            && self.panes.live.contains(&self.sheet_pane_tab())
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
        let (slot, history) = if tab == Tab::Pcb {
            (&mut self.pcb_camera, &mut self.zoom_history[1])
        } else if self.documents.hierarchy.last_sheet == Some(tab) {
            (&mut self.schematic_camera, &mut self.zoom_history[0])
        } else {
            let (slot, history) = self.documents.nav.cameras.entry(tab).or_default();
            (slot, history)
        };
        let camera = slot.get_or_insert_with(|| Camera::fit(rect, bounds(s, tab)));
        camera.vertical = if tab == Tab::Pcb { -1. } else { 1. };
        let old = *camera;
        if let Some(bounds) = self.documents.cross.zoom.remove(&tab) {
            let visible = self.free.docks.unobscured(rect);
            *camera = Camera::fit(visible, bounds);
            camera.vertical = old.vertical;
            camera.pan(visible.center() - rect.center());
            self.focused = self.focused.filter(|(t, _)| *t != tab);
        }
        let mut layers = 0;
        if let Some(p) = response.hover_pos()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            history.pointer(rect, p);
            layers = ui.input(|i| self.preferences.wheel.navigate(camera, rect, p, &i.events));
        }
        if let Some((t, p)) = self.focused
            && t == tab
        {
            if self.panes.probe.is_none() || self.preferences.probe_zoom {
                camera.scale = camera.scale.max(if tab == Tab::Pcb { 35. } else { 10. });
            }
            camera.center_on(p);
            camera.pan(self.free.docks.unobscured(rect).center() - rect.center());
            self.focused = None;
        }
        if old != *camera {
            history.remember(old, true);
            if old.scale != camera.scale {
                history.reset_fine();
            }
        }
        let view = View {
            pcb_origin: (tab == Tab::Pcb).then_some(self.pcb_ui.origin),
            rect,
            camera: *camera,
        };
        let mut selection = Selection::default();
        selection.ids = if self.tab == tab {
            self.selection.ids.clone()
        } else {
            self.documents
                .selections
                .get(&tab)
                .cloned()
                .unwrap_or_default()
        };
        selection.ids.sort_unstable();
        selection.pins = if tab == self.tab {
            self.selection.pins.clone()
        } else {
            self.documents
                .cross
                .pins
                .get(&tab)
                .cloned()
                .unwrap_or_default()
        };
        let painter = ui.painter_at(rect);
        if tab == Tab::Pcb {
            self.paint_static_board(&painter, s, &view, &selection);
            self.paint_board_navigation(&painter, &view, s);
        } else {
            painter.rect_filled(rect, 0., Color32::from_rgb(188, 196, 201));
            self.paint_sheet(&painter, s, &view, &selection);
        }
        self.cross_overlay(&painter, s, &view, tab, &selection);
        if tab == Tab::Pcb && !self.placement_paused && !self.command_help && self.path.is_empty() {
            self.step_layers(layers);
        }
    }
}

impl DesktopApp {
    pub(super) fn pane_content(&mut self, ui: &mut egui::Ui, tab: Tab, active: bool) {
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
            if active {
                egui::ScrollArea::horizontal()
                    .id_salt("pcb layer tabs")
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(&mut tabs, |ui| self.layer_tabs(ui));
            } else {
                tabs.label("PCB");
            }
        }
        let mut canvas = ui.new_child(egui::UiBuilder::new().id_salt("drawing").max_rect(body));
        canvas.set_clip_rect(body.intersect(ui.clip_rect()));
        if active {
            self.active_canvas(&mut canvas);
        } else {
            self.peer_canvas(&mut canvas, tab);
        }
    }
}

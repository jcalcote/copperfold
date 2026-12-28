//! Draftsman uses the regular design space, document history and Properties panel.
use super::*;
impl DesktopApp {
    pub(in crate::desktop::ui) fn membership_drawing_dirty(&self) -> bool {
        self.draftsman
            .as_ref()
            .is_some_and(|e| e.busy() || e.book != e.original)
    }
    #[cfg(test)]
    pub(in crate::desktop::ui) fn remove_drawing(&mut self, i: usize) {
        if !self.flush_drawing() {
            return;
        }
        let Some(mut book) = self.state.as_ref().and_then(|s| Book::read(s).ok()) else {
            return;
        };
        if i >= book.documents.len() {
            return;
        }
        let removed = book.documents.remove(i);
        let ids = &mut book.drawing_output.selected;
        if !ids.is_empty() {
            ids.retain(|id| *id != removed.id);
            if ids.is_empty() {
                book.drawing_pdf = false;
            }
        }
        if book.documents.is_empty() {
            book.drawing_pdf = false;
        }
        if !self.execute_result(Command::SetDocumentation {
            book: serde_json::json!(book),
        }) {
            return;
        }
        self.draftsman = None;
        self.ensure_drawing();
        self.documents.focus = Some(self.tab);
    }
    pub(in crate::desktop::ui) fn drawing_title(&self, i: usize) -> String {
        self.state
            .as_ref()
            .and_then(|s| Book::read(s).ok())
            .and_then(|b| b.documents.get(i).map(|d| d.title.clone()))
            .unwrap_or_else(|| "Removed drawing".into())
    }
    pub(in crate::desktop::ui) fn active_drawing(&mut self) -> Option<&mut Editor> {
        let Tab::Drawing(id) = self.tab else {
            return None;
        };
        let i = self.drawing_index(id)?;
        self.draftsman.as_mut().filter(|e| {
            e.doc == i
                && e.book.documents.get(i).is_some_and(|d| d.id == id)
                && e.refreshing.is_none()
        })
    }
    pub(in crate::desktop::ui) fn ensure_drawing(&mut self) {
        let Tab::Drawing(id) = self.tab else { return };
        let Some(i) = self.drawing_index(id) else {
            return;
        };
        if let Some(e) = &self.draftsman
            && (e.busy() || e.original != e.book || (e.doc == i && e.revision == self.revision))
        {
            return;
        }
        let Some(mut e) = self.publication(Mode::Drawing) else {
            return;
        };
        if let Some(d) = e.book.documents.get(i) {
            e.doc = i;
            e.editable = true;
            if let Some((page, zoom, selected)) = self.documents.nav.drawing_views.get(&id)
                && let Some(index) = d.sheets.iter().position(|s| s.id == *page)
            {
                e.index = index;
                e.zoom = *zoom;
                e.selected = d.sheets[index]
                    .items
                    .iter()
                    .position(|o| Some(o.id) == *selected);
            }
            if let Some(old) = &mut self.draftsman
                && old.doc == i
                && old.book.documents.get(i).is_some_and(|d| d.id == id)
            {
                let page = old.book.documents[i].sheets[old.index].id;
                e.index = d
                    .sheets
                    .iter()
                    .position(|s| s.id == page)
                    .unwrap_or_else(|| old.index.min(d.sheets.len() - 1));
                e.group.snapping = old.group.snapping;
                e.selected = old
                    .selected
                    .and_then(|n| old.book.documents[i].sheets[old.index].items.get(n))
                    .and_then(|v| d.sheets[e.index].items.iter().position(|o| v.id == o.id));
                e.zoom = old.zoom;
                // Book v1 uses document and sheet ordinals. Never carry a
                // different page into a slot vacated by removal or insertion.
                if old.book.documents.len() == e.book.documents.len()
                    && old.book.documents[i].id == d.id
                    && old.book.documents[i].sheets.len() == d.sheets.len()
                    && old.index == e.index
                    && d.sheets[e.index].id == page
                {
                    e.renderer.carry_display(&mut old.renderer, e.index);
                }
            }
            self.draftsman = Some(e);
        } else {
            self.draftsman = None;
            self.documents.tabs.retain(|tab| *tab != Tab::Drawing(id));
            if let Some(id) = self.state.as_ref().and_then(|s| s.manifest.primary_job()) {
                self.select_tab(Tab::OutputJob(id));
            }
        }
    }
    pub(in crate::desktop::ui) fn flush_drawing(&mut self) -> bool {
        let Some(mut e) = self.draftsman.take() else {
            return true;
        };
        if !e.busy()
            && e.revision == self.revision
            && e.book != e.original
            && let Some(d) = e.book.documents.get_mut(e.doc)
        {
            d.remember_references(&e.source);
        }
        let ok = if e.busy() {
            self.status = "Wait for the drawing task to finish".into();
            false
        } else if e.book == e.original {
            true
        } else if e.revision != self.revision {
            self.status = "Project changed. Reload the drawing before continuing.".into();
            false
        } else if let Err(err) = e.book.check() {
            self.status = err.to_string();
            false
        } else if self.execute_result(Command::SetDocumentation {
            book: serde_json::json!(e.book),
        }) {
            if let Some(book) = self.state.as_ref().and_then(|s| Book::read(s).ok()) {
                e.book = book;
            }
            e.original = e.book.clone();
            e.revision = self.revision;
            e.error.clear();
            true
        } else {
            false
        };
        if ok
            && let Some(d) = e.book.documents.get(e.doc)
            && let Some(page) = d.sheets.get(e.index)
        {
            self.documents.nav.drawing_views.insert(
                d.id,
                (
                    page.id,
                    e.zoom,
                    e.selected.and_then(|n| page.items.get(n)).map(|o| o.id),
                ),
            );
        }
        if !ok {
            e.error = self.status.clone();
        }
        self.draftsman = Some(e);
        ok
    }
    pub(in crate::desktop::ui) fn drawing_frame(&mut self, ctx: &egui::Context) {
        self.new_document(ctx);
        if let Some(e) = &mut self.draftsman {
            if e.refreshing.is_some() && e.revision != self.revision {
                e.refreshing = None;
                self.status =
                    "Project changed during refresh. Retry Import Changes on the current revision."
                        .into();
            }
            if e.refreshing.is_some() {
                e.import_dialog(ctx);
            }
            e.poll_jobs(ctx);
            if !e.busy()
                && e.drag.is_none()
                && e.book != e.original
                && !ctx.text_edit_focused()
                && !ctx.input(|i| i.pointer.any_down())
            {
                self.flush_drawing();
            }
        }
    }
    pub(in crate::desktop::ui) fn drawing_keys(&mut self, ui: &mut Ui) {
        if ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
            || self.new_drawing.is_some()
            || !ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
        {
            return;
        }
        use egui::{Key, Modifiers};
        let interactive = self.active_drawing().is_some_and(|e| e.gesture());
        for (key, redo) in [(Key::Z, false), (Key::Y, true)] {
            if !interactive
                && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key))
                && self.flush_drawing()
            {
                self.change_history(redo);
                return;
            }
        }
        let Some(e) = self.active_drawing() else {
            return;
        };
        if e.grid_dialog.is_some()
            || e.dxf.is_some()
            || e.motion.offsets.is_some()
            || e.popup_keys(ui)
        {
            return;
        }
        if e.sketch.resizing() && ui.input_mut(|i| i.consume_key(i.modifiers, Key::Delete)) {
            e.sketch.remove = true;
            return;
        }
        if e.placing.is_some_and(|k| k.graphical())
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))
        {
            e.sketch.back();
            e.error.clear();
            return;
        }
        if !e.gesture() {
            if ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Delete)) {
                e.change_source(true);
                return;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
                e.change_source(false);
                return;
            }
            e.edit_keys(ui);
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            e.captions.cycle = true;
        }
        let grid = &mut e.book.documents[e.doc].grid;
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::G)) {
            grid.visible = !grid.visible;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::G)) {
            e.grid_dialog = Some(grid.spacing().to_string());
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::E)) {
            grid.snap = !grid.snap;
        }
        // Ctrl is part of caption pickup and can remain held through drop.
        if ui.input_mut(|i| i.consume_key(i.modifiers, Key::Escape)) {
            if let (Some(at), Some(i)) = (e.drag, e.selected) {
                let item = &mut e.book.documents[e.doc].sheets[e.index].items[i];
                if let Some(title) = e.title_drag.take() {
                    item.title = title;
                } else {
                    item.at = at;
                }
            }
            if e.placing == Some(Kind::Region) {
                e.error = "Region discarded".into();
            }
            e.clear_selection();
        }
        if !e.gesture() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
            e.delete_selected(ui);
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::PageDown)) {
            e.zoom = 1.;
        }
        for (k, m) in [(Key::PageUp, 1.25), (Key::PageDown, 0.8)] {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, k)) {
                e.motion.zoom = Some(m);
            }
        }
    }
    pub(in crate::desktop::ui) fn draftsman_canvas(&mut self, ui: &mut Ui) {
        self.ensure_drawing();
        if let Some(e) = &mut self.draftsman
            && e.refreshing.is_some()
        {
            ui.disable();
            let size = ui.available_size();
            e.canvas(ui, egui::vec2(size.x, (size.y - 35.).max(90.)));
            return;
        }
        let rev = self.revision;
        let Some(e) = self.active_drawing() else {
            rendering::loading(ui, "Preparing drawing…");
            return;
        };
        if !e.error.is_empty() || e.revision != rev {
            let mut revert = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(&e.error);
                if e.original == e.book && e.revision == rev && ui.small_button("Dismiss").clicked()
                {
                    e.error.clear();
                }
                if e.original != e.book {
                    revert = ui.button("Discard pending edit").clicked();
                }
            });
            if revert {
                self.draftsman = None;
                return;
            }
            if e.revision != rev {
                return;
            }
        }
        if e.output.is_some() {
            rendering::loading(ui, "Exporting drawing…");
        }
        e.motion_dialog(ui);
        e.popup(ui);
        e.dxf_dialog(ui.ctx());
        e.find_bar(ui);
        let mut properties = false;
        ui.horizontal_wrapped(|ui| {
            e.pager(ui);
            if ui.small_button("Fit Sheet").clicked() {
                e.zoom = 1.;
            }
            ui.label(format!("{:.2}×", e.zoom));
            ui.menu_button("Place", |ui| e.place_menu(ui));
            properties = ui.button("Properties").clicked();
            if ui.available_width() > 160. {
                ui.add(
                    egui::Slider::new(&mut e.zoom, 1.0..=4.)
                        .show_value(false)
                        .text("Zoom"),
                );
            }
        });
        e.issue_bar(ui);
        let grid = e.book.documents[e.doc].grid;
        let status = if grid.snap { "On" } else { "Off" };
        ui.add(
            egui::Label::new(format!(
                "Grid {} mm{} · Snap {status}{}   {}",
                grid.spacing(),
                if !grid.visible {
                    " hidden"
                } else if ui.input(|i| i.modifiers.ctrl && i.modifiers.shift) {
                    " bypassed"
                } else {
                    ""
                },
                if grid.snap && e.group.snapping {
                    " + frames"
                } else {
                    ""
                },
                if let Some(hint) = e.motion.hint() {
                    hint.into()
                } else if e.group.floating.is_some() {
                    "Paste · Click to place · Esc to cancel".into()
                } else if e.painting {
                    "Format Painter · Click titles or notes · Esc to finish".into()
                } else if e.captions.dragging {
                    "Space rotates · Esc cancels".into()
                } else {
                    if e.group.ids.len() > 1 {
                        format!("{} selected", e.group.ids.len())
                    } else {
                        e.prompt()
                    }
                }
            ))
            .truncate(),
        );
        let size = egui::vec2(
            ui.available_width().max(100.),
            (ui.available_height() - 35.).max(90.),
        );
        e.canvas(ui, size);
        if properties
            || std::mem::take(&mut e.item_properties)
            || (ui.rect_contains_pointer(ui.min_rect())
                && ui.input(|i| {
                    i.pointer
                        .button_double_clicked(egui::PointerButton::Primary)
                }))
        {
            self.reveal(PanelTab::Properties);
        }
    }
}
impl Editor {
    pub(in crate::desktop::ui) fn drawing_grid(&self) -> f64 {
        self.book.documents[self.doc].grid.spacing()
    }
    pub(in crate::desktop::ui) fn gesture(&self) -> bool {
        self.placing.is_some()
            || self.sketch.resizing()
            || self.motion.active()
            || self.group.floating.is_some()
            || self.captions.dragging
            || self.title_drag.is_some()
            || self.drag.is_some()
            || self.painting
            || self.pick.is_some()
    }
    fn busy(&self) -> bool {
        self.refreshing.is_some() || self.output.is_some()
    }
    pub(in crate::desktop::ui) fn export(&mut self) {
        if !self.busy() {
            self.publish(None);
        }
    }
    pub(in crate::desktop::ui) fn tools(&mut self, ui: &mut Ui) {
        let file = self
            .source
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == eda_model::DocumentKind::Pcb)
            .and_then(|d| std::path::Path::new(&d.path).file_name()?.to_str())
            .unwrap_or("PCB (missing)");
        if ui.button(format!("Import Changes From {file}")).clicked() {
            self.refreshing = Some(revision::Import::start(
                self.source.clone(),
                &self.book.documents[self.doc],
            ));
            ui.close();
        }
        if ui
            .add_enabled(
                self.book.documents[self.doc].sheets.len() < 256,
                egui::Button::new("Add New Sheet"),
            )
            .clicked()
        {
            self.insert_sheet();
            ui.close();
        }
        if ui
            .add_enabled(
                self.book.documents[self.doc].sheets.len() > 1,
                egui::Button::new("Remove Sheet"),
            )
            .clicked()
        {
            let sheets = &mut self.book.documents[self.doc].sheets;
            sheets.remove(self.index);
            self.renderer.forget_display();
            self.index = self.index.min(sheets.len() - 1);
            self.clear_selection();
            ui.close();
        }
        if ui.button("Save as Template…").clicked() {
            self.error = properties::template_save(&self.book.documents[self.doc])
                .unwrap_or_else(|e| e.to_string());
            ui.close();
        }
    }
    fn insert_sheet(&mut self) {
        let sheets = &mut self.book.documents[self.doc].sheets;
        let mut sh = DrawingSheet::blank(&format!("Sheet {}", sheets.len() + 1));
        let _ = sh.apply_format(&sheets[self.index].format());
        self.index += 1;
        sheets.insert(self.index, sh);
        self.renderer.forget_display();
        self.clear_selection();
    }
    pub(in crate::desktop::ui) fn view_menu(&mut self, ui: &mut Ui) {
        if ui
            .add(egui::Button::new("Select Overlapped").shortcut_text("Shift+Tab"))
            .clicked()
        {
            self.captions.cycle = true;
            ui.close();
        }
        let grid = &mut self.book.documents[self.doc].grid;
        if ui
            .add(egui::Button::new("Set Grid Size…").shortcut_text("G"))
            .clicked()
        {
            self.grid_dialog = Some(grid.spacing().to_string());
            ui.close();
        }
        ui.checkbox(&mut grid.visible, "Show Grid");
        if ui
            .add(
                egui::Button::new("Toggle Snapping")
                    .selected(grid.snap)
                    .shortcut_text("Shift+E"),
            )
            .clicked()
        {
            grid.snap = !grid.snap;
            ui.close();
        }
        ui.separator();
        for (label, key, multiplier) in [
            ("Zoom In", "PgUp", 1.25),
            ("Zoom Out", "PgDn", 0.8),
            ("Fit Document (active sheet)", "Ctrl+PgDn", 0.),
        ] {
            if ui
                .add(egui::Button::new(label).shortcut_text(key))
                .clicked()
            {
                self.zoom = (self.zoom * multiplier).clamp(1., 4.);
                ui.close();
            }
        }
        ui.separator();
    }
    fn place_command(&mut self, ui: &mut Ui, k: Kind, label: &str) {
        if ui.button(label).clicked() {
            self.clear_selection();
            self.placing = Some(k);
            ui.close();
        }
    }
    fn graphic_menu(&mut self, ui: &mut Ui, alias: bool) {
        use Kind::*;
        for (k, name) in [
            (Line, "Line"),
            (Rectangle, "Rectangle"),
            (Circle, "Circle"),
            (Arc, if alias { "Arc" } else { "Arc (By Center)" }),
            (Arc, "Arc (3 Points)"),
            (Region, if alias { "Solid Region" } else { "Region" }),
            (Note, "Text"),
            (Picture, if alias { "Image…" } else { "Graphic…" }),
        ] {
            if ui.button(name).clicked() {
                self.clear_selection();
                if k == Picture {
                    match graphics::picture() {
                        Ok(Some(g)) => self.sketch.image = g,
                        Ok(None) => return,
                        Err(e) => {
                            self.error = e.to_string();
                            return;
                        }
                    }
                }
                self.sketch.through = name == "Arc (3 Points)";
                self.error.clear();
                self.placing = Some(k);
                ui.close();
            }
        }
    }
    pub(in crate::desktop::ui) fn place_menu(&mut self, ui: &mut Ui) {
        use Kind::*;
        self.graphic_menu(ui, false);
        ui.separator();
        self.place_command(ui, Assembly, "Board Assembly View");
        self.place_command(ui, Fabrication, "Board Fabrication View");
        ui.menu_button("Additional Views", |ui| {
            let sh = &self.book.documents[self.doc].sheets[self.index];
            let assembly = sh.items.iter().any(|o| o.kind == Assembly);
            let detail = sh
                .items
                .iter()
                .any(|o| matches!(o.kind, Assembly | Fabrication | Drill));
            ui.add_enabled_ui(assembly, |ui| {
                self.place_command(ui, Section, "Board Section View")
            });
            ui.add_enabled_ui(detail, |ui| {
                ui.menu_button("Board Detail View", |ui| {
                    for (circle, label) in [
                        (true, "Circle area detail view"),
                        (false, "Rectangle area detail view"),
                    ] {
                        if ui.button(label).clicked() {
                            self.clear_selection();
                            self.placing = Some(Detail);
                            self.derived.circle = circle;
                            ui.close();
                        }
                    }
                });
            });
            self.place_command(ui, Drill, "Drill Drawing View");
            self.place_command(ui, Isometric, "Board Isometric View");
            self.place_command(ui, Profile, "Board Profile");
        });
        self.place_command(ui, Stack, "Layer Stack Legend");
        ui.menu_button("Graphics", |ui| self.graphic_menu(ui, true));
        ui.separator();
        self.place_command(ui, Horizontal, "Linear Dimension");
        self.place_command(ui, Vertical, "Vertical Dimension");
        self.place_command(ui, Aligned, "Aligned Dimension");
        self.place_command(ui, Radius, "Radial Dimension");
        self.place_command(ui, Diameter, "Diametral Dimension");
        self.place_command(ui, Angular, "Angular Dimension");
        self.place_command(ui, Ordinate, "Ordinate Dimension");
        ui.menu_button("Annotations", |ui| {
            self.place_command(ui, Balloon, "Callout");
            self.place_command(ui, Leader, "Text Leader");
            self.place_command(ui, Datum, "Datum Feature");
            self.place_command(ui, FeatureControl, "Feature Control Frame");
            self.place_command(ui, SurfaceFinish, "Surface Finish");
            self.place_command(ui, Center, "Center Mark");
            self.place_command(ui, Note, "Note");
        });
        ui.separator();
        self.place_command(ui, Bom, "Bill Of Materials");
        self.place_command(ui, DrillTable, "Drill Table");
        self.place_command(ui, Custom, "Table");
        self.place_command(ui, Variants, "Variants");
        self.place_command(ui, Revisions, "Revisions");
    }
    fn place(&mut self, o: Object) {
        let k = o.kind;
        let sh = &mut self.book.documents[self.doc].sheets[self.index];
        debug_assert_eq!(k.targets(), 0);
        self.floating = Default::default();
        self.selected = Some(sh.items.len());
        sh.items.push(o);
        if k.planar() || matches!(k, Kind::Stack | Kind::Isometric | Kind::Section) {
            self.placing = None;
        }
    }
    pub(super) fn interactive(&mut self, ui: &mut Ui, r: &egui::Response, z: f32) -> bool {
        if self.group.floating.is_some() {
            self.paste_at(ui, r, z);
            return true;
        }
        if let Some(k) = self.placing {
            if matches!(k, Kind::Section | Kind::Detail) {
                self.derived_input(ui, r, z, k);
                return true;
            }
            if k.graphical() {
                self.sketch_input(ui, r, z, k);
                return true;
            }
            if k.targets() > 0 {
                self.annotation(ui, r, z, k);
                return true;
            }
            if r.secondary_clicked() {
                self.clear_selection();
                return true;
            }
            if let Some(pos) = r.hover_pos() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let d = &self.book.documents[self.doc];
                let raw = (pos - r.rect.min) / z;
                let at = motion::effective(ui, d.grid).position([raw.x as f64, raw.y as f64]);
                let view = floating::ordinary(k, &self.source, at, d.sheets[self.index].size);
                let rect = Rect::from_min_size(
                    r.rect.min + egui::vec2(view.at[0] as f32, view.at[1] as f32) * z,
                    egui::vec2(view.size[0] as f32, view.size[1] as f32) * z,
                );
                let ready = if k.has_title() {
                    self.floating.show(
                        ui,
                        &self.source,
                        &view,
                        &d.sheets[self.index],
                        d.variant,
                        rect,
                    )
                } else {
                    ui.painter().rect_stroke(
                        rect,
                        1.,
                        (1., Color32::BLUE),
                        egui::StrokeKind::Outside,
                    );
                    true
                };
                if ready
                    && (r.clicked()
                        || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)))
                {
                    self.place(view);
                }
            }
            return true;
        }
        if self.painting && r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if let Some(pos) = r.hover_pos() {
                ui.painter().text(
                    pos + egui::vec2(12., 8.),
                    egui::Align2::LEFT_TOP,
                    "Paint",
                    egui::FontId::proportional(14.),
                    Color32::DARK_BLUE,
                );
            }
        }
        if self.pick.is_none() {
            r.context_menu(|ui| {
                ui.menu_button("Place", |ui| self.place_menu(ui));
                if self.motion.overlaps.len() > 1 {
                    ui.menu_button("Select Overlapped", |ui| {
                        for i in self.motion.overlaps.clone() {
                            let Some(o) = self.book.documents[self.doc].sheets[self.index]
                                .items
                                .get(i)
                            else {
                                continue;
                            };
                            if ui.button(format!("{}  {:?}", i + 1, o.kind)).clicked() {
                                self.clear_selection();
                                self.selected = Some(i);
                                ui.close();
                                break;
                            }
                        }
                    });
                }
                self.source_commands(ui);
                self.painter_command(ui);
                self.clip_commands(ui);
                self.tools(ui);
                if ui
                    .add_enabled(
                        self.selected.is_some(),
                        egui::Button::new("Item Properties"),
                    )
                    .clicked()
                {
                    self.item_properties = true;
                    ui.close();
                }
                ui.menu_button("Edit", |ui| self.edit_menu(ui));
            });
            if r.context_menu_opened() {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project() -> (tempfile::TempDir, DesktopApp) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drawing.edaproj");
        let s = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let mut book = Book {
            documents: vec![Drawing::new(&s, "First"), Drawing::new(&s, "Second")],
            ..Default::default()
        };
        book.board.mirror = true;
        assert!(app.execute_result(Command::SetDocumentation {
            book: serde_json::json!(book)
        }));
        app.select_tab(Tab::Drawing(book.documents[1].id));
        (dir, app)
    }
    #[test]
    fn revision_compact_panel_scrolls_to_both_reference_picks() {
        let (_dir, mut app) = project();
        let editor = app.active_drawing().unwrap();
        let mut d = Drawing::standard(&editor.source);
        let mut line = Object::new(Kind::Horizontal, [100., 50.]);
        line.view = Some(d.sheets[0].items[0].id);
        line.anchors = vec!["removed-a".into(), "removed-b".into()];
        editor.selected = Some(d.sheets[0].items.len());
        d.sheets[0].items.push(line);
        editor.book.documents[editor.doc] = d.clone();
        editor.features = Some(pubdoc::features(&editor.source));
        let ctx = egui::Context::default();
        let mut seen = [false; 2];
        for offset in [0., 120., 220., 300., 360., 440.] {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(264., 400.))),
                    ..Default::default()
                },
                |ui| {
                    egui::ScrollArea::both()
                        .vertical_scroll_offset(offset)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_max_width(264.);
                            ui.set_max_height(400.);
                            editor.drawing_controls(ui);
                        });
                },
            );
            frame.textures_delta.clear();
            for shape in frame.shapes {
                if let egui::Shape::Text(text) = shape.shape
                    && shape.clip_rect.contains(text.pos)
                {
                    for (i, found) in seen.iter_mut().enumerate() {
                        *found |= text.galley.text() == format!("Pick feature {} in view", i + 1);
                    }
                }
            }
        }
        assert_eq!(seen, [true, true]);
        assert_eq!(editor.book.documents[editor.doc], d);
    }

    #[test]
    fn revision_worker_cannot_overwrite_newer_inputs_or_other_identity() {
        let (_dir, mut app) = project();
        let editor = app.active_drawing().unwrap();
        let before = editor.book.clone();
        let ctx = egui::Context::default();
        for replace in [false, true] {
            editor.refreshing = Some(revision::Import::start(
                editor.source.clone(),
                &before.documents[editor.doc],
            ));
            let d = &mut editor.book.documents[editor.doc];
            if replace {
                d.id = Id::new_v4();
            } else {
                d.title = "Later edit".into();
            }
            let edited = editor.book.clone();
            editor.import_dialog(&ctx);
            assert!(editor.refreshing.is_none());
            assert_eq!(editor.book, edited);
            editor.book = before.clone();
        }
    }

    #[test]
    fn sheet_identity_survives_reorder_history_and_selection_never_follows_a_reused_slot() {
        let (_dir, mut app) = project();
        let editor = app.active_drawing().unwrap();
        editor.insert_sheet();
        let item = Object::new(Kind::Note, [10., 20.]);
        editor.place(item.clone());
        let id = editor.book.documents[1].sheets[1].id;
        assert!(app.flush_drawing());
        let editor = app.active_drawing().unwrap();
        editor.book.documents[1].sheets.swap(0, 1);
        editor.index = 0;
        editor.book.documents[1].sheets[0].items[0] = Object::new(Kind::Note, [20., 40.]);
        assert!(app.flush_drawing());
        app.change_history(false);
        app.ensure_drawing();
        let editor = app.active_drawing().unwrap();
        assert_eq!(editor.book.documents[1].sheets[editor.index].id, id);
        assert_eq!(editor.index, 1);
        assert_eq!(editor.selected, None);
        assert_eq!(editor.book.documents[1].sheets[1].items[0], item);
    }

    #[test]
    fn offset_dialog_checks_linked_destination_before_enter_and_after_idle() {
        use egui::{Event, Key, Modifiers, RawInput};
        let (_dir, mut app) = project();
        let ctx = egui::Context::default();
        let e = app.active_drawing().unwrap();
        let mut view = Object::new(Kind::Profile, [10., 25.]);
        let mut dim = Object::new(Kind::Horizontal, [9999., 40.]);
        dim.view = Some(view.id);
        view.size = [80., 40.];
        e.place(view);
        e.book.documents[e.doc].sheets[0].items.push(dim);
        let before = e.book.clone();
        let frame = |e: &mut Editor, enter: bool| {
            let events = if enter {
                [true, false]
                    .map(|pressed| Event::Key {
                        key: Key::Enter,
                        pressed,
                        physical_key: None,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    })
                    .to_vec()
            } else {
                vec![]
            };
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| e.motion_dialog(ui),
            );
            output.textures_delta.clear();
            output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("±10000 mm")))
        };
        for x in ["10001", "2"] {
            e.motion.offsets = Some([x.into(), "0".into()]);
            frame(e, false);
            assert!(frame(e, false));
            frame(e, true);
            assert!(frame(e, false));
            assert!(e.motion.offsets.is_some());
            assert_eq!(e.book, before);
        }
        e.motion.offsets = Some(["1 mm".into(), "0".into()]);
        assert!(!frame(e, false));
        frame(e, true);
        assert!(e.motion.offsets.is_none());
        let sh = &e.book.documents[e.doc].sheets[0];
        assert_eq!(sh.items[0].at, [11., 25.]);
        assert_eq!(sh.items[1].at, [10000., 40.]);
    }
    #[test]
    fn commands_preserve_placement_and_select_only_active_sheet() {
        use egui::{Event, Key, Modifiers, RawInput};
        let (_dir, mut app) = project();
        let ctx = egui::Context::default();
        let editor = app.active_drawing().unwrap();
        editor.place(Object::new(Kind::Profile, [1., 1.]));
        editor.insert_sheet();
        editor.place(Object::new(Kind::Assembly, [5., 10.]));
        editor.zoom = 3.;
        editor.placing = Some(Kind::Line);
        let original = editor.book.clone();
        let mut frame = |key, modifiers| {
            let events = [true, false].map(|pressed| Event::Key {
                key,
                pressed,
                physical_key: None,
                repeat: false,
                modifiers,
            });
            ctx.run_ui(
                RawInput {
                    events: std::iter::once(Event::ModifiersChanged(modifiers))
                        .chain(events)
                        .collect(),
                    ..Default::default()
                },
                |ui| app.drawing_keys(ui),
            )
            .textures_delta
            .clear();
        };
        frame(Key::V, Modifiers::NONE);
        frame(Key::F, Modifiers::NONE);
        frame(Key::D, Modifiers::COMMAND);
        frame(Key::Delete, Modifiers::NONE);
        frame(Key::Z, Modifiers::COMMAND);
        frame(Key::Escape, Modifiers::NONE);
        frame(Key::A, Modifiers::COMMAND);
        frame(Key::M, Modifiers::NONE);
        frame(Key::S, Modifiers::NONE);
        let e = app.active_drawing().unwrap();
        assert_eq!(e.zoom, 1.);
        assert_eq!(e.book, original);
        assert_eq!(e.group.ids.len(), 1);
        assert!(
            e.group
                .ids
                .contains(&original.documents[1].sheets[1].items[0].id)
        );
        assert!(e.motion.active());
    }
    #[test]
    fn replacement_at_same_index_does_not_reuse_open_document() {
        let (_dir, mut app) = project();
        let old = app.tab;
        let mut book = Book::read(app.state.as_ref().unwrap()).unwrap();
        let new = Drawing::new(app.state.as_ref().unwrap(), "Replacement");
        let tab = Tab::Drawing(new.id);
        book.documents[1] = new;
        app.active_drawing().unwrap().zoom = 2.5;
        app.select_tab(Tab::Pcb);
        app.documents.selections.insert(old, vec![Id::new_v4()]);
        assert!(app.execute_result(Command::SetDocumentation {
            book: serde_json::json!(book)
        }));
        assert!(!app.documents.nav.order.contains(&EditorView::Document(old)));
        assert!(!app.documents.selections.contains_key(&old));
        assert!(app.document_id(old).is_none());
        app.select_tab(old);
        assert_eq!(app.tab, Tab::Pcb);
        app.select_tab(tab);
        assert_eq!(app.active_drawing().unwrap().zoom, 1.);
    }
    #[test]
    fn projects_lists_native_drawings_without_a_job_extension() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drawing.edaproj");
        let mut engine = eda_engine::Engine::new(eda_engine::fixture::power_io());
        let book = Book {
            documents: vec![Drawing::new(engine.snapshot(), "Native")],
            ..Default::default()
        };
        engine
            .execute(
                engine.revision(),
                Command::SetDocumentation {
                    book: serde_json::json!(book),
                },
            )
            .unwrap();
        assert!(
            !engine
                .snapshot()
                .output_job
                .extensions
                .contains_key("extension.documentation")
        );
        eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let tab = Tab::Drawing(book.documents[0].id);
        assert!(
            app.members()
                .iter()
                .any(|m| m.view == EditorView::Document(tab))
        );
        app.select_tab(tab);
        assert_eq!(app.drawing_title(0), "Native");
    }
    #[test]
    fn dimension_hover_switches_between_edge_and_projected_span_before_enter() {
        use egui::{Event, Key, Modifiers, RawInput};
        let (_dir, mut app) = project();
        let ctx = egui::Context::default();
        let e = app.active_drawing().unwrap();
        let mut v = Object::new(Kind::Profile, [25., 25.]);
        v.scale = Some(2.);
        let fs = pubdoc::features(&e.source);
        let mut edges = fs.iter().filter_map(|f| f.edge(&v));
        let screen = |[x, y]: [f64; 2]| egui::pos2(4. * x as f32, 4. * y as f32);
        let [a, b] = edges.next().unwrap().map(screen);
        let [c, d] = edges.nth(1).unwrap().map(screen);
        let first = a.lerp(b, 0.25);
        let second = c.lerp(d, 0.4);
        let empty = egui::pos2(85., 280.);
        let length = format!("{:.3}", a.distance(b) / 8.);
        let span = format!("{:.3}", a.distance(d) / 8.);
        assert_ne!(length, span);
        e.features = Some(fs);
        e.place(v);
        let mut other = Object::new(Kind::Profile, [165., 25.]);
        other.scale = Some(2.);
        e.place(other);
        e.book.documents[e.doc].dimension_defaults.prefix = "REF ".into();
        e.placing = Some(Kind::Horizontal);
        let mut frame = |pos, enter| {
            let mut events = vec![Event::PointerMoved(pos)];
            if enter {
                for pressed in [true, false] {
                    events.push(Event::Key {
                        key: Key::Enter,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let r = ui.allocate_rect(
                        Rect::from_min_size(Pos2::ZERO, Vec2::splat(1200.)),
                        egui::Sense::click_and_drag(),
                    );
                    e.annotation(ui, &r, 4., Kind::Horizontal);
                },
            );
            output.textures_delta.clear();
            output.shapes.into_iter().find_map(|s| {
                if let egui::Shape::Text(t) = s.shape
                    && t.galley.text().starts_with("REF ")
                {
                    Some(t.galley.text().to_owned())
                } else {
                    None
                }
            })
        };
        frame(first, false);
        frame(first, true);
        // The second view is 140 mm to the right. Enter on its edge
        // must leave the first pick pending, not finish an edge length.
        assert_eq!(frame(second + egui::vec2(560., 0.), true), None);
        assert_eq!(frame(empty, false), Some(format!("REF {length}")));
        assert_eq!(frame(second, false), Some(format!("REF {span}")));
        assert_eq!(frame(empty, false), Some(format!("REF {length}")));
        frame(second, true);
        assert_eq!(frame(empty, true), Some(format!("REF {span}")));
        let sh = &e.book.documents[e.doc].sheets[0];
        assert_eq!(sh.items.len(), 3);
        assert_eq!(
            pubdoc::measure(sh, &sh.items[2], e.features.as_ref().unwrap())
                .unwrap()
                .value,
            format!("REF {span}")
        );
    }
    #[test]
    fn reference_drag_releases_once_and_invalid_drop_keeps_the_attachment() {
        use egui::{Event, Modifiers, RawInput};
        let (_dir, mut app) = project();
        let ctx = egui::Context::default();
        let e = app.active_drawing().unwrap();
        let mut view = Object::new(Kind::Profile, [25., 25.]);
        view.scale = Some(2.);
        let mut dim = Object::new(Kind::Horizontal, [90., 22.]);
        dim.view = Some(view.id);
        dim.anchors = vec!["TL".into(), "TR".into()];
        e.place(view);
        e.features = Some(pubdoc::features(&e.source));
        let sh = &mut e.book.documents[e.doc].sheets[0];
        sh.items.push(dim.clone());
        e.selected = Some(1);
        let page = e.book.documents[e.doc].render(&e.source, 0).unwrap();
        let [a, b] = page.annotations[&dim.id]
            .linear
            .unwrap()
            .handles(dim.at)
            .map(|[x, y]| egui::pos2(x as f32 * 4., y as f32 * 4.));
        let frame = |e: &mut Editor, events| {
            ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let r = ui.allocate_rect(
                        Rect::from_min_size(Pos2::ZERO, Vec2::splat(1200.)),
                        egui::Sense::click_and_drag(),
                    );
                    e.adjust_reference(ui, &r, 4., &page.annotations);
                },
            )
            .textures_delta
            .clear();
        };
        let mouse = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        for target in [a, egui::pos2(900., 800.), a.lerp(b, 0.5)] {
            frame(e, vec![Event::PointerMoved(b)]);
            frame(e, vec![mouse(b, true)]);
            frame(e, vec![Event::PointerMoved(target)]);
            assert!(e.dragging_reference);
            assert_eq!(e.book.documents[e.doc].sheets[0].items[1], dim);
            frame(e, vec![mouse(target, false)]);
            assert!(!e.dragging_reference && e.pick.is_none());
            let updated = &e.book.documents[e.doc].sheets[0].items[1];
            if target == a.lerp(b, 0.5) {
                assert_eq!(updated.anchors[0], "TL");
                assert!(updated.anchors[1].starts_with("edge:"));
                assert_eq!(updated.at, dim.at);
            } else {
                assert_eq!(updated, &dim);
            }
        }
    }
    #[test]
    fn ctrl_escape_discards_rotated_caption_before_drop() {
        use egui::{Event, Key, Modifiers, PointerButton, RawInput};
        let (_dir, mut app) = project();
        let ctx = egui::Context::default();
        let e = app.active_drawing().unwrap();
        e.source = Arc::new(
            eda_format::project_io::load_project(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../fixtures/power_io_routed/power_io.edaproj"),
            )
            .unwrap(),
        );
        e.place(Object::new(Kind::Assembly, [25., 25.]));
        let before = e.book.clone();
        let start = std::time::Instant::now();
        let preview = loop {
            let mut ready = None;
            ctx.run_ui(Default::default(), |ui| {
                ready = e
                    .renderer
                    .show(
                        ui,
                        &e.source,
                        Content::Editor(&e.book.documents[e.doc]),
                        e.index,
                        false,
                        &mut e.features,
                    )
                    .cloned();
            })
            .textures_delta
            .clear();
            if let Some(c) = ready {
                break c;
            }
            assert!(start.elapsed().as_secs() < 15, "caption preview timed out");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let caption = preview.captions.iter().find(|c| c.name == "TP2").unwrap();
        let screen = |[x, y]: [f64; 2]| egui::pos2(4. * x as f32, 4. * y as f32);
        let [a, b] = caption.bounds.map(screen);
        let origin = Rect::from_min_max(a, b).center();
        let end = origin + egui::vec2(36., 24.);
        let modifiers = Modifiers::CTRL | Modifiers::COMMAND;
        let key = |key, pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        let mouse = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers,
        };
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.drawing_keys(ui);
                    let e = app.active_drawing().unwrap();
                    let r = ui.allocate_rect(
                        Rect::from_min_size(Pos2::ZERO, Vec2::splat(900.)),
                        egui::Sense::click_and_drag(),
                    );
                    if r.drag_started() {
                        assert_eq!(
                            e.captions.pick(&preview, origin, screen, true, modifiers),
                            Some(caption.view)
                        );
                    }
                    let d = &mut e.book.documents[e.doc];
                    e.captions
                        .paint(ui, &r, &preview, &mut d.sheets[e.index], 4., d.grid);
                },
            )
            .textures_delta
            .clear();
        };
        for cancel in [true, false] {
            frame(
                &mut app,
                vec![
                    Event::ModifiersChanged(modifiers),
                    Event::PointerMoved(origin),
                ],
            );
            frame(&mut app, vec![mouse(origin, true)]);
            frame(&mut app, vec![Event::PointerMoved(end)]);
            frame(&mut app, vec![key(Key::Space, true)]);
            assert!(app.active_drawing().unwrap().captions.dragging);
            frame(&mut app, vec![key(Key::Space, false)]);
            if cancel {
                frame(&mut app, vec![key(Key::Escape, true)]);
                assert!(!app.active_drawing().unwrap().captions.dragging);
                frame(&mut app, vec![key(Key::Escape, false)]);
            }
            frame(&mut app, vec![mouse(end, false)]);
            let e = app.active_drawing().unwrap();
            if cancel {
                assert_eq!(e.book, before)
            } else {
                let style = e.book.documents[e.doc].sheets[e.index].items[0]
                    .captions
                    .overrides[&caption.component];
                assert_eq!(style.rotation, caption.rotation + 90.into());
                assert_eq!(style.position, pubdoc::CaptionPosition::Manual);
            }
        }
    }

    #[test]
    fn history_keeps_the_visible_sheet_until_its_replacement_is_ready() {
        let (_dir, mut app) = project();
        let ctx = egui::Context::default();
        let frame = |e: &mut Editor| {
            let mut visible = None;
            ctx.run_ui(Default::default(), |ui| {
                visible = e
                    .renderer
                    .show(
                        ui,
                        &e.source,
                        Content::Editor(&e.book.documents[e.doc]),
                        e.index,
                        false,
                        &mut e.features,
                    )
                    .map(|p| p.texture.id());
            })
            .textures_delta
            .clear();
            visible
        };
        let e = app.active_drawing().unwrap();
        e.place(Object::new(Kind::Assembly, [20., 25.]));
        assert!(app.flush_drawing());
        let start = std::time::Instant::now();
        loop {
            if frame(app.active_drawing().unwrap()).is_some() {
                break;
            }
            assert!(start.elapsed().as_secs() < 15, "drawing preview timed out");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        for redo in [false, true, false, true] {
            app.change_history(redo);
            app.ensure_drawing();
            let e = app.active_drawing().unwrap();
            assert_eq!(
                e.book.documents[e.doc].sheets[0].items.len(),
                usize::from(redo)
            );
            assert!(frame(e).is_some(), "history exposed an empty canvas");
        }
        app.active_drawing().unwrap().insert_sheet();
        assert!(app.flush_drawing());
        app.change_history(false);
        app.ensure_drawing();
        assert!(!app.active_drawing().unwrap().renderer.refreshing());
    }
    #[test]
    fn normalized_template_is_never_overwritten() {
        let (dir, mut app) = project();
        let drawing = &app.active_drawing().unwrap().book.documents[0];
        let dest = dir.path().join("Drawing.cfdtemplate");
        std::fs::write(&dest, b"preserve").unwrap();
        assert!(properties::write_template(&dir.path().join("Drawing.other"), drawing).is_err());
        assert_eq!(std::fs::read(&dest).unwrap(), b"preserve");
        properties::write_template(&dir.path().join("New.other"), drawing).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("New.cfdtemplate")).unwrap(),
            drawing.template().unwrap()
        );
    }
    #[test]
    fn first_drawing_save_refuses_occupied_name_then_retries_and_removes_membership()
    -> anyhow::Result<()> {
        let (dir, mut app) = project();
        let path = dir.path().join("drawing.edaproj");
        let state = app.client.snapshot()?;
        let drawing = state
            .manifest
            .documents
            .iter()
            .find(|d| state.drawings.contains_key(&d.id))
            .unwrap();
        let member = path.with_file_name(&drawing.path);
        let manifest = std::fs::read(&path)?;
        // Even a valid drawing with the expected ID isn't part of this project yet.
        let foreign = serde_json::to_vec(&state.drawings[&drawing.id])?;
        std::fs::write(&member, &foreign)?;
        assert!(app.client.request(Operation::SaveAll)?.error_code.is_some());
        assert_eq!(std::fs::read(&member)?, foreign);
        assert_eq!(std::fs::read(&path)?, manifest);
        assert!(eda_format::project_io::inspect_save_intent(&path)?.is_none());
        std::fs::remove_file(&member)?;
        assert_eq!(app.client.request(Operation::SaveAll)?.error_message, None);
        assert_eq!(
            eda_format::project_io::load_project(&path)?.drawings,
            state.drawings
        );
        let prior = std::fs::read(&member)?;
        app.refresh();
        app.remove_drawing(0);
        assert_eq!(app.client.request(Operation::SaveAll)?.error_message, None);
        assert_eq!(
            eda_format::project_io::load_project(&path)?.drawings.len(),
            1
        );
        assert_eq!(std::fs::read(&member)?, prior);
        assert!(app._host.as_ref().unwrap().desktop_files().current);
        Ok(())
    }

    #[test]
    fn active_drawing_print_is_a_read_only_snapshot_and_save_reopens() {
        let (dir, mut app) = project();
        let editor = app.active_drawing().unwrap();
        editor.insert_sheet();
        editor.place(Object::new(Kind::Assembly, [23., 35.]));
        app.print_active();
        let preview = app.publisher.as_mut().unwrap();
        assert_eq!(
            (preview.mode, preview.doc, preview.index),
            (Mode::Drawing, 1, 1)
        );
        assert!(!preview.editable && !preview.job);
        preview.index = 0;
        preview.range = Some((1, 1));
        assert_eq!(app.active_drawing().unwrap().index, 1);
        app.save_tab(app.tab);
        app.confirm_linked_save();
        let reopened =
            eda_format::project_io::load_project(&dir.path().join("drawing.edaproj")).unwrap();
        let book = Book::read(&reopened).unwrap();
        assert_eq!(book.documents[0].sheets.len(), 1);
        assert_eq!(book.documents[1].sheets[1].items[0].at, [23., 35.]);
        assert!(!book.drawing_pdf);
        app.select_tab(Tab::Pcb);
        app.print_active();
        let preview = app.publisher.as_mut().unwrap();
        assert_eq!(preview.mode, Mode::Board);
        assert!(book.board.mirror);
        assert!(!preview.book.board.mirror);
        preview.book.board_pdf = true;
        assert!(app.can_leave_publication());
        assert_eq!(Book::read(app.state.as_ref().unwrap()).unwrap(), book);
    }
    #[test]
    fn insert_after_current_inherits_paper_and_invalid_edit_cannot_leave() {
        let (_dir, mut app) = project();
        let e = app.active_drawing().unwrap();
        e.book.documents[1].sheets[0].size = [210., 297.];
        e.insert_sheet();
        e.book.documents[1].sheets[1].name = "Last".into();
        e.index = 0;
        e.insert_sheet();
        let doc = &mut e.book.documents[1];
        assert_eq!(doc.sheets[1].size, [210., 297.]);
        assert_eq!(doc.sheets[2].name, "Last");
        doc.title.clear();
        app.select_tab(Tab::Pcb);
        let second = app.tab;
        assert!(matches!(second, Tab::Drawing(_)));
        app.active_drawing().unwrap().book.documents[1].title = "Revised".into();
        assert!(app.flush_drawing());
        app.change_history(false);
        app.ensure_drawing();
        assert_eq!(app.drawing_title(1), "Second");
        app.change_history(true);
        app.ensure_drawing();
        assert_eq!(app.drawing_title(1), "Revised");
        app.remove_drawing(0);
        assert_eq!(app.tab, second);
        assert_eq!(app.drawing_title(0), "Revised");
        assert!(app.documents.tabs.contains(&second));
    }

    #[test]
    fn native_page_format_and_direct_print_are_independent_of_job() {
        let (dir, mut app) = project();
        let editor = app.active_drawing().unwrap();
        editor.book.drawing_output.selected = vec![editor.book.documents[1].id];
        editor.book.drawing_output.paper = Some([594., 420.]);
        let job = editor.book.drawing_output.clone();
        let first = &mut editor.book.documents[0];
        let tab = Tab::Drawing(first.id);
        first.sheets[0].hide_border = true;
        first.sheets[0]
            .items
            .push(Object::new(Kind::Assembly, [20., 30.]));
        first.sheets.push(DrawingSheet::blank("Other"));
        let before = first.clone();
        first.sheets[0].apply_format(&properties::ANSI_B).unwrap();
        assert_eq!(first.title, before.title);
        assert_eq!(first.sheets[0].items, before.sheets[0].items);
        assert_eq!(first.sheets[1], before.sheets[1]);
        assert!(app.flush_drawing());
        for target in [tab, app.tab] {
            app.print_document(target);
            let preview = app.publisher.as_ref().unwrap();
            let doc = &preview.book.documents[preview.doc];
            assert_eq!(target, Tab::Drawing(doc.id));
            assert_eq!(preview.book.drawing_output, Default::default());
            assert_eq!(
                preview
                    .book
                    .drawing_output
                    .page(doc, &preview.source, 0)
                    .unwrap()
                    .size,
                if target == tab {
                    [431.8, 279.4]
                } else {
                    [297., 210.]
                }
            );
        }
        app.save_tab(app.tab);
        app.confirm_linked_save();
        let reopened =
            eda_format::project_io::load_project(&dir.path().join("drawing.edaproj")).unwrap();
        let book = Book::read(&reopened).unwrap();
        assert_eq!(book.drawing_output, job);
        assert_eq!(book.documents[0].sheets[0].format(), properties::ANSI_B);
    }

    #[test]
    fn legacy_edit_and_linked_save_migrate_both_files_and_selection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Legacy.edaproj");
        let mut s = eda_engine::fixture::power_io();
        let mut original = Book {
            documents: vec![Drawing::new(&s, "First"), Drawing::new(&s, "Second")],
            drawing_pdf: true,
            ..Default::default()
        };
        let a = original.documents[0].id;
        let b = original.documents[1].id;
        original.drawing_output.selected = vec![b];
        let raw = serde_json::to_string(&serde_json::to_string(&original).unwrap()).unwrap();
        s.output_job
            .extensions
            .entry("extension.documentation".into())
            .or_default()
            .insert("book".into(), raw);
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Drawing(a));
        assert_eq!(app.document_id(app.tab), Some(s.output_job.id));
        app.active_drawing().unwrap().book.documents[0].author = "Changed".into();
        assert!(app.flush_drawing());
        assert_eq!(app.document_id(app.tab), Some(a));
        let deps = app.dependencies(vec![a], app.revision.unwrap()).unwrap();
        assert_eq!(deps.len(), 4);
        for id in [a, b, s.output_job.id, s.manifest.id] {
            assert!(deps.contains(&id));
        }
        let snapshot = app
            .client
            .request(Operation::SaveSnapshot {
                document_id: a,
                destination: dir.path().join("Bad.edadwf"),
                copy: false,
                expected_revision: app.revision.unwrap(),
            })
            .unwrap();
        assert!(snapshot.error_message.is_some());
        assert!(!dir.path().join("Bad.edadwf").exists());
        app.save_tab(app.tab);
        app.dispatch_group(&egui::Context::default());
        assert!(app.group.review.take().is_some());
        let load = || eda_format::project_io::load_project(&path).unwrap();
        assert!(load().drawings.is_empty());
        assert_eq!(Book::read(&load()).unwrap(), original);
        app.save_tab(app.tab);
        app.confirm_linked_save();
        original.documents[0].author = "Changed".into();
        assert_eq!(load().drawings.len(), 2);
        assert_eq!(Book::read(&load()).unwrap(), original);
    }
}

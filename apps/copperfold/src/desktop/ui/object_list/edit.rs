use super::*;
use egui::Key;

/// A preview is a proposal against one exact projection of the session.
#[derive(PartialEq)]
pub(super) struct Guard {
    rev: ProjectRevision,
    tab: Tab,
    visibility: selection::Visibility,
    selected: HashSet<Id>,
    cells: Option<HashSet<Cell>>,
    order: Vec<(Id, Id)>,
    cols: Vec<Col>,
    layout: Layout,
    scope: Scope,
    types: Option<BTreeSet<Col>>,
    sort: Option<(Col, bool)>,
    documents: usize,
    query: String,
    trim: Option<HashSet<Id>>,
    open: Vec<Tab>,
    filters: HashMap<Tab, (Id, Vec<Id>, query_panel::Display)>,
    mode: (bool, bool),
}
pub(super) struct Inline {
    pub cell: Cell,
    guard: Guard,
    text: String,
    dirty: bool,
    rect: Option<Rect>,
    initial: bool,
}
impl Inline {
    pub fn show(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let id = ui.scope_id().with(("edit cell", self.cell));
        self.rect = Some(rect);
        let response = ui.put(
            rect,
            egui::TextEdit::singleline(&mut self.text)
                .id(id)
                .desired_width(rect.width()),
        );
        self.dirty |= response.changed();
        response.request_focus();
        if std::mem::take(&mut self.initial)
            && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
        {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(self.text.chars().count()),
                )));
            state.store(ui.ctx(), id);
        }
    }
}
pub(super) struct Property {
    rev: ProjectRevision,
    ids: Vec<Id>,
    values: Vec<(Col, String, String, bool)>,
}
pub(super) struct Smart {
    guard: Guard,
    col: Col,
    formula: bool,
    pairs: Vec<(String, String)>,
    text: String,
    pub properties: bool,
}
impl Smart {
    fn new(guard: Guard, col: Col, properties: bool) -> Self {
        Self {
            guard,
            col,
            formula: col == WIDTH,
            pairs: vec![Default::default(); 3],
            text: "!".into(),
            properties,
        }
    }
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        layout: &Layout,
        rows: &[&Row],
    ) -> Result<Vec<Edit>, String> {
        ui.heading(format!(
            "Smart Edit · {} · {} selected",
            self.col,
            rows.len()
        ));
        ui.horizontal(|ui| {
            if self.col != WIDTH {
                ui.selectable_value(&mut self.formula, false, "Batch Replace");
            }
            ui.selectable_value(&mut self.formula, true, "Formula");
        });
        if self.formula {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.text)
                        .desired_width((ui.available_width() - 105.).max(110.)),
                );
                ui.menu_button("History", |ui| {
                    if layout.history.is_empty() {
                        ui.label("No saved formulas");
                    }
                    for expr in &layout.history {
                        if ui.button(expr).clicked() {
                            self.text = expr.clone();
                            ui.close();
                        }
                    }
                });
            });
            ui.label(if self.col == WIDTH {
                "Default unit mm · ! + 1mil · Width * 2 · sqrt(100)"
            } else {
                "! + '_MEM'   ·   Copy(!, 1, Length(!) - 1)   ·   'It''s ' + !"
            });
        } else {
            egui::ScrollArea::vertical()
                .id_salt("pairs")
                .max_height(125.)
                .show(ui, |ui| {
                    let width = ((ui.available_width() - 18.) * 0.5).clamp(110., 234.);
                    ui.horizontal(|ui| {
                        for label in ["From", "To"] {
                            ui.add_sized(
                                [width, 18.],
                                egui::Label::new(egui::RichText::new(label).strong()),
                            );
                        }
                    });
                    for (from, to) in &mut self.pairs {
                        ui.horizontal(|ui| {
                            for s in [from, to] {
                                ui.add_sized([width, 20.], egui::TextEdit::singleline(s));
                            }
                        });
                    }
                });
            if ui
                .add_enabled(self.pairs.len() < 128, egui::Button::new("+ Add pair"))
                .clicked()
            {
                self.pairs.push(Default::default());
            }
        }
        let pairs: Vec<_> = self
            .pairs
            .iter()
            .filter(|(a, b)| !a.is_empty() || !b.is_empty())
            .cloned()
            .collect();
        if !self.formula {
            ui.label(
                pairs
                    .iter()
                    .map(|(f, t)| format!("{{{f}={t}}}"))
                    .collect::<String>(),
            );
        }
        let mut edits = Vec::new();
        for row in rows {
            let field = row.field(self.col).ok_or("This field is read only")?;
            let value = if self.formula {
                expression::formula(row, self.col, &self.text)?
            } else {
                expression::replace(row.text(self.col), &pairs)?
            };
            edits.push(Edit {
                id: row.id,
                field,
                value,
            });
        }
        ui.separator();
        ui.strong("Preview  ·  Original -> Proposed");
        egui::ScrollArea::both()
            .max_height((ui.ctx().content_rect().height() * 0.30).min(240.))
            .show_rows(ui, 20., rows.len(), |ui, range| {
                for i in range {
                    let row = rows[i];
                    let old = row.text(self.col);
                    let new = &edits[i].value;
                    ui.horizontal(|ui| {
                        ui.label(&row.name).on_hover_text(row.identity());
                        ui.label(old.as_str());
                        ui.label("->");
                        if old == *new {
                            ui.label("unchanged");
                        } else {
                            proposal_label(ui, new, 180.);
                        }
                    });
                }
            });
        Ok(edits)
    }
}
impl Grid {
    pub fn guard(&self, app: &DesktopApp, v: &ViewRows<'_>) -> Guard {
        Guard {
            rev: app.revision.unwrap(),
            tab: app.tab,
            visibility: app.visibility_key(),
            selected: self.selected(app),
            cells: self.cells.clone(),
            order: v.rows.iter().map(|r| (r.document, r.id)).collect(),
            cols: v.cols.clone(),
            layout: self.layout.clone(),
            scope: self.scope,
            types: self.types.clone(),
            sort: self.sort,
            documents: self.documents,
            query: self.query.clone(),
            trim: self.trim.clone(),
            open: app.documents.tabs.clone(),
            mode: (self.matches_only, self.edit),
            filters: app
                .documents
                .filters
                .iter()
                .map(|(&tab, f)| (tab, (f.generation, f.ids.clone(), f.display)))
                .collect(),
        }
    }
    pub fn check(&self, app: &DesktopApp, v: &ViewRows<'_>, guard: &Guard) -> Result<(), String> {
        if &self.guard(app, v) != guard
            || guard.rev.session_id != app.session()
            || app.group.inactive
            || app.free.active.is_some()
            || app.flow.active.is_some()
            || app.documents.hierarchy.compiled.is_some()
        {
            return Err("Design, selection or view changed. Cancel and select again.".into());
        }
        if v.selected.is_empty()
            || !app.selection.segments.is_empty()
            || !app.selection.captions.is_empty()
        {
            return Err("Select whole objects or editable cells first".into());
        }
        let mut selected = v.selection().into_iter();
        let first = selected.next().ok_or("Select rows first")?;
        if selected.any(|r| r.document != first.document) {
            return Err("Edit one document at a time".into());
        }
        if !app.documents.tabs.contains(&first.tab)
            || app
                .documents
                .filters
                .get(&first.tab)
                .is_some_and(|f| !f.revision_current(guard.rev))
        {
            return Err("Open the document and refresh its filter first".into());
        }
        if v.selected.iter().any(|id| v.blocked.contains(id)) {
            return Err("Protected row".into());
        }
        Ok(())
    }
    fn column(&self, v: &ViewRows<'_>) -> Result<Col, String> {
        let Some(Cell(id, col)) = self.focus else {
            return Err("Select an editable cell".into());
        };
        if !v.selected.contains(&id)
            || !v.cols.contains(&col)
            || v.selection().iter().any(|r| r.field(col).is_none())
        {
            return Err(
                "Choose Value or Designator on components, Name on net labels or Width on tracks."
                    .into(),
            );
        }
        if let Some(cells) = &self.cells
            && (cells.len() != v.selected.len()
                || cells
                    .iter()
                    .any(|c| c.1 != col || !v.selected.contains(&c.0)))
        {
            return Err("Select cells in one common editable attribute".into());
        }
        Ok(col)
    }
    pub fn apply(
        &self,
        app: &mut DesktopApp,
        v: &ViewRows<'_>,
        guard: &Guard,
        edits: Vec<Edit>,
    ) -> Result<(), String> {
        self.check(app, v, guard)?;
        if edits.is_empty() || edits.iter().any(|e| !v.selected.contains(&e.id)) {
            return Err("Check the destination cells".into());
        }
        let document_id = v.selection()[0].document;
        if !app.execute_result(Command::EditCells { document_id, edits }) {
            return Err(app.status.clone());
        }
        Ok(())
    }
    pub fn begin(&mut self, app: &DesktopApp, v: &ViewRows<'_>, smart: bool) -> Result<(), String> {
        if !self.edit {
            return Err("Switch to Edit mode first".into());
        }
        let guard = self.guard(app, v);
        self.check(app, v, &guard)?;
        let col = self.column(v)?;
        if smart {
            self.dialog = Some(Dialog::Smart(Smart::new(guard, col, false)));
        } else {
            let cell = self.focus.unwrap();
            let text = v.rows.iter().find(|r| r.id == cell.0).unwrap().text(col);
            self.inline = Some(Inline {
                cell,
                guard,
                text,
                dirty: false,
                rect: None,
                initial: true,
            });
            self.scroll = true;
        }
        Ok(())
    }
    pub fn inline_keys(&mut self, ui: &mut egui::Ui, app: &mut DesktopApp) {
        let draft = self.inline.take().unwrap();
        let key = ui.input_mut(|i| {
            [Key::Escape, Key::Enter, Key::Tab].into_iter().find(|&k| {
                i.consume_key(egui::Modifiers::NONE, k) || i.consume_key(egui::Modifiers::SHIFT, k)
            })
        });
        if key == Some(Key::Escape) {
            self.message.clear();
            ui.memory_mut(|m| m.stop_text_input());
            return;
        }
        app.prepare_eligibility();
        let source = self.source(app);
        let v = self.view(app, &source);
        if let Err(e) = self.check(app, &v, &draft.guard) {
            self.message = e;
            ui.memory_mut(|m| m.stop_text_input());
            return;
        }
        let outside = ui.input(|i| {
            i.pointer.any_pressed()
                && !i
                    .pointer
                    .interact_pos()
                    .is_some_and(|p| draft.rect.is_some_and(|r| r.contains(p)))
        });
        if key.is_none() && !outside {
            self.inline = Some(draft);
            return;
        }
        let col = draft.cell.1;
        let rows = v.selection();
        let next = if key == Some(Key::Enter) && rows.len() == 1 {
            v.rows
                .iter()
                .position(|r| r.id == draft.cell.0)
                .and_then(|i| v.rows.get(i + 1))
                .filter(|r| r.field(col).is_some() && r.document == rows[0].document)
                .map(|r| Cell(r.id, col))
        } else {
            None
        };
        let result = if !draft.dirty {
            Ok(())
        } else {
            rows.iter()
                .map(|row| {
                    Ok(Edit {
                        id: row.id,
                        field: row.field(col).ok_or("Read-only field")?,
                        value: expression::direct(row, col, &draft.text)?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()
                .and_then(|edits| self.apply(app, &v, &draft.guard, edits))
        };
        if let Err(e) = result {
            self.message = format!("{e} · correct or Esc");
            self.inline = Some(draft);
            self.scroll = true;
            if outside {
                self.block_outside(ui, app);
            }
            return;
        }
        self.message.clear();
        self.next = next;
        if key == Some(Key::Tab) {
            self.tab_after(ui);
        }
        ui.memory_mut(|m| m.stop_text_input());
    }
    // Consume both ends of the rejected click. Canvas selection responds to
    // release even when the press frame had disabled its host UI.
    pub fn block_outside(&mut self, ui: &mut egui::Ui, app: &mut DesktopApp) {
        self.block_click = ui.input(|i| i.pointer.any_down());
        ui.disable();
        app.swallow_release();
        ui.ctx().stop_dragging();
    }
    pub fn dialogs(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut DesktopApp,
        v: &ViewRows<'_>,
        source: &[Row],
    ) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut done = false;
        let name = match dialog {
            Dialog::Columns(_) => "List Columns Setup",
            Dialog::Types(_) => "List Object Types",
            Dialog::Smart(_) => "List Smart Edit",
            Dialog::Paste(_) => "List Grid Paste",
        };
        let modal = surface::dialog(ui.ctx(), name).show(ui.ctx(), |ui| {
            let size = ui.ctx().content_rect().size();
            let desired = if matches!(dialog, Dialog::Paste(_)) {
                820.
            } else {
                500.
            };
            ui.set_width((size.x - 56.).min(desired));
            ui.set_max_height((size.y - 64.).max(100.));
            let rows = v.selection();
            let mut result = None;
            egui::ScrollArea::both()
                .id_salt(("dialog body", name))
                .max_height((size.y - 110.).max(65.))
                .show(ui, |ui| {
                    match &mut dialog {
                        Dialog::Columns(setup) => setup.show(ui, &v.attrs),
                        Dialog::Types(types) => {
                            ui.heading("Object Types");
                            if ui.radio(types.is_none(), "Display all objects").clicked() {
                                *types = None;
                            }
                            if ui.radio(types.is_some(), "Display only").clicked()
                                && types.is_none()
                            {
                                *types = Some(Default::default());
                            }
                            for k in source.iter().map(|r| r.kind).collect::<BTreeSet<_>>() {
                                let mut checked = types.as_ref().is_none_or(|t| t.contains(k));
                                if ui
                                    .add_enabled(
                                        types.is_some(),
                                        egui::Checkbox::new(&mut checked, k),
                                    )
                                    .changed()
                                    && let Some(t) = types
                                {
                                    if checked {
                                        t.insert(k);
                                    } else {
                                        t.remove(k);
                                    }
                                }
                            }
                        }
                        Dialog::Smart(s) => {
                            result = Some(self.check(app, v, &s.guard).and(s.show(
                                ui,
                                &self.layout,
                                &rows,
                            )))
                        }
                        Dialog::Paste(p) => {
                            result = Some(self.check(app, v, &p.guard).and(p.show(ui, &rows)))
                        }
                    }
                    if let Some(Err(e)) = &result {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    if result.is_some() && !self.message.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, &self.message);
                    }
                });
            let choice = if let Dialog::Columns(s) = &mut dialog {
                s.buttons(ui)
            } else {
                buttons(ui, result.as_ref().is_none_or(Result::is_ok))
            };
            let Some(ok) = choice else {
                return;
            };
            if ok {
                match &dialog {
                    Dialog::Columns(setup) => {
                        self.layout = setup.layout.clone();
                        self.save(app);
                    }
                    Dialog::Types(types) => self.types = types.clone(),
                    Dialog::Smart(_) | Dialog::Paste(_) => {
                        let guard = match &dialog {
                            Dialog::Smart(s) => &s.guard,
                            Dialog::Paste(p) => &p.guard,
                            _ => unreachable!(),
                        };
                        let Some(Ok(edits)) = result else {
                            return;
                        };
                        if let Err(e) = self.apply(app, v, guard, edits) {
                            self.message = e;
                            return;
                        }
                        self.message.clear();
                        if let Dialog::Smart(s) = &dialog
                            && s.formula
                        {
                            self.layout.history.retain(|f| f != &s.text);
                            self.layout.history.insert(0, s.text.clone());
                            self.layout.history.truncate(20);
                            self.save(app);
                        }
                    }
                }
            } else {
                self.message.clear();
            }
            done = true;
        });
        if !done && !modal.should_close() {
            self.dialog = Some(dialog);
        } else {
            ui.memory_mut(|m| m.stop_text_input());
        }
    }
}
fn buttons(ui: &mut egui::Ui, valid: bool) -> Option<bool> {
    let mut answer = None;
    ui.separator();
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui.button("Cancel").clicked() {
                answer = Some(false);
            }
            if ui.add_enabled(valid, egui::Button::new("OK")).clicked() {
                answer = Some(true);
            }
        },
    );
    answer
}

impl Grid {
    fn properties(&mut self, ui: &mut egui::Ui, app: &mut DesktopApp, request: Option<Col>) {
        let rev = app.revision.unwrap();
        let source = self.source(app);
        let selected: HashSet<_> = app.selection.ids.iter().copied().collect();
        let rows: Vec<_> = source
            .iter()
            .filter(|r| r.tab == app.tab && selected.contains(&r.id))
            .collect();
        if rows.len() != selected.len() || rows.is_empty() {
            ui.label("Selection changed. Select again.");
            return;
        }
        let v = ViewRows {
            rows,
            selected,
            blocked: app.object_list.excluded.clone(),
            attrs: Default::default(),
            cols: vec![],
            total: app.selection.ids.len(),
        };
        if app.tab.is_schematic() && v.rows.len() == 1 {
            if let Some(key) = request {
                self.message.clear();
                self.dialog = Some(Dialog::Smart(Smart::new(self.guard(app, &v), key, true)));
            }
            if self.property_dialog() {
                self.dialogs(ui, app, &v, &source);
            }
            return;
        }
        let mut draft = self
            .property
            .take()
            .filter(|p| {
                p.ids == app.selection.ids
                    && (p.rev == rev || p.values.iter().any(|(_, s, b, _)| s != b))
            })
            .unwrap_or_else(|| {
                let mut values = Vec::new();
                for key in ["Designator", "Value", "Name", WIDTH] {
                    if v.rows.iter().all(|r| r.field(key).is_some()) {
                        let first = v.rows[0].text(key);
                        let mixed = v.rows.iter().any(|r| r.text(key) != first);
                        let baseline = if mixed { String::new() } else { first };
                        values.push((key, baseline.clone(), baseline, mixed));
                    }
                }
                Property {
                    rev,
                    ids: app.selection.ids.clone(),
                    values,
                }
            });
        if draft.rev != rev {
            ui.label("Session changed. Reload to replace this draft.");
            if !ui.button("Reload values").clicked() {
                self.property = Some(draft);
            }
            return;
        }
        let guard = self.guard(app, &v);
        let mut apply = None;
        for (key, text, baseline, mixed) in &mut draft.values {
            ui.label(*key);
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(text)
                        .desired_width((ui.available_width() - 42.).max(72.))
                        .hint_text(if *mixed { "*" } else { "" }),
                );
                if response.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter))
                    && text != baseline
                {
                    apply = Some((*key, text.clone()));
                }
                if ui.button("…").on_hover_text("Smart Edit").clicked() {
                    self.message.clear();
                    self.dialog = Some(Dialog::Smart(Smart::new(self.guard(app, &v), key, true)));
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        text != baseline,
                        egui::Button::new(format!(
                            "Apply {}",
                            if *key == WIDTH { "Width" } else { *key }
                        )),
                    )
                    .clicked()
                {
                    apply = Some((*key, text.clone()));
                }
                if text != baseline && ui.button("Cancel edit").clicked() {
                    text.clone_from(baseline);
                    self.message.clear();
                }
            });
        }
        if let Some((key, text)) = apply {
            let edits = v
                .rows
                .iter()
                .map(|r| {
                    Ok(Edit {
                        id: r.id,
                        field: r.field(key).unwrap(),
                        value: expression::direct(r, key, &text)?,
                    })
                })
                .collect::<Result<Vec<_>, String>>();
            match edits.and_then(|edits| self.apply(app, &v, &guard, edits)) {
                Ok(()) => {
                    self.message.clear();
                    return;
                }
                Err(e) => self.message = e,
            }
        }
        if !self.message.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.message);
        }
        self.property = Some(draft);
        if self.property_dialog() {
            self.dialogs(ui, app, &v, &source);
        }
    }
    pub fn property_dialog(&self) -> bool {
        matches!(&self.dialog,Some(Dialog::Smart(s)) if s.properties)
    }
    pub fn pending(&self) -> bool {
        self.property
            .as_ref()
            .is_some_and(|p| p.values.iter().any(|(_, s, b, _)| s != b))
            || self.inline.is_some()
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn list_properties(&mut self, ui: &mut egui::Ui) {
        self.single_smart(ui, None);
    }
    pub(in crate::desktop::ui) fn single_smart(&mut self, ui: &mut egui::Ui, request: Option<Col>) {
        if self.revision.is_none() {
            return;
        }
        self.prepare_eligibility();
        let mut grid = std::mem::take(&mut self.object_list.grid);
        grid.ensure(self);
        grid.properties(ui, self, request);
        self.object_list.grid = grid;
    }
    pub(in crate::desktop::ui) fn list_pending(&self) -> bool {
        self.object_list.grid.pending()
    }
}

// The default egui "strong" style adjusts contrast only. Overstrike the
// proposed value for a visible weight change without requiring another font.
pub(super) fn proposal_label(ui: &mut egui::Ui, text: &str, width: f32) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.), Sense::hover());
    let painter = ui.painter_at(rect);
    let color = ui.visuals().strong_text_color();
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.into(),
        egui::FontId::proportional(13.),
        color,
    );
    job.wrap.max_width = width - 6.;
    job.wrap.max_rows = 1;
    let galley = painter.layout_job(job);
    let at = rect.center() - galley.size() * 0.5;
    painter.galley(at, galley.clone(), color);
    painter.galley(at + Vec2::new(0.7, 0.), galley, color);
    response.on_hover_text(text);
}

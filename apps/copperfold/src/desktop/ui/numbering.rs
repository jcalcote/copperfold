//! A revision-bound draft owns selection, edits and scheme choices until OK.
use super::*;
use eda_engine::numbering::{self, Edit, Numbering, Row};
use egui::{Align2, FontId, Key, Ui, vec2};
use std::collections::{BTreeMap, BTreeSet};
type Cell = (usize, usize);

#[derive(Default)]
struct Scheme {
    order: usize,
    reverse: bool,
    prefix: String,
    start: String,
    postfix: String,
    step: String,
}
impl Scheme {
    fn values(&self, rows: &[Row]) -> Result<Vec<(usize, String)>, String> {
        let start = self
            .start
            .parse::<u32>()
            .map_err(|_| "Enter a non-negative starting number")?;
        let step = self
            .step
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("Enter a positive step")?;
        let mut indices: Vec<_> = (0..rows.len()).collect();
        match self.order {
            1 => indices.sort_by_key(|&i| rows[i].depth),
            2 => indices.sort_by_key(|&i| rows[i].breadth),
            _ => {}
        }
        if self.reverse {
            indices.reverse()
        }
        indices
            .into_iter()
            .enumerate()
            .map(|(i, row)| {
                let value = step
                    .checked_mul(i as u32)
                    .and_then(|v| v.checked_add(start))
                    .ok_or("Number out of range")?;
                let text = format!("{}{value}{}", self.prefix, self.postfix);
                if !numbering::valid(&text) {
                    return Err("Use at most 255 printable characters".into());
                }
                Ok((row, text))
            })
            .collect()
    }
    fn split(&mut self, ui: &mut Ui, label: &str, document: bool) -> bool {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            let apply = ui.button(label).clicked();
            let arrow = ui.add_sized([18., ui.spacing().interact_size.y], egui::Button::new(""));
            let center = arrow.rect.center();
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    center + vec2(-4., -2.),
                    center + vec2(4., -2.),
                    center + vec2(0., 2.),
                ],
                ui.style().interact(&arrow).text_color(),
                Stroke::NONE,
            ));
            egui::Popup::from_toggle_button_response(&arrow)
                .width((ui.ctx().content_rect().width() - 36.).clamp(230., 500.))
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6., 5.);
                    ui.horizontal_wrapped(|ui| {
                        ui.vertical(|ui| {
                            ui.strong("Select Numbering Scheme");
                            for (i, name) in [
                                "Display Order",
                                "Sheets Hierarchical Structure - Depth First",
                                "Sheets Hierarchical Structure - Breadth First",
                            ]
                            .iter()
                            .enumerate()
                            {
                                ui.radio_value(&mut self.order, i, *name);
                            }
                        });
                        ui.vertical(|ui| {
                            ui.strong("Select Numbering Method");
                            ui.radio_value(&mut self.reverse, false, "Increasing");
                            ui.radio_value(&mut self.reverse, true, "Decreasing");
                        });
                    });
                    if document {
                        ui.separator();
                        ui.strong("Parameters");
                        ui.horizontal_wrapped(|ui| {
                            for (name, v) in [
                                ("Prefix", &mut self.prefix),
                                ("Start", &mut self.start),
                                ("Postfix", &mut self.postfix),
                                ("Step", &mut self.step),
                            ] {
                                ui.label(name);
                                ui.add(egui::TextEdit::singleline(v).desired_width(56.));
                            }
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            ui.close();
                        }
                    });
                });
            apply
        })
        .inner
    }
}

struct Editor {
    text: String,
    fresh: bool,
    changed: bool,
    id: egui::Id,
}

pub(super) struct Draft {
    revision: ProjectRevision,
    project: String,
    compiled: bool,
    rows: Vec<Row>,
    original: Numbering,
    original_docs: BTreeMap<Id, String>,
    edit: Edit,
    focus: Cell,
    anchor: Cell,
    selection: BTreeSet<Cell>,
    editor: Option<Editor>,
    reveal: bool,
    schemes: [Scheme; 2],
    error: String,
    read_only: Option<String>,
}

impl Draft {
    fn new(
        m: &eda_model::Manifest,
        s: &eda_model::Schematic,
        revision: ProjectRevision,
        compiled: bool,
    ) -> Result<Self, eda_engine::EngineError> {
        let original = numbering::load(m, s)?;
        let rows = numbering::rows(&original, m, s, compiled)?;
        if rows.is_empty() {
            return Err(eda_engine::EngineError::UnknownId);
        }
        Ok(Self {
            revision,
            project: m.name.clone(),
            compiled,
            rows,
            original_docs: s
                .sheets
                .iter()
                .map(|p| (p.id, p.page.document_number.clone()))
                .collect(),
            edit: Edit {
                settings: original.clone(),
                ..Default::default()
            },
            original,
            focus: (0, 0),
            anchor: (0, 0),
            selection: BTreeSet::from([(0, 0)]),
            editor: None,
            reveal: false,
            schemes: std::array::from_fn(|_| Scheme {
                start: "1".into(),
                step: "1".into(),
                ..Default::default()
            }),
            error: String::new(),
            read_only: None,
        })
    }

    fn value(&self, (i, c): Cell, original: bool) -> &str {
        let row = &self.rows[i];
        let n = if original {
            &self.original
        } else {
            &self.edit.settings
        };
        match c {
            0 => &row.document,
            1 if self.compiled => &row.path,
            2 if self.compiled => n
                .compiled
                .get(&row.id)
                .or_else(|| n.numbers.get(&row.sheet))
                .map_or("", String::as_str),
            1 => n.numbers.get(&row.sheet).map_or("", String::as_str),
            2 => {
                if original {
                    &self.original_docs[&row.sheet]
                } else {
                    self.edit
                        .documents
                        .get(&row.sheet)
                        .unwrap_or(&self.original_docs[&row.sheet])
                }
            }
            _ => n.total.as_deref().unwrap_or(""),
        }
    }
    fn writable(&self, c: usize) -> bool {
        self.read_only.is_none()
            && (c == 2 || (c == 1 && !self.compiled && !self.edit.settings.automatic))
    }
    fn set(&mut self, (i, c): Cell, value: String) {
        let row = &self.rows[i];
        if self.compiled {
            self.edit.settings.compiled.insert(row.id, value);
        } else if c == 1 {
            self.edit.settings.numbers.insert(row.id, value);
        } else if value == self.original_docs[&row.sheet] && !value.is_empty() {
            self.edit.documents.remove(&row.sheet);
        } else {
            self.edit.documents.insert(row.sheet, value);
        }
    }
    fn select(&mut self, cell: Cell, shift: bool, ctrl: bool) {
        if self.compiled || !ctrl {
            self.selection.clear()
        }
        if shift && !self.compiled {
            let (a, b) = self.anchor;
            for i in a.min(cell.0)..=a.max(cell.0) {
                for j in b.min(cell.1)..=b.max(cell.1) {
                    self.selection.insert((i, j));
                }
            }
        } else {
            self.anchor = cell;
            if !self.selection.insert(cell) && self.selection.len() > 1 {
                self.selection.remove(&cell);
                self.focus = *self.selection.first().unwrap();
                return;
            }
        }
        self.focus = cell;
    }
    fn copy(&self) -> String {
        let mut rows = BTreeMap::<usize, Vec<&str>>::new();
        for &(i, c) in &self.selection {
            rows.entry(i).or_default().push(self.value((i, c), false))
        }
        let mut text = rows
            .values()
            .map(|v| v.join("\t"))
            .collect::<Vec<_>>()
            .join("\n");
        // Preserve an empty final cell when a TSV consumer strips one newline.
        if text.ends_with('\n') {
            text.push('\n');
        }
        text
    }
    fn paste(&mut self, text: &str) -> Result<(), String> {
        let text = text.replace("\r\n", "\n");
        let data: Vec<_> = text
            .strip_suffix('\n')
            .unwrap_or(&text)
            .split('\n')
            .map(|s| s.split('\t').collect::<Vec<_>>())
            .collect();
        let columns = data[0].len();
        if data
            .iter()
            .any(|row| row.len() != columns || row.iter().any(|v| !numbering::valid(v)))
        {
            return Err("Paste a rectangular range of printable numbers".into());
        }
        let mut changes = vec![];
        if columns == 1 && data.len() == 1 {
            for &cell in &self.selection {
                changes.push((cell, data[0][0]));
            }
        } else {
            let (i, j) = *self.selection.first().unwrap();
            for (r, line) in data.iter().enumerate() {
                for (c, &text) in line.iter().enumerate() {
                    changes.push(((i + r, j + c), text))
                }
            }
            if self.compiled
                || self.selection.len() > 1
                    && !self
                        .selection
                        .iter()
                        .copied()
                        .eq(changes.iter().map(|v| v.0))
            {
                return Err("Clipboard range does not match the selection".into());
            }
        }
        if changes
            .iter()
            .any(|&((i, c), _)| i >= self.rows.len() || !self.writable(c))
        {
            return Err("Select editable cells within the table".into());
        }
        self.selection.clear();
        for (cell, text) in changes {
            self.selection.insert(cell);
            self.set(cell, text.to_owned())
        }
        self.error.clear();
        Ok(())
    }
    fn start(&mut self) {
        if self.selection.iter().all(|&(_, c)| self.writable(c)) {
            self.editor = Some(Editor {
                text: self.value(self.focus, false).to_string(),
                fresh: true,
                changed: false,
                id: egui::Id::unique(Id::new_v4()),
            });
            self.reveal = true;
        }
    }
    fn commit(&mut self) -> bool {
        if let Some(editor) = self.editor.take() {
            if !numbering::valid(&editor.text) {
                self.error = "Use at most 255 printable characters".into();
                self.editor = Some(editor);
                return false;
            }
            for cell in self.selection.clone() {
                if editor.changed || self.value(cell, false) != editor.text {
                    self.set(cell, editor.text.clone())
                }
            }
            self.error.clear();
        }
        true
    }
    fn move_to(&mut self, index: usize) {
        let i = self.focus.0;
        self.rows.swap(i, index);
        let n = &mut self.edit.settings;
        if self.compiled {
            n.compiled_order.swap(i, index)
        } else {
            n.order.swap(i, index);
            n.refresh()
        }
        self.select((index, self.focus.1), false, false);
        self.reveal = true;
    }
    fn generate(&mut self, document: bool) {
        match self.schemes[usize::from(document)].values(&self.rows) {
            Ok(changes) => {
                let col = if document || self.compiled { 2 } else { 1 };
                for (i, value) in changes {
                    self.set((i, col), value)
                }
                self.error.clear();
            }
            Err(e) => self.error = e,
        }
    }
    fn input(&mut self, ui: &mut Ui) {
        if egui::Popup::is_any_open(ui.ctx()) {
            return;
        }
        let tab = ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, Key::Tab)
                || i.consume_key(egui::Modifiers::SHIFT, Key::Tab)
        });
        if self.editor.is_some() {
            if tab && !self.commit() {
                return;
            }
            if !tab {
                ui.input_mut(|i| {
                    i.events.retain(|e| {
                        if matches!(e,egui::Event::Paste(s) if !numbering::valid(s)) {
                            self.error = "Paste one printable field while editing".into();
                            false
                        } else {
                            true
                        }
                    })
                });
                return;
            }
        }
        let (i, c) = self.focus;
        let cols = if self.compiled { 3 } else { 4 };
        let shift = ui.input(|i| i.modifiers.shift);
        let mut next = self.focus;
        if tab {
            let count = self.rows.len() * cols;
            let k = (i * cols + c + if shift { count - 1 } else { 1 }) % count;
            next = (k / cols, k % cols);
        } else {
            for e in ui.input(|i| i.events.clone()) {
                match e {
                    egui::Event::Copy => ui.ctx().copy_text(self.copy()),
                    egui::Event::Paste(s) => {
                        if let Err(e) = self.paste(&s) {
                            self.error = e
                        }
                    }
                    egui::Event::Key {
                        key, pressed: true, ..
                    } => match key {
                        Key::ArrowDown => next.0 = (i + 1).min(self.rows.len() - 1),
                        Key::ArrowUp => next.0 = i.saturating_sub(1),
                        Key::ArrowRight => next.1 = (c + 1).min(cols - 1),
                        Key::ArrowLeft => next.1 = c.saturating_sub(1),
                        Key::Enter | Key::F2 => self.start(),
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        if next != self.focus {
            self.select(next, shift && !tab, false);
            self.reveal = true;
        }
    }

    fn cell(&mut self, ui: &mut Ui, cell: Cell, rect: Rect) {
        let (i, c) = cell;
        if cell == self.focus && std::mem::take(&mut self.reveal) {
            ui.scroll_to_rect(rect, None)
        }
        if cell == self.focus
            && let Some(editor) = &mut self.editor
        {
            let id = editor.id;
            let response = ui.put(
                rect,
                egui::TextEdit::singleline(&mut editor.text)
                    .id(id)
                    .desired_width(rect.width())
                    .margin(2.),
            );
            editor.changed |= response.changed();
            if std::mem::take(&mut editor.fresh) {
                response.request_focus();
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(editor.text.chars().count()),
                        )));
                    state.store(ui.ctx(), id);
                }
            }
            if response.lost_focus() {
                self.commit();
            }
            return;
        }
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        let r = ui.interact(rect, ui.scope_id().with(cell), Sense::click());
        let selected = self.selection.contains(&cell);
        if selected || r.hovered() {
            p.rect_filled(
                rect,
                0.,
                if selected {
                    ui.visuals().selection.bg_fill
                } else {
                    ui.visuals().widgets.hovered.bg_fill
                },
            );
        }
        if !self.compiled && (c == 3 || c == 1 && self.edit.settings.automatic) {
            for dx in (0..rect.width() as i32 + 22).step_by(6) {
                let a = rect.left_top() + vec2(dx as f32, 0.);
                p.line_segment(
                    [a, a + vec2(-rect.height(), rect.height())],
                    (1., Color32::from_white_alpha(21)),
                );
            }
        }
        p.rect_stroke(
            rect,
            0.,
            (
                1.,
                if cell == self.focus {
                    Color32::LIGHT_BLUE
                } else {
                    Color32::from_black_alpha(50)
                },
            ),
            egui::StrokeKind::Inside,
        );
        let mut pos = rect.left_center() + vec2(4., 0.);
        if c == 0 {
            let glyph = Rect::from_min_size(pos - vec2(0., 5.), vec2(14., 10.));
            p.rect_filled(glyph, 1., Color32::from_rgb(239, 211, 142));
            p.rect_filled(
                Rect::from_min_size(glyph.min - vec2(0., 2.), vec2(6., 3.)),
                1.,
                Color32::from_rgb(239, 211, 142),
            );
            p.rect_stroke(
                Rect::from_min_size(pos + vec2(7., 0.), vec2(6., 4.)),
                0.,
                (1., Color32::DARK_GRAY),
                egui::StrokeKind::Inside,
            );
            pos.x += 18.;
        }
        let value = self.value(cell, false);
        p.text(
            pos,
            Align2::LEFT_CENTER,
            value,
            FontId::proportional(12.),
            ui.visuals().text_color(),
        );
        let row = &self.rows[i];
        let changed = match c {
            1 if !self.compiled => {
                self.original.numbers.get(&row.id) != self.edit.settings.numbers.get(&row.id)
            }
            2 if self.compiled => {
                self.original.compiled.get(&row.id) != self.edit.settings.compiled.get(&row.id)
            }
            2 => self.edit.documents.contains_key(&row.sheet),
            _ => value != self.value(cell, true),
        };
        if changed {
            let a = rect.right_top();
            p.add(egui::Shape::convex_polygon(
                vec![a, a - vec2(8., 0.), a + vec2(0., 8.)],
                Color32::from_rgb(43, 159, 255),
                Stroke::NONE,
            ));
        }
        if r.clicked() || r.secondary_clicked() {
            let mods = ui.input(|i| i.modifiers);
            if self.commit() {
                if r.secondary_clicked() && selected {
                    self.focus = cell
                } else if r.clicked()
                    && !mods.shift
                    && !mods.command
                    && (self.focus == cell || r.double_clicked())
                {
                    self.start()
                } else {
                    self.select(cell, mods.shift, mods.command)
                }
            }
        }
        r.on_hover_text(
            if c == 0
                && self
                    .rows
                    .iter()
                    .any(|r| r.id != self.rows[i].id && r.document == self.rows[i].document)
            {
                self.rows[i].path.clone()
            } else {
                self.value(cell, false).to_owned()
            },
        )
        .context_menu(|ui| {
            let enabled = self.selection.iter().all(|&(_, col)| self.writable(col));
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(self.copy());
                ui.close();
            }
            if ui
                .add_enabled(enabled, egui::Button::new("Paste"))
                .clicked()
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                ui.close();
            }
            if ui.add_enabled(enabled, egui::Button::new("Edit")).clicked() {
                self.start();
                ui.close();
            }
        });
    }

    fn grid(&mut self, ui: &mut Ui, height: f32) {
        let columns: &[(&str, f32)] = if self.compiled {
            &[
                ("Document", 202.),
                ("Hierarchy Path", 442.),
                ("Sheet Number", 129.),
            ]
        } else {
            &[
                ("Schematic Document", 215.),
                ("SheetNumber", 151.),
                ("DocumentNumber", 155.),
                ("SheetTotal", 130.),
            ]
        };
        let base: f32 = columns.iter().map(|v| v.1).sum();
        let width = (ui.available_width() - 7.).max(base);
        egui::Frame::group(ui.style())
            .inner_margin(2.)
            .fill(ui.visuals().extreme_bg_color)
            .show(ui, |ui| {
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .max_height(height)
                    .show(ui, |ui| {
                        let (table, _) = ui.allocate_exact_size(
                            vec2(width, (self.rows.len() + 1) as f32 * 21.),
                            Sense::hover(),
                        );
                        let mut x = table.left();
                        for (c, &(label, w)) in columns.iter().enumerate() {
                            let header = Rect::from_min_size(
                                egui::pos2(x, table.top()),
                                vec2(w * width / base, 21.),
                            );
                            ui.painter().rect_filled(
                                header,
                                0.,
                                ui.visuals().widgets.inactive.bg_fill,
                            );
                            ui.painter().text(
                                header.left_center() + vec2(4., 0.),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(12.),
                                ui.visuals().text_color(),
                            );
                            x = header.right();
                            for i in 0..self.rows.len() {
                                let rect = header.translate(vec2(0., (i + 1) as f32 * 21.));
                                if ui.is_rect_visible(rect) || self.focus == (i, c) {
                                    self.cell(ui, (i, c), rect);
                                }
                            }
                        }
                    });
            });
    }

    fn automatic(&mut self, ui: &mut Ui) {
        if !self.compiled
            && ui
                .checkbox(
                    &mut self.edit.settings.automatic,
                    "Automatic Sheet Numbering (Project Option)",
                )
                .changed()
        {
            self.edit.settings.refresh()
        }
    }
    fn actions(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let manual = self.compiled || !self.edit.settings.automatic;
            ui.add_enabled_ui(manual, |ui| {
                if self.schemes[0].split(
                    ui,
                    if self.compiled {
                        "Annotate Sheet"
                    } else {
                        "Auto Sheet Number"
                    },
                    false,
                ) {
                    self.generate(false)
                }
            });
            if !self.compiled {
                if self.schemes[1].split(ui, "Auto Document Number", true) {
                    self.generate(true)
                }
                if ui
                    .add_enabled(manual, egui::Button::new("Update Sheet Count"))
                    .clicked()
                {
                    self.edit.settings.total = Some(self.rows.len().to_string());
                }
            }
            if ui
                .add_enabled(self.focus.0 > 0, egui::Button::new("Move Up"))
                .clicked()
            {
                self.move_to(self.focus.0 - 1)
            }
            if ui
                .add_enabled(
                    self.focus.0 + 1 < self.rows.len(),
                    egui::Button::new("Move Down"),
                )
                .clicked()
            {
                self.move_to(self.focus.0 + 1)
            }
        });
    }
}
impl DesktopApp {
    pub(super) fn number_menu(&mut self, ui: &mut Ui) {
        for (compiled, label) in [
            (false, "Number Schematic Sheets…"),
            (true, "Annotate Compiled Sheets…"),
        ] {
            if ui.button(label).clicked() {
                ui.close();
                let (Some(s), Some(rev)) = (&self.state, self.revision) else {
                    return;
                };
                let sch = self
                    .documents
                    .full_schematic
                    .as_ref()
                    .unwrap_or(&s.schematic);
                match Draft::new(&s.manifest, sch, rev, compiled) {
                    Ok(mut draft) => {
                        draft.read_only =
                            numbering::writable(&s.manifest, &self.client.record.manifest_path)
                                .err();
                        self.numbering = Some(draft)
                    }
                    Err(e) => self.open_notice = Some(e.to_string()),
                }
            }
        }
    }
    pub(super) fn number_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.numbering.take() else {
            return;
        };
        let mut open = true;
        let mut cancel = false;
        let mut apply = false;
        let stale = Some(d.revision) != self.revision;
        let bounds = ctx.content_rect().size() - vec2(36., 64.);
        let title = if d.compiled {
            "Annotate Compiled Sheets".to_owned()
        } else if bounds.x < 530. {
            "Sheet Numbering For Project".to_owned()
        } else {
            format!(
                "Sheet Numbering For Project: {} - {} Schematic Sheets",
                d.project.chars().take(24).collect::<String>(),
                d.rows.len()
            )
        };
        let id = egui::Id::unique(("number sheets", d.compiled));
        surface::tool(title)
            .id(id)
            .open(&mut open)
            .default_size(vec2(866., if d.compiled { 286. } else { 354. }).min(bounds))
            .min_size(vec2(270., 180.))
            .max_size(bounds.max(vec2(270., 180.)))
            .resizable(true)
            .show(ctx, |ui| {
                ui.memory_mut(|m| m.set_modal_layer(ui.layer_id()));
                ui.spacing_mut().item_spacing = vec2(5., 5.);
                if !egui::Popup::is_any_open(ctx) && ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancel = true;
                }
                d.input(ui);
                let compact = ui.available_width() < 823.;
                let reserve = if d.compiled {
                    if compact { 80. } else { 45. }
                } else if compact {
                    131.
                } else {
                    67.
                };
                let warning = if stale {
                    Some("Project changed. Close and reopen to review the current values.")
                } else {
                    d.read_only
                        .as_deref()
                        .or_else(|| (!d.error.is_empty()).then_some(&d.error))
                };
                let height =
                    (ui.available_height() - reserve - if warning.is_some() { 26. } else { 0. })
                        .max(55.);
                if let Some(message) = warning {
                    ui.add(
                        egui::Label::new(egui::RichText::new(message).color(Color32::LIGHT_RED))
                            .truncate(),
                    )
                    .on_hover_text(message);
                }
                if bounds.x < 530. && !d.compiled {
                    ui.add(
                        egui::Label::new(format!(
                            "{} · {} Schematic Sheets",
                            d.project,
                            d.rows.len()
                        ))
                        .truncate(),
                    );
                }
                d.grid(ui, height);
                let enabled = !stale && d.read_only.is_none();
                if !d.compiled {
                    ui.add_enabled_ui(enabled, |ui| d.automatic(ui));
                }
                let mut finish = |ui: &mut Ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        cancel |= ui
                            .add_sized([70., 24.], egui::Button::new("Cancel"))
                            .clicked();
                        apply = ui
                            .add_enabled(enabled, egui::Button::new("OK").min_size(vec2(70., 24.)))
                            .clicked();
                    });
                };
                if compact {
                    ui.add_enabled_ui(enabled, |ui| d.actions(ui));
                    finish(ui);
                } else {
                    ui.horizontal(|ui| {
                        ui.allocate_ui(vec2(ui.available_width() - 155., 25.), |ui| {
                            ui.add_enabled_ui(enabled, |ui| d.actions(ui));
                        });
                        finish(ui);
                    });
                }
            });
        if cancel || !open {
            return;
        }
        if apply && d.commit() {
            if self.execute_result(Command::NumberSheets {
                edit: Box::new(d.edit.clone()),
            }) {
                return;
            }
            d.error = self.status.clone();
        }
        self.numbering = Some(d);
    }
}

#[test]
fn numbering_grids_fit_screen_after_resize() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let s = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &s).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let ctx = egui::Context::default();
    surface::install(&ctx);
    for compiled in [false, true] {
        app.numbering =
            Some(Draft::new(&s.manifest, &s.schematic, app.revision.unwrap(), compiled).unwrap());
        for (w, h) in [(1270., 800.), (525., 425.), (910., 640.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            let mut labels = HashMap::new();
            for _ in 0..8 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| app.number_dialog(ui.ctx()),
                );
                output.textures_delta.clear();
                labels.clear();
                for item in output.shapes {
                    if let egui::Shape::Text(t) = item.shape {
                        labels.insert(t.galley.text().to_owned(), t.pos);
                    }
                }
            }
            for label in ["Move Up", "Move Down", "OK", "Cancel"] {
                assert!(
                    screen.contains(labels[label]),
                    "{label} at {:?} outside {screen:?}",
                    labels[label]
                );
            }
            if !compiled {
                let auto = labels["Auto Sheet Number"];
                assert!(labels["Automatic Sheet Numbering (Project Option)"].y < auto.y);
                if w > 1200. {
                    for label in [
                        "Auto Document Number",
                        "Update Sheet Count",
                        "Move Up",
                        "Move Down",
                        "OK",
                        "Cancel",
                    ] {
                        assert!((labels[label].y - auto.y).abs() < 6., "{labels:?}");
                    }
                }
            }
            let rect = ctx
                .memory(|m| m.area_rect(egui::Id::unique(("number sheets", compiled))))
                .unwrap();
            assert!(screen.contains_rect(rect), "{rect:?} outside {screen:?}");
        }
    }
}
#[test]
fn numbering_scheme_and_range_validation() {
    let s = eda_engine::fixture::power_io();
    let mut d = Draft::new(
        &s.manifest,
        &s.schematic,
        ProjectRevision::new_session(),
        false,
    )
    .unwrap();
    let mut row = d.rows[0].clone();
    for (level, depth) in [(1, 1), (2, 2), (1, 3)] {
        row.level = level;
        row.depth = depth;
        row.breadth = [0, 1, 3, 2][depth];
        row.id = Id::new_v4();
        row.sheet = row.id;
        d.original_docs.insert(row.sheet, String::new());
        d.rows.push(row.clone());
    }
    let scheme = &mut d.schemes[1];
    scheme.prefix = "D.".into();
    scheme.postfix = "/1".into();
    scheme.step = "100".into();
    scheme.order = 2;
    let values = |scheme: &Scheme| scheme.values(&d.rows).unwrap();
    assert_eq!(
        values(scheme),
        [
            (0, "D.1/1".into()),
            (1, "D.101/1".into()),
            (3, "D.201/1".into()),
            (2, "D.301/1".into())
        ]
    );
    scheme.order = 1;
    scheme.reverse = true;
    assert_eq!(
        values(scheme).iter().map(|v| v.0).collect::<Vec<_>>(),
        [3, 2, 1, 0]
    );
    for step in ["0", "-1", "4294967295"] {
        scheme.step = step.into();
        assert!(scheme.values(&d.rows).is_err());
    }
    d.select((0, 1), false, false);
    d.select((1, 2), true, false);
    let before = d.edit.clone();
    for bad in ["A\tB", "A\tB\nC", "A\tB\nC\t\u{1b}"] {
        assert!(d.paste(bad).is_err());
        assert_eq!(d.edit, before);
    }
    d.paste("A\tB\r\nC\tD").unwrap();
    assert_eq!(d.copy(), "A\tB\nC\tD");
    d.start();
    d.editor.as_mut().unwrap().text = "X".to_string();
    assert!(d.commit());
    assert_eq!(d.copy(), "X\tX\nX\tX");
    d.edit.settings.automatic = true;
    let before = d.edit.clone();
    assert!(d.paste("123").is_err());
    assert_eq!(d.edit, before);
}

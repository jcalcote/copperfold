//! Active Draftsman documents and snapshot-based print dialogs.
use super::*;
use crate::desktop::surface;
use anyhow::Result;
use eda_engine::publishing::{
    self as pubdoc, Book, Color, Drawing, DrawingSheet, Feature, Kind, Object, Page,
};
use egui::{DragValue, Ui};
mod composite;
pub(super) use composite::Composite;
mod annotation;
mod captions;
mod derived;
mod draftsman;
mod floating;
mod new_document;
pub(super) use new_document::NewDocument;
mod callout;
mod edit;
mod exchange;
mod graphics;
mod motion;
mod printer;
mod properties;
pub(super) use properties::{paper, scale};
mod rendering;
mod revision;
mod sheets;
pub(super) use rendering::Job;
use rendering::{Content, Renderer};
pub(super) use sheets::{expansions, source_control};
use std::sync::Arc;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Schematic,
    Board,
    Drawing,
}
// Print previews center the paper inside any unused space. Record the
// current viewport relative to that center, including a user's manual pan.
#[derive(Clone, Copy)]
struct PrintView {
    paper: Vec2,
    viewport: Rect,
}
impl PrintView {
    fn resized(self, paper: Vec2, size: Vec2) -> Option<Vec2> {
        if self.paper == paper && self.viewport.size() == size {
            return None;
        }
        let displacement =
            self.viewport.center().to_vec2() - self.paper.max(self.viewport.size()) * 0.5;
        let limit = (paper - size).max(Vec2::ZERO);
        Some((limit * 0.5 + displacement / self.paper * paper).clamp(Vec2::ZERO, limit))
    }
}

// egui applies scroll physics against the preceding frame's content bounds.
// An anchored zoom can legitimately exceed those bounds. Don't turn the
// resize into an overscroll spring or carry its velocity into later frames.
fn paper_scroll(
    ui: &mut Ui,
    area: egui::ScrollArea,
    offset: Option<Vec2>,
    draw: impl FnOnce(&mut Ui, Rect),
) {
    if let Some(offset) = offset {
        let previous = ui.spacing().scroll.kinetic;
        let kinetic = &mut ui.spacing_mut().scroll.kinetic;
        kinetic.rubber_band = false;
        kinetic.decay_time = 0.;
        area.scroll_offset(offset).show_viewport(ui, draw);
        ui.spacing_mut().scroll.kinetic = previous;
    } else {
        area.show_viewport(ui, draw);
    }
}

fn sheet_label(sh: &DrawingSheet, index: usize, s: &ProjectState) -> String {
    let mut label = format!("{}   {}", index + 1, sh.name);
    let mut seen = Vec::new();
    for view in sh.items.iter().filter(|o| o.kind == Kind::Fabrication) {
        let film = view.film_name(s);
        if !seen.contains(&film) {
            label.push_str(" · ");
            label.push_str(&film);
            seen.push(film);
        }
    }
    label
}

pub(super) struct Editor {
    source: Arc<ProjectState>,
    focus: bool,
    editing_field: bool,
    revision: Option<ProjectRevision>,
    mode: Mode,
    book: Book,
    original: Book,
    doc: usize,
    index: usize,
    selected: Option<usize>,
    group: edit::Group,
    sketch: graphics::Sketch,
    derived: derived::Placement,
    floating: floating::Floating,
    item_properties: bool,
    renderer: Renderer,
    sheets: sheets::Sheets,
    composite: Composite,

    client: Client,
    refreshing: Option<revision::Import>,
    issues: revision::Issues,
    output: Option<Job<String>>,
    grid_dialog: Option<String>,
    motion: motion::State,
    captions: captions::Selection,
    title_selection: Option<eda_model::Id>,
    title_drag: Option<pubdoc::ViewTitle>,
    drag: Option<[f64; 2]>,
    error: String,
    confirm: bool,
    features: Option<Vec<Feature>>,
    field: String,
    sheet_path: String,
    page_options: bool,
    format_mode: properties::FormatMode,
    format_feedback: properties::FormatFeedback,
    bookmark_query: String,
    find: edit::Find,
    painting: bool,
    format_brush: Option<pubdoc::TitleFont>,
    dxf: Option<exchange::Dialog>,
    preview_grid: bool,
    preview_region: bool,
    zoom: f32,
    zoom_offset: Option<Vec2>,
    zoom_anchor: Option<Vec2>,
    print_view: Option<PrintView>,
    print: Option<printer::Printer>,
    branch: Option<(Id, usize)>,
    pick: Option<(eda_model::Id, usize)>,
    dragging_reference: bool,
    job: bool,
    editable: bool,
    pending: annotation::Picks,
    placing: Option<Kind>,
    range: Option<(usize, usize)>,
}
#[derive(Clone)]
struct Preview {
    sheet: Option<Arc<DrawingSheet>>,
    titles: Arc<std::collections::HashMap<eda_model::Id, pubdoc::TitleGeometry>>,
    captions: Arc<Vec<pubdoc::CaptionGeometry>>,
    labels: Arc<rendering::Labels>,
    view_scales: Arc<std::collections::HashMap<Id, pubdoc::ViewScale>>,
    board_extents: Arc<std::collections::HashMap<eda_model::Id, [[f64; 2]; 2]>>,
    annotations: Arc<std::collections::HashMap<eda_model::Id, pubdoc::Annotation>>,
    texture: egui::TextureHandle,
    reduced: Vec<egui::TextureHandle>,
    size: [f64; 2],
    warnings: Vec<String>,
}
impl DesktopApp {
    fn publication(&mut self, mode: Mode) -> Option<Editor> {
        let mut source = Box::new(self.output_view()?);
        if let Some(full) = &self.documents.full_schematic {
            source.schematic.clone_from(full);
        }
        let book = Book::read(&source)
            .map_err(|e| self.status = e.to_string())
            .ok()?;
        Some(Editor {
            composite: Default::default(),
            sheets: sheets::Sheets::new(&source, &book.schematic),
            features: None,

            client: self.client.clone(),
            refreshing: None,
            issues: Default::default(),
            output: None,
            source: source.into(),
            focus: true,
            editing_field: false,
            revision: self.revision,
            mode,
            original: book.clone(),
            doc: 0,
            book,
            index: 0,
            selected: None,
            group: Default::default(),
            sketch: Default::default(),
            derived: Default::default(),
            floating: Default::default(),
            item_properties: false,
            renderer: Renderer::default(),
            grid_dialog: None,
            motion: Default::default(),
            captions: Default::default(),
            title_selection: None,
            title_drag: None,
            drag: None,
            error: String::new(),
            confirm: false,
            field: String::new(),
            zoom: 1.,
            zoom_offset: None,
            zoom_anchor: None,
            print_view: None,
            print: None,
            branch: None,
            pick: None,
            dragging_reference: false,
            job: false,
            editable: false,
            pending: Default::default(),
            placing: None,
            range: None,
            sheet_path: String::new(),
            page_options: false,
            format_mode: Default::default(),
            format_feedback: Default::default(),
            bookmark_query: String::new(),
            find: Default::default(),
            painting: false,
            format_brush: None,
            dxf: None,
            preview_grid: false,
            preview_region: false,
        })
    }
    pub(super) fn print_active(&mut self) {
        let mode = match self.tab {
            Tab::Drawing(_) => Mode::Drawing,
            Tab::Pcb => Mode::Board,
            Tab::Symbols | Tab::Footprints | Tab::Stackup | Tab::Bom | Tab::OutputJob(_) => {
                self.status = "Choose a documentation output to configure in the Output Job".into();
                return;
            }
            _ => Mode::Schematic,
        };
        self.open_publication(mode, false);
    }
    pub(super) fn print_document(&mut self, tab: Tab) {
        self.open_target(
            match tab {
                Tab::Pcb => Mode::Board,
                Tab::Drawing(_) => Mode::Drawing,
                _ => Mode::Schematic,
            },
            false,
            tab,
        );
        if let Some(e) = &mut self.publisher
            && e.mode == Mode::Schematic
            && !e.job
        {
            e.sheets.tab = None;
        }
    }
    fn open_publication(&mut self, mode: Mode, job: bool) {
        self.open_target(mode, job, self.tab);
    }
    fn open_target(&mut self, mode: Mode, job: bool, target: Tab) {
        if !self.flush_drawing() {
            return;
        }
        if let Some(e) = &mut self.publisher {
            e.focus = true;
            if e.output.is_some() || e.job && e.book != e.original {
                self.status = "Finish the open print task first".into();
                return;
            }
        }
        let Some(mut e) = self.publication(mode) else {
            return;
        };
        e.job = job;
        if !job {
            // Direct print must never inherit an OutJob's layer mask, mirror or range.
            if mode == Mode::Schematic && self.preferences.iec_symbols {
                // Resolve the personal default only on the private print snapshot.
                for c in &mut Arc::make_mut(&mut e.source).schematic.components {
                    if c.part_options.symbol_mode.is_default() {
                        c.part_options.symbol_mode = eda_engine::generic::SymbolMode::Iec;
                    }
                }
            }
            let defaults = Book::default();
            e.book.drawing_output = Default::default();
            e.book.board = if mode == Mode::Board {
                pubdoc::default_board_print(&e.source)
            } else {
                defaults.board
            };
            e.book.schematic = defaults.schematic;
            e.sheets = sheets::Sheets::new(&e.source, &e.book.schematic);
            if mode == Mode::Schematic {
                let sch = &e.source.schematic;
                let Some(sh) = sch
                    .sheets
                    .iter()
                    .find(|sh| Some(sch.file_id(sh)) == self.document_id(target))
                else {
                    self.status = "Select an available schematic to print.".into();
                    return;
                };
                e.sheets.open(sh.id);
                e.sheets.tab = self.documents.hierarchy.compiled;
            }
            e.print = Some(printer::Printer::open());
        }
        if let Tab::Drawing(id) = target
            && mode == Mode::Drawing
        {
            let Some(i) = e.book.documents.iter().position(|d| d.id == id) else {
                self.status = "Drawing unavailable. Reopen the document.".into();
                return;
            };
            e.doc = i;
            let d = &e.book.documents[i];
            e.index = self
                .draftsman
                .as_ref()
                .filter(|a| a.book.documents[a.doc].id == id)
                .map_or(0, |a| a.index)
                .min(d.sheets.len() - 1);
        }
        self.publisher = Some(e);
    }
    pub(super) fn drawing_index(&self, id: Id) -> Option<usize> {
        navigation::drawings(self.state.as_ref()?)
            .iter()
            .position(|d| *d == id)
    }
    pub(super) fn documentation_job(&mut self, ui: &mut Ui, state: &ProjectState) {
        ui.heading("Documentation Outputs");
        let Ok(mut b) = Book::read(state) else {
            ui.colored_label(Color32::LIGHT_RED, "Unreadable documentation profile");
            return;
        };
        for (mode, label) in [
            (Mode::Schematic, "Schematic Prints"),
            (Mode::Board, "PCB Prints"),
            (Mode::Drawing, "Draftsman PDF"),
        ] {
            ui.horizontal(|ui| {
                let enabled = match mode {
                    Mode::Board => &mut b.board_pdf,
                    Mode::Drawing => &mut b.drawing_pdf,
                    _ => &mut b.schematic_pdf,
                };
                if ui
                    .add_enabled(
                        mode != Mode::Drawing || !b.documents.is_empty(),
                        egui::Checkbox::new(enabled, label),
                    )
                    .changed()
                {
                    self.execute(Command::SetDocumentation {
                        book: serde_json::json!(b),
                    });
                }
                if ui
                    .small_button(if mode == Mode::Drawing && b.documents.is_empty() {
                        "New Drawing…"
                    } else {
                        "Configure…"
                    })
                    .clicked()
                {
                    if mode == Mode::Drawing && b.documents.is_empty() {
                        self.begin_draftsman();
                    } else {
                        self.open_publication(mode, true);
                    }
                }
            });
        }
    }
    pub(super) fn can_leave_publication(&mut self) -> bool {
        if let Some(editor) = &mut self.publisher
            && (editor.job && editor.book != editor.original
                || editor.output.is_some()
                || editor.refreshing.is_some())
        {
            editor.focus = true;
            editor.confirm = editor.job && editor.book != editor.original;
            self.status =
                "Finish the print task or discard pending job settings before leaving the project."
                    .into();
            return false;
        }
        self.publisher = None;
        true
    }
    pub(super) fn publication_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.publisher.take() else {
            return;
        };
        e.poll_jobs(ctx);
        let wrong_job = e.job && self.tab.job_id() != Some(e.source.output_job.id);
        let stale = wrong_job || e.revision != self.revision;
        let idle = e.output.is_none();
        let mut close = false;
        let mut apply = false;
        let mut reload = false;
        let title = if e.job { "Configure Output" } else { "Print" };
        let name = match e.mode {
            Mode::Drawing => &e.book.documents[e.doc].title,
            Mode::Schematic => "Schematics",
            Mode::Board => e
                .source
                .manifest
                .documents
                .iter()
                .find(|d| d.kind == eda_model::DocumentKind::Pcb)
                .map_or("PCB", |d| d.path.as_str()),
        };
        let requested = surface::workspace(
            ctx,
            "print_preview",
            &format!("{title} · {name} · {}", e.source.manifest.name),
            std::mem::take(&mut e.focus),
            |ui| {
                let schematic = e.mode == Mode::Schematic && !e.job;
                let board = e.mode == Mode::Board;
                #[cfg(unix)]
                if let Some(printer) = &mut e.print {
                    printer.poll(ui.ctx());
                }
                if schematic || board {
                    ui.visuals_mut().widgets.active.bg_stroke =
                        egui::Stroke::new(1.5, Color32::LIGHT_BLUE);
                }
                if wrong_job {
                    ui.colored_label(
                        Color32::YELLOW,
                        "Return to the original output job to apply print settings.",
                    );
                } else if stale {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            Color32::YELLOW,
                            "Source changed. Reload resets settings and uses the active document.",
                        );
                        reload = ui.add_enabled(idle, egui::Button::new("Reload")).clicked();
                    });
                }
                if e.confirm {
                    ui.horizontal(|ui| {
                        ui.label("Discard unapplied job settings?");
                        if ui.button("Discard").clicked() {
                            e.confirm = false;
                            close = true;
                            e.original = e.book.clone();
                        }
                        if ui.button("Keep editing").clicked() {
                            e.confirm = false;
                        }
                    });
                }
                if !idle {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Preparing output…");
                    });
                }
                if !e.error.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("print status")
                        .max_height(56.)
                        .show(ui, |ui| {
                            if board {
                                ui.small("Previous output · settings may have changed");
                            }
                            ui.label(&e.error);
                        });
                }
                let height = (ui.available_height() - 46.).max(200.);
                let mut available = false;
                let controls = if schematic || board {
                    (ui.available_width() * 0.36).clamp(310., 369.)
                } else {
                    305.
                };
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), height),
                    egui::Layout::left_to_right(egui::Align::Min),
                    |ui| {
                        ui.set_min_height(height);
                        ui.allocate_ui_with_layout(
                            egui::vec2(controls, height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("print controls")
                                    .max_height(height)
                                    .show(ui, |ui| {
                                        ui.set_width(controls - 19.);
                                        ui.spacing_mut().item_spacing.y = 6.;
                                        if board {
                                            ui.horizontal(|ui| {
                                                ui.selectable_value(
                                                    &mut e.composite.pages,
                                                    false,
                                                    "General",
                                                );
                                                ui.selectable_value(
                                                    &mut e.composite.pages,
                                                    true,
                                                    "Pages",
                                                );
                                            });
                                            if e.composite.pages {
                                                ui.strong("Pages · 1");
                                                e.composite.card(
                                                    ui,
                                                    &e.source,
                                                    &mut e.book.board,
                                                    1,
                                                );
                                                available = e
                                                    .print
                                                    .as_ref()
                                                    .is_some_and(printer::Printer::available);
                                                return;
                                            }
                                        } else {
                                            ui.heading("General");
                                        }
                                        if let Some(printer) = &mut e.print {
                                            if schematic || board {
                                                ui.strong("Printer & Presets Settings");
                                            }
                                            available = printer.settings(ui);
                                            ui.separator();
                                        }
                                        if e.mode == Mode::Drawing {
                                            e.drawing_print_controls(ui);
                                            let count = e.book.documents[e.doc].sheets.len();
                                            if !e.job {
                                                ui.strong("Print Range");
                                                ui.radio_value(&mut e.range, None, "All Pages");
                                                if ui
                                                    .radio(e.range.is_some(), "Pages From")
                                                    .clicked()
                                                {
                                                    e.range = Some((1, count));
                                                }
                                                if let Some((a, b)) = &mut e.range {
                                                    ui.horizontal(|ui| {
                                                        ui.add(DragValue::new(a).range(1..=count));
                                                        ui.label("to");
                                                        ui.add(DragValue::new(b).range(*a..=count));
                                                        *b = (*b).max(*a);
                                                    });
                                                }
                                            }
                                            ui.strong("Preview sheet");
                                            for (i, sh) in
                                                e.book.documents[e.doc].sheets.iter().enumerate()
                                            {
                                                ui.selectable_value(
                                                    &mut e.index,
                                                    i,
                                                    sheet_label(sh, i, &e.source),
                                                );
                                            }
                                        } else {
                                            e.print_controls(ui);
                                        }
                                    });
                            },
                        );
                        ui.separator();
                        ui.vertical(|ui| {
                            e.zoom_bar(ui);
                            let area = egui::vec2(
                                ui.available_width().max(100.),
                                height - if schematic || board { 116. } else { 90. },
                            );
                            ui.allocate_ui(area, |ui| {
                                if schematic || board {
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(ui.cursor().min, area),
                                        0.,
                                        Color32::from_gray(44),
                                    );
                                }
                                e.canvas(ui, area);
                            });
                            if e.mode == Mode::Schematic {
                                e.sheets.pager(ui, &e.book.schematic.sheets);
                            } else if board {
                                ui.vertical_centered(|ui| {
                                    ui.label("Page 1 of 1");
                                });
                            } else if e.mode == Mode::Drawing {
                                e.pager(ui);
                            }
                        });
                    },
                );
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close |= ui.add_enabled(idle, egui::Button::new("Cancel")).clicked();
                    let ready = idle
                        && !stale
                        && (e.mode != Mode::Schematic || e.sheets.ready(&e.book.schematic.sheets))
                        && (!board || e.renderer.board_ready(&e.book.board));
                    if e.job {
                        apply = ui
                            .add_enabled(ready, egui::Button::new("Apply to Job"))
                            .clicked();
                    } else {
                        let action = if cfg!(unix) {
                            "Print"
                        } else {
                            "Save and Open PDF…"
                        };
                        if ui
                            .add_enabled(ready && available, egui::Button::new(action))
                            .clicked()
                        {
                            e.publish(e.print.as_ref().map(|p| p.request.clone()));
                        }
                    }
                    if ui
                        .add_enabled(ready, egui::Button::new("Export PDF…"))
                        .clicked()
                    {
                        e.publish(None);
                    }
                });
                if e.editing_field {
                    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                }
                e.editing_field = ui.ctx().output(|o| o.ime.is_some());
            },
        );
        if apply
            && self.execute_result(Command::SetDocumentation {
                book: serde_json::json!(e.book),
            })
        {
            return;
        }
        if apply {
            e.error = self.status.clone();
        }
        if reload {
            if e.job {
                self.open_publication(e.mode, true);
            } else if self.tab.job_id().is_some() {
                self.status = "Select a source document and use Print again.".into();
            } else {
                self.print_active();
            }
            return;
        }
        if (close || requested) && idle {
            ctx.request_repaint();
            if !e.job || e.original == e.book {
                return;
            }
            e.confirm = true;
        }
        self.publisher = Some(e);
    }
}
impl Editor {
    fn zoom_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.zoom, 1.0..=4.).text("Zoom"));
            if ui.small_button("Fit").clicked() {
                self.zoom = 1.;
            }
        });
    }
    fn pager(&mut self, ui: &mut Ui) {
        let count = self.book.documents[self.doc].sheets.len();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.index > 0, egui::Button::new("Previous"))
                .clicked()
            {
                self.index -= 1;
                self.clear_selection();
            }
            egui::ComboBox::from_id_salt("drawing page")
                .width(110.)
                .selected_text(format!("Page {} of {count}", self.index + 1))
                .show_ui(ui, |ui| {
                    for i in 0..count {
                        if ui
                            .selectable_label(
                                i == self.index,
                                sheet_label(
                                    &self.book.documents[self.doc].sheets[i],
                                    i,
                                    &self.source,
                                ),
                            )
                            .clicked()
                        {
                            self.index = i;
                            self.clear_selection();
                        }
                    }
                });
            if ui
                .add_enabled(self.index + 1 < count, egui::Button::new("Next"))
                .clicked()
            {
                self.index += 1;
                self.clear_selection();
            }
            if self
                .range
                .is_some_and(|(a, b)| !(a..=b).contains(&(self.index + 1)))
            {
                ui.label("Excluded");
            }
        });
    }
    fn clear_selection(&mut self) {
        self.motion.cancel();
        self.painting = false;
        self.group.clear();
        self.sketch = Default::default();
        self.derived = Default::default();
        self.floating = Default::default();
        self.captions = Default::default();
        self.title_drag = None;
        self.title_selection = None;
        self.branch = None;
        self.pick = None;
        self.dragging_reference = false;
        self.selected = None;
        self.drag = None;
        self.pending = Default::default();
        self.placing = None;
    }

    fn canvas(&mut self, ui: &mut Ui, size: Vec2) {
        if self.mode == Mode::Schematic && self.sheets.needs_review(&self.book.schematic.sheets) {
            ui.set_min_size(size);
            return;
        }
        let (view, preview_index) = self.sheets.preview(&self.book.schematic);
        let index = if self.mode == Mode::Schematic {
            preview_index
        } else {
            self.index
        };
        if self.editable {
            self.book.documents[self.doc].sheets[index].sync_projections();
        }
        let content = match self.mode {
            Mode::Board => Content::Board(&self.book.board),
            Mode::Schematic => Content::Schematic(&view),
            Mode::Drawing if self.editable => Content::Editor(&self.book.documents[self.doc]),
            Mode::Drawing => {
                Content::Drawing(&self.book.documents[self.doc], &self.book.drawing_output)
            }
        };
        let Some(c) = self.renderer.show(
            ui,
            &self.source,
            content,
            index,
            self.drag.is_some() || self.captions.dragging,
            &mut self.features,
        ) else {
            ui.set_min_size(
                size + egui::vec2(
                    0.,
                    if self.mode == Mode::Schematic {
                        20.
                    } else {
                        0.
                    },
                ),
            );
            return;
        };
        let c = c.clone();
        let refreshing = self.renderer.refreshing();
        let previous = c.sheet.as_deref().filter(|sheet| {
            refreshing
                && self.drag.is_none()
                && *sheet != &self.book.documents[self.doc].sheets[index]
        });
        let [w, h] = c.size;
        let z = (size.x / w as f32).min(size.y / h as f32) * self.zoom;
        let paper_size = egui::vec2(w as f32 * z, h as f32 * z);
        let offset = if self.mode == Mode::Drawing {
            if let Some(i) = self.motion.focus.take()
                && let Some(o) = self.book.documents[self.doc].sheets[index].items.get(i)
            {
                let origin = o.center();
                self.zoom_offset = Some(
                    (egui::vec2(origin[0] as f32, origin[1] as f32) * z - size * 0.5)
                        .max(Vec2::ZERO),
                );
            }
            if self.zoom == 1. {
                self.zoom_offset = None;
                Some(Vec2::ZERO)
            } else {
                self.zoom_offset.take()
            }
        } else {
            self.print_view
                .map_or(Some((paper_size - size).max(Vec2::ZERO) * 0.5), |view| {
                    view.resized(paper_size, size)
                })
        };
        paper_scroll(
            ui,
            egui::ScrollArea::both()
                .id_salt(("paper", self.editable, self.doc, index))
                .max_width(size.x)
                .max_height(size.y),
            offset,
            |ui, viewport| {
                let r = if self.mode != Mode::Drawing {
                    self.print_view = Some(PrintView {
                        paper: paper_size,
                        viewport,
                    });
                    let (frame, _) =
                        ui.allocate_exact_size(size.max(paper_size), egui::Sense::hover());
                    let rect = Rect::from_center_size(frame.center(), paper_size);
                    let pixels = paper_size.x.max(paper_size.y) * ui.ctx().pixels_per_point();
                    let texture = c
                        .reduced
                        .iter()
                        .rev()
                        .find(|t| {
                            let [w, h] = t.size();
                            w.max(h) as f32 >= pixels * 0.85
                        })
                        .unwrap_or(&c.texture);
                    ui.painter().image(
                        texture.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
                        Color32::WHITE,
                    );
                    let r = ui.interact(
                        frame,
                        ui.scope_id().with("sheet preview"),
                        egui::Sense::click(),
                    );
                    r.context_menu(|ui| {
                        for (label, value) in [
                            ("Zoom In", (self.zoom + 0.5).min(4.)),
                            ("Zoom Out", (self.zoom - 0.5).max(1.)),
                            ("Fit", 1.),
                        ] {
                            if ui
                                .add_enabled(self.zoom != value, egui::Button::new(label))
                                .clicked()
                            {
                                self.zoom = value;
                                ui.close();
                            }
                        }
                    });
                    r
                } else {
                    ui.add(
                        egui::Image::new((c.texture.id(), paper_size))
                            .sense(egui::Sense::click_and_drag()),
                    )
                };
                if !self.editable && self.mode == Mode::Drawing {
                    if self.preview_grid {
                        annotation::paint_grid(
                            ui,
                            r.rect,
                            z,
                            pubdoc::DrawingGrid {
                                mm: 10.,
                                visible: true,
                                snap: false,
                            },
                        );
                    }
                    if self.preview_region {
                        ui.painter().rect_stroke(
                            r.rect.shrink(self.book.drawing_output.margin as f32 * z),
                            0.,
                            (1., Color32::BLUE),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                if self.editable {
                    let screen = |[x, y]: [f64; 2]| r.rect.min + egui::vec2(x as f32, y as f32) * z;
                    let grid = motion::effective(ui, self.book.documents[self.doc].grid);
                    annotation::paint_grid(ui, r.rect, z, self.book.documents[self.doc].grid);
                    if let (Some([x, y]), Some(index)) = (self.drag, self.selected)
                        && let Some(delta) = ui.input(|i| {
                            i.pointer
                                .interact_pos()
                                .zip(i.pointer.press_origin())
                                .map(|(a, b)| (a - b) / z)
                        })
                    {
                        let sheet = &mut self.book.documents[self.doc].sheets[self.index];
                        let at = grid.position([x + delta.x as f64, y + delta.y as f64]);
                        let o = &mut sheet.items[index];
                        o.title.location = pubdoc::TitleLocation::Manual;
                        o.title.offset = [at[0] - o.at[0], at[1] - o.at[1]];
                    }
                    self.captions.paint(
                        ui,
                        &r,
                        &c,
                        &mut self.book.documents[self.doc].sheets[self.index],
                        z,
                        grid,
                    );
                    // Preview linked strokes against the moving view outline.
                    // Keep original positions intact until drop so Esc and
                    // intermediate pointer samples cannot accumulate drift.
                    let moving = if previous.is_none() && !(refreshing && self.features.is_none()) {
                        self.move_preview(ui, &r, z, &c)
                    } else {
                        None
                    };
                    let translation = |owner: Option<Id>| {
                        moving
                            .as_ref()
                            .filter(|(ids, _)| owner.is_some_and(|id| ids.contains(&id)))
                            .map_or(Vec2::ZERO, |(_, v)| {
                                egui::vec2(v[0] as f32, v[1] as f32) * z
                            })
                    };
                    let new_cut = self.derived.pending_section().filter(|&parent| {
                        !self.book.documents[self.doc].sheets[self.index].has_section(parent)
                    });
                    let title_rect = |o: &Object| {
                        let title = c.titles.get(&o.id)?;
                        let [min, max] = title.bounds.map(screen);
                        let shift = if o.title.location == pubdoc::TitleLocation::Manual {
                            screen([o.at[0] + o.title.offset[0], o.at[1] + o.title.offset[1]])
                                - screen(title.origin)
                                + translation(Some(o.id))
                        } else {
                            let dy = if new_cut == Some(o.id) {
                                o.title.location.section_offset() as f32 * z
                            } else {
                                0.
                            };
                            translation(Some(o.id)) + egui::vec2(0., dy)
                        };
                        Some(Rect::from_min_max(min, max).translate(shift))
                    };
                    // Composite the current label and strokes over the static sheet.
                    // No SVG parsing or document regeneration on pointer motion.
                    if !c.labels.is_empty() {
                        let sh =
                            previous.unwrap_or(&self.book.documents[self.doc].sheets[self.index]);
                        let painter = ui.painter_at(r.rect);
                        for (i, o) in sh.items.iter().enumerate() {
                            let Some(texture) = c.labels.get(&o.id) else {
                                continue;
                            };
                            if let Some(bounds) = title_rect(o) {
                                painter.image(
                                    texture.id(),
                                    bounds,
                                    Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                                    Color32::WHITE,
                                );
                                continue;
                            }
                            let a = &c.annotations[&o.id];
                            if !a.measurement {
                                continue;
                            }
                            if self.dragging_reference && self.pick.is_some_and(|p| p.0 == o.id) {
                                continue;
                            }
                            let selected =
                                Some(i) == self.selected || self.group.ids.contains(&o.id);
                            let linked = translation(o.view);
                            let shift = if linked == Vec2::ZERO {
                                translation(Some(o.id))
                            } else {
                                Vec2::ZERO
                            };
                            let at = [
                                o.at[0] + (shift.x / z) as f64,
                                o.at[1] + (shift.y / z) as f64,
                            ];
                            let stroke = if selected {
                                egui::Stroke::new(1.6, Color32::from_rgb(16, 133, 210))
                            } else {
                                egui::Stroke::new(
                                    (o.dimension.width as f32 * z).max(0.7),
                                    Color32::from_rgb(28, 85, 113),
                                )
                            };
                            if a.linear.is_none() && shift != Vec2::ZERO {
                                let mut next = o.clone();
                                next.at = at;
                                if let Ok(m) = pubdoc::measure(
                                    sh,
                                    &next,
                                    self.features.as_deref().unwrap_or_default(),
                                ) {
                                    annotation::paint_measurement(
                                        &painter, r.rect.min, z, &next, &m,
                                    );
                                    continue;
                                }
                            }
                            let lines = a.linear.map(|linear| linear.segments(at));
                            for segment in lines.as_deref().unwrap_or(&a.lines) {
                                painter.line_segment(
                                    segment.map(|pt| screen(pt) + translation(o.view)),
                                    stroke,
                                );
                            }
                            let [min, max] = a.bounds.map(screen);
                            painter.image(
                                texture.id(),
                                Rect::from_min_max(min, max).translate(shift + translation(o.view)),
                                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                                Color32::WHITE,
                            );
                        }
                    }
                    let right = r.dragged_by(egui::PointerButton::Secondary);
                    let zoom_drag = r.dragged_by(egui::PointerButton::Middle)
                        || right && ui.input(|i| i.modifiers.ctrl);
                    if !zoom_drag || r.drag_started() {
                        self.zoom_anchor = None;
                    }
                    if right && !zoom_drag {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        self.zoom_offset =
                            Some((viewport.min.to_vec2() - r.drag_delta()).max(Vec2::ZERO));
                        ui.ctx().request_repaint();
                        return;
                    }
                    let gesture = if let Some(factor) = self.motion.zoom.take() {
                        Some((
                            r.hover_pos().unwrap_or_else(|| ui.clip_rect().center()),
                            factor,
                        ))
                    } else if zoom_drag {
                        ui.input(|i| i.pointer.press_origin())
                            .map(|anchor| (anchor, drag_zoom_factor(r.drag_delta().y)))
                    } else {
                        r.hover_pos().map(|pos| (pos, ui.input(|i| i.zoom_delta())))
                    };
                    if let Some((anchor, factor)) = gesture {
                        let next = (self.zoom * factor).clamp(1., 4.);
                        if next != self.zoom {
                            // Apply the offset when the resized image exists. The
                            // current scroll frame still clamps to the old size.
                            // Retain the original paper coordinate even while
                            // one axis is too small to scroll at intermediate zooms.
                            let local = anchor - r.rect.min;
                            let paper = local / self.zoom;
                            let fixed = if zoom_drag {
                                *self.zoom_anchor.get_or_insert(paper)
                            } else {
                                paper
                            };
                            let offset = viewport.min.to_vec2() + fixed * next - local;
                            self.zoom_offset = Some(offset.max(Vec2::ZERO));
                            self.zoom = next;
                            ui.ctx().request_repaint();
                        }
                    }
                    if zoom_drag {
                        return;
                    }
                    if (ui.ctx().text_edit_focused()
                        && !r.clicked()
                        && !r.drag_started()
                        && !r.drag_stopped()
                        && !r.secondary_clicked())
                        || moving.is_some()
                        || previous.is_some()
                        || refreshing && self.features.is_none()
                    {
                        return;
                    }
                    if !self.gesture()
                        && r.secondary_clicked()
                        && let Some(pos) = r.interact_pointer_pos()
                    {
                        let sheet = &self.book.documents[self.doc].sheets[self.index];
                        self.motion.overlaps = sheet
                            .items
                            .iter()
                            .enumerate()
                            .rev()
                            .filter(|(_, o)| {
                                if let Some(a) = c.annotations.get(&o.id) {
                                    let [lo, hi] = a.bounds.map(screen);
                                    return Rect::from_min_max(lo, hi).expand(2.).contains(pos)
                                        || a.lines.iter().any(|l| {
                                            annotation::closest(pos, l.map(screen)).distance(pos)
                                                <= 3.
                                        });
                                }
                                if o.kind.graphical() {
                                    return graphics::hit(o, pos, screen);
                                }
                                let [a, b] = c
                                    .board_extents
                                    .get(&o.id)
                                    .copied()
                                    .unwrap_or([[0.; 2], o.size])
                                    .map(|v| screen([o.at[0] + v[0], o.at[1] + v[1]]));
                                title_rect(o).is_some_and(|r| r.contains(pos))
                                    || o.kind.targets() == 0
                                        && Rect::from_two_pos(a, b).expand(2.).contains(pos)
                            })
                            .map(|(i, _)| i)
                            .collect();
                        let hit = self
                            .motion
                            .overlaps
                            .iter()
                            .copied()
                            .find(|&i| sheet.items[i].kind == Kind::Balloon)
                            .or_else(|| {
                                derived::context_target(sheet, &self.source, screen, pos, |_| false)
                            })
                            .or_else(|| self.motion.overlaps.first().copied());
                        let branch = hit.and_then(|i| {
                            let o = &sheet.items[i];
                            callout::branch(o, c.annotations.get(&o.id)?, pos, screen)
                        });
                        if let Some(i) = hit
                            && self.selected != Some(i)
                            && !self.group.ids.contains(&sheet.items[i].id)
                        {
                            let hits = std::mem::take(&mut self.motion.overlaps);
                            self.clear_selection();
                            self.motion.overlaps = hits;
                            self.selected = Some(i);
                        }
                        self.branch = branch;
                    }
                    // A changed static layer is display-only until the worker
                    // returns matching geometry. Dimension-only moves stay live.
                    if self.interactive(ui, &r, z) {
                        return;
                    }
                    if self.pick.is_none()
                        && self.group.ids.len() <= 1
                        && self.adjust_view(ui, &r, z, &c)
                    {
                        return;
                    }
                    if self.adjust_reference(ui, &r, z, &c.annotations) {
                        return;
                    }
                    let sh = &mut self.book.documents[self.doc].sheets[self.index];
                    if self.group.ids.len() <= 1
                        && let Some(o) = self.selected.and_then(|i| sh.items.get_mut(i))
                        && o.kind.graphical()
                        && self.sketch.resize(ui, &r, o, z, grid)
                    {
                        return;
                    }
                    let rect = |o: &Object| {
                        if let Some(a) = c.annotations.get(&o.id) {
                            let [min, max] = a.bounds.map(screen);
                            Rect::from_min_max(min, max).expand(2.)
                        } else if let Some(bounds) = c.board_extents.get(&o.id) {
                            let [min, max] =
                                bounds.map(|[x, y]| screen([o.at[0] + x, o.at[1] + y]));
                            Rect::from_min_max(min, max).expand(2.)
                        } else {
                            Rect::from_min_size(
                                screen(o.at),
                                egui::vec2(o.size[0] as f32, o.size[1] as f32) * z,
                            )
                        }
                    };
                    if (r.clicked() || r.drag_started_by(egui::PointerButton::Primary))
                        && let Some(pos) = r.interact_pointer_pos()
                    {
                        let pos = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
                        let label = sh.items.iter().rposition(|o| {
                            c.annotations.contains_key(&o.id) && rect(o).contains(pos)
                        });
                        let title = sh.items.iter().rposition(|o| {
                            title_rect(o).is_some_and(|b| b.expand(2.).contains(pos))
                        });
                        if self.painting {
                            if let Some(i) = title.or_else(|| {
                                sh.items
                                    .iter()
                                    .rposition(|o| o.kind == Kind::Note && rect(o).contains(pos))
                            }) {
                                sh.items[i].title.font = self.format_brush;
                                self.error.clear();
                            } else {
                                self.error = "Choose a note or a view title".into();
                            }
                            return;
                        }
                        self.title_selection = None;
                        self.branch = sh.items.iter().rev().find_map(|o| {
                            callout::branch(o, c.annotations.get(&o.id)?, pos, screen)
                        });
                        if self.branch.is_none()
                            && (title.is_none()
                                && label.is_none()
                                && !(ui.input(|i| i.modifiers.shift)
                                    && self.captions.view.is_none()
                                    && self.selected.is_some())
                                || (r.drag_started() && ui.input(|i| i.modifiers.ctrl)))
                            && let Some(view) = self.captions.pick(
                                &c,
                                pos,
                                screen,
                                r.drag_started(),
                                ui.input(|i| i.modifiers),
                            )
                        {
                            self.group.clear();
                            self.selected = sh.items.iter().position(|o| o.id == view);
                            if self.captions.ids.is_empty() {
                                self.captions = Default::default();
                                self.selected = None;
                            }
                            return;
                        }
                        self.captions = Default::default();
                        self.title_selection = title.map(|i| sh.items[i].id);
                        let last = self.selected;
                        self.selected = self
                            .branch
                            .and_then(|(id, _)| sh.items.iter().position(|o| o.id == id))
                            .or(title)
                            .or(label)
                            .or_else(|| {
                                sh.items.iter().rposition(|o| {
                                    c.annotations.get(&o.id).is_some_and(|a| {
                                        a.lines.iter().any(|line| {
                                            pos.distance(annotation::closest(pos, line.map(screen)))
                                                <= 3.
                                        })
                                    })
                                })
                            })
                            .or_else(|| {
                                sh.items.iter().rposition(|o| {
                                    o.kind.targets() == 0
                                        && if o.kind.graphical() {
                                            graphics::hit(o, pos, screen)
                                        } else {
                                            rect(o).contains(pos)
                                        }
                                })
                            });
                        let additive = ui.input(|i| i.modifiers.shift && !i.modifiers.ctrl);
                        if title.is_some() {
                            self.group.clear();
                        } else if let Some(i) = self.selected {
                            let id = sh.items[i].id;
                            if additive {
                                self.group.ids = self.group.collect(sh, last);
                                self.group.ids.insert(id);
                            } else if !self.group.ids.contains(&id) {
                                self.group.clear();
                            }
                        } else {
                            if additive {
                                self.group.ids = self.group.collect(sh, last);
                                self.selected = last;
                            } else {
                                self.group.clear();
                            }
                            if r.drag_started() {
                                self.group.marquee = Some(pos);
                            }
                        }
                        if r.drag_started() && self.group.marquee.is_none() {
                            self.drag = self
                                .selected
                                .filter(|&i| {
                                    sh.items[i].kind != Kind::Center
                                        && (label.is_some() || sh.items[i].kind.targets() == 0)
                                })
                                .map(|i| {
                                    let o = &sh.items[i];
                                    if title == Some(i) {
                                        self.title_drag = Some(o.title.clone());
                                        c.titles[&o.id].origin
                                    } else {
                                        let pickup = (pos - r.rect.min) / z;
                                        self.motion.start([pickup.x as f64, pickup.y as f64], true);
                                        o.at
                                    }
                                })
                                .filter(|_| self.title_drag.is_some());
                        }
                    }
                    let blue = egui::Stroke::new(1.4, Color32::from_rgb(16, 133, 210));
                    if let Some(origin) = self.group.marquee
                        && let Some(end) = r
                            .interact_pointer_pos()
                            .or_else(|| ui.input(|i| i.pointer.latest_pos()))
                    {
                        let area = Rect::from_two_pos(origin, end);
                        ui.painter()
                            .rect_stroke(area, 0., blue, egui::StrokeKind::Inside);
                        if r.drag_stopped() {
                            for o in &sh.items {
                                if if origin.x <= end.x {
                                    area.contains_rect(rect(o))
                                } else {
                                    area.intersects(rect(o))
                                } {
                                    self.group.ids.insert(o.id);
                                }
                            }
                            self.selected =
                                sh.items.iter().position(|o| self.group.ids.contains(&o.id));
                            self.group.marquee = None;
                        }
                    }
                    for (i, o) in sh.items.iter().enumerate() {
                        if self.captions.active(o)
                            || !(self.group.ids.contains(&o.id) || Some(i) == self.selected)
                        {
                            continue;
                        }
                        if let Some(a) = c.annotations.get(&o.id)
                            && !c.labels.contains_key(&o.id)
                            && o.kind != Kind::Center
                            && self.drag.is_none()
                        {
                            if !a.unresolved {
                                for line in &a.lines {
                                    ui.painter().line_segment(line.map(screen), blue);
                                }
                            }
                            if let Some((id, n)) = self.branch
                                && o.id == id
                                && let Some(line) = callout::leader(o, a, n)
                            {
                                let ink = Color32::from_rgb(224, 101, 12);
                                ui.painter().line_segment(line.map(screen), (2.5, ink));
                                ui.painter().circle_filled(screen(line[0]), 5., ink);
                            }
                        }
                        let bounds = if self.title_selection == Some(o.id)
                            && let Some(bounds) = title_rect(o)
                        {
                            bounds.expand(2.)
                        } else {
                            rect(o)
                        };
                        if o.kind.has_title()
                            && self.title_selection != Some(o.id)
                            && bounds.is_positive()
                        {
                            ui.painter().extend(egui::Shape::dashed_line(
                                &[
                                    bounds.min,
                                    bounds.right_top(),
                                    bounds.max,
                                    bounds.left_bottom(),
                                    bounds.min,
                                ],
                                blue,
                                6.,
                                3.,
                            ));
                            if self.group.ids.len() > 1 {
                                ui.painter().rect_filled(
                                    Rect::from_center_size(bounds.right_top(), Vec2::splat(6.)),
                                    0.,
                                    blue.color,
                                );
                            }
                        } else {
                            ui.painter()
                                .rect_stroke(bounds, 1., blue, egui::StrokeKind::Outside);
                        }
                    }
                    if r.drag_stopped() {
                        self.title_drag = None;
                        self.drag = None;
                    }
                }
            },
        );
        if self.pick.is_some() {
            ui.label(if self.dragging_reference {
                "Release on a highlighted feature to reattach · Esc cancels"
            } else {
                "Click a highlighted feature in the linked view. Right-click to cancel."
            });
        } else if refreshing {
            if self.mode == Mode::Schematic {
                rendering::loading(ui, "Updating preview…");
            } else {
                ui.label("Updating drawing…");
            }
        } else if c.warnings.is_empty() && self.mode == Mode::Schematic {
            ui.label(format!("{w:.2} × {h:.2} mm"));
        } else if c.warnings.is_empty() {
            ui.label(format!("{w:.2} × {h:.2} mm   ·   Page {}", self.index + 1));
        } else {
            ui.add(
                egui::Label::new(egui::RichText::new(&c.warnings[0]).color(Color32::YELLOW))
                    .truncate(),
            )
            .on_hover_text(c.warnings.join("\n"));
        }
    }
}

impl DesktopApp {
    pub(super) fn drawing_peer(&mut self, ui: &mut Ui, id: Id) {
        if self
            .panes
            .drawings
            .get(&id)
            .is_none_or(|e| e.revision != self.revision)
        {
            let Some(i) = self.drawing_index(id) else {
                return;
            };
            let Some(mut e) = self.publication(Mode::Drawing) else {
                return;
            };
            e.doc = i;
            self.panes.drawings.insert(id, e);
        }
        if let Some(e) = self.panes.drawings.get_mut(&id) {
            if let Some((page, zoom, _)) = self.documents.nav.drawing_views.get(&id)
                && let Some(index) = e.book.documents[e.doc]
                    .sheets
                    .iter()
                    .position(|s| s.id == *page)
            {
                e.index = index;
                e.zoom = *zoom;
            }
            e.canvas(ui, ui.available_size())
        }
    }
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    #[test]
    fn print_zoom_centers_both_axes_preserves_pan_and_clamps_fit() {
        let size = egui::vec2(600., 500.);
        let paper = egui::vec2(600., 400.);
        let view = PrintView {
            paper,
            viewport: Rect::from_min_size(Pos2::ZERO, size),
        };
        assert_eq!(view.resized(paper, size), None);
        assert_eq!(view.resized(paper * 4., size), Some(egui::vec2(900., 550.)));
        let panned = PrintView {
            paper: paper * 2.,
            viewport: Rect::from_min_size(egui::pos2(450., 50.), size),
        };
        assert_eq!(
            panned.resized(paper * 4., size),
            Some(egui::vec2(1200., 350.))
        );
        assert_eq!(panned.resized(paper, size), Some(Vec2::ZERO));
        assert_eq!(
            panned.resized(paper * 1.25, size),
            Some(egui::vec2(150., 0.))
        );
    }
    #[test]
    fn expanding_paper_past_old_scroll_limit_does_not_coast() {
        let ctx = egui::Context::default();
        let frame = |width: f32, offset: Option<Vec2>| {
            let mut origin = Vec2::ZERO;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let physics = ui.spacing().scroll.kinetic;
                let area = egui::ScrollArea::both().max_width(300.).max_height(200.);
                paper_scroll(ui, area, offset, |ui, viewport| {
                    origin = viewport.min.to_vec2();
                    ui.set_min_size(Vec2::splat(width));
                });
                assert_eq!(ui.spacing().scroll.kinetic, physics);
            });
            output.textures_delta.clear();
            origin
        };
        for _ in 0..3 {
            frame(340., None);
        }
        let target = egui::vec2(200., 170.);
        assert_eq!(frame(800., Some(target)), target);
        for _ in 0..60 {
            assert_eq!(frame(800., None), target);
        }
    }
}

#[cfg(test)]
mod default_board_layers_tests {
    use super::*;
    use eda_engine::fixture;
    use eda_model::{Id, Layer, Net, Point, Track};

    fn mm(x: i64, y: i64) -> Point {
        Point::new(x * 393701, y * 393701)
    }

    #[test]
    fn board_direct_open_uses_stack_copper_while_job_open_keeps_saved_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pcb-direct.edaproj");
        let mut s = fixture::empty_project("DirectLayers");
        s.pcb.board.outline = vec![mm(0, 0), mm(30, 0), mm(30, 20), mm(0, 20)];
        let net_id = Id::new_v4();
        s.pcb.nets = vec![Net {
            id: net_id,
            color: Default::default(),
            member_pad_ids: vec![],
            preserve_loops: false,
            name: "GND".into(),
        }];
        s.pcb.tracks = vec![Track {
            width_nm: None,
            id: Id::new_v4(),
            locked: false,
            net_id,
            layer: Layer::BottomCopper,
            width: 393701,
            vertices: vec![mm(3, 10), mm(25, 10)],
        }];
        eda_format::project_io::save_all(&path, &s).unwrap();
        let host = eda_session::host::Host::start(&path, eda_session::owner::SessionMode::Visible)
            .unwrap();
        let client = eda_session::ipc::Client::attach(&path).unwrap();
        let mut app = DesktopApp::new(client, Some(host));

        let mut job_book = Book::default();
        job_book.board.layers = vec!["top_copper".into()];
        job_book.board.mirror = true;
        job_book.board.margin = 13.;
        assert!(app.execute_result(Command::SetDocumentation {
            book: serde_json::json!(job_book),
        }));
        let saved = Book::read(app.state.as_ref().unwrap()).unwrap();

        app.select_tab(Tab::Pcb);
        app.open_target(Mode::Board, false, Tab::Pcb);
        {
            let preview = app.publisher.as_ref().unwrap();
            assert!(!preview.job);
            let expected = pubdoc::default_board_print(app.state.as_ref().unwrap());
            assert_eq!(preview.book.board, expected);
            assert_eq!(preview.book.board.layers[0], "bottom_copper");
            assert!(preview.book.board.layers.contains(&"top_copper".to_owned()));
            assert!(!preview.book.board.mirror);
            assert_eq!(preview.book.board.margin, 8.);
            assert_eq!(preview.book.board.paper, Some([297., 210.]));
        }
        // Direct print left project/job book and dirty state untouched.
        assert_eq!(Book::read(app.state.as_ref().unwrap()).unwrap(), saved);
        assert!(app.can_leave_publication());

        app.open_target(Mode::Board, true, Tab::Pcb);
        {
            let preview = app.publisher.as_ref().unwrap();
            assert!(preview.job);
            assert_eq!(preview.book.board, saved.board);
            assert_eq!(preview.book.board.layers, vec!["top_copper".to_owned()]);
            assert!(preview.book.board.mirror);
            assert_eq!(preview.book.board.margin, 13.);
        }
        assert_eq!(Book::read(app.state.as_ref().unwrap()).unwrap(), saved);
    }
}

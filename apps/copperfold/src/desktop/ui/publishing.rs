//! Print and linked drawing workspace. Changes are staged until Apply.
use super::*;
use crate::desktop::surface;
use anyhow::Result;
use eda_engine::publishing::{
    self as pubdoc, Book, Color, Drawing, DrawingSheet, Feature, Kind, Object, Page,
};
use egui::{DragValue, Ui};
mod properties;
mod rendering;
mod sheets;
use rendering::{Content, Job, Renderer};
use std::sync::Arc;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Schematic,
    Board,
    Drawing,
}
pub(super) struct Editor {
    source: Arc<ProjectState>,
    focus: bool,
    revision: Option<ProjectRevision>,
    mode: Mode,
    book: Book,
    original: Book,
    doc: usize,
    index: usize,
    selected: Option<usize>,
    renderer: Renderer,
    sheets: sheets::Sheets,
    creating: Option<Job<Drawing>>,
    refreshing: Option<Job<String>>,
    output: Option<Job<String>>,
    drag: Option<[f64; 2]>,
    error: String,
    confirm: bool,
    features: Option<Vec<Feature>>,
    field: String,
    zoom: f32,
    print: bool,
    pick: Option<(eda_model::Id, usize)>,
    direct_sheets: Option<Vec<eda_model::Id>>,
}
struct Preview {
    texture: egui::TextureHandle,
    size: [f64; 2],
    warnings: Vec<String>,
}
impl DesktopApp {
    pub(super) fn print_active(&mut self) {
        if let Some(editor) = &mut self.publisher {
            editor.focus = true;
            return;
        }
        let mode = match self.tab {
            Tab::Pcb => Mode::Board,
            Tab::OutputJob => Mode::Drawing,
            _ => Mode::Schematic,
        };
        self.open_publication(mode, false);
        if mode == Mode::Schematic
            && let Some(e) = &mut self.publisher
            && let Some(sh) = self.state.as_ref().and_then(|s| s.schematic.sheets.first())
        {
            e.direct_sheets = Some(e.book.schematic.sheets.clone());
            e.book.schematic.sheets.clear();
            e.sheets.open(sh.id);
            e.original = e.book.clone();
        }
    }
    pub(super) fn open_publication(&mut self, mode: Mode, new: bool) {
        if let Some(editor) = &mut self.publisher {
            editor.focus = true;
            if editor.creating.is_none() && editor.refreshing.is_none() {
                editor.reset();
                editor.mode = mode;
                if new || mode == Mode::Drawing && editor.book.documents.is_empty() {
                    editor.creating = Some(rendering::standard(editor.source.clone()));
                }
            }
            return;
        }
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let mut source = Box::new(state.clone());
        if let Some(full) = &self.documents.full_schematic {
            source.schematic.clone_from(full);
        }
        let book = match Book::read(&source) {
            Ok(b) => b,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        let original = book.clone();
        let source: Arc<ProjectState> = source.into();
        let creating = (new || mode == Mode::Drawing && book.documents.is_empty())
            .then(|| rendering::standard(source.clone()));
        self.publisher = Some(Editor {
            sheets: sheets::Sheets::new(&source, &book.schematic),
            features: None,
            creating,
            refreshing: None,
            output: None,
            source,
            focus: true,
            revision: self.revision,
            mode,
            original,
            doc: book.documents.len().saturating_sub(1),
            book,
            index: 0,
            selected: None,
            renderer: Renderer::default(),
            drag: None,
            error: String::new(),
            confirm: false,
            field: String::new(),
            zoom: 1.,
            print: false,
            pick: None,
            direct_sheets: None,
        });
    }
    pub(super) fn document_drawings(&mut self, ui: &mut Ui) {
        let Some(s) = &self.state else { return };
        if !s
            .output_job
            .extensions
            .contains_key("extension.documentation")
        {
            return;
        }
        let Ok(b) = Book::read(s) else { return };
        if !b.documents.is_empty() {
            egui::CollapsingHeader::new("Documentation")
                .default_open(true)
                .show(ui, |ui| {
                    for (i, d) in b.documents.iter().enumerate() {
                        if ui
                            .selectable_label(false, &d.title)
                            .on_hover_text("Double-click to open Draftsman")
                            .double_clicked()
                        {
                            self.open_publication(Mode::Drawing, false);
                            if let Some(e) = &mut self.publisher
                                && i < e.book.documents.len()
                                && e.refreshing.is_none()
                            {
                                e.doc = i;
                            }
                        }
                    }
                });
        }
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
                if ui.small_button("Configure…").clicked() {
                    self.open_publication(mode, false);
                }
            });
        }
    }
    pub(super) fn can_leave_publication(&mut self) -> bool {
        if let Some(editor) = &mut self.publisher
            && (editor.book != editor.original
                || editor.output.is_some()
                || editor.creating.is_some()
                || editor.refreshing.is_some())
        {
            editor.focus = true;
            editor.confirm = editor.book != editor.original;
            self.status =
                "Finish or discard the open print and drawing draft before leaving the project."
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
        let mut close = false;
        let mut apply = false;
        let mut reload = false;
        e.poll_jobs(ctx);
        let stale = e.revision != self.revision;
        let ready = !stale && e.refreshing.is_none() && e.creating.is_none() && e.output.is_none();
        let requested = surface::workspace(
            ctx,
            "drawing_workspace",
            &format!("Print & Draftsman · {}", e.source.manifest.name),
            std::mem::take(&mut e.focus),
            |ui| {
                let size = ui.available_size();
                ui.horizontal_wrapped(|ui| {
                    for (mode, name) in [
                        (Mode::Schematic, "Schematic"),
                        (Mode::Board, "PCB"),
                        (Mode::Drawing, "Draftsman"),
                    ] {
                        if ui
                            .add_enabled(
                                e.creating.is_none() && e.refreshing.is_none(),
                                egui::Button::selectable(e.mode == mode, name),
                            )
                            .clicked()
                        {
                            e.print = false;
                            e.mode = mode;
                            e.reset();
                            if mode == Mode::Drawing && e.book.documents.is_empty() {
                                e.creating = Some(rendering::standard(e.source.clone()));
                            }
                        }
                    }
                    ui.separator();
                    if ui
                        .add_enabled(
                            ready && e.creating.is_none(),
                            egui::Button::new("Export PDF…"),
                        )
                        .clicked()
                    {
                        e.publish(false);
                    }
                    if ui
                        .add_enabled(ready && e.creating.is_none(), egui::Button::new("Print…"))
                        .clicked()
                    {
                        e.print = true;
                    }
                    if ui
                        .add_enabled(
                            ready && e.creating.is_none(),
                            egui::Button::new("Apply to Job"),
                        )
                        .on_hover_text("Commit settings and drawings, then Save All to write them")
                        .clicked()
                    {
                        apply = true;
                    }
                    if ui
                        .add_enabled(e.output.is_none(), egui::Button::new("Close"))
                        .clicked()
                    {
                        close = true;
                    }
                });
                if stale {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            Color32::YELLOW,
                            "Project changed. Reload discards this draft.",
                        );
                        reload = ui.button("Reload").clicked();
                    });
                }
                if e.print && ready && e.creating.is_none() {
                    ui.horizontal_wrapped(|ui|{
 if cfg!(unix){ui.label("Print all selected pages at actual size on the default CUPS printer?");}
 else{ui.label("Open a saved PDF in the system viewer to select a printer.");}
 if ui.button("Continue").clicked(){e.print=false;e.publish(true);}
 if ui.button("Cancel").clicked(){e.print=false;}
 });
                }
                if e.confirm {
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::YELLOW, "Discard unapplied changes?");
                        if ui.button("Discard").clicked() {
                            e.original = e.book.clone();
                            close = true;
                        }
                        if ui.button("Keep editing").clicked() {
                            e.confirm = false;
                        }
                    });
                }
                if e.output.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Preparing PDF from the selected pages…");
                    });
                }
                if !e.error.is_empty() {
                    ui.label(&e.error);
                }
                if e.creating.is_some() || e.refreshing.is_some() {
                    ui.set_min_height(size.y - 100.);
                    rendering::loading(ui, "Preparing drawing sheets…");
                    return;
                }
                ui.separator();
                let height = (ui.available_height() - 8.).max(250.);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(305., height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("print controls")
                                .max_height(height)
                                .show(ui, |ui| {
                                    ui.set_width(286.);
                                    ui.spacing_mut().item_spacing.y = 6.;
                                    if e.mode == Mode::Drawing {
                                        e.drawing_controls(ui);
                                    } else {
                                        e.print_controls(ui);
                                    }
                                });
                        },
                    );
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.strong("Preview");
                            ui.add(egui::Slider::new(&mut e.zoom, 1.0..=4.).text("Zoom"));
                            if ui.small_button("Fit").clicked() {
                                e.zoom = 1.;
                            }
                        });
                        let schematic = e.mode == Mode::Schematic;
                        let area = egui::vec2(
                            (size.x - 338.).max(120.),
                            height - if schematic { 90. } else { 52. },
                        );
                        ui.allocate_ui(area, |ui| e.canvas(ui, area));
                        if schematic {
                            e.sheets.pager(ui, &e.book.schematic.sheets);
                        }
                    });
                });
            },
        );
        if apply {
            let mut job = e.book.clone();
            if e.mode != Mode::Schematic
                && e.original.schematic.sheets == e.book.schematic.sheets
                && let Some(saved) = &e.direct_sheets
            {
                job.schematic.sheets.clone_from(saved);
            } else {
                e.direct_sheets = None;
            }
            if self.execute_result(Command::SetDocumentation {
                book: serde_json::json!(job),
            }) {
                e.original = e.book.clone();
                e.confirm = false;
                e.revision = self.revision;
                e.error = "Applied to Output Job · Save All to keep changes".into();
            } else {
                e.error = self.status.clone();
            }
        }
        if reload && e.output.is_none() {
            self.open_publication(e.mode, false);
            return;
        }
        if (close || requested) && e.output.is_none() {
            if e.original == e.book {
                ctx.request_repaint();
                return;
            }
            e.confirm = true;
            ctx.request_repaint();
        }
        self.publisher = Some(e);
    }
}
impl Editor {
    fn reset(&mut self) {
        self.pick = None;
        self.index = 0;
        self.selected = None;
        self.drag = None;

        self.zoom = 1.;
        self.error.clear();
    }
    fn canvas(&mut self, ui: &mut Ui, size: Vec2) {
        let (view, preview_index) = self.sheets.preview(&self.book.schematic);
        let index = if self.mode == Mode::Schematic {
            preview_index
        } else {
            self.index
        };
        let content = match self.mode {
            Mode::Board => Content::Board(&self.book.board),
            Mode::Schematic => Content::Schematic(&view),
            Mode::Drawing => Content::Drawing(&self.book.documents[self.doc]),
        };
        let Some(c) = self.renderer.show(
            ui,
            &self.source,
            content,
            index,
            self.drag.is_some(),
            &mut self.features,
        ) else {
            ui.set_min_size(size);
            return;
        };
        let [w, h] = c.size;
        let z = (size.x / w as f32).min(size.y / h as f32) * self.zoom;
        let paper_size = egui::vec2(w as f32 * z, h as f32 * z);
        egui::ScrollArea::both()
            .id_salt("paper")
            .max_width(size.x)
            .max_height(size.y)
            .show(ui, |ui| {
                let r = ui.add(
                    egui::Image::new((c.texture.id(), paper_size))
                        .sense(egui::Sense::click_and_drag()),
                );
                if self.mode == Mode::Drawing {
                    let sh = &mut self.book.documents[self.doc].sheets[self.index];
                    if let Some((id, n)) = self.pick {
                        if let Some(i) = self.selected.filter(|i| {
                            sh.items
                                .get(*i)
                                .is_some_and(|o| o.id == id && o.anchors.len() > n)
                        }) && let Some(view) =
                            sh.items.iter().find(|v| Some(v.id) == sh.items[i].view)
                        {
                            if r.secondary_clicked() {
                                self.pick = None;
                                return;
                            }
                            if let Some(pos) = r.hover_pos() {
                                let nearest = self
                                    .features
                                    .as_deref()
                                    .unwrap_or_default()
                                    .iter()
                                    .filter_map(|f| {
                                        if matches!(sh.items[i].kind, Kind::Diameter | Kind::Radius)
                                            && f.diameter.is_none()
                                        {
                                            return None;
                                        }
                                        let [x, y] = f.on_view(&self.source, view)?;
                                        let pt = r.rect.min + egui::vec2(x as f32, y as f32) * z;
                                        let dist = pt.distance(pos);
                                        (dist <= 14.).then_some((dist, f, pt))
                                    })
                                    .min_by(|a, b| a.0.total_cmp(&b.0));
                                if let Some((_, f, point)) = nearest {
                                    ui.painter().circle_stroke(
                                        point,
                                        6.,
                                        egui::Stroke::new(2., Color32::RED),
                                    );
                                    ui.painter().text(
                                        point + egui::vec2(8., -8.),
                                        egui::Align2::LEFT_BOTTOM,
                                        &f.name,
                                        egui::FontId::proportional(15.),
                                        Color32::DARK_RED,
                                    );
                                    if r.clicked() {
                                        sh.items[i].anchors[n].clone_from(&f.key);
                                        self.pick = None;
                                    }
                                }
                            }
                            return;
                        }
                        self.pick = None;
                    }
                    let rect = |o: &Object| {
                        let mut start = r.rect.min + egui::vec2(o.at[0] as f32, o.at[1] as f32) * z;
                        if o.kind.targets() > 0 {
                            start -= egui::vec2(3., 3.) * z;
                        }
                        Rect::from_min_size(
                            start,
                            egui::vec2(o.size[0] as f32, o.size[1] as f32) * z,
                        )
                    };
                    if (r.clicked() || r.drag_started())
                        && let Some(pos) = r.interact_pointer_pos()
                    {
                        let pos = pos - r.drag_delta();
                        self.selected = sh.items.iter().rposition(|o| rect(o).contains(pos));
                        if r.drag_started() {
                            self.drag = self.selected.map(|i| sh.items[i].at);
                        }
                    }
                    if let Some(o) = self.selected.and_then(|i| sh.items.get_mut(i)) {
                        if let Some([x, y]) = self.drag {
                            let delta = ui
                                .input(|i| {
                                    i.pointer
                                        .interact_pos()
                                        .zip(i.pointer.press_origin())
                                        .map(|(a, b)| a - b)
                                })
                                .unwrap_or_default()
                                / z;
                            if r.dragged() {
                                o.at = [x + delta.x as f64, y + delta.y as f64];
                            }
                        }
                        ui.painter().rect_stroke(
                            rect(o),
                            1.,
                            egui::Stroke::new(1.6, Color32::from_rgb(16, 133, 210)),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if r.drag_stopped() {
                        self.drag = None;
                    }
                }
            });
        if self.pick.is_some() {
            ui.label("Click a highlighted feature in the linked view. Right-click to cancel.");
        } else if c.warnings.is_empty() && self.mode == Mode::Schematic {
            ui.label(format!("{w:.2} × {h:.2} mm"));
        } else if c.warnings.is_empty() {
            ui.label(format!("{w:.2} × {h:.2} mm   ·   Page {}", self.index + 1));
        } else {
            ui.colored_label(Color32::YELLOW, &c.warnings[0]);
        }
    }
}

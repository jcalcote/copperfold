//! Print and linked drawing workspace. Changes are staged until Apply.
use super::*;
use anyhow::Result;
use eda_engine::publishing::{
    self as pubdoc, Book, Color, Drawing, DrawingSheet, Feature, Kind, Object, Page,
};
use egui::{DragValue, Ui};
mod properties;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Schematic,
    Board,
    Drawing,
}
pub(super) struct Editor {
    source: Box<ProjectState>,
    revision: Option<ProjectRevision>,
    mode: Mode,
    book: Book,
    original: Book,
    doc: usize,
    index: usize,
    selected: Option<usize>,
    cache: Option<Preview>,
    drag: Option<[f64; 2]>,
    error: String,
    confirm: bool,
    features: Vec<Feature>,
    field: String,
    zoom: f32,
    print: bool,
    pick: Option<(eda_model::Id, usize)>,
    direct_sheets: Option<Vec<eda_model::Id>>,
}
struct Preview {
    key: Vec<u8>,
    texture: egui::TextureHandle,
    size: [f64; 2],
    warnings: Vec<String>,
}
impl DesktopApp {
    pub(super) fn print_active(&mut self) {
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
            e.book.schematic.sheets = vec![sh.id];
            e.original = e.book.clone();
        }
    }
    pub(super) fn open_publication(&mut self, mode: Mode, new: bool) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let mut source = Box::new(state.clone());
        if let Some(full) = &self.documents.full_schematic {
            source.schematic.clone_from(full);
        }
        let mut book = match Book::read(&source) {
            Ok(b) => b,
            Err(e) => {
                self.status = e.to_string();
                return;
            }
        };
        let original = book.clone();
        if new || mode == Mode::Drawing && book.documents.is_empty() {
            book.documents.push(Drawing::standard(&source));
        }
        self.publisher = Some(Editor {
            features: pubdoc::features(&source),
            source,
            revision: self.revision,
            mode,
            original,
            doc: book.documents.len().saturating_sub(1),
            book,
            index: 0,
            selected: None,
            cache: None,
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
                            if let Some(e) = &mut self.publisher {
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
    pub(super) fn publication_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.publisher.take() else {
            return;
        };
        let mut close = false;
        let mut apply = false;
        let mut reload = false;
        let stale = e.revision != self.revision;
        let modal =
            egui::Modal::new(egui::Id::unique("drawing_workspace")).show(ctx, |ui| {
                let size = ctx.content_rect().size() - egui::vec2(52., 62.);
                ui.set_width(size.x.max(420.));
                ui.horizontal_wrapped(|ui| {
                    ui.heading("Print & Draftsman");
                    for (mode, name) in [
                        (Mode::Schematic, "Schematic"),
                        (Mode::Board, "PCB"),
                        (Mode::Drawing, "Draftsman"),
                    ] {
                        if ui.selectable_label(e.mode == mode, name).clicked() {
                            e.mode = mode;
                            e.reset();
                            if mode == Mode::Drawing && e.book.documents.is_empty() {
                                e.book.documents.push(Drawing::standard(&e.source));
                            }
                        }
                    }
                    ui.separator();
                    if ui
                        .add_enabled(!stale, egui::Button::new("Export PDF…"))
                        .clicked()
                    {
                        e.publish(false);
                    }
                    if ui
                        .add_enabled(!stale, egui::Button::new("Print…"))
                        .clicked()
                    {
                        e.print = true;
                    }
                    if ui
                        .add_enabled(!stale, egui::Button::new("Apply to Job"))
                        .on_hover_text("Commit settings and drawings, then Save All to write them")
                        .clicked()
                    {
                        apply = true;
                    }
                    if ui.button("Close").clicked() {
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
                if e.print {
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
                if !e.error.is_empty() {
                    ui.label(&e.error);
                }
                ui.separator();
                let height = (size.y - 105.).max(250.);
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
                        e.canvas(ui, egui::vec2((size.x - 338.).max(120.), height - 52.));
                    });
                });
            });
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
        if reload {
            self.open_publication(e.mode, false);
            return;
        }
        if close || modal.should_close() {
            if e.original == e.book {
                return;
            }
            e.confirm = true;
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
        self.cache = None;
        self.zoom = 1.;
        self.error.clear();
    }
    fn pages(&self) -> Result<Vec<Page>> {
        match self.mode {
            Mode::Schematic => pubdoc::schematics(&self.source, &self.book.schematic),
            Mode::Board => pubdoc::pages(&self.source, "pcb", &self.book.board),
            Mode::Drawing => {
                let d = &self.book.documents[self.doc];
                (0..d.sheets.len())
                    .map(|i| d.render(&self.source, i))
                    .collect()
            }
        }
    }
    fn publish(&mut self, print: bool) {
        self.error = match self.output(print) {
            Ok(text) => text,
            Err(e) => format!("Cannot publish · {e:#}"),
        };
    }
    fn output(&self, print: bool) -> Result<String> {
        let pages = self.pages()?;
        #[cfg(unix)]
        if print {
            let tmp = tempfile::tempdir()?;
            let file = tmp.path().join("drawing.pdf");
            pubdoc::save_pdf(&pages, &file)?;
            let response = std::process::Command::new("lp")
                .args(["-o", "print-scaling=none"])
                .arg(&file)
                .output()
                .map_err(|e| {
                    anyhow::anyhow!("CUPS lp failed ({e}). Export PDF to print from a viewer.")
                })?;
            anyhow::ensure!(
                response.status.success(),
                "{}",
                String::from_utf8_lossy(&response.stderr)
            );
            return Ok(String::from_utf8_lossy(&response.stdout).into_owned());
        }
        let name = match self.mode {
            Mode::Board => "PCB.pdf",
            Mode::Drawing => "Drawings.pdf",
            Mode::Schematic => "Schematics.pdf",
        };
        let Some(mut path) = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .set_file_name(name)
            .save_file()
        else {
            return Ok("Export canceled".into());
        };
        path.set_extension("pdf");
        pubdoc::save_pdf(&pages, &path)?;
        #[cfg(windows)]
        if print {
            std::process::Command::new("explorer.exe")
                .arg(&path)
                .spawn()?;
        }
        Ok(format!("Saved {} pages · {}", pages.len(), path.display()))
    }
    fn canvas(&mut self, ui: &mut Ui, size: Vec2) {
        let key = serde_json::to_vec(&(self.mode as u8, self.doc, self.index, &self.book)).unwrap();
        if !self.cache.as_ref().is_some_and(|v| v.key == key) && self.drag.is_none() {
            let result = (|| -> Result<Preview> {
                let page = if self.mode == Mode::Drawing {
                    self.book.documents[self.doc].render(&self.source, self.index)?
                } else {
                    self.pages()?
                        .into_iter()
                        .nth(self.index)
                        .ok_or_else(|| anyhow::anyhow!("Choose a page"))?
                };
                let (w, h, data) = pubdoc::preview(&page, 2150)?;
                let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
                Ok(Preview {
                    key,
                    texture: ui
                        .ctx()
                        .load_texture("paper", img, egui::TextureOptions::LINEAR),
                    size: page.size,
                    warnings: page.warnings,
                })
            })();
            match result {
                Ok(v) => self.cache = Some(v),
                Err(err) => {
                    self.cache = None;
                    ui.colored_label(Color32::LIGHT_RED, err.to_string());
                    return;
                }
            }
        }
        let Some(c) = &self.cache else { return };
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
        } else if c.warnings.is_empty() {
            ui.label(format!("{w:.2} × {h:.2} mm   ·   Page {}", self.index + 1));
        } else {
            ui.colored_label(Color32::YELLOW, &c.warnings[0]);
        }
    }
}

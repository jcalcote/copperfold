//! Page decoration never enters the schematic connectivity hit list.
use super::*;
use crate::desktop::surface;
use eda_model::{
    Sheet,
    schematic::{DrawingKind, SheetGraphic, SymbolText, TextAnchor},
};
#[derive(Default)]
pub(super) struct Editor {
    dialog: Option<(Option<usize>, SymbolText)>,
    placing: Option<Placement>,
    revision: Option<ProjectRevision>,
}
impl Editor {
    pub(super) fn busy(&self) -> bool {
        self.dialog.is_some() || self.placing.is_some()
    }
}
enum Placement {
    Text(Option<usize>, SymbolText),
    Figure(Option<usize>, DrawingKind, Option<Point>),
}
pub(super) fn paint(painter: &egui::Painter, v: &View, s: &Sheet) {
    for g in &s.graphics {
        let (a, b) = (v.screen(g.start), v.screen(g.end));
        let rect = Rect::from_two_pos(a, b);
        let stroke = Stroke::new(
            (g.width_um as f32 / 1000. * v.camera.scale).max(0.5),
            rgb(g.color),
        );
        match g.kind {
            DrawingKind::Line => {
                painter.line_segment([a, b], stroke);
            }
            DrawingKind::Rectangle => {
                painter.rect_stroke(rect, 0., stroke, egui::StrokeKind::Middle);
            }
            DrawingKind::Ellipse => {
                painter.add(egui::Shape::ellipse_stroke(
                    rect.center(),
                    rect.size() * 0.5,
                    stroke,
                ));
            }
        }
    }
}
fn update(s: &Sheet) -> Command {
    Command::SetSheetDrawing {
        sheet_id: s.id,
        notes: s.notes.clone(),
        graphics: s.graphics.clone(),
    }
}
impl DesktopApp {
    fn begin_drawing(&mut self) {
        self.bar_tool(Tool::Select);
        self.selection.replace(None);
        self.drawing.revision = self.revision;
    }
    pub(super) fn drawing_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Text String…").clicked() {
            self.begin_drawing();
            self.drawing.dialog = Some((
                None,
                SymbolText {
                    value: String::new(),
                    spans: vec![],
                    position: Point::new(0, 0),
                    height: (2. * NATIVE_PER_MM) as i64,
                    rotation: 0,
                    bold: false,
                    italic: false,
                    horizontal: TextAnchor::Start,
                    vertical: TextAnchor::Center,
                },
            ));
            ui.close();
        }
        ui.menu_button("Drawing Tools", |ui| {
            for kind in [
                DrawingKind::Line,
                DrawingKind::Rectangle,
                DrawingKind::Ellipse,
            ] {
                if ui.button(format!("{kind:?}")).clicked() {
                    self.begin_drawing();
                    self.drawing.placing = Some(Placement::Figure(None, kind, None));
                    self.status = "Click two points · Esc cancels".into();
                    ui.close();
                }
            }
        });
    }
    pub(super) fn text_dialog(&mut self, ctx: &egui::Context) {
        let Some((index, mut text)) = self.drawing.dialog.take() else {
            return;
        };
        if self.drawing.revision != self.revision {
            self.status = "Drawing changed · reopen the text".into();
            return;
        }
        let mut place = false;
        let mut apply = false;
        let result = surface::dialog(ctx, "sheet text").show(ctx, |ui| {
            surface::title(ui, "Text String", surface::Size::Form);
            if ui.text_edit_singleline(&mut text.value).changed() {
                text.spans.clear();
            }
            ui.horizontal(|ui| {
                let mut mm = text.height as f32 / NATIVE_PER_MM;
                if ui
                    .add(
                        egui::DragValue::new(&mut mm)
                            .range(0.1..=100.)
                            .speed(0.1)
                            .suffix(" mm"),
                    )
                    .changed()
                {
                    text.height = (mm * NATIVE_PER_MM).round() as i64;
                }
                ui.checkbox(&mut text.bold, "Bold");
                ui.checkbox(&mut text.italic, "Italic");
                if ui.button(format!("Rotate {}°", text.rotation)).clicked() {
                    text.rotation = (text.rotation + 90) % 360;
                }
            });
            ui.horizontal(|ui| {
                if index.is_some()
                    && ui
                        .add_enabled(!text.value.trim().is_empty(), egui::Button::new("Apply"))
                        .clicked()
                {
                    apply = true;
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !text.value.trim().is_empty(),
                        egui::Button::new(if index.is_some() { "Move" } else { "Place" }),
                    )
                    .clicked()
                {
                    place = true;
                    ui.close();
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        if place {
            self.drawing.placing = Some(Placement::Text(index, text));
            self.status = "Click to place text · Space rotates · Esc cancels".into();
        } else if apply
            && let Some(i) = index
            && let Some(mut s) = self
                .state
                .as_ref()
                .and_then(|s| s.schematic.sheets.first())
                .cloned()
            && let Some(t) = s.notes.get_mut(i)
        {
            *t = text;
            self.execute(update(&s));
        } else if !result.should_close() {
            self.drawing.dialog = Some((index, text));
        }
    }
    pub(super) fn drawing_controls(&mut self, ui: &mut egui::Ui, s: &Sheet) {
        if s.notes.is_empty() && s.graphics.is_empty() {
            return;
        }
        ui.collapsing("Sheet text and drawings", |ui| {
            for (i, n) in s.notes.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.button("Edit").clicked() {
                        self.begin_drawing();
                        self.drawing.dialog = Some((Some(i), n.clone()));
                    }
                    if ui.button("Delete").clicked() {
                        let mut dst = s.clone();
                        dst.notes.remove(i);
                        self.execute(update(&dst));
                    }
                    ui.label(&n.value);
                });
            }
            for (i, g) in s.graphics.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.button("Redraw").clicked() {
                        self.begin_drawing();
                        self.drawing.placing = Some(Placement::Figure(Some(i), g.kind, None));
                    }
                    if ui.button("Delete").clicked() {
                        let mut dst = s.clone();
                        dst.graphics.remove(i);
                        self.execute(update(&dst));
                    }
                    ui.label(format!("{} · {:?}", i + 1, g.kind));
                });
            }
        });
    }
    pub(super) fn drawing_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        v: &View,
        s: &mut ProjectState,
    ) -> bool {
        let Some(mode) = self.drawing.placing.as_mut() else {
            return false;
        };
        if self.revision != self.drawing.revision
            || response.secondary_clicked()
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.drawing = Editor::default();
            self.status = "Drawing canceled".into();
            return true;
        }
        let Some(p) = response.hover_pos() else {
            return true;
        };
        let q = v.native(p, self.grid);
        let Some(page) = s.schematic.sheets.first_mut() else {
            return true;
        };
        let click = response.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
        match mode {
            Placement::Text(index, t) => {
                if ui.input(|i| i.key_pressed(egui::Key::Space)) {
                    t.rotation = (t.rotation + 270) % 360;
                }
                t.position = q;
                if let Some(i) = *index {
                    page.notes[i] = t.clone();
                } else {
                    page.notes.push(t.clone());
                }
            }
            Placement::Figure(index, kind, anchor) => {
                let Some(a) = *anchor else {
                    if click {
                        *anchor = Some(q);
                        self.status = "Click opposite point · Esc cancels".into();
                    }
                    return true;
                };
                let graphic = SheetGraphic {
                    kind: *kind,
                    start: a,
                    end: q,
                    width_um: 250,
                    color: [34, 58, 107],
                };
                if !graphic.valid() {
                    return true;
                }
                if let Some(i) = *index {
                    page.graphics[i] = SheetGraphic {
                        start: a,
                        end: q,
                        ..page.graphics[i]
                    };
                } else {
                    page.graphics.push(graphic);
                }
            }
        }
        if click {
            self.drawing = Editor::default();
            self.execute(update(page));
        }
        true
    }
}

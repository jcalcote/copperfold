use super::*;
use crate::desktop::surface;
use eda_engine::drill_drawing::Plot;
use eda_model::project::FabricationOutput as F;
#[derive(Default)]
pub(super) struct Preview {
    pub open: bool,
    bottom: bool,
    guide: bool,
    tool: Option<(String, i64)>,
}
impl DesktopApp {
    fn fabrication_flag(&mut self, ui: &mut egui::Ui, s: &ProjectState, flag: F, label: &str) {
        let mut enabled = s.output_job.fabrication_enabled(flag);
        if ui.checkbox(&mut enabled, label).changed() {
            self.execute(Command::SetFabricationOutput {
                output: flag,
                enabled,
            });
        }
    }
    pub(super) fn fabrication_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        egui::CollapsingHeader::new("Drill Drawings and Guides").show(ui, |ui| {
            for (flag, name) in [
                (F::DrillDrawingTop, "Top drill drawing (SVG)"),
                (F::DrillDrawingBottom, "Bottom drill drawing (SVG)"),
                (F::DrillGuide, "Drill guide (SVG)"),
                (F::DrillCoordinates, "NC hit coordinates (CSV)"),
                (F::DrillTrueSize, "Draw actual hole sizes"),
                (F::DrillImperial, "Report dimensions in mils"),
                (F::HidePlated, "Exclude plated from drawings and hit list"),
                (
                    F::HideNonplated,
                    "Exclude nonplated from drawings and hit list",
                ),
            ] {
                self.fabrication_flag(ui, s, flag, name);
            }
            if ui.button("Preview Drill Drawing…").clicked() {
                self.drill_preview.open = true;
            }
        });
        self.fabrication_flag(ui, s, F::TestCoverage, "Testpoint coverage (CSV)");
        self.fabrication_flag(ui, s, F::IpcNetlist, "IPC-D-356A electrical netlist");
        if s.output_job.fabrication_enabled(F::IpcNetlist) {
            self.fabrication_flag(ui, s, F::OmitUnconnected, "Omit unconnected pads");
        }
    }
    pub(super) fn drill_preview_window(&mut self, ctx: &egui::Context) {
        let preview = &mut self.drill_preview;
        if !preview.open {
            return;
        }
        let Some(s) = self.state.as_ref() else {
            return;
        };
        let mut jump = None;
        let mut open = true;
        surface::tool("Drill Drawing")
            .open(&mut open)
            .default_width(520.)
            .show(ctx, |ui| {
                let plot = match Plot::new(s) {
                    Ok(p) => p,
                    Err(e) => {
                        ui.label(e.to_string());
                        return;
                    }
                };
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut preview.bottom, false, "Top view");
                    ui.selectable_value(&mut preview.bottom, true, "Bottom view");
                    ui.checkbox(&mut preview.guide, "Drill guide");
                });
                ui.weak("Hit list and drawing use board coordinates restored from the NC grid.");
                if preview.tool.as_ref().is_some_and(|(name, diameter)| {
                    !plot
                        .tools
                        .iter()
                        .any(|t| &t.program == name && t.diameter == *diameter)
                }) {
                    preview.tool = None;
                }
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().max(120.), 200.),
                    Sense::hover(),
                );
                ui.painter().rect_filled(rect, 0., Color32::WHITE);
                let [x0, y0, x1, y1] = plot.bounds;
                let scale = ((rect.width() - 18.) / ((x1 - x0).max(1) as f32))
                    .min((rect.height() - 18.) / ((y1 - y0).max(1) as f32));
                let point = |(x, y): (i64, i64)| {
                    rect.center()
                        + Vec2::new(
                            (x as f64 - (x1 + x0) as f64 / 2.) as f32
                                * if preview.bottom { -scale } else { scale },
                            ((y1 + y0) as f64 / 2. - y as f64) as f32 * scale,
                        )
                };
                ui.painter().add(egui::Shape::closed_line(
                    plot.outline.iter().copied().map(point).collect(),
                    Stroke::new(1., Color32::BLACK),
                ));
                for t in &plot.tools {
                    let selected = preview
                        .tool
                        .as_ref()
                        .is_none_or(|(pr, di)| pr == &t.program && *di == t.diameter);
                    let color = if selected {
                        Color32::BLACK
                    } else {
                        Color32::LIGHT_GRAY
                    };
                    for &p in &t.hits {
                        let at = point(p);
                        let r = if plot.true_size {
                            t.diameter as f32 * scale / 2.
                        } else {
                            5.
                        };
                        if preview.guide {
                            ui.painter().line_segment(
                                [at - Vec2::X * r, at + Vec2::X * r],
                                Stroke::new(1., color),
                            );
                            ui.painter().line_segment(
                                [at - Vec2::Y * r, at + Vec2::Y * r],
                                Stroke::new(1., color),
                            );
                        } else {
                            ui.painter().circle_stroke(at, r, Stroke::new(1., color));
                            ui.painter().text(
                                at,
                                egui::Align2::CENTER_CENTER,
                                &t.symbol,
                                egui::FontId::proportional((r * 1.6).clamp(4., 16.)),
                                color,
                            );
                        }
                    }
                }
                if ui.small_button("Show all tools").clicked() {
                    preview.tool = None;
                }
                egui::ScrollArea::vertical()
                    .max_height(152.)
                    .show(ui, |ui| {
                        for t in &plot.tools {
                            let key = (t.program.to_owned(), t.diameter);
                            if ui
                                .selectable_label(
                                    preview.tool.as_ref() == Some(&key),
                                    format!(
                                        "{} · {} T{:02} · Ø {} {} · {} hits",
                                        t.symbol,
                                        t.program,
                                        t.number,
                                        plot.length(t.diameter),
                                        plot.unit(),
                                        t.hits.len()
                                    ),
                                )
                                .clicked()
                            {
                                preview.tool = Some(key.clone());
                            }
                            if preview.tool.as_ref() == Some(&key) {
                                for (i, &(x, y)) in t.hits.iter().enumerate() {
                                    if ui
                                        .small_button(format!(
                                            "Hit {} · {}, {} {}",
                                            i + 1,
                                            plot.length(x),
                                            plot.length(y),
                                            plot.unit()
                                        ))
                                        .on_hover_text("Locate on PCB")
                                        .clicked()
                                    {
                                        jump = Some(Point::new(
                                            (x as f64 / 2.54).round() as i64,
                                            (y as f64 / 2.54).round() as i64,
                                        ));
                                    }
                                }
                            }
                        }
                    });
            });
        preview.open = open;
        if let Some(pos) = jump {
            preview.open = false;
            self.select_tab(Tab::Pcb);
            self.focused = Some((Tab::Pcb, pos));
            self.jump_marker = self.focused;
        }
    }
}

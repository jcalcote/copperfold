use super::*;
pub(super) struct Dialog {
    export: bool,
    path: String,
    scale: f64,
    offset: [f64; 2],
    error: String,
}
impl Editor {
    pub(in crate::desktop::ui) fn dxf_menu(&mut self, ui: &mut Ui) {
        for (export, label) in [
            (false, "Import from DXF…"),
            (true, "Export Graphics to DXF…"),
        ] {
            if ui.button((surface::gutter(""), label)).clicked() {
                self.clear_selection();
                self.dxf = Some(Dialog {
                    export,
                    path: String::new(),
                    scale: 1.,
                    offset: [0.; 2],
                    error: String::new(),
                });
                ui.close();
            }
        }
    }
    pub(super) fn dxf_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dxf.take() else {
            return;
        };
        let mut done = false;
        let response = surface::dialog(ctx, "drawing_dxf").show(ctx, |ui| {
            ui.heading(if dialog.export {
                "Export Graphics to DXF"
            } else {
                "DXF Import Settings"
            });
            ui.label(&self.book.documents[self.doc].sheets[self.index].name);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut dialog.path).hint_text("DXF file"));
                if ui.button("Browse…").clicked() {
                    let chooser = rfd::FileDialog::new().add_filter("Drawing geometry", &["dxf"]);
                    if let Some(path) = if dialog.export {
                        chooser.set_file_name("Graphics.dxf").save_file()
                    } else {
                        chooser.pick_file()
                    } {
                        dialog.path = path.display().to_string();
                    }
                }
            });
            if dialog.export {
                ui.label("Outlines only · mm · no views, annotations, notes, dimensions, styling or fills");
            } else {
                ui.label("From lower left · unitless files assumed mm · layers, styling and font metrics lost");
                ui.add(
                    DragValue::new(&mut dialog.scale)
                        .speed(0.01)
                        .range(0.001..=1000.)
                        .prefix("Scale "),
                );
                properties::pair(ui, "Offset", &mut dialog.offset, -3000.);
            }
            if !dialog.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &dialog.error);
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !dialog.path.trim().is_empty(),
                        egui::Button::new(if dialog.export { "Export" } else { "Import" }),
                    )
                    .clicked()
                {
                    let result=(||{
                        if dialog.export {
                            pubdoc::DrawingOutput::default().print_pages(&self.book.documents[self.doc],&self.source,None)?;
                            super::revision::check_live(&self.client,self.revision)?;
                        }
                        dialog.apply(&mut self.book.documents[self.doc].sheets[self.index])
                    })();
                    match result {
                        Ok(first) => {
                            done = true;
                            if let Some(i) = first {
                                self.selected = Some(i);
                                self.group.ids = self.book.documents[self.doc].sheets[self.index]
                                    .items[i..]
                                    .iter()
                                    .map(|o| o.id)
                                    .collect();
                            }
                        }
                        Err(e) => dialog.error = e.to_string(),
                    }
                }
                done |= ui.button("Cancel").clicked();
            });
        });
        if !done && !response.should_close() {
            self.dxf = Some(dialog);
        }
    }
}
impl Dialog {
    fn apply(&self, sh: &mut DrawingSheet) -> Result<Option<usize>> {
        let path = std::path::Path::new(self.path.trim());
        if self.export {
            properties::write_new(&path.with_extension("dxf"), sh.graphics_dxf()?.as_bytes())?;
            Ok(None)
        } else {
            use std::io::Read;
            let mut data = String::new();
            std::fs::File::open(path)?
                .take(8_000_001)
                .read_to_string(&mut data)?;
            let first = sh.items.len();
            sh.import_dxf(&data, self.scale, self.offset)?;
            Ok(Some(first))
        }
    }
}

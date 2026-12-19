use super::*;
fn pair(ui: &mut Ui, label: &str, v: &mut [f64; 2], min: f64) {
    ui.horizontal(|ui| {
        ui.label(label);
        for n in v {
            ui.add(
                DragValue::new(n)
                    .speed(0.2)
                    .range(min..=3000.)
                    .suffix(" mm"),
            );
        }
    });
}
fn paper(ui: &mut Ui, size: &mut [f64; 2]) {
    ui.horizontal(|ui| {
        for (n, d) in [
            ("A4", [297., 210.]),
            ("A3", [420., 297.]),
            ("Letter", [279.4, 215.9]),
            ("A2", [594., 420.]),
        ] {
            if ui.small_button(n).clicked() {
                *size = d;
            }
        }
        if ui.small_button("Rotate").clicked() {
            size.swap(0, 1);
        }
    });
    pair(ui, "Paper", size, 110.);
}
fn scale(ui: &mut Ui, v: &mut Option<f64>) {
    ui.horizontal(|ui| {
        if ui.selectable_label(v.is_none(), "Fit").clicked() {
            *v = None;
        }
        if ui.selectable_label(*v == Some(1.), "1:1").clicked() {
            *v = Some(1.);
        }
        if ui.button("Scale").clicked() {
            v.get_or_insert(1.);
        }
        if let Some(x) = v {
            ui.add(
                DragValue::new(x)
                    .range(0.001..=100.)
                    .speed(0.01)
                    .suffix(" ×"),
            );
        }
    });
}
fn toggle<T: PartialEq>(ui: &mut Ui, values: &mut Vec<T>, key: T, label: &str) {
    let mut on = values.contains(&key);
    if ui.checkbox(&mut on, label).changed() {
        if on {
            values.push(key);
        } else {
            values.retain(|k| k != &key);
        }
    }
}
impl Editor {
    pub(super) fn print_controls(&mut self, ui: &mut Ui) {
        let pcb = self.mode == Mode::Board;
        let (p, enabled) = if pcb {
            (&mut self.book.board, &mut self.book.board_pdf)
        } else {
            (&mut self.book.schematic, &mut self.book.schematic_pdf)
        };
        ui.heading(if pcb {
            "PCB Prints"
        } else {
            "Schematic Prints"
        });
        ui.checkbox(enabled, "Include PDF in Output Job");
        let mut auto = p.paper.is_none();
        if !pcb && ui.checkbox(&mut auto, "Use design size").changed() {
            p.paper = (!auto).then_some([297., 210.]);
        }
        if pcb {
            p.paper.get_or_insert([297., 210.]);
        }
        if let Some(d) = &mut p.paper {
            paper(ui, d);
        }
        ui.horizontal(|ui| {
            ui.label("Margins");
            ui.add(
                DragValue::new(&mut p.margin)
                    .range(0.0..=500.)
                    .suffix(" mm"),
            );
        });
        scale(ui, &mut p.scale);
        ui.horizontal(|ui| {
            for (v, n) in [
                (Color::Color, "Color"),
                (Color::Gray, "Grayscale"),
                (Color::Mono, "Mono"),
            ] {
                ui.selectable_value(&mut p.color, v, n);
            }
        });
        ui.separator();
        if pcb {
            ui.checkbox(&mut p.mirror, "Mirror horizontally");
            ui.checkbox(&mut p.holes, "Show drill holes");
            ui.strong("Layers");
            for name in eda_model::OutputJob::GERBER_LAYERS
                .into_iter()
                .map(String::from)
                .chain(
                    self.source
                        .pcb
                        .board
                        .layers()
                        .iter()
                        .filter(|l| l.bit() > 2)
                        .map(|l| l.gerber()),
                )
            {
                toggle(ui, &mut p.layers, name.clone(), &name.replace('_', " "));
            }
        } else {
            let sheets = &self.source.schematic.sheets;
            if ui
                .selectable_label(p.sheets.is_empty(), "All sheets")
                .clicked()
            {
                p.sheets.clear();
                self.index = 0;
            }
            ui.label("Select sheets in print order");
            for sh in sheets {
                let label = p
                    .sheets
                    .iter()
                    .position(|v| *v == sh.id)
                    .map_or_else(|| sh.name.clone(), |i| format!("{}  {}", i + 1, sh.name));
                toggle(ui, &mut p.sheets, sh.id, &label);
            }
            let count = if p.sheets.is_empty() {
                sheets.len()
            } else {
                p.sheets.len()
            };
            self.index = self.index.min(count.saturating_sub(1));
            ui.horizontal(|ui| {
                if ui.button("Previous").clicked() {
                    self.index = self.index.saturating_sub(1);
                }
                ui.label(format!("{} / {count}", self.index + 1));
                if ui.button("Next").clicked() && self.index + 1 < count {
                    self.index += 1;
                }
            });
        }
    }
    pub(super) fn drawing_controls(&mut self, ui: &mut Ui) {
        let mut doc = self.doc;
        egui::ComboBox::from_id_salt("document")
            .selected_text(&self.book.documents[doc].title)
            .show_ui(ui, |ui| {
                for (i, d) in self.book.documents.iter().enumerate() {
                    ui.selectable_value(&mut doc, i, &d.title);
                }
            });
        ui.horizontal(|ui| {
            if ui.button("+ Blank").clicked() {
                doc = self.book.documents.len();
                self.book
                    .documents
                    .push(Drawing::new(&self.source, "Drawing"));
            }
            if ui.button("+ Standard").clicked() {
                doc = self.book.documents.len();
                self.book.documents.push(Drawing::standard(&self.source));
            }
            if ui.button("Remove").clicked() {
                self.book.documents.remove(self.doc);
                doc = 0;
                self.reset();
                if self.book.documents.is_empty() {
                    self.book.drawing_pdf = false;
                    self.mode = Mode::Board;
                }
            }
        });
        if self.book.documents.is_empty() {
            return;
        }
        if doc != self.doc {
            self.doc = doc;
            self.reset();
        }
        ui.checkbox(&mut self.book.drawing_pdf, "Include drawings in Output Job");

        ui.menu_button("Tools", |ui| {
            if ui.button("Import Changes From PCB").clicked() {
                self.book.documents[doc].refresh(&self.source);
                self.error = "Views updated. Check annotations before export.".into();
                ui.close();
            }
            if ui.button("Save as Template…").clicked() {
                self.error =
                    template_save(&self.book.documents[doc]).unwrap_or_else(|e| e.to_string());
                ui.close();
            }
            if ui.button("New from Template…").clicked() {
                match template_load(&self.source) {
                    Ok(Some(v)) => {
                        self.doc = self.book.documents.len();
                        self.book.documents.push(v);
                        self.index = 0;
                        self.selected = None;
                    }
                    Ok(None) => (),
                    Err(e) => self.error = e.to_string(),
                }
                ui.close();
            }
        });
        let d = &mut self.book.documents[self.doc];
        ui.collapsing("Document and title block", |ui| {
            for (label, v) in [
                ("Title", &mut d.title),
                ("Number", &mut d.number),
                ("Author", &mut d.author),
                ("Revision", &mut d.revision),
            ] {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(v).desired_width(158.));
                });
            }
            let old = d.variant;
            egui::ComboBox::from_label("Variant")
                .selected_text(
                    d.variant
                        .and_then(|id| self.source.manifest.variants.get(&id))
                        .map_or("Base design", |v| &v.name),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.variant, None, "Base design");
                    for (id, v) in &self.source.manifest.variants {
                        ui.selectable_value(&mut d.variant, Some(*id), &v.name);
                    }
                });
            if old != d.variant {
                d.refresh(&self.source);
            }
            d.fields.retain(|k, v| {
                let mut keep = true;
                ui.horizontal(|ui| {
                    ui.label(format!("{{{k}}}"));
                    ui.add(egui::TextEdit::singleline(v).desired_width(116.));
                    keep = !ui.small_button("×").clicked();
                });
                keep
            });
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.field)
                        .hint_text("Parameter")
                        .desired_width(120.),
                );
                if ui.button("Add").clicked() && !self.field.trim().is_empty() {
                    d.fields.entry(std::mem::take(&mut self.field)).or_default();
                }
            });
        });
        ui.separator();
        for (i, sh) in d.sheets.iter().enumerate() {
            if ui
                .selectable_label(self.index == i, format!("{}   {}", i + 1, sh.name))
                .clicked()
            {
                self.index = i;
                self.selected = None;
            }
        }
        ui.horizontal(|ui| {
            if ui.button("+ Sheet").clicked() {
                self.index = d.sheets.len();
                d.sheets.push(DrawingSheet::blank("New sheet"));
                self.selected = None;
            }
            if ui
                .add_enabled(d.sheets.len() > 1, egui::Button::new("Delete sheet"))
                .clicked()
            {
                d.sheets.remove(self.index);
                self.index = 0;
                self.selected = None;
            }
        });
        let sh = &mut d.sheets[self.index];
        ui.collapsing("Sheet properties", |ui| {
            ui.text_edit_singleline(&mut sh.name);
            paper(ui, &mut sh.size);
        });
        ui.menu_button("Place", |ui| {
            for k in Kind::ALL {
                if ui.button(format!("{k:?}")).clicked() {
                    let mut o = Object::new(k, [18., 26.]);
                    if k.targets() > 0 {
                        o.view = sh.items.iter().find(|v| v.kind.planar()).map(|v| v.id);
                        o.anchors = ["TL", if k == Kind::Vertical { "BL" } else { "TR" }, "BR"]
                            .into_iter()
                            .take(k.targets())
                            .map(String::from)
                            .collect();
                    }
                    self.selected = Some(sh.items.len());
                    sh.items.push(o);
                    ui.close();
                }
            }
        });
        for (i, o) in sh.items.iter().enumerate() {
            ui.selectable_value(
                &mut self.selected,
                Some(i),
                format!("{}   {:?}", i + 1, o.kind),
            );
        }
        if let Some(i) = self.selected {
            ui.separator();
            if ui.button("Delete object").clicked() {
                sh.items.remove(i);
                self.selected = None;
            } else {
                properties(ui, sh, i, &self.features, &mut self.pick);
            }
        }
    }
}
fn properties(
    ui: &mut Ui,
    sh: &mut DrawingSheet,
    i: usize,
    features: &[Feature],
    pick: &mut Option<(eda_model::Id, usize)>,
) {
    let views: Vec<_> = sh
        .items
        .iter()
        .enumerate()
        .filter(|(_, v)| v.kind.planar())
        .map(|(n, v)| (v.id, format!("{}  {:?}", n + 1, v.kind)))
        .collect();
    let o = &mut sh.items[i];
    pair(ui, "Position", &mut o.at, -3000.);
    if o.kind.targets() > 0 {
        egui::ComboBox::from_label("View")
            .selected_text(
                views
                    .iter()
                    .find(|v| Some(v.0) == o.view)
                    .map_or("Choose view", |v| &v.1),
            )
            .show_ui(ui, |ui| {
                for (id, name) in views {
                    ui.selectable_value(&mut o.view, Some(id), name);
                }
            });
        o.anchors.resize(o.kind.targets(), String::new());
        for (n, key) in o.anchors.iter_mut().enumerate() {
            if ui
                .add_enabled(
                    o.view.is_some(),
                    egui::Button::new(format!("Pick feature {} in view", n + 1)),
                )
                .clicked()
            {
                *pick = Some((o.id, n));
            }
            let name = |f: &Feature| format!("{} ({:.2}, {:.2})", f.name, f.point[0], f.point[1]);
            egui::ComboBox::from_id_salt(("target", n))
                .selected_text(
                    features
                        .iter()
                        .find(|f| f.key == *key)
                        .map_or_else(|| "Missing feature".into(), name),
                )
                .show_ui(ui, |ui| {
                    for f in features {
                        ui.selectable_value(key, f.key.clone(), name(f));
                    }
                });
        }
    } else {
        pair(ui, "Size", &mut o.size, 1.);
        if o.kind.planar() {
            scale(ui, &mut o.scale);
        }
        if o.kind.planar() || o.kind == Kind::Isometric {
            ui.checkbox(&mut o.bottom, "Bottom view");
        }
        if matches!(o.kind, Kind::Detail | Kind::Section) {
            pair(ui, "Focus", &mut o.focus, -3000.);
        }
        if o.kind.table() {
            ui.horizontal(|ui| {
                ui.label("Skip");
                ui.add(DragValue::new(&mut o.start).range(0..=1000000));
                ui.label("Rows (0 all)");
                ui.add(DragValue::new(&mut o.rows).range(0..=10000));
            });
        }
    }
    if o.kind.targets() > 0 || matches!(o.kind, Kind::Note | Kind::Revisions | Kind::Custom) {
        ui.label("Text / tolerance");
        ui.text_edit_multiline(&mut o.text);
    }
}
fn template_save(d: &Drawing) -> Result<String> {
    let Some(mut path) = rfd::FileDialog::new()
        .set_file_name("Drawing.edadtemplate")
        .save_file()
    else {
        return Ok("Canceled".into());
    };
    path.set_extension("edadtemplate");
    std::fs::write(path, d.template()?)?;
    Ok("Saved layout and note text. Project values cleared.".into())
}
fn template_load(s: &ProjectState) -> Result<Option<Drawing>> {
    rfd::FileDialog::new()
        .add_filter("Drawing template", &["edadtemplate"])
        .pick_file()
        .map(|path| Drawing::from_template(s, &std::fs::read(path)?))
        .transpose()
}

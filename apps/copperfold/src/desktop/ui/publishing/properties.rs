use super::*;
pub(super) fn pair(ui: &mut Ui, label: &str, v: &mut [f64; 2], min: f64) {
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
pub(in crate::desktop::ui) fn paper(ui: &mut Ui, size: &mut [f64; 2]) {
    ui.horizontal_wrapped(|ui| {
        for (n, d) in [
            ("A4", [297., 210.]),
            ("A3", [420., 297.]),
            ("Letter", [279.4, 215.9]),
            ("A2", [594., 420.]),
            ("ANSI B", [431.8, 279.4]),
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
pub(in crate::desktop::ui) fn scale(ui: &mut Ui, v: &mut Option<f64>) {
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
fn page_settings(ui: &mut Ui, p: &mut pubdoc::Print, pcb: bool) {
    ui.separator();
    ui.strong("Page Settings");
    ui.horizontal(|ui| {
        ui.label("Color Set");
        for (value, name) in [
            (Color::Gray, "Gray"),
            (Color::Mono, "Mono"),
            (Color::Color, "Color"),
        ] {
            ui.selectable_value(&mut p.color, value, name);
        }
    });
    let mut auto = p.paper.is_none();
    if !pcb && ui.checkbox(&mut auto, "Use design size").changed() {
        p.paper = (!auto).then_some([297., 210.]);
    }
    if let Some(size) = &mut p.paper {
        let papers = [
            ("A4", [297., 210.]),
            ("A3", [420., 297.]),
            ("Letter", [279.4, 215.9]),
            ("A2", [594., 420.]),
            ("ANSI B", [431.8, 279.4]),
        ];
        let portrait = size[0] < size[1];
        let mut landscape = if portrait { [size[1], size[0]] } else { *size };
        let selected = papers
            .iter()
            .find(|(_, d)| *d == landscape)
            .map_or("Custom", |(name, _)| *name);
        ui.horizontal(|ui| {
            ui.label("Page Size");
            egui::ComboBox::from_id_salt("page size")
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for (name, d) in papers {
                        ui.selectable_value(&mut landscape, d, name);
                    }
                });
        });
        *size = if portrait {
            [landscape[1], landscape[0]]
        } else {
            landscape
        };
        pair(ui, "Paper", size, 10.);
        ui.horizontal(|ui| {
            ui.label("Orientation");
            let portrait = size[0] < size[1];
            if ui.selectable_label(portrait, "Portrait").clicked() && !portrait
                || ui.selectable_label(!portrait, "Landscape").clicked() && portrait
            {
                size.swap(0, 1);
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label("Margins");
        ui.add(
            DragValue::new(&mut p.margin)
                .range(0.0..=500.)
                .suffix(" mm"),
        );
    });
    ui.separator();
    ui.strong("Scale & Position Settings");
    ui.horizontal(|ui| {
        if ui
            .selectable_label(p.scale.is_some(), "Actual Size")
            .clicked()
        {
            p.scale.get_or_insert(1.);
        }
        if ui
            .selectable_label(p.scale.is_none(), "Fit On Page")
            .clicked()
        {
            p.scale = None;
        }
    });
    ui.horizontal(|ui| {
        ui.label("Scale");
        let active = p.scale.is_some();
        let mut value = p.scale.unwrap_or(1.);
        if ui
            .add_enabled(
                active,
                DragValue::new(&mut value)
                    .range(0.001..=100.)
                    .speed(0.01)
                    .suffix(" ×"),
            )
            .changed()
        {
            p.scale = Some(value);
        }
        if ui.add_enabled(active, egui::Button::new("1:1")).clicked() {
            p.scale = Some(1.);
        }
    });
}
impl Editor {
    pub(super) fn print_controls(&mut self, ui: &mut Ui) {
        let pcb = self.mode == Mode::Board;
        let (p, enabled) = if pcb {
            (&mut self.book.board, &mut self.book.board_pdf)
        } else {
            (&mut self.book.schematic, &mut self.book.schematic_pdf)
        };
        if !pcb && !self.job {
            self.sheets.controls(ui, &self.source, p);
            page_settings(ui, p, false);
            return;
        }
        if pcb {
            if self.job {
                ui.checkbox(enabled, "Include PDF in Output Job");
            }
            ui.strong("1. Multilayer Composite Print");
            ui.small("Entire board · centered");
            p.paper.get_or_insert([297., 210.]);
            page_settings(ui, p, true);
            return;
        }
        ui.heading("Schematic Prints");
        ui.checkbox(enabled, "Include PDF in Output Job");
        let mut auto = p.paper.is_none();
        if ui.checkbox(&mut auto, "Use design size").changed() {
            p.paper = (!auto).then_some([297., 210.]);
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
        self.sheets.controls(ui, &self.source, p);
    }
    pub(in crate::desktop::ui) fn drawing_controls(&mut self, ui: &mut Ui) {
        // The docking host owns scrolling and initially constrains children to
        // one viewport. Lay out every row before it measures the scroll extent.
        ui.set_max_height(f32::INFINITY);
        if self.group.ids.len() <= 1
            && let Some(i) = self.selected
            && self.book.documents[self.doc].sheets[self.index]
                .items
                .get(i)
                .is_some_and(|o| o.kind == Kind::Center)
        {
            let d = &mut self.book.documents[self.doc];
            let sh = &mut d.sheets[self.index];
            let id = sh.items[i].id;
            ui.push_id(id, |ui| {
                if center_mark(ui, &mut sh.items[i]) {
                    properties(
                        ui,
                        sh,
                        i,
                        self.features.as_deref().unwrap_or_default(),
                        &mut self.pick,
                        d.title_font,
                        &self.source,
                    );
                }
            });
            if self.pick.is_some() {
                self.placing = None;
                self.pending = Default::default();
                ui.weak("Click a drill outline · Esc cancels");
            }
            if ui.button("Delete object").clicked() {
                self.delete_selected(ui);
                return;
            }
            if !self.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.error);
            }
            ui.separator();
            ui.small("1 object selected");
            return;
        }
        if self.selected.is_none() {
            ui.strong("Document Options");
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.page_options, false, "General");
                ui.selectable_value(&mut self.page_options, true, "Page Options");
            });
            if self.page_options {
                ui.separator();
                ui.label("Current Page");
                self.pager(ui);
                sheet_format(
                    ui,
                    &mut self.book.documents[self.doc],
                    self.index,
                    &mut self.sheet_path,
                    &mut self.format_mode,
                    &mut self.format_feedback,
                );
                if !self.error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &self.error);
                }
                return;
            }
        } else {
            self.page_options = false;
        }
        ui.small("Drawing document · Project undo");
        self.bookmarks(ui);
        let d = &mut self.book.documents[self.doc];
        ui.collapsing("Document font for view titles", |ui| {
            title_font(ui, &mut d.title_font)
        });
        ui.collapsing("Grid and snapping", |ui| {
            ui.checkbox(&mut d.grid.visible, "Show Grid");
            ui.checkbox(&mut d.grid.snap, "Snapping");
            ui.checkbox(&mut self.group.snapping, "Snap to Object Frames");
            if ui
                .button(format!("Grid Size  {} mm…", d.grid.spacing()))
                .clicked()
            {
                self.grid_dialog = Some(d.grid.spacing().to_string());
            }
        });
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
                self.error =
                    "Variant changed. Use Tools → Import Changes From PCB before publishing."
                        .into();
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
                .selectable_label(self.index == i, sheet_label(sh, i, &self.source))
                .clicked()
            {
                self.clear_selection();
                self.index = i;
                return;
            }
        }
        ui.collapsing("Sheet properties", |ui| {
            sheet_format(
                ui,
                d,
                self.index,
                &mut self.sheet_path,
                &mut self.format_mode,
                &mut self.format_feedback,
            );
        });
        let sh = &mut d.sheets[self.index];
        for (i, o) in sh.items.iter().enumerate() {
            if ui
                .selectable_label(
                    self.selected == Some(i) || self.group.ids.contains(&o.id),
                    format!("{}   {:?}", i + 1, o.kind),
                )
                .clicked()
            {
                let mut ids = Default::default();
                if ui.input(|i| i.modifiers.shift) {
                    ids = self.group.collect(sh, self.selected);
                    ids.insert(o.id);
                }
                self.clear_selection();
                self.selected = Some(i);
                self.group.ids = ids;
                return;
            }
        }
        if self.group.ids.len() > 1 {
            ui.separator();
            ui.strong(format!("{} selected on sheet", self.group.ids.len()));
            let Some(last) = self.selected else { return };
            let mut primary = sh.items[last].clone();
            if primary.kind.planar()
                && sh
                    .items
                    .iter()
                    .filter(|o| self.group.ids.contains(&o.id))
                    .all(|o| o.kind == primary.kind)
            {
                ui.label(format!("{:?} views · last selected", primary.kind));
                let scale = view_scale(ui, &mut primary, &self.source);
                let mut side = None;
                if primary.kind != Kind::Detail
                    || primary.view.is_none()
                        && sh
                            .items
                            .iter()
                            .filter(|o| self.group.ids.contains(&o.id))
                            .all(|o| o.view.is_none())
                {
                    ui.horizontal(|ui| {
                        ui.label("View Side");
                        for (bottom, label) in [(false, "Top"), (true, "Bottom")] {
                            if ui
                                .selectable_label(primary.bottom == bottom, label)
                                .clicked()
                            {
                                side = Some(bottom);
                            }
                        }
                    });
                } else {
                    ui.label("Side follows the source view");
                }
                for o in sh
                    .items
                    .iter_mut()
                    .filter(|o| self.group.ids.contains(&o.id))
                {
                    if scale {
                        let before = o.scale;
                        o.scale = primary.scale;
                        o.custom_scale = primary.custom_scale;
                        resize_scale(o, before, &self.source);
                    }
                    if let Some(bottom) = side {
                        o.bottom = bottom;
                    }
                }
            } else {
                ui.label("Select one object to edit its properties.");
            }
            return;
        }
        if let Some(i) = self.selected {
            ui.separator();
            if matches!(sh.items[i].kind, Kind::Bom | Kind::DrillTable | Kind::Stack)
                && ui
                    .button("Reflow table across sheets")
                    .on_hover_text(
                        "Recalculate this table series and append continuation sheets as needed",
                    )
                    .clicked()
            {
                if let Err(e) = d.reflow(&self.source, self.index, i) {
                    self.error = e.to_string();
                } else {
                    self.clear_selection();
                }
                return;
            }
            if sh.items[i].kind.measurement() {
                let (defaults, label) = if sh.items[i].kind == Kind::Angular {
                    (&mut d.angle_defaults, "Use style for new angles")
                } else {
                    (&mut d.dimension_defaults, "Use style for new dimensions")
                };
                if ui.button(label).clicked() {
                    *defaults = sh.items[i].dimension.clone();
                }
                if ui.button("Apply document style").clicked() {
                    sh.items[i].dimension = defaults.clone();
                }
            }
            if sh.items[i].kind.has_title() {
                ui.strong(format!("Board {:?} View", sh.items[i].kind));
                view_scale(ui, &mut sh.items[i], &self.source);
            }
            if sh.items[i].kind == Kind::Assembly {
                self.captions.controls(ui, &mut sh.items[i], &self.source);
            }
            if self.captions.active(&sh.items[i]) {
                if ui.button("Select assembly view").clicked() {
                    self.captions = Default::default();
                }
                return;
            }
            if ui.button("Delete object").clicked() {
                self.delete_selected(ui);
            } else if sh.items[i].kind.graphical() {
                let o = &mut sh.items[i];
                pair(ui, "Position", &mut o.at, -3000.);
                graphics::controls(ui, o, &mut self.error);
            } else {
                let fs = self.features.as_deref().unwrap_or_default();
                if sh.items[i].kind == Kind::Balloon {
                    let o = &sh.items[i];
                    let mut remove = None;
                    if let Some(view) = sh.items.iter().find(|v| Some(v.id) == o.view) {
                        for (n, end) in o
                            .endpoints(&self.source, d.variant, view, fs)
                            .iter()
                            .enumerate()
                        {
                            let row = end.row.map_or("N/A".into(), |row| row.to_string());
                            ui.horizontal_wrapped(|ui| {
                                ui.selectable_value(
                                    &mut self.branch,
                                    Some((o.id, n)),
                                    format!("Source {} · BOM {row}", n + 1),
                                );
                                if o.anchors.len() > 1 && ui.button("Delete Source").clicked() {
                                    remove = Some(n);
                                }
                            });
                            if let Some(error) = &end.error {
                                ui.colored_label(Color32::LIGHT_RED, error);
                            }
                        }
                    }
                    if let Some(n) = remove {
                        sh.items[i].remove_source(n);
                        self.branch = None;
                        self.pick = None;
                        return;
                    }
                }
                let old = (sh.items[i].kind.targets() > 0).then(|| sh.items[i].clone());
                properties(
                    ui,
                    sh,
                    i,
                    self.features.as_deref().unwrap_or_default(),
                    &mut self.pick,
                    d.title_font,
                    &self.source,
                );
                if let Some(old) = old
                    && let Some(n) = old
                        .anchors
                        .iter()
                        .zip(&sh.items[i].anchors)
                        .position(|(a, b)| a != b)
                {
                    if let Err(err) = sh.items[i].validate_pick(&self.source, d.variant, sh, fs, n)
                    {
                        sh.items[i] = old;
                        self.error = err.to_string();
                    } else {
                        self.branch = Some((old.id, n));
                        self.pick = None;
                        self.error.clear();
                    }
                }
                if self.pick.is_some() {
                    self.placing = None;
                    self.pending = Default::default();
                }
            }
        }
    }
}
fn title_font(ui: &mut Ui, f: &mut pubdoc::TitleFont) {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut f.mono, false, "Ubuntu");
        ui.selectable_value(&mut f.mono, true, "Hack");
        ui.add(
            DragValue::new(&mut f.mm)
                .range(0.5..=30.)
                .speed(0.1)
                .suffix(" mm"),
        );
        ui.color_edit_button_srgb(&mut f.color);
    });
    ui.horizontal(|ui| {
        ui.toggle_value(&mut f.bold, egui::RichText::new("B").strong())
            .on_hover_text("Bold");
        ui.toggle_value(&mut f.italic, egui::RichText::new("I").italics())
            .on_hover_text("Italic");
        ui.toggle_value(&mut f.underline, egui::RichText::new("U").underline())
            .on_hover_text("Underline");
        ui.toggle_value(&mut f.strike, egui::RichText::new("S").strikethrough())
            .on_hover_text("Strikeout");
    });
}
fn view_scale(ui: &mut Ui, o: &mut Object, s: &ProjectState) -> bool {
    let mut edited = false;
    let before = o.scale;
    let presets = [
        (None, "Fit"),
        (Some(0.2), "1:5"),
        (Some(0.5), "1:2"),
        (Some(1.), "1:1"),
        (Some(2.), "2:1"),
        (Some(3.), "3:1"),
        (Some(4.), "4:1"),
        (Some(5.), "5:1"),
        (Some(10.), "10:1"),
    ];
    let preset = presets.iter().find(|(v, _)| *v == o.scale);
    let mut custom = o.custom_scale || preset.is_none();
    egui::ComboBox::from_label("Scale")
        .selected_text(if custom { "Custom" } else { preset.unwrap().1 })
        .show_ui(ui, |ui| {
            for (v, name) in presets {
                if ui.selectable_label(!custom && o.scale == v, name).clicked() {
                    edited = true;
                    o.scale = v;
                    custom = false;
                    o.custom_scale = false;
                }
            }
        });
    if ui.checkbox(&mut custom, "Use Custom Scale").changed() {
        edited = true;
        o.custom_scale = custom;
        if !custom && preset.is_none() {
            o.scale = Some(1.);
        }
    }
    if custom {
        let v = o.scale.get_or_insert(1.);
        edited |= ui
            .add(
                DragValue::new(v)
                    .range(0.001..=100.)
                    .speed(0.01)
                    .suffix(" ×")
                    .max_decimals(5),
            )
            .changed();
    }
    resize_scale(o, before, s);
    edited
}
fn resize_scale(o: &mut Object, before: Option<f64>, s: &ProjectState) {
    if before != o.scale
        && let Some(z) = o.scale
    {
        let center = o.center();
        let mut previous = o.clone();
        previous.scale = before;
        if let Some(old) = previous.source_scale(s) {
            if o.kind == Kind::Detail {
                o.size = o.size.map(|v| (v * z / old).clamp(1., 3000.));
            } else if o.kind.planar()
                && let Some([a, b]) = o.source_extent(s)
            {
                o.size = [0, 1].map(|i| (b[i] - a[i] + padding(o.kind)).clamp(1., 3000.));
            }
            o.at = [0, 1].map(|i| center[i] - o.size[i] / 2.);
        }
    }
}

pub(super) fn padding(k: Kind) -> f64 {
    if k == Kind::Drill { 14. } else { 6. }
}

fn view_title(ui: &mut Ui, o: &mut Object, font: pubdoc::TitleFont) {
    use pubdoc::TitleLocation;
    egui::CollapsingHeader::new("Title")
        .default_open(true)
        .show(ui, |ui| {
            let t = &mut o.title;
            let mut visible = !t.hidden;
            if ui.checkbox(&mut visible, "Show title").changed() {
                t.hidden = !visible;
            }
            let mut pattern = t.pattern(o.kind);
            if ui.text_edit_singleline(&mut pattern).changed() {
                t.template = Some(pattern);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Default").clicked() {
                    *t = Default::default();
                }
                for token in [
                    "=ViewSide",
                    "=ViewScale",
                    "=ViewType",
                    "=ViewLayerName",
                    "=ViewLabel",
                    "=ViewVariantName",
                ] {
                    if token == "=ViewLabel" && o.projection.label == 0
                        || token == "=ViewVariantName"
                            && !matches!(o.kind, Kind::Assembly | Kind::Isometric)
                    {
                        continue;
                    }
                    if token == "=ViewLayerName" && o.kind != Kind::Fabrication {
                        continue;
                    }
                    if ui.small_button(token).clicked() {
                        t.template = Some(format!("{} {token}", t.pattern(o.kind)));
                    }
                }
            });
            let options = TitleLocation::OPTIONS;
            egui::ComboBox::from_label("Location")
                .selected_text(options.iter().find(|(l, _)| *l == t.location).unwrap().1)
                .show_ui(ui, |ui| {
                    for (location, label) in options {
                        ui.selectable_value(&mut t.location, location, label);
                    }
                });
            if t.location == TitleLocation::Manual {
                pair(ui, "Offset", &mut t.offset, -3000.);
            }
            let mut inherit = t.font.is_none();
            if ui.checkbox(&mut inherit, "Use Document Font").changed() {
                t.font = (!inherit).then_some(font);
            }
            if let Some(f) = &mut t.font {
                title_font(ui, f);
            }
        });
}
/// Return whether to include the existing view and attachment controls.
fn center_mark(ui: &mut Ui, o: &mut Object) -> bool {
    use pubdoc::CenterPattern::*;
    ui.strong("Center Mark");
    let key = ui.scope_id().with("mark search");
    let mut query = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
    panel_tools::search(ui, &mut query);
    ui.data_mut(|d| d.insert_temp(key, query.clone()));
    let query = query.trim().to_lowercase();
    let show = |keywords: &str| keywords.contains(&query);
    let style =
        show("style line thickness width thin medium thick pattern solid dashed center color");
    let rotation = show("properties rotation angle");
    let attachment = show("attachment view pick feature drill pad via");
    if style {
        egui::CollapsingHeader::new("Style")
            .default_open(true)
            .open((!query.is_empty()).then_some(true))
            .show_unindented(ui, |ui| {
                let [r, g, b] = o.center_style.color;
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 22.),
                    egui::Sense::hover(),
                );
                let stroke = egui::Stroke::new(
                    (o.dimension.width * 8.).max(1.) as f32,
                    Color32::from_rgb(r, g, b),
                );
                ui.painter().rect_filled(rect, 2., Color32::from_gray(226));
                let step = rect.width() / 4.;
                for n in 0..4 {
                    for &[a, b] in o.center_style.pattern.intervals() {
                        let pair = [a, b].map(|d| {
                            rect.left_center() + Vec2::X * step * (n as f32 + 0.5 + d as f32 / 4.)
                        });
                        ui.painter().line_segment(pair, stroke);
                    }
                }
                ui.label("Line Style");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    let choices = [(0.18, "Thin"), (0.35, "Medium"), (0.5, "Thick")];
                    let w = &mut o.dimension.width;
                    let width = choices
                        .iter()
                        .find(|(v, _)| *v == *w)
                        .map_or_else(|| format!("{w} mm"), |(_, name)| name.to_string());
                    egui::ComboBox::from_id_salt("thickness")
                        .width(75.)
                        .selected_text(width)
                        .show_ui(ui, |ui| {
                            for (v, label) in choices {
                                ui.selectable_value(w, v, label)
                                    .on_hover_text(format!("{v} mm"));
                            }
                        });
                    egui::ComboBox::from_id_salt("pattern")
                        .width(75.)
                        .selected_text(format!("{:?}", o.center_style.pattern))
                        .show_ui(ui, |ui| {
                            for v in [Solid, Dashed, Center] {
                                ui.selectable_value(
                                    &mut o.center_style.pattern,
                                    v,
                                    format!("{v:?}"),
                                );
                            }
                        });
                    ui.color_edit_button_srgb(&mut o.center_style.color)
                        .on_hover_text("Line color");
                });
            });
    }
    if rotation {
        egui::CollapsingHeader::new("Properties")
            .default_open(true)
            .open((!query.is_empty()).then_some(true))
            .show_unindented(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Rotation");
                    ui.add(
                        DragValue::new(&mut o.center_style.rotation)
                            .speed(0.5)
                            .suffix("°")
                            .range(-360.0..=360.0),
                    )
                    .on_hover_text("Counterclockwise on paper");
                });
            });
    }
    if attachment {
        ui.strong("Attachment");
    }
    if !style && !rotation && !attachment {
        ui.weak("No matching properties");
    }
    attachment
}

fn properties(
    ui: &mut Ui,
    sh: &mut DrawingSheet,
    i: usize,
    features: &[Feature],
    pick: &mut Option<(eda_model::Id, usize)>,
    document_font: pubdoc::TitleFont,
    s: &ProjectState,
) {
    let views: Vec<_> = sh
        .items
        .iter()
        .enumerate()
        .filter(|(_, v)| v.kind.planar())
        .map(|(n, v)| {
            (
                v.clone(),
                format!("{}  {:?} · {}", n + 1, v.kind, &v.id.to_string()[..8]),
            )
        })
        .collect();
    let datums: Vec<_> = sh
        .items
        .iter()
        .filter(|t| t.kind == Kind::Datum)
        .map(|t| (t.text.clone(), t.id))
        .collect();
    if sh.items[i].kind != Kind::Center {
        let mut at = sh.items[i].at;
        pair(ui, "Position", &mut at, -3000.);
        sh.move_item(i, at);
    }
    if sh.items[i].kind.measurement() {
        match pubdoc::measure(sh, &sh.items[i], features) {
            Ok(m) => {
                ui.strong(m.value);
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        }
    }
    let o = &mut sh.items[i];
    if o.kind.measurement() {
        dimension_style(ui, o);
    }
    if matches!(
        o.kind,
        Kind::SurfaceFinish | Kind::Datum | Kind::FeatureControl
    ) && views.iter().any(|(v, _)| {
        Some(v.id) == o.view
            && features
                .iter()
                .any(|f| Some(&f.key) == o.anchors.first() && f.edge(v).is_some())
    }) {
        let mut pos = o.control.edge_fraction.unwrap_or(0.5) * 100.;
        if ui
            .add(
                DragValue::new(&mut pos)
                    .range(0.0..=100.)
                    .prefix("Along edge ")
                    .suffix("%"),
            )
            .changed()
        {
            o.control.edge_fraction = Some(pos / 100.);
        }
    }
    if o.kind.targets() > 0 {
        egui::ComboBox::from_label("View")
            .selected_text(
                views
                    .iter()
                    .find(|v| Some(v.0.id) == o.view)
                    .map_or("Choose view", |v| &v.1),
            )
            .show_ui(ui, |ui| {
                for (v, name) in &views {
                    ui.selectable_value(&mut o.view, Some(v.id), name);
                }
            });
        let view = views.iter().find(|(v, _)| Some(v.id) == o.view);
        let features: Vec<_> = features
            .iter()
            .filter(|f| view.is_some_and(|(v, _)| f.target(v, o.kind).is_some()))
            .collect();
        if o.anchors.len() < o.kind.targets() && !(o.kind == Kind::Angular && o.anchors.len() == 2)
        {
            o.anchors.resize(o.kind.targets(), String::new());
        }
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
            let name = |f: &Feature| {
                view.map_or_else(String::new, |(v, label)| {
                    format!("{} · View {label}", f.description(v))
                })
            };
            ui.small(format!("{} · {:.16}", n + 1, key))
                .on_hover_text(key.as_str());
            egui::ComboBox::from_id_salt(("target", n))
                .width(ui.available_width())
                .truncate()
                .selected_text(
                    features
                        .iter()
                        .copied()
                        .find(|f| f.key == *key)
                        .map_or_else(|| "Missing feature".into(), name),
                )
                .show_ui(ui, |ui| {
                    for f in features.iter().filter(|f| f.reference_choice(o.kind)) {
                        if ui.selectable_value(key, f.key.clone(), name(f)).clicked() {
                            o.references.remove(key);
                        }
                    }
                });
        }
    } else {
        if o.projection.circle {
            ui.label("Diameter");
            ui.add(DragValue::new(&mut o.size[0]).range(1.0..=3000.).speed(0.1));
            o.size[1] = o.size[0];
        } else {
            pair(ui, "Size", &mut o.size, 1.);
        }

        if o.kind == Kind::Fabrication {
            use pubdoc::Film;
            egui::ComboBox::from_label("Layer")
                .selected_text(o.film.label(s))
                .show_ui(ui, |ui| {
                    for f in [Film::Face, Film::All]
                        .into_iter()
                        .chain(Film::choices(s, [true; 4]))
                    {
                        ui.selectable_value(&mut o.film, f, f.label(s));
                    }
                });
            ui.label(o.film_name(s));
            ui.horizontal(|ui| {
                ui.label("View Side");
                ui.selectable_value(&mut o.bottom, false, "Top");
                ui.selectable_value(&mut o.bottom, true, "Bottom");
            });
        } else if o.kind == Kind::Isometric {
            ui.horizontal_wrapped(|ui| {
                ui.label("Face side");
                for (upright, bottom, label) in [
                    (true, false, "Top"),
                    (false, false, "Front"),
                    (false, true, "Bottom"),
                ] {
                    if ui
                        .selectable_label(o.upright == upright && o.bottom == bottom, label)
                        .clicked()
                    {
                        o.upright = upright;
                        o.bottom = bottom;
                    }
                }
            });
            let variant = o.iso_variant.map_or("Document", |id| {
                if id.is_nil() {
                    "Base design"
                } else {
                    s.manifest
                        .variants
                        .get(&id)
                        .map_or("Missing variant", |v| v.name.as_str())
                }
            });
            egui::ComboBox::from_label("Variation")
                .selected_text(variant)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut o.iso_variant, None, "Document");
                    ui.selectable_value(
                        &mut o.iso_variant,
                        Some(eda_model::Id::nil()),
                        "Base design",
                    );
                    for (id, v) in &s.manifest.variants {
                        ui.selectable_value(&mut o.iso_variant, Some(*id), &v.name);
                    }
                });
        } else if o.kind.planar() && o.view.is_none() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut o.bottom, "Bottom view");
            });
        }
        if matches!(o.kind, Kind::Detail | Kind::Section) {
            egui::ComboBox::from_label("Source view")
                .selected_text(
                    views
                        .iter()
                        .find(|v| Some(v.0.id) == o.view)
                        .map_or("Select source", |v| &v.1),
                )
                .show_ui(ui, |ui| {
                    for (v, name) in &views {
                        if o.accepts_parent(v.kind) {
                            ui.selectable_value(&mut o.view, Some(v.id), name);
                        }
                    }
                });
            if o.kind == Kind::Section {
                ui.checkbox(&mut o.projection.vertical, "Vertical cut");
                ui.checkbox(&mut o.projection.reverse, "Flip View Direction");
            }
            pair(ui, "Focus", &mut o.focus, -3000.);
        }
        if o.kind.has_title() {
            view_title(ui, o, document_font);
        }
        if o.kind.table() {
            ui.horizontal(|ui| {
                ui.label("Table ID");
                ui.add(DragValue::new(&mut o.table_id));
            });
            ui.checkbox(&mut o.subset,"Intentional subset").on_hover_text("Label a partial table in the output. Otherwise use the same table ID on every continuation.");
            ui.horizontal(|ui| {
                ui.label("Skip");
                ui.add(DragValue::new(&mut o.start).range(0..=1000000));
                ui.label("Rows (0 all)");
                ui.add(DragValue::new(&mut o.rows).range(0..=10000));
            });
        }
    }
    if o.kind == Kind::FeatureControl {
        use pubdoc::Characteristic::*;
        let c = &mut o.control;
        egui::ComboBox::from_label("Control")
            .selected_text(format!("{:?}", c.characteristic))
            .show_ui(ui, |ui| {
                for k in [
                    Position,
                    Flatness,
                    Straightness,
                    Circularity,
                    Parallelism,
                    Perpendicularity,
                ] {
                    ui.selectable_value(&mut c.characteristic, k, format!("{k:?}"));
                }
            });
        ui.checkbox(&mut c.diameter, "Diameter zone");
        ui.label("Tolerance (mm)");
        ui.text_edit_singleline(&mut c.tolerance);
        ui.label("Datums in order (e.g. A B C)");
        if ui.text_edit_singleline(&mut c.references).changed()
            || ui.button("Reattach datums by letter").clicked()
        {
            c.datums = c
                .references
                .split_whitespace()
                .map(|k| {
                    let mut hits = datums.iter().filter(|(name, _)| name == k);
                    match (hits.next(), hits.next()) {
                        (Some((_, id)), None) => *id,
                        _ => eda_model::Id::nil(),
                    }
                })
                .collect();
        }
        return;
    }
    if matches!(o.kind, Kind::Datum | Kind::SurfaceFinish) {
        ui.label(if o.kind == Kind::Datum {
            "Datum letters"
        } else {
            "Surface finish (e.g. Ra 1.6)"
        });
        ui.text_edit_singleline(&mut o.text);
        return;
    }
    if o.kind == Kind::Note {
        ui.collapsing("Note font", |ui| {
            let mut f = o.title.font.unwrap_or(pubdoc::TitleFont {
                mm: 3.,
                ..Default::default()
            });
            let old = f;
            title_font(ui, &mut f);
            if f != old {
                o.title.font = Some(f);
            }
        });
    }
    if o.kind.measurement()
        || matches!(
            o.kind,
            Kind::Leader | Kind::Note | Kind::Revisions | Kind::Custom
        )
    {
        ui.label(
            if matches!(
                o.kind,
                Kind::Leader | Kind::Note | Kind::Revisions | Kind::Custom
            ) {
                "Text"
            } else {
                "Suffix"
            },
        );
        ui.text_edit_multiline(&mut o.text);
    }
}
pub(super) fn template_save(d: &Drawing) -> Result<String> {
    let Some(path) = rfd::FileDialog::new()
        .set_file_name("Drawing.cfdtemplate")
        .save_file()
    else {
        return Ok("Canceled".into());
    };

    write_template(&path, d)?;
    if let Err(e) = Drawing::read_template(&d.template()?) {
        return Ok(format!(
            "Saved layout. Before reuse, revise the drawing and save a new template. {e}"
        ));
    }
    Ok("Saved layout including notes, manual tables and leaders. Cleared title metadata, revisions and field values.".into())
}

// The platform chooser may confirm a different extension. Publish only
// to a new final path, just as for PDF export.
pub(super) fn write_template(path: &std::path::Path, d: &Drawing) -> Result<()> {
    write_new(
        &eda_format::native::DRAWING_TEMPLATE.normalize(path),
        &d.template()?,
    )
}
pub(super) fn write_new(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut tmp =
        tempfile::NamedTempFile::new_in(path.parent().unwrap_or(std::path::Path::new(".")))?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path).map_err(|e| {
        anyhow::anyhow!(
            "Cannot save {}. Choose a new template name. {}",
            path.display(),
            e.error
        )
    })?;
    Ok(())
}

fn precision(text: &str) -> Option<f64> {
    text.trim()
        .parse::<u8>()
        .ok()
        .filter(|v| *v <= 5)
        .map(f64::from)
}
fn magnitude(text: &str) -> Option<f64> {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| (0.0..=10000.).contains(v))
}
fn dimension_style(ui: &mut Ui, o: &mut Object) {
    use pubdoc::Tolerance;
    let angular = o.kind == Kind::Angular;
    let s = &mut o.dimension;
    ui.collapsing("Dimension style", |ui| {
        ui.small("Precision 0–5 · Tolerances 0–10000 · Invalid entries keep the previous value");
        ui.horizontal(|ui| {
            ui.label("Prefix");
            ui.text_edit_singleline(&mut s.prefix);
        });
        if !angular {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut s.inches, false, "mm");
                ui.selectable_value(&mut s.inches, true, "in");
                ui.checkbox(&mut s.show_units, "Show units");
            });
            ui.checkbox(&mut s.dual, "Dual units");
            if s.dual {
                for (label, n, base) in [
                    (
                        "Secondary precision",
                        &mut s.secondary_precision,
                        s.precision.unwrap_or(3),
                    ),
                    (
                        "Secondary tolerance",
                        &mut s.secondary_tolerance_precision,
                        s.tolerance_precision,
                    ),
                ] {
                    ui.horizontal(|ui| {
                        let mut custom = n.is_some();
                        if ui.checkbox(&mut custom, label).changed() {
                            *n = custom.then_some(base);
                        }
                        if let Some(v) = n {
                            ui.add(
                                DragValue::new(v)
                                    .range(0..=5)
                                    .update_while_editing(false)
                                    .custom_parser(precision),
                            );
                        }
                    });
                }
            }
            if matches!(o.kind, Kind::Horizontal | Kind::Vertical | Kind::Aligned) {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut s.arrows, false, "Ticks");
                    ui.selectable_value(&mut s.arrows, true, "Open arrows");
                });
                if s.arrows {
                    ui.checkbox(&mut s.outside, "Outside")
                        .on_hover_text("Short spans always use outside arrows");
                }
            }
        }
        ui.horizontal(|ui| {
            ui.label("Value precision");
            let mut value = s.precision.unwrap_or(if angular { 2 } else { 3 });
            if ui
                .add(
                    DragValue::new(&mut value)
                        .range(0..=5)
                        .update_while_editing(false)
                        .custom_parser(precision),
                )
                .changed()
            {
                s.precision = Some(value);
            }
        });
        egui::ComboBox::from_label("Tolerance")
            .selected_text(format!("{:?}", s.tolerance))
            .show_ui(ui, |ui| {
                for t in [
                    Tolerance::None,
                    Tolerance::Symmetric,
                    Tolerance::Bilateral,
                    Tolerance::Limits,
                ] {
                    ui.selectable_value(&mut s.tolerance, t, format!("{t:?}"));
                }
            });
        if s.tolerance != Tolerance::None {
            ui.horizontal(|ui| {
                ui.label("Tolerance precision");
                ui.add(
                    DragValue::new(&mut s.tolerance_precision)
                        .range(0..=5)
                        .update_while_editing(false)
                        .custom_parser(precision),
                );
            });
            let unit = if angular { "°" } else { " mm" };
            ui.horizontal(|ui| {
                ui.label("+");
                ui.add(
                    DragValue::new(&mut s.plus)
                        .speed(0.01)
                        .range(0.0..=10000.)
                        .update_while_editing(false)
                        .custom_parser(magnitude)
                        .suffix(unit),
                );
                if s.tolerance != Tolerance::Symmetric {
                    ui.label("−");
                    ui.add(
                        DragValue::new(&mut s.minus)
                            .speed(0.01)
                            .range(0.0..=10000.)
                            .update_while_editing(false)
                            .custom_parser(magnitude)
                            .suffix(unit),
                    );
                }
            });
        }
        for (label, v, min, max) in [
            ("Text height", &mut s.height, 0.5, 30.),
            ("Line width", &mut s.width, 0.01, 5.),
        ] {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(DragValue::new(v).range(min..=max).speed(0.01).suffix(" mm"));
            });
        }
        if matches!(o.kind, Kind::Horizontal | Kind::Vertical | Kind::Aligned) {
            for (label, v) in [
                ("Extension gap", &mut s.gap),
                ("Extension offset", &mut s.overrun),
            ] {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.add(
                        DragValue::new(v)
                            .range(0.0..=100.)
                            .speed(0.05)
                            .suffix(" mm"),
                    );
                });
            }
        }
        if ui.button("Reset dimension style").clicked() {
            *s = Default::default();
        }
    });
}

#[derive(Default, PartialEq)]
pub(super) enum FormatMode {
    #[default]
    Template,
    Standard,
    Custom,
}

pub(super) const ANSI_B: pubdoc::SheetFormat = pubdoc::SheetFormat {
    size: [431.8, 279.4],
    border: true,
    heading: true,
    title_block: true,
};

/// A failed file operation belongs to its sheet, not the pending design edit.
/// Leave it visible on idle frames and clear it even on a no-op retry.
#[derive(Default)]
pub(super) struct FormatFeedback(Option<(Id, String)>);

impl FormatFeedback {
    fn update(&mut self, sheet: Id, result: Result<bool>) -> Option<&str> {
        match result {
            Err(error) => self.0 = Some((sheet, error.to_string())),
            Ok(true) => self.0 = None,
            Ok(false) => {}
        }
        self.0
            .as_ref()
            .filter(|(id, _)| *id == sheet)
            .map(|(_, error)| error.as_str())
    }
}

fn sheet_format(
    ui: &mut Ui,
    d: &mut Drawing,
    index: usize,
    path: &mut String,
    mode: &mut FormatMode,
    feedback: &mut FormatFeedback,
) {
    let result = edit_format(ui, d, index, path, mode);
    if let Some(error) = feedback.update(d.sheets[index].id, result) {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
}

fn edit_format(
    ui: &mut Ui,
    d: &mut Drawing,
    index: usize,
    path: &mut String,
    mode: &mut FormatMode,
) -> Result<bool> {
    let mut completed = false;
    let sh = &mut d.sheets[index];
    ui.text_edit_singleline(&mut sh.name);
    let mut f = sh.format();
    ui.strong("Formatting and Size");
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(mode, FormatMode::Template, "Template");
        ui.selectable_value(mode, FormatMode::Standard, "Standard");
        ui.selectable_value(mode, FormatMode::Custom, "Custom");
    });
    match mode {
        FormatMode::Template => {
            egui::ComboBox::from_id_salt("sheet format")
                .selected_text(if f == ANSI_B {
                    "ANSI B Landscape"
                } else {
                    "Choose template…"
                })
                .show_ui(ui, |ui| {
                    ui.strong("Local");
                    ui.selectable_value(&mut f, ANSI_B, "ANSI B Landscape");
                });
            ui.small("Applies local formatting once. No template link.");
            ui.label(format!("{} × {} mm", f.size[0], f.size[1]));
        }
        FormatMode::Standard => paper(ui, &mut f.size),
        FormatMode::Custom => pair(ui, "Paper", &mut f.size, 110.),
    }
    ui.checkbox(&mut f.border, "Border");
    ui.checkbox(&mut f.heading, "Sheet heading");
    ui.checkbox(&mut f.title_block, "Title block");
    ui.add(egui::TextEdit::singleline(path).hint_text("Template path (blank to browse)"));
    if ui.button("Load Sheet Template…").clicked()
        && let Some(p) = if path.trim().is_empty() {
            rfd::FileDialog::new()
                .add_filter("Sheet template", &eda_format::native::SHEET_TEMPLATE.0)
                .pick_file()
        } else {
            Some(eda_format::native::SHEET_TEMPLATE.normalize(std::path::Path::new(path.trim())))
        }
    {
        f = serde_json::from_slice(&std::fs::read(p)?)?;
        completed = true;
    }
    completed |= f != sh.format();
    sh.apply_format(&f)?;
    if ui.button("Save Sheet Template…").clicked()
        && let Some(p) = if path.trim().is_empty() {
            rfd::FileDialog::new()
                .set_file_name("Sheet.cfstemplate")
                .save_file()
        } else {
            Some(std::path::PathBuf::from(path.trim()))
        }
    {
        write_new(
            &eda_format::native::SHEET_TEMPLATE.normalize(&p),
            &serde_json::to_vec_pretty(&f)?,
        )?;
        completed = true;
    }
    if ui.button("Apply format to all sheets").clicked() {
        completed = true;
        for page in &mut d.sheets {
            page.apply_format(&f)?;
        }
    }
    Ok(completed)
}
#[test]
fn sheet_error_persists_until_retry_even_when_the_format_is_unchanged() {
    let mut feedback = FormatFeedback::default();
    let page = Id::new_v4();
    assert_eq!(
        feedback.update(page, Err(anyhow::anyhow!("missing file"))),
        Some("missing file")
    );
    assert_eq!(feedback.update(Id::new_v4(), Ok(false)), None);
    assert_eq!(feedback.update(page, Ok(false)), Some("missing file"));
    assert_eq!(feedback.update(page, Ok(true)), None);
    assert_eq!(feedback.update(page, Ok(false)), None);
}

impl Editor {
    pub(super) fn drawing_print_controls(&mut self, ui: &mut Ui) {
        let p = &mut self.book.drawing_output;
        if self.job {
            ui.checkbox(&mut self.book.drawing_pdf, "Include PDF in Output Job");
            ui.strong("Source documents");
            if ui.radio(p.selected.is_empty(), "All drawings").clicked() {
                p.selected.clear();
            }
            for (i, d) in self.book.documents.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut checked = p.includes(d.id);
                    if ui
                        .add_enabled(
                            !checked
                                || p.selected.len() > 1
                                || p.selected.is_empty() && self.book.documents.len() > 1,
                            egui::Checkbox::without_text(&mut checked),
                        )
                        .changed()
                    {
                        if p.selected.is_empty() {
                            p.selected = self.book.documents.iter().map(|v| v.id).collect();
                        }
                        if checked {
                            p.selected.push(d.id);
                        } else {
                            p.selected.retain(|id| *id != d.id);
                        }
                    }
                    if ui
                        .selectable_value(&mut self.doc, i, format!("{}  {}", i + 1, d.title))
                        .changed()
                    {
                        self.index = 0;
                    }
                });
            }
            ui.checkbox(&mut p.separate, "Separate PDF per drawing");
            ui.label("Filename suffix");
            ui.text_edit_singleline(&mut p.name);
        }
        ui.checkbox(&mut self.preview_grid, "Show Grid (10 mm)");
        ui.checkbox(&mut self.preview_region, "Show Print Region");
        ui.strong("Page Setup");
        let mut actual = p.paper.is_none();
        if ui.checkbox(&mut actual, "Use drawing sheet size").changed() {
            p.paper = (!actual).then_some([297., 210.]);
        }
        if let Some(v) = &mut p.paper {
            paper(ui, v);
        }
        ui.add(
            DragValue::new(&mut p.margin)
                .range(0.0..=500.)
                .speed(0.2)
                .prefix("Margin ")
                .suffix(" mm"),
        );
        scale(ui, &mut p.scale);
        if ui.button("Restore actual sheet size").clicked() {
            p.scale = None;
            p.margin = 0.;
            p.paper = None;
        }
    }
}

#[test]
fn dimension_style_rejects_out_of_range_input_instead_of_clamping() {
    for text in ["-1", "6", "1.5", "nan"] {
        assert!(precision(text).is_none());
    }
    for text in ["-0.01", "10000.01", "inf", "nan"] {
        assert!(magnitude(text).is_none());
    }
    assert_eq!(precision("5"), Some(5.));
    assert_eq!(magnitude("0.127"), Some(0.127));
}

#[test]
fn opening_properties_preserves_a_high_reflow_id() {
    let s = eda_engine::fixture::power_io();
    let mut d = Drawing::new(&s, "Tall IDs");
    let mut table = Object::new(Kind::Stack, [12., 20.]);
    table.table_id = 9999;
    d.sheets[0].items.push(table);
    d.sheets[0]
        .items
        .push(Object::new(Kind::Stack, [140., 20.]));
    d.reflow(&s, 0, 1).unwrap();
    assert_eq!(d.sheets[0].items[1].table_id, 10000);
    let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
        properties(ui, &mut d.sheets[0], 1, &[], &mut None, d.title_font, &s);
    });
    output.textures_delta.clear();
    assert_eq!(d.sheets[0].items[1].table_id, 10000);
}

#[test]
fn selected_center_mark_properties_expose_style_and_rotation_without_editing() {
    let mut mark = Object::new(Kind::Center, [8., 8.]);
    let old = mark.clone();
    let mut frame = egui::Context::default().run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(214., 340.))),
            ..Default::default()
        },
        |ui| {
            assert!(center_mark(ui, &mut mark));
        },
    );
    frame.textures_delta.clear();
    let labels = frame
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>();
    for name in [
        "Center Mark",
        "Line Style",
        "Thin",
        "Solid",
        "Rotation",
        "Attachment",
    ] {
        assert!(labels.contains(&name), "{labels:?}");
    }
    assert_eq!(mark, old);
}

#[test]
fn revision_assembly_side_precedes_title_in_compact_panel() {
    let s = eda_engine::fixture::power_io();
    let mut d = Drawing::new(&s, "Assembly");
    d.sheets[0]
        .items
        .push(Object::new(Kind::Assembly, [10., 20.]));
    let mut frame = egui::Context::default().run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(258., 320.))),
            ..Default::default()
        },
        |ui| {
            ui.set_max_height(f32::INFINITY);
            properties(ui, &mut d.sheets[0], 0, &[], &mut None, d.title_font, &s);
        },
    );
    frame.textures_delta.clear();
    let bounds = |label: &str| {
        frame
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.text() == label
                {
                    Some(Rect::from_min_size(text.pos, text.galley.size()))
                } else {
                    None
                }
            })
            .unwrap()
    };
    assert!(bounds("Size").bottom() <= bounds("Bottom view").top());
    assert!(bounds("Bottom view").bottom() <= bounds("Title").top());
}

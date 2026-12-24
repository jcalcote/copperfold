use super::*;
use sim::{
    expressions::{Output, token},
    measurements::{Kind, Measurement},
};
use studies::entry;

pub(super) struct Editor {
    study: Analysis,
    row: usize,
    new: bool,
    pub(super) draft: Output,
    measurements: bool,
    x: bool,
    category: usize,
}
struct Drag(Analysis, usize);
fn new_plot(rows: &[Output]) -> u16 {
    rows.iter()
        .map(|o| o.plot)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .min(64)
}
fn available(s: &Setup, a: Analysis) -> Vec<(usize, String)> {
    let mut s = s.clone();
    s.analysis = a;
    let mut options = vec![];
    for n in &s.probes {
        if !s.disabled_probes.contains(&format!("{n} [V]")) {
            options.push((1, format!("v({n})")));
        }
    }
    for pair in &s.differential {
        let label = sim::difference_label(pair);
        if !s.disabled_probes.contains(&label) {
            options.push((2, token(&label)));
        }
    }
    for p in &s.currents {
        if s.measures_current(p) {
            options.push((3, token(&p.label())));
        }
        if s.measures_power(p) && a != Analysis::Ac {
            options.push((4, token(&p.power_label())));
        }
    }
    for (i, src) in s.sources.iter().enumerate() {
        if src.enabled && !src.current {
            options.push((3, format!("I(V{})", i + 1)));
        }
    }
    options
}
impl Dashboard {
    pub(super) fn outputs_ui(&mut self, ui: &mut egui::Ui, a: Analysis) {
        ui.strong("Output Expressions");
        let options = available(&self.setup, a);
        ui.weak(format!(
            "Available · {}",
            options
                .iter()
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>()
                .join("   ")
        ));
        let mut rows = self.setup.outputs.remove(&a).unwrap_or_default();
        let selected = self.studies.selection.entry(a).or_default();
        *selected = (*selected).min(rows.len().saturating_sub(1));
        let mut remove = None;
        let mut duplicate = None;
        let mut reorder = None;
        let mut edit = None;
        let len = rows.len();
        for (i, o) in rows.iter_mut().enumerate() {
            let row = ui.push_id(("out", i), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let (_, r) =
                        ui.allocate_exact_size(egui::vec2(25., 22.), Sense::click_and_drag());
                    r.dnd_set_drag_payload(Drag(a, i));
                    if r.clicked() {
                        *selected = i;
                    }
                    let c = if *selected == i {
                        ui.visuals().selection.bg_fill
                    } else {
                        ui.visuals().faint_bg_color
                    };
                    ui.painter().rect_filled(r.rect, 2., c);
                    ui.painter().text(
                        r.rect.center(),
                        egui::Align2::CENTER_CENTER,
                        (i + 1).to_string(),
                        egui::FontId::proportional(12.),
                        ui.visuals().text_color(),
                    );
                    if ui.checkbox(&mut o.enabled, "").changed() {
                        *selected = i;
                    }
                    let field = entry(ui, "", &mut o.y, 114.);
                    if field.has_focus() {
                        *selected = i;
                    }
                    if ui
                        .button("…")
                        .on_hover_text("Edit Output Expression")
                        .clicked()
                    {
                        edit = Some((i, false));
                    }
                    ui.color_edit_button_srgb(&mut o.color);
                    if i > 0 && ui.small_button("Up").clicked() {
                        reorder = Some((i, i - 1));
                    }
                    if i + 1 < len && ui.small_button("Down").clicked() {
                        reorder = Some((i, i + 1));
                    }
                    if ui.small_button("Duplicate").clicked() {
                        duplicate = Some(i);
                    }
                    if ui
                        .small_button("×")
                        .on_hover_text("Remove expression")
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .selectable_label(
                            *selected == i,
                            format!("{} · Plot {} / Y{}", o.title(), o.plot, o.axis),
                        )
                        .clicked()
                    {
                        *selected = i;
                    }
                    if ui.link("Measurements").clicked() {
                        edit = Some((i, true));
                    }
                    for m in &o.measurements {
                        if m.enabled {
                            ui.label(&m.name);
                        } else {
                            ui.weak(format!("{} (off)", m.name));
                        }
                    }
                });
                let (blank, r) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.), Sense::drag());
                r.dnd_set_drag_payload(Drag(a, i));
                if r.hovered() {
                    ui.painter().hline(
                        blank.x_range(),
                        blank.center().y,
                        Stroke::new(1., ui.visuals().hyperlink_color),
                    );
                }
            });
            if let Some(d) = row.response.dnd_release_payload::<Drag>()
                && d.0 == a
                && d.1 < len
            {
                reorder = Some((d.1, i));
            }
        }
        if let Some(i) = remove {
            rows.remove(i);
        }
        if let Some(i) = duplicate {
            let mut copy = rows[i].clone();
            copy.name = format!("{} copy", copy.title());
            rows.insert(i + 1, copy);
            *selected = i + 1;
        }
        if let Some((i, j)) = reorder {
            let o = rows.remove(i);
            rows.insert(j, o);
            *selected = j;
        }
        let index = (*selected + 1).min(rows.len());
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("+ Add").clicked() {
                rows.insert(
                    index,
                    Output {
                        plot: new_plot(&rows),
                        ..Default::default()
                    },
                );
                *selected = index;
            }
            if ui.small_button("Add Output Expression…").clicked() {
                self.studies.editor = Some(Editor {
                    study: a,
                    row: index,
                    new: true,
                    draft: Output {
                        plot: new_plot(&rows),
                        ..Default::default()
                    },
                    measurements: false,
                    x: false,
                    category: 0,
                });
            }
        });
        if !rows.is_empty() {
            self.setup.outputs.insert(a, rows);
        }
        if let Some((i, m)) = edit {
            self.edit_output(a, i, m);
        }
    }
    pub(super) fn edit_output(&mut self, a: Analysis, i: usize, measurements: bool) {
        let Some(draft) = self
            .setup
            .outputs
            .get(&a)
            .and_then(|rows| rows.get(i))
            .cloned()
        else {
            return;
        };
        self.studies.selection.insert(a, i);
        self.studies.editor = Some(Editor {
            study: a,
            row: i,
            new: false,
            draft,
            measurements,
            x: false,
            category: 0,
        });
    }
    pub(super) fn add_measurement(&mut self, a: Analysis, label: &str) {
        let rows = self.setup.outputs.get(&a).map_or(&[][..], |r| r.as_slice());
        let phase = a == Analysis::Ac && self.phase;
        let raw = token(label);
        let y = if phase { format!("phase({raw})") } else { raw };
        let title = if phase {
            format!(
                "Phase {raw_label} [°]",
                raw_label = label.rsplit_once(" [").map_or(label, |(n, _)| n)
            )
        } else {
            label.into()
        };
        if let Some(i) = rows
            .iter()
            .position(|r| r.enabled && r.y == y && r.x.is_empty() && r.units.is_empty())
        {
            self.edit_output(a, i, true);
            if let Some(editor) = &mut self.studies.editor {
                editor.append();
            }
            return;
        }
        let mut name = title.clone();
        let mut n = 1;
        while rows.iter().any(|r| r.title() == name) {
            n += 1;
            name = format!("{title} {n}");
        }
        let draft = Output {
            name,
            y,
            plot: new_plot(rows),
            measurements: vec![Measurement::default()],
            ..Default::default()
        };
        self.studies.editor = Some(Editor {
            study: a,
            row: rows.len(),
            new: true,
            draft,
            measurements: true,
            x: false,
            category: 0,
        });
    }
    pub(super) fn expression_dialog(&mut self, owner: &egui::Ui) {
        let ctx = owner.ctx();
        let Some(mut edit) = self.studies.editor.take() else {
            return;
        };
        let rows = self
            .setup
            .outputs
            .get(&edit.study)
            .map_or(&[][..], |r| r.as_slice());
        let mut save = false;
        let mut close = false;
        let response = crate::desktop::surface::dialog(ctx, "output expression").show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 50.).clamp(240., 465.));
            ui.heading(if edit.new {
                "Add Output Expression"
            } else {
                "Edit Waveform"
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut edit.measurements, false, "Expression");
                ui.selectable_value(&mut edit.measurements, true, "Measurements");
            });
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 195.).max(120.))
                .show(ui, |ui| {
                    if edit.measurements {
                        rules(ui, &mut edit.draft, rows);
                    } else {
                        edit.form(ui, &self.setup, rows);
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                save = ui.button(if edit.new { "Create" } else { "OK" }).clicked();
                close = ui.button("Cancel").clicked();
            });
        });
        panel_groups::own_dialog(owner, &response.response);
        if save {
            let rows = self.setup.outputs.entry(edit.study).or_default();
            if edit.new {
                rows.insert(edit.row.min(rows.len()), edit.draft);
            } else if let Some(row) = rows.get_mut(edit.row) {
                *row = edit.draft;
            }
            self.studies.selection.insert(edit.study, edit.row);
        } else if !close && !response.should_close() {
            self.studies.editor = Some(edit);
        }
    }
}
impl Editor {
    pub(super) fn captured(a: Analysis, row: usize, draft: Output) -> Self {
        Self {
            study: a,
            row,
            new: false,
            draft,
            measurements: false,
            x: false,
            category: 0,
        }
    }
    pub(super) fn captured_form(&mut self, ui: &mut egui::Ui, s: &Setup, rows: &[Output]) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.measurements, false, "Expression");
            ui.selectable_value(&mut self.measurements, true, "Measurements");
        });
        if self.measurements {
            rules(ui, &mut self.draft, rows)
        } else {
            self.form(ui, s, rows)
        }
    }
    fn form(&mut self, ui: &mut egui::Ui, s: &Setup, rows: &[Output]) {
        ui.strong("Wave Setup");
        let mut append = None;
        let mut function = None;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            let categories = ["All", "Node Voltages", "Differences", "Currents", "Power"];
            ui.label("Waveforms");
            egui::ComboBox::from_id_salt("filters")
                .selected_text(categories[self.category])
                .show_ui(ui, |ui| {
                    for (i, name) in categories.into_iter().enumerate() {
                        ui.selectable_value(&mut self.category, i, name);
                    }
                });
            egui::ScrollArea::vertical()
                .id_salt("wave list")
                .max_height(128.)
                .show(ui, |ui| {
                    for (category, item) in available(s, self.study) {
                        if (self.category == 0 || category == self.category)
                            && ui.selectable_label(false, &item).clicked()
                        {
                            append = Some(item);
                        }
                    }
                });
            let ui = &mut cols[1];
            ui.label("Functions");
            ui.horizontal_wrapped(|ui| {
                for token in ["+", "-", "*", "/", "(", ")", "pi", "e", "x"] {
                    if ui.small_button(token).clicked() {
                        append = Some(token.into());
                    }
                }
                for f in ["abs", "real", "imag", "mag"] {
                    if ui.small_button(f).clicked() {
                        function = Some(f);
                    }
                }
            });
            ui.strong("Complex Functions");
            for (name, f) in [("Magnitude (dB)", "db"), ("Phase (Deg)", "phase")] {
                if ui.button(name).clicked() {
                    function = Some(f);
                }
            }
        });
        let out = &mut self.draft;
        let target = if self.x { &mut out.x } else { &mut out.y };
        if let Some(t) = append {
            target.push_str(&t);
        }
        if let Some(f) = function {
            *target = if target.is_empty() {
                format!("{f}(")
            } else {
                format!("{f}({target})")
            };
        }
        for (is_x, label, field) in [
            (true, "Expression X", &mut out.x),
            (false, "Expression Y", &mut out.y),
        ] {
            if ui.selectable_label(self.x == is_x, label).clicked() {
                self.x = is_x;
            }
            if ui
                .add(egui::TextEdit::singleline(field).desired_width(ui.available_width()))
                .has_focus()
            {
                self.x = is_x;
            }
        }
        ui.weak("X blank uses acquisition axis · pick waves from enabled probes");
        ui.horizontal_wrapped(|ui| {
            entry(ui, "Name", &mut out.name, 160.);
            entry(ui, "Units", &mut out.units, 65.);
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Plot Number");
            ui.add(egui::DragValue::new(&mut out.plot).range(1..=64));
            if ui.small_button("New Plot").clicked() {
                out.plot = new_plot(rows);
                out.axis = 1;
            }
            ui.label("Axis Number");
            ui.add(egui::DragValue::new(&mut out.axis).range(1..=64));
            if ui.small_button("New Axis").clicked() {
                out.axis = rows
                    .iter()
                    .filter(|r| r.plot == out.plot)
                    .map(|r| r.axis)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1)
                    .min(64);
            }
            ui.label("Color");
            ui.color_edit_button_srgb(&mut out.color);
        });
    }
}
fn rules(ui: &mut egui::Ui, out: &mut Output, rows: &[Output]) {
    ui.strong(format!("Waveform · {}", out.title()));
    ui.weak("Blank bounds use actual endpoints · From and To in acquisition order · first matching crossing");
    let mut remove = None;
    for (i, m) in out.measurements.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut m.enabled, "");
                    entry(ui, "Name", &mut m.name, 110.);
                    egui::ComboBox::from_id_salt("kind")
                        .selected_text(m.kind.title())
                        .show_ui(ui, |ui| {
                            for k in Kind::ALL {
                                ui.selectable_value(&mut m.kind, k, k.title());
                            }
                        });
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    entry(ui, "From", &mut m.from, 80.);
                    entry(ui, "To", &mut m.to, 80.);
                });
                ui.horizontal_wrapped(|ui| match m.kind {
                    Kind::Rise | Kind::Fall => {
                        entry(ui, "Low", &mut m.level, 80.);
                        entry(ui, "High", &mut m.end_level, 80.);
                    }
                    Kind::Crossing | Kind::Delay => {
                        entry(ui, "Level", &mut m.level, 80.);
                        ui.checkbox(&mut m.falling, "Falling");
                        if m.kind == Kind::Delay {
                            ui.label("To wave");
                            let names = rows
                                .iter()
                                .filter(|o| o.enabled)
                                .map(|o| o.title().to_owned())
                                .collect();
                            choose(ui, "other", &mut m.other, &names);
                            entry(ui, "To level", &mut m.end_level, 70.);
                            ui.checkbox(&mut m.other_falling, "To falling");
                        }
                    }
                    _ => {}
                });
            })
        });
    }
    if let Some(i) = remove {
        out.measurements.remove(i);
    }
    if ui.button("+ Add Measurement").clicked() {
        out.measurements.push(Measurement {
            name: format!("Measurement {}", out.measurements.len() + 1),
            ..Default::default()
        });
    }
}
impl Editor {
    pub(super) fn append(&mut self) {
        let mut n = self.draft.measurements.len() + 1;
        while self
            .draft
            .measurements
            .iter()
            .any(|m| m.name == format!("Measurement {n}"))
        {
            n += 1;
        }
        self.draft.measurements.push(Measurement {
            name: format!("Measurement {n}"),
            ..Default::default()
        });
    }
}
#[test]
fn raw_phase_and_repeated_measurements_preserve_projection() {
    let mut d = Dashboard {
        phase: true,
        ..Default::default()
    };
    let a = Analysis::Ac;
    d.add_measurement(a, "+5V [V]");
    let first = d.studies.editor.take().unwrap();
    assert_eq!(first.draft.y, "phase(v(+5V))");
    d.setup.outputs.insert(a, vec![first.draft]);
    d.add_measurement(a, "+5V [V]");
    let next = d.studies.editor.take().unwrap();
    assert!(!next.new);
    assert_ne!(
        next.draft.measurements[0].name,
        next.draft.measurements[1].name
    );
    let plot = Plot {
        operating: None,
        more: vec![],
        varied: Default::default(),
        readings: vec![],
        comparisons: vec![],
        axis: vec![100., 200.],
        analysis: a,
        traces: vec![sim::Trace {
            label: "+5V [V]".into(),
            values: vec![1.996064, 1.98],
            phase_deg: vec![56.404726, 52.],
        }],
    };
    let chart = d.setup.chart(&plot);
    let result = chart.measurements[0].reading.as_ref().unwrap();
    assert_eq!(result.unit, "°");
    assert!((result.value - 56.404726).abs() < 1e-9);
    d.phase = false;
    d.add_measurement(a, "+5V [V]");
    let other = d.studies.editor.take().unwrap();
    assert!(other.new);
    assert_ne!(other.draft.title(), next.draft.title());
}

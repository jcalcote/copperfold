use super::*;
#[derive(Clone, Copy)]
pub(super) enum Action {
    Edit(usize),
    Add,
    Remove,
    Copy(bool),
    Paste(bool),
    Probe(usize),
    Cursor(usize, usize),
    Off(usize),
    Clear,
    Move(u16),
    Reorder(u16, u16),
    Tabs(usize, usize),
    Export(usize),
    Text,
}
use Action::*;
#[derive(Clone)]
struct Clipboard(Vec<Arc<Series>>);
fn clip() -> egui::Id {
    egui::Id::unique("Simulation waves")
}
pub(super) fn menu(
    ui: &mut egui::Ui,
    c: &Chart,
    i: Option<usize>,
    linked: bool,
    command: &mut Option<Action>,
) {
    let mut item = |ui: &mut egui::Ui, label: &str, action: Action| {
        if ui.button(label).clicked() {
            *command = Some(action);
            ui.close()
        }
    };
    item(ui, "Add Wave…", Add);
    if let Some(i) = i {
        item(ui, "Edit Waveform…", Edit(i));
        for (k, name) in ["Cursor A", "Cursor B"].into_iter().enumerate() {
            if c.view.cursors[k].is_some_and(|m| m.line == i) {
                item(ui, &format!("{name} Off"), Off(k))
            } else {
                item(ui, name, Cursor(k, i))
            }
        }
        if ui
            .add_enabled(
                linked && matches!(c.lines[i].source, Origin::Raw(..)),
                egui::Button::new("Cross Probe to Schematic"),
            )
            .clicked()
        {
            item_probe(command, i);
            ui.close();
            return;
        }
        item(ui, "Move to New Plot", Move(0));
    }
    ui.separator();
    item(ui, "Cut", Copy(true));
    item(ui, "Copy", Copy(false));
    item(ui, "Paste", Paste(false));
    item(ui, "Paste to New Plot", Paste(true));
    item(ui, "Delete", Remove);
    item(ui, "Clear", Clear);
}
fn item_probe(command: &mut Option<Action>, i: usize) {
    *command = Some(Probe(i))
}
fn selected(c: &Chart) -> BTreeSet<usize> {
    if !c.view.selected.is_empty() {
        return c.view.selected.clone();
    }
    c.lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| (l.output.plot == c.view.active).then_some(i))
        .collect()
}
pub(super) fn unique(c: &Chart, base: &str, other: &[Series]) -> String {
    let base = base.trim();
    let mut name = base.to_string();
    let mut n = 1;
    while c.lines.iter().any(|l| l.output.title() == name)
        || c.imports.iter().any(|s| s.wave.name.trim() == name)
        || c.run
            .passes
            .iter()
            .any(|p| p.traces.iter().any(|t| t.label == name))
        || other.iter().any(|s| s.wave.name.trim() == name)
    {
        n += 1;
        name = format!("{base} {n}")
    }
    name
}
impl Editor {
    pub(super) fn data_ready(&mut self) -> Result<()> {
        if self.data.is_none() {
            self.data = Some(
                self.doc
                    .charts
                    .get(self.doc.active)
                    .context("Run a simulation or open Simulation Data")?
                    .render()?,
            );
        }
        Ok(())
    }
    pub(super) fn execute(&mut self, ctx: &egui::Context, action: Action) {
        self.message.clear();
        if let Err(e) = self.apply(ctx, action) {
            self.message = format!("{e:#}")
        }
    }
    fn apply(&mut self, ctx: &egui::Context, action: Action) -> Result<()> {
        self.data_ready()?;
        let mut c = self.doc.charts[self.doc.active].clone();
        let indices = selected(&c);
        let data = self.data.as_ref().unwrap();
        match action {
            Cursor(slot, i) => {
                let w = &data[i].wave;
                c.view.cursors[slot] = Some(sdf::Cursor {
                    line: i,
                    x: w.x[if slot == 0 { 0 } else { w.x.len() - 1 }],
                });
            }
            Off(slot) => c.view.cursors[slot] = None,
            Clear => c.view.selected.clear(),
            Probe(i) => {
                ensure!(self.linked, "Historical result");
                if let Origin::Raw(p, k) = c.lines[i].source {
                    self.probe = Some(c.run.passes[p].traces[k].label.clone())
                }
                return Ok(());
            }
            Edit(i) => {
                self.dialog = Some(Dialog::Wave(
                    i,
                    Box::new(outputs::Editor::captured(
                        c.run.analysis(),
                        i,
                        c.lines[i].output.clone(),
                    )),
                ));
                return Ok(());
            }
            Add => {
                self.dialog = Some(Dialog::Add(None, true));
                return Ok(());
            }
            Copy(cut) => {
                ensure!(!indices.is_empty(), "Select waves to copy");
                let clip_data =
                    Clipboard(indices.iter().map(|i| Arc::new(data[*i].clone())).collect());
                ctx.data_mut(|d| d.insert_temp(clip(), clip_data));
                if !cut {
                    self.message = format!("Copied {} wave(s) · internal clipboard", indices.len());
                    return Ok(());
                }
                c.remove(&indices);
            }
            Paste(new) => {
                let Clipboard(items) = ctx
                    .data(|d| d.get_temp::<Clipboard>(clip()))
                    .context("Wave clipboard empty")?;
                let plot = if new || c.view.active == 0 {
                    c.vacant()?
                } else {
                    c.view.active
                };
                c.view.selected.clear();
                for data in items {
                    let mut source = (*data).clone();
                    source.wave.name = unique(&c, &source.wave.name, &[]);
                    let id = c.imports.len();
                    c.imports.push(Arc::new(source));
                    c.view.selected.insert(c.lines.len());
                    c.lines.push(import_line(&c, id, plot));
                }
                c.view.active = plot;
                self.commit(c)?;
                ctx.data_mut(|d| d.remove::<Clipboard>(clip()));
                return Ok(());
            }
            Remove => {
                ensure!(!indices.is_empty(), "No waves to delete");
                c.remove(&indices)
            }
            Move(p) => {
                let plot = if p == 0 { c.vacant()? } else { p };
                for i in indices {
                    c.lines[i].output.plot = plot;
                }
                c.view.active = plot;
            }
            Reorder(from, to) => {
                let v = &mut c.view.plots;
                if let Some(i) = v.iter().position(|p| *p == from) {
                    v.remove(i);
                    let j = v.iter().position(|p| *p == to).unwrap_or(v.len());
                    v.insert(j, from)
                }
            }
            Tabs(i, j) => {
                self.checkpoint();
                let chart = self.doc.charts.remove(i);
                self.doc.charts.insert(j, chart);
                self.doc.active = j;
                return Ok(());
            }
            Export(scope) => {
                self.dialog = Some(Dialog::Export(scope, false, ",".into()));
                return Ok(());
            }
            Text => {
                let text = String::from_utf8(exchange::export(data, true, b'\t')?)?;
                ctx.copy_text(text);
                self.message = "Chart copied as tab-delimited text".into();
                return Ok(());
            }
        }
        self.commit(c)
    }
    pub(in crate::desktop::ui) fn menu(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        let mut undo = None;
        if !ui.ctx().text_edit_focused()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && self.dialog.is_none()
            && !egui::Popup::is_any_open(ui.ctx())
        {
            let ctrl = |key| free::exact_key(ui, key, |m| m.ctrl && !m.shift && !m.alt);
            if ctrl(egui::Key::S) {
                self.save(false);
            }
            if ctrl(egui::Key::O) {
                self.choose()
            }
            if ctrl(egui::Key::F4) {
                self.active = false
            }
            if ctrl(egui::Key::Z) {
                undo = Some(false)
            }
            if ctrl(egui::Key::Y) {
                undo = Some(true)
            }
            if ctrl(egui::Key::X) {
                action = Some(Copy(true))
            }
            if ctrl(egui::Key::C) {
                action = Some(Copy(false))
            }
            if free::exact_key(ui, egui::Key::Delete, |m| m.is_none()) {
                action = Some(Remove)
            }
            if free::exact_key(ui, egui::Key::Escape, |m| m.is_none())
                || free::exact_key(ui, egui::Key::C, |m| m.shift_only())
            {
                self.drag = None;
                egui::DragAndDrop::clear_payload(ui.ctx());
                action = Some(Clear)
            }
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    match e {
                        egui::Event::Copy => action = Some(Copy(false)),
                        egui::Event::Cut => action = Some(Copy(true)),
                        // winit consumes Ctrl+V on key-down even if the OS
                        // clipboard is empty. In that case only key-up arrives.
                        egui::Event::Paste(_) | egui::Event::PasteImage(_) => {
                            self.paste_delivered = true;
                            action = Some(Paste(false))
                        }
                        egui::Event::Key {
                            key: egui::Key::V,
                            pressed,
                            modifiers,
                            ..
                        } => {
                            let paired = std::mem::replace(&mut self.paste_delivered, *pressed);
                            if !modifiers.command && !modifiers.ctrl {
                                return true;
                            }
                            if *pressed || !paired {
                                action = Some(Paste(false))
                            }
                        }
                        _ => return true,
                    }
                    false
                })
            });
            self.keys(ui);
        } else {
            self.paste_delivered = false;
        }
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Open Simulation Data…").clicked() {
                    self.choose();
                    ui.close()
                }
                if ui.button("Save    Ctrl+S").clicked() {
                    self.save(false);
                    ui.close()
                }
                if ui.button("Save As…").clicked() {
                    self.save(true);
                    ui.close()
                }
                if !self.doc.charts.is_empty() {
                    if ui.button("Import…").clicked() {
                        self.import();
                        ui.close()
                    }
                    ui.menu_button("Export", |ui| {
                        for (i, name) in ["Chart…", "Plot…", "Waveform…"].into_iter().enumerate()
                        {
                            if ui.button(name).clicked() {
                                action = Some(Export(i));
                                ui.close()
                            }
                        }
                    });
                }
                if ui.button("Close Document").clicked() {
                    self.active = false;
                    ui.close()
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Undo    Ctrl+Z").clicked() {
                    undo = Some(false);
                    ui.close()
                }
                if ui.button("Redo    Ctrl+Y").clicked() {
                    undo = Some(true);
                    ui.close()
                }
                if let Some(c) = self.doc.charts.get(self.doc.active) {
                    menu(
                        ui,
                        c,
                        c.view.selected.first().copied(),
                        self.linked,
                        &mut action,
                    )
                }
            });
            ui.menu_button("Wave", |ui| {
                if let Some(c) = self.doc.charts.get(self.doc.active) {
                    menu(
                        ui,
                        c,
                        c.view.selected.first().copied(),
                        self.linked,
                        &mut action,
                    )
                }
            });
            ui.menu_button("Tools", |ui| {
                if ui.button("Document Options…").clicked() {
                    self.dialog = Some(Dialog::Options(
                        self.doc.similar,
                        self.doc.points,
                        self.doc.visible,
                    ));
                    ui.close()
                }
                if ui.button("Copy to Clipboard as Text").clicked() {
                    action = Some(Text);
                    ui.close()
                }
            });
            if ui.selectable_label(self.text, "Text Results").clicked() {
                self.text = !self.text
            }
            if ui.button("Source Data").clicked() {
                action = Some(Add)
            }
            if ui.button("Fit").clicked()
                && let Some(c) = self.doc.charts.get_mut(self.doc.active)
            {
                c.view.zoom.clear();
                self.changed()
            }
        });
        if let Some(redo) = undo {
            self.history(redo)
        }
        if let Some(a) = action {
            self.execute(ui.ctx(), a)
        }
    }
}
pub(super) fn import_line(c: &Chart, id: usize, plot: u16) -> Line {
    let name = c.imports[id].wave.name.clone();
    Line {
        source: Origin::Imported(id),
        output: Output {
            name: name.clone(),
            y: name,
            plot,
            color: sdf::palette(c.lines.len()),
            ..Default::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Editor {
        let mut d = Editor::default();
        let pass = Plot {
            analysis: Analysis::Transient,
            axis: vec![0., 0.1, 0.5],
            traces: ["A", "B"]
                .into_iter()
                .map(|name| sim::Trace {
                    label: format!("{name} [V]"),
                    values: vec![1., 2., 1.],
                    phase_deg: vec![],
                })
                .collect(),
            operating: None,
            readings: vec![],
            varied: BTreeMap::new(),
            comparisons: vec![],
            more: vec![],
        };
        let catalog: Catalog = serde_json::from_value(serde_json::json!({
            "R1":{"value":"1k","pins":{"1":"A","2":"B"}},
            "R2":{"value":"1k","pins":{"1":"B","2":"GND"}}
        }))
        .unwrap();
        let setup = Setup {
            analysis: Analysis::Transient,
            parts: catalog
                .iter()
                .map(|(k, part)| Binding::suggest(k, part).unwrap())
                .collect(),
            sources: vec![Source {
                positive: "A".into(),
                current: true,
                ..Default::default()
            }],
            probes: vec!["A".into(), "B".into()],
            stop: 0.5,
            step: 0.1,
            ..Default::default()
        };
        let decks = sim::prepare(&catalog, &setup).unwrap().inputs();
        d.accept(
            Capture {
                project: "Filter".into(),
                solver: "ngspice".into(),
                design: String::new(),
                date: "2026-12-24".into(),
                catalog,
                setup,
                expected: 1,
                passes: vec![pass],
                decks,
                failure: None,
            },
            true,
        );
        d
    }
    #[test]
    fn internal_clipboard_view_history_and_recovery() -> Result<()> {
        let ctx = egui::Context::default();
        let mut a = fixture();
        let mut b = fixture();
        a.apply(&ctx, Cursor(0, 1))?;
        a.doc.charts[0].view.selected.insert(0);
        a.apply(&ctx, Copy(true))?;
        assert_eq!(a.doc.charts[0].view.cursors[0].unwrap().line, 0);
        b.apply(&ctx, Paste(false))?;
        assert_eq!(b.doc.charts[0].lines.len(), 3);
        assert!(b.apply(&ctx, Paste(false)).is_err());
        b.apply(&ctx, Move(0))?;
        b.apply(&ctx, Clear)?;
        b.apply(&ctx, Remove)?;
        assert_eq!(b.doc.charts[0].lines.len(), 2);
        assert_eq!(b.doc.charts[0].imports.len(), 1);
        b.history(false);
        assert_eq!(b.doc.charts[0].lines.len(), 3);
        b.doc.validate()?;
        a.history(false);
        assert_eq!(a.doc.charts[0].view.cursors[0].unwrap().line, 1);
        a.doc.validate()
    }
    #[test]
    fn late_edit_survives_publication_and_undo() -> Result<()> {
        let mut e = fixture();
        let ctx = egui::Context::default();
        e.begin_run();
        e.apply(&ctx, Remove)?;
        let mut other = fixture();
        let run = Arc::try_unwrap(other.doc.charts.pop().unwrap().run).unwrap();
        e.accept(run, true);
        e.end_run();
        assert_eq!(e.doc.charts.len(), 2);
        assert!(e.doc.charts[0].locked);
        assert_eq!(e.doc.charts[0].lines.len(), 1);
        e.history(false);
        assert_eq!(e.doc.charts.len(), 2);
        assert_eq!(e.doc.charts[0].lines.len(), 2);
        e.doc.validate()
    }
    #[test]
    fn paste_with_empty_system_clipboard_or_paired_key_release() {
        let ctx = egui::Context::default();
        let mut e = fixture();
        let release = egui::Event::Key {
            key: egui::Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        };
        for event in [
            egui::Event::Copy,
            release.clone(),
            egui::Event::Copy,
            egui::Event::Paste("unrelated".into()),
            release,
        ] {
            ctx.run_ui(
                egui::RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ui| e.menu(ui),
            )
            .textures_delta
            .clear();
        }
        assert!(e.message.is_empty(), "{}", e.message);
        assert_eq!(e.doc.charts[0].lines.len(), 4);
    }
    #[test]
    fn profile_rejects_changed_source_identity() {
        let mut e = fixture();
        let run = Arc::get_mut(&mut e.doc.charts[0].run).unwrap();
        run.setup.sources.push(Source {
            positive: "in".into(),
            ..Default::default()
        });
        let mut d = Dashboard {
            setup: run.setup.clone(),
            ..Default::default()
        };
        d.setup.sources[0].positive = "rebound".into();
        let saved = d.setup.clone();
        assert!(
            d.load_profile(run)
                .unwrap_err()
                .to_string()
                .contains("Source identity")
        );
        assert_eq!(saved, d.setup);
    }
    #[test]
    fn workspace_renders_in_restricted_width_and_text_mode() {
        let ctx = egui::Context::default();
        let mut e = fixture();
        for width in [820., 315.] {
            for text in [false, true] {
                e.text = text;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 541.))),
                        ..Default::default()
                    },
                    |ui| {
                        e.menu(ui);
                        e.workspace(ui, &Default::default())
                    },
                );
                assert!(!out.shapes.is_empty());
                out.textures_delta.clear();
            }
        }
    }
}

use super::*;
use eda_engine::outputs::{Edit, profile};
use eda_model::outputs::{Generator as G, Profile};
use std::path::Path;

#[derive(Default)]
pub(super) struct Editor {
    selected: Option<G>,
    configure: Option<G>,
    dialog: Option<(ProjectRevision, Edit)>,
    order: Option<(ProjectRevision, usize, usize)>,
    error: String,
}
fn row(g: G) -> (&'static str, &'static str, &'static str) {
    match g {
        G::Gerber => (
            "Fabrication",
            "Gerber Files",
            "*.gbr, stackup.csv if defined",
        ),
        G::Drill => (
            "Fabrication",
            "NC Drill Files",
            "*.drl, drill-report.csv if drilled",
        ),
        G::Fabrication => (
            "Fabrication",
            "Drill drawings, guides, hit list, coverage and IPC",
            "",
        ),
        G::FabTests => (
            "Fabrication",
            "Fabrication Testpoints",
            "fabrication-testpoints.csv",
        ),
        G::PickPlace => ("Assembly", "Pick and Place", "pick-place.csv"),
        G::Drawings => (
            "Assembly",
            "Assembly Drawings",
            "assembly-top.svg, assembly-bottom.svg",
        ),
        G::AssemblyTests => ("Assembly", "Assembly Testpoints", "assembly-testpoints.csv"),
        G::Bom => ("Report", "Bill of Materials", "bill-of-materials.csv"),
        G::Consolidated => ("Report", "Consolidated BOM", "consolidated-bom.csv"),
        G::Variants => ("Report", "Detailed Variant Report", "variant-report.html"),
        G::Drc => ("Validation", "Design Rules Check", "drc.json"),
        G::Pdf => (
            "Documentation",
            "Schematic Prints, PCB Prints and Draftsman",
            "",
        ),
    }
}
fn options(g: G) -> bool {
    matches!(
        g,
        G::Gerber | G::Drill | G::PickPlace | G::Bom | G::Pdf | G::Fabrication
    )
}
fn planned(s: &ProjectState, g: G) -> String {
    let mut files = vec![];
    match g {
        G::PickPlace if s.output_job.report(g).is_some_and(|r| r.text) => {
            return if s.output_job.report(g).unwrap().omit_csv {
                "pick-place.txt"
            } else {
                "pick-place.csv, pick-place.txt"
            }
            .into();
        }
        G::Pdf => {
            if let Ok(b) = eda_engine::publishing::Book::read(s) {
                if b.schematic_pdf {
                    files.push("Schematics.pdf");
                }
                if b.board_pdf {
                    files.push("PCB.pdf");
                }
                if b.drawing_pdf {
                    files.push("Drawings*.pdf");
                }
            }
        }
        G::Fabrication => {
            for (k, file) in eda_engine::outputs::FAB.into_iter().zip([
                "drill-drawing-top.svg",
                "drill-drawing-bottom.svg",
                "drill-guide.svg",
                "drill-coordinates.csv",
                "electrical-test.ipc",
                "testpoint-coverage.csv",
            ]) {
                if s.output_job.fabrication_enabled(k) {
                    files.push(file);
                }
            }
        }
        _ => return row(g).2.into(),
    }
    if files.is_empty() {
        "Configure group members".into()
    } else {
        files.join(", ")
    }
}
impl DesktopApp {
    fn apply_output(&mut self, edit: Edit) -> bool {
        self.execute_result(Command::EditOutputs { edit })
    }
    fn prompt_output(&mut self, edit: Edit) {
        self.output_ui.error.clear();
        self.output_ui.dialog = self.revision.map(|r| (r, edit));
    }
    fn setup_folder(&mut self) {
        if let Some(s) = &self.state
            && let Some(f) = profile(s).folder()
        {
            self.prompt_output(Edit::ChangeFolder {
                name: f.name.clone(),
                child: f.child.clone(),
            });
        }
    }
    fn can_run(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|s| profile(s).folder().is_some_and(|f| !f.links.is_empty()))
    }
    pub(super) fn run_button(&self, ui: &mut egui::Ui, label: &str) -> bool {
        ui.add_enabled(self.can_run(), egui::Button::new(label))
            .on_disabled_hover_text("Enable an output for this folder")
            .clicked()
    }
    pub(super) fn output_tools(&mut self, ui: &mut egui::Ui) {
        if self.run_button(ui, "Run    F9") {
            self.generate_outputs();
            ui.close();
        }
        if ui.button("Container Setup…    Ctrl+Shift+O").clicked() {
            self.setup_folder();
            ui.close();
        }
        ui.separator();
    }
    pub(super) fn output_edit_menu(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(
                self.output_ui.selected.is_some_and(options),
                egui::Button::new("Configure…   Alt+Enter"),
            )
            .clicked()
        {
            self.output_ui.configure = self.output_ui.selected;
            ui.close();
        }
    }
    pub(super) fn output_controls(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        use Edit::*;
        let j = &s.output_job;
        let p = profile(s);
        let Some(f) = p.folder() else {
            ui.label("Missing folder");
            return;
        };
        if self
            .output_ui
            .selected
            .is_some_and(|g| !p.rows.contains(&g))
        {
            self.output_ui.selected = None;
            self.output_ui.configure = None;
        }
        if !ui.ctx().text_edit_focused()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.memory(|m| m.is_above_modal_layer(ui.layer_id()))
            && self.publisher.is_none()
            && self.output_ui.dialog.is_none()
            && self.output_ui.order.is_none()
        {
            for (key, redo) in [(egui::Key::Z, false), (egui::Key::Y, true)] {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, key)) {
                    self.change_history(redo);
                    return;
                }
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F9)) {
                if self.can_run() {
                    self.generate_outputs();
                } else {
                    self.status = "Enable an output for this folder".into();
                }
            }
            if ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::O)
            }) {
                self.setup_folder();
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::Enter)) {
                self.output_ui.configure = self.output_ui.selected.filter(|g| options(*g));
            }
        }
        ui.horizontal(|ui| {
            ui.heading("Output Job");
            egui::ComboBox::from_id_salt("output_job_choice")
                .selected_text(&j.name)
                .show_ui(ui, |ui| {
                    ui.label(&j.name);
                    if let Some(l) = &j.layout {
                        for (other, job) in &l.inactive {
                            if ui.button(&job.name).clicked() {
                                self.apply_output(SelectJob { id: other.id });
                                ui.close();
                            }
                        }
                    }
                });
            if ui.button("Add Job…").clicked() {
                self.prompt_output(AddJob {
                    name: String::new(),
                });
            }
            if ui.button("Duplicate Job…").clicked() {
                self.prompt_output(DuplicateJob {
                    name: format!("{} Copy", j.name),
                });
            }
            if ui.button("Rename…").clicked() {
                self.prompt_output(RenameJob {
                    name: j.name.clone(),
                });
            }
            if ui
                .add_enabled(
                    j.layout.as_ref().is_some_and(|l| !l.inactive.is_empty()),
                    egui::Button::new("Delete Job…"),
                )
                .clicked()
            {
                self.prompt_output(DeleteJob { id: p.id });
            }
        });
        ui.weak(
            "All jobs save together in one .edaoutjob. Save to retain the selected job and folder.",
        );
        let mut separate = p.publication.separate;
        if ui
            .checkbox(&mut separate, "Choose variants separately for each output")
            .changed()
        {
            self.apply_output(SetSeparate { separate });
        }
        if !separate {
            self.job_variant(ui, s);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.heading(format!("Output Containers · {}", f.name));
            let path = (1..)
                .map(|n| format!("Output-{n}"))
                .find(|c| !p.folders.iter().any(|f| f.child.eq_ignore_ascii_case(c)))
                .unwrap();
            if ui.button("Add…").clicked() {
                self.prompt_output(AddFolder {
                    name: String::new(),
                    child: path.clone(),
                });
            }
            if ui.button("Change…").clicked() {
                self.setup_folder();
            }
            if ui.button("Duplicate…").clicked() {
                self.prompt_output(DuplicateFolder {
                    name: format!("{} Copy", f.name),
                    child: path,
                });
            }
            if ui
                .add_enabled(p.folders.len() > 1, egui::Button::new("Delete…"))
                .clicked()
            {
                self.prompt_output(DeleteFolder { id: f.id });
            }
        });
        ui.horizontal_wrapped(|ui| {
            for folder in &p.folders {
                let current = f.id == folder.id;
                let r = ui.selectable_label(current, format!("Folder Structure · {}", folder.name));
                if !current && (r.clicked() || r.secondary_clicked()) {
                    self.apply_output(SelectFolder { id: folder.id });
                }
                if current && r.double_clicked() {
                    self.setup_folder();
                }
                r.context_menu(|ui| {
                    if ui.button("Properties…").clicked() {
                        self.setup_folder();
                        ui.close();
                    }
                    if current && self.run_button(ui, "Run") {
                        self.generate_outputs();
                        ui.close();
                    }
                });
            }
        });
        let root = Path::new(&self.output_dir);
        if let Some(rev) = self.revision {
            match eda_engine::export::directory(root, f, rev) {
                Ok(dir) => {
                    ui.label(format!("Next destination   {}", root.join(dir).display()));
                }
                Err(e) => {
                    ui.colored_label(Color32::LIGHT_RED, e.to_string());
                }
            }
        }
        ui.separator();
        for cat in [
            "Fabrication",
            "Assembly",
            "Report",
            "Validation",
            "Documentation",
        ] {
            let all = G::ALL.into_iter().filter(|g| row(*g).0 == cat);
            let rows: Vec<_> = all.clone().filter(|g| p.rows.contains(g)).collect();
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::Label::new(egui::RichText::new(format!("{cat} Outputs")).strong())
                        .sense(Sense::click()),
                );
                r.context_menu(|ui| {
                    for (label, enable) in [("Enable All", true), ("Disable All", false)] {
                        if ui.button(label).clicked() {
                            let mut links = f.links.clone();
                            for g in &rows {
                                if enable && !links.contains(g) {
                                    links.push(*g);
                                } else if !enable {
                                    links.retain(|k| k != g);
                                }
                            }
                            self.apply_output(SetLinks { links });
                            ui.close();
                        }
                    }
                });
                if all.clone().any(|g| !rows.contains(&g)) {
                    ui.menu_button(format!("Add New {cat} Output"), |ui| {
                        for g in all.filter(|g| !rows.contains(g)) {
                            if ui.button(row(g).1).clicked() {
                                self.apply_output(Add { generator: g });
                                ui.close();
                            }
                        }
                    });
                }
            });
            for g in rows {
                ui.horizontal(|ui| {
                    let position = f.links.iter().position(|k| *k == g);
                    let mut enabled = position.is_some();
                    if ui.checkbox(&mut enabled, "Enabled").changed() {
                        let mut links = f.links.clone();
                        if enabled {
                            links.push(g);
                        } else {
                            links.retain(|k| *k != g);
                        }
                        self.apply_output(SetLinks { links });
                    }
                    if let Some(i) = position {
                        if ui
                            .small_button(
                                egui::RichText::new(format!("#{}", i + 1)).strong().color(
                                    if ui.visuals().dark_mode {
                                        Color32::LIGHT_GREEN
                                    } else {
                                        Color32::DARK_GREEN
                                    },
                                ),
                            )
                            .on_hover_text("Double-click to change order")
                            .double_clicked()
                        {
                            self.output_ui.order = self.revision.map(|r| (r, i, i + 1));
                        }
                    } else {
                        ui.weak("—");
                    }
                    let r = ui.selectable_label(self.output_ui.selected == Some(g), row(g).1);
                    if r.clicked() || r.secondary_clicked() {
                        self.output_ui.selected = Some(g);
                    }
                    if options(g) {
                        if r.double_clicked() || ui.small_button("Configure…").clicked() {
                            self.output_ui.selected = Some(g);
                            self.output_ui.configure = Some(g);
                        }
                        r.context_menu(|ui| {
                            if ui.button("Configure…").clicked() {
                                self.output_ui.configure = Some(g);
                                ui.close();
                            }
                        });
                    }
                    ui.weak(
                        if matches!(g, G::Bom | G::Consolidated | G::Variants | G::Pdf) {
                            "[Project]"
                        } else {
                            "[PCB Document]"
                        },
                    );
                });
                if g == G::Consolidated {
                    ui.label("All populations");
                }
                if g.population() {
                    if separate {
                        let mut id = j.population(g);
                        variants::choice(ui, s, &format!("variant_{g:?}"), &mut id);
                        if id != j.population(g) {
                            self.apply_output(SetPopulation {
                                generator: g,
                                variant_id: id,
                            });
                        }
                    }
                    if let Some(v) = eda_engine::assembly::population(s, g) {
                        if g == G::Gerber && !v.vary_paste {
                            ui.label("Paste variation disabled · base stencil");
                        }
                        if let Err(e) = eda_engine::variants::check_alternates(s, v) {
                            ui.colored_label(Color32::DARK_RED, e);
                        }
                    }
                }
                if self.output_ui.configure == Some(g) && matches!(g, G::PickPlace | G::Bom) {
                    self.output_ui.configure = None;
                    self.open_report(g, false);
                } else if self.output_ui.configure == Some(g) && matches!(g, G::Gerber | G::Drill) {
                    self.output_ui.configure = None;
                    self.open_plot_setup(g == G::Drill, None);
                } else if self.output_ui.configure == Some(g) {
                    ui.group(|ui| {
                        if ui.small_button("Close settings").clicked() {
                            self.output_ui.configure = None;
                        }
                        match g {
                            G::Fabrication => self.fabrication_controls(ui, s),
                            G::Pdf => self.documentation_job(ui, s),
                            _ => (),
                        }
                    });
                }
            }
        }
        ui.separator();
        ui.strong(format!("{} · planned contents", f.name));
        if f.links.is_empty() {
            ui.label("Enable an output to generate content.");
        }
        for (i, g) in f.links.iter().enumerate() {
            ui.label(format!("{}. {}   {}", i + 1, row(*g).1, planned(s, *g)));
        }
        self.output_dialog(ui, &p, &j.name);
    }
    fn output_dialog(&mut self, ui: &mut egui::Ui, p: &Profile, job: &str) {
        use Edit::*;
        let f = p.folder().unwrap();
        if let Some((rev, i, mut pos)) = self.output_ui.order.take()
            && Some(rev) == self.revision
            && i < f.links.len()
        {
            let mut done = false;
            let r = surface::dialog(ui.ctx(), "order_link").show(ui.ctx(), |ui| {
                ui.heading("Output position");
                ui.add(egui::DragValue::new(&mut pos).range(1..=f.links.len()));
                if ui.button("Apply").clicked() {
                    let mut links = f.links.clone();
                    let g = links.remove(i);
                    links.insert(pos - 1, g);
                    done = self.apply_output(SetLinks { links });
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
            if !done && !r.should_close() {
                self.output_ui.order = Some((rev, i, pos));
            }
        }
        let Some((rev, mut edit)) = self.output_ui.dialog.take() else {
            return;
        };
        if Some(rev) != self.revision {
            self.status = "Project changed. Reopen the Output Job dialog.".into();
            return;
        }
        let mut done = false;
        let r = surface::dialog(ui.ctx(), "output_dialog").show(ui.ctx(), |ui| {
            let delete = matches!(edit, DeleteJob { .. } | DeleteFolder { .. });
            match &mut edit {
                AddJob { name } | DuplicateJob { name } | RenameJob { name } => {
                    ui.heading("Output Job name");
                    ui.text_edit_singleline(name);
                }
                DeleteJob { .. } => {
                    ui.heading(format!("Delete job {job}?"));
                }
                DeleteFolder { .. } => {
                    ui.heading(format!("Delete folder {} from job?", f.name));
                }
                AddFolder { name, child }
                | ChangeFolder { name, child }
                | DuplicateFolder { name, child } => {
                    ui.heading("Folder Structure");
                    ui.label("Name");
                    ui.text_edit_singleline(name);
                    ui.label("Subfolder (blank for root)");
                    ui.text_edit_singleline(child);
                    ui.label(format!(
                        "Destination   {}",
                        Path::new(&self.output_dir).join(child).display()
                    ));
                }
                _ => unreachable!(),
            }
            if !self.output_ui.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.output_ui.error);
            }
            ui.horizontal(|ui| {
                if ui.button(if delete { "Delete" } else { "Apply" }).clicked() {
                    done = self.apply_output(edit.clone());
                    if !done {
                        self.output_ui.error = self.status.clone();
                    }
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
        });
        if !done && !r.should_close() {
            self.output_ui.dialog = Some((rev, edit));
        }
    }
}

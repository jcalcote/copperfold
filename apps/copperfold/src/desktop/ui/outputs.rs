use super::*;
use eda_engine::publishing as doc;
mod prints;
use eda_engine::outputs::{Edit, profile};
use eda_model::outputs::{Generator as G, Profile};
use std::path::Path;

#[derive(Default)]
pub(super) struct Editor {
    print: Option<prints::Draft>,
    folded: std::collections::HashSet<&'static str>,
    selected: Option<G>,
    configure: Option<G>,
    dialog: Option<(ProjectRevision, Edit)>,
    order: Option<(ProjectRevision, usize, usize)>,
    error: String,
}
impl Editor {
    pub(super) fn pending_edit(&self) -> bool {
        self.dialog.is_some() || self.order.is_some() || self.print.is_some()
    }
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
        G::Erc => ("Validation", "Electrical Rules Check", "erc.json"),
        G::CopyFiles => ("PostProcess", "Copy Files", ""),
        G::Drc => ("Validation", "Design Rules Check", "drc.json"),
        G::SchematicPrints | G::PcbPrints | G::Draftsman => {
            ("Documentation", doc::output_name(g), "")
        }
        G::Pdf => (
            "Documentation",
            "Schematic Prints, PCB Prints and Draftsman",
            "",
        ),
    }
}
fn options(g: G) -> bool {
    g.print()
        || matches!(
            g,
            G::FabTests
                | G::AssemblyTests
                | G::Gerber
                | G::Drill
                | G::PickPlace
                | G::Bom
                | G::Pdf
                | G::Fabrication
                | G::CopyFiles
                | G::Erc
                | G::Drc
        )
}
fn planned(s: &ProjectState, g: G) -> String {
    let mut files = vec![];
    match g {
        G::Gerber
            if s.pcb.board.stack_details.source.is_some()
                || !s.pcb.board.stack_details.finish.is_empty() =>
        {
            return format!("{}, process-notes.txt", row(g).2);
        }
        G::Bom if s.output_job.report(g).is_some_and(|r| r.pdf) => {
            return "Bill of Materials.pdf".into();
        }
        G::PickPlace if s.output_job.report(g).is_some_and(|r| r.text) => {
            return if s.output_job.report(g).unwrap().omit_csv {
                "pick-place.txt"
            } else {
                "pick-place.csv, pick-place.txt"
            }
            .into();
        }
        G::CopyFiles => return profile(s).copies.join(", "),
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
    pub(super) fn output_view(&self) -> Option<ProjectState> {
        let s = self.state.as_ref()?;
        let mut view = if let Some(id) = self.tab.job_id() {
            s.job_view(id).ok()?
        } else {
            s.clone()
        };
        if let Some(full) = &self.documents.full_schematic {
            view.schematic.clone_from(full);
        }
        Some(view)
    }
    fn apply_output(&mut self, edit: Edit) -> bool {
        self.execute_result(Command::EditOutputs { edit })
    }
    fn prompt_output(&mut self, edit: Edit) {
        self.output_ui.error.clear();
        self.output_ui.dialog = self.revision.map(|r| (r, edit));
    }
    fn setup_folder(&mut self) {
        if let Some(s) = &self.output_view()
            && let Some(f) = profile(s).folder()
        {
            if let Some(settings) = &f.pdf {
                self.prompt_output(Edit::ChangePdf {
                    name: f.name.clone(),
                    child: f.child.clone(),
                    settings: settings.clone(),
                });
                return;
            }
            self.prompt_output(Edit::ChangeFolder {
                name: f.name.clone(),
                child: f.child.clone(),
            });
        }
    }
    fn can_run(&self) -> bool {
        self.output_view()
            .as_ref()
            .is_some_and(|s| profile(s).folder().is_some_and(|f| !f.links.is_empty()))
    }
    pub(super) fn run_button<'a>(
        &self,
        ui: &mut egui::Ui,
        label: impl egui::IntoAtoms<'a>,
    ) -> bool {
        ui.add_enabled(self.can_run(), egui::Button::new(label))
            .on_disabled_hover_text("Enable an output for this container")
            .clicked()
    }
    pub(super) fn output_tools(&mut self, ui: &mut egui::Ui) {
        let pdf = self
            .output_view()
            .as_ref()
            .is_some_and(|s| profile(s).folder().is_some_and(|f| f.pdf.is_some()));
        if self.run_button(
            ui,
            if pdf {
                "Generate Content    F9"
            } else {
                "Run    F9"
            },
        ) {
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
        let pdf = f.pdf.is_some();
        let schedule = eda_engine::export::protection::planned_schedule(s, &f.links);
        if schedule.is_some() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                eda_engine::export::protection::WARNING,
            );
        }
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
            && !self.output_ui.pending_edit()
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
                    self.status = "Enable an output for this container".into();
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
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.document_name(self.tab));
            ui.label("Profile");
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
            if ui.button("Add Profile…").clicked() {
                self.prompt_output(AddJob {
                    name: String::new(),
                });
            }
            if ui.button("Duplicate Profile…").clicked() {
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
                    egui::Button::new("Delete Profile…"),
                )
                .clicked()
            {
                self.prompt_output(DeleteJob { id: p.id });
            }
        });
        ui.weak(
            "Profiles share this file. Add another Output Job File in Projects for independent saves.",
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
        let width = ui.available_width();
        if width >= 725. {
            let left = width - 278.;
            ui.horizontal_top(|ui| {
                let ports = ui
                    .vertical(|ui| {
                        ui.set_width(left);
                        self.job_rows(ui, s, &p)
                    })
                    .inner;
                ui.add_space(29.);
                let anchor = ui
                    .vertical(|ui| {
                        ui.set_width(220.);
                        self.job_containers(ui, s, &p)
                    })
                    .inner;
                if let Some(end) = anchor {
                    let color = if ui.visuals().dark_mode {
                        Color32::LIGHT_GREEN
                    } else {
                        Color32::DARK_GREEN
                    };
                    for start in ports {
                        if end.x > start.x {
                            let bend = egui::pos2(end.x - 25., start.y);
                            ui.painter().line_segment([start, bend], (1.2, color));
                            ui.painter().arrow(bend, end - bend, (1.2, color));
                        }
                    }
                }
            });
        } else {
            ui.set_min_width(405.);
            self.job_containers(ui, s, &p);
            self.job_rows(ui, s, &p);
        }
        ui.separator();
        ui.strong(format!("{} · planned contents", f.name));
        if f.links.is_empty() {
            ui.label("Enable an output to generate content.");
        }
        for (i, g) in f.links.iter().enumerate() {
            ui.label(format!(
                "{}. {}   {}",
                i + 1,
                row(*g).1,
                if pdf {
                    match doc::print_settings(&p, *g) {
                        Ok(doc::PrintSettings::Board(pages)) => pages
                            .into_iter()
                            .map(|page| page.name)
                            .collect::<Vec<_>>()
                            .join(" · "),
                        Ok(doc::PrintSettings::Drawing {
                            document: Some(id),
                            sheets,
                            ..
                        }) => {
                            match doc::Book::read(s)
                                .ok()
                                .and_then(|b| b.documents.into_iter().find(|d| d.id == id))
                            {
                                Some(d)
                                    if sheets
                                        .iter()
                                        .any(|id| !d.sheets.iter().any(|sh| sh.id == *id)) =>
                                {
                                    "Missing sheet".into()
                                }
                                Some(d) if !sheets.is_empty() && sheets.len() < d.sheets.len() => {
                                    format!(
                                        "{} · Extract · {} selected sheets",
                                        d.title,
                                        sheets.len()
                                    )
                                }
                                Some(d) => format!("{} · All {} sheets", d.title, d.sheets.len()),
                                None => "Missing drawing".into(),
                            }
                        }
                        Ok(doc::PrintSettings::Drawing { document: None, .. }) => {
                            "All Draftsman Documents".into()
                        }
                        _ => String::new(),
                    }
                } else {
                    planned(s, *g)
                }
            ));
        }
        if let Some(name) = schedule {
            ui.label(format!("Via process schedule   {name}"));
        }
        self.output_dialog(ui, &p, &j.name, s);
        self.print_dialog(ui, s);
    }
    fn job_containers(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        p: &Profile,
    ) -> Option<egui::Pos2> {
        use Edit::*;
        let f = p.folder()?;
        let pdf = f.pdf.is_some();
        ui.strong("Output Containers");
        ui.separator();
        let mut anchor = None;
        for folder in &p.folders {
            let current = f.id == folder.id;
            let is_pdf = folder.pdf.is_some();
            let fill = if current {
                if ui.visuals().dark_mode {
                    Color32::from_rgb(57, 95, 137)
                } else {
                    Color32::from_rgb(172, 207, 244)
                }
            } else {
                ui.visuals().faint_bg_color
            };
            let card = egui::Frame::new()
                .fill(fill)
                .inner_margin(5.)
                .show(ui, |ui| {
                    ui.set_min_width((ui.available_width() - 5.).max(130.));
                    ui.horizontal_wrapped(|ui| {
                        let title = if is_pdf { "PDF" } else { "Folder Structure" };
                        let response = ui.button((
                            surface::gutter(if is_pdf { "PDF" } else { "Folder" }),
                            egui::RichText::new(&folder.name).strong(),
                        ));
                        if !current && (response.clicked() || response.secondary_clicked()) {
                            self.apply_output(SelectFolder { id: folder.id });
                        }
                        if current && response.double_clicked() {
                            self.setup_folder();
                        }
                        response.context_menu(|ui| {
                            if ui.button("Properties…").clicked() {
                                self.setup_folder();
                                ui.close();
                            }
                            if current
                                && self
                                    .run_button(ui, if is_pdf { "Generate Content" } else { "Run" })
                            {
                                self.generate_outputs();
                                ui.close();
                            }
                        });
                        if current && ui.link("Change…").clicked() {
                            self.setup_folder();
                        }
                        if title != folder.name {
                            ui.label(title);
                        }
                    });
                    if current
                        && self.run_button(ui, if is_pdf { "Generate content" } else { "Run" })
                    {
                        self.generate_outputs();
                    }
                    ui.small(format!(
                        "{} · {} links",
                        if folder.managed() {
                            "Release managed"
                        } else {
                            "Manual"
                        },
                        folder.links.len()
                    ));
                    if !folder.child.is_empty() {
                        ui.small(&folder.child);
                    }
                });
            if current {
                anchor = Some(card.response.rect.left_center())
            }
            ui.add_space(3.);
        }
        ui.collapsing("New / manage containers", |ui| {
            ui.horizontal_wrapped(|ui| {
                let path = (1..)
                    .map(|n| format!("Output-{n}"))
                    .find(|c| !p.folders.iter().any(|f| f.child.eq_ignore_ascii_case(c)))
                    .unwrap();
                if ui.button("New Folder…").clicked() {
                    self.prompt_output(AddFolder {
                        name: String::new(),
                        child: path.clone(),
                    });
                }
                if ui.button("Add PDF…").clicked() {
                    self.prompt_output(AddPdf {
                        name: String::new(),
                        child: String::new(),
                        settings: Default::default(),
                    });
                }

                if ui.button("Duplicate…").clicked() {
                    if let Some(settings) = &f.pdf {
                        self.prompt_output(DuplicatePdf {
                            name: format!("{} Copy", f.name),
                            child: path,
                            settings: settings.clone(),
                        });
                    } else {
                        self.prompt_output(DuplicateFolder {
                            name: format!("{} Copy", f.name),
                            child: path,
                        });
                    }
                }
                let index = p.folders.iter().position(|v| v.id == f.id).unwrap();
                for (label, position) in [("Move left", index), ("Move right", index + 2)] {
                    if ui
                        .add_enabled(
                            (1..=p.folders.len()).contains(&position),
                            egui::Button::new(label),
                        )
                        .on_hover_text("Move container")
                        .clicked()
                    {
                        self.apply_output(MoveContainer { position });
                    }
                }
                if ui
                    .add_enabled(
                        pdf || p.folders.iter().filter(|f| f.pdf.is_none()).count() > 1,
                        egui::Button::new("Delete…"),
                    )
                    .clicked()
                {
                    self.prompt_output(DeleteFolder { id: f.id });
                }
            });
        });
        ui.separator();
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        if !pdf {
            let mut managed = f.managed();
            if ui.checkbox(&mut managed, "Release Managed").changed() {
                self.apply_output(ManageFolder {
                    release_managed: managed,
                });
            }
        }
        let root = Path::new(&self.output_dir);
        if let Some(rev) = self.revision {
            let mut expanded = f.clone();
            let mut files = vec![];
            if let Some(cfg) = &f.pdf {
                ui.label(if cfg.release_managed {
                    "Release Managed"
                } else {
                    "Manually Managed"
                });
                match doc::pdf_paths(s, f) {
                    Ok((child, names)) => {
                        expanded.child = child;
                        files = names;
                    }
                    Err(e) => {
                        ui.colored_label(Color32::LIGHT_RED, e.to_string());
                        expanded.child.clear();
                    }
                }
            }
            match eda_engine::export::directory(root, &expanded, rev) {
                Ok(dir) => {
                    ui.label(format!("Next destination   {}", root.join(&dir).display()));
                    for file in files {
                        ui.label(root.join(&dir).join(file).display().to_string());
                    }
                }
                Err(e) => {
                    ui.colored_label(Color32::LIGHT_RED, e.to_string());
                }
            }
        }
        ui.separator();
        anchor
    }
    fn job_rows(&mut self, ui: &mut egui::Ui, s: &ProjectState, p: &Profile) -> Vec<egui::Pos2> {
        use Edit::*;
        let f = p.folder().unwrap();
        let pdf = f.pdf.is_some();
        let separate = p.publication.separate;
        let j = &s.output_job;
        let green = if ui.visuals().dark_mode {
            Color32::LIGHT_GREEN
        } else {
            Color32::DARK_GREEN
        };
        let mut ports = vec![];
        let name_width = ((ui.available_width() - 158.) * 0.54).max(118.);
        let source_width = (ui.available_width() - name_width - 132.).max(90.);
        let label = |ui: &mut egui::Ui, w: f32, text: &str| {
            ui.add_sized([w, 19.], egui::Label::new(text).truncate())
                .on_hover_text(text);
        };
        ui.horizontal(|ui| {
            label(ui, name_width, "Name");
            label(ui, source_width, "Data Source");
            ui.strong("Enabled");
        });
        ui.separator();
        for cat in [
            "Documentation",
            "Assembly",
            "Fabrication",
            "Report",
            "Validation",
            "PostProcess",
        ] {
            let all = G::ALL.into_iter().filter(|g| row(*g).0 == cat);
            if all.clone().next().is_none() {
                continue;
            }
            let rows: Vec<_> = all.clone().filter(|g| p.rows.contains(g)).collect();
            let folded = self.output_ui.folded.contains(cat);
            ui.horizontal_wrapped(|ui| {
                let triangle = egui::Atom::paint(egui::vec2(9., 11.), move |ui, a| {
                    let c = a.rect.center();
                    let corners = if folded {
                        [(-2., -4.), (3., 0.), (-2., 4.)]
                    } else {
                        [(-4., -2.), (4., -2.), (0., 3.)]
                    };
                    ui.painter().add(egui::Shape::convex_polygon(
                        corners.iter().map(|&(x, y)| c + egui::vec2(x, y)).collect(),
                        a.fallback_text_color,
                        egui::Stroke::NONE,
                    ));
                });
                if ui
                    .add(egui::Button::new(triangle).frame(false))
                    .on_hover_text(if folded { "Expand" } else { "Collapse" })
                    .clicked()
                {
                    if folded {
                        self.output_ui.folded.remove(cat);
                    } else {
                        self.output_ui.folded.insert(cat);
                    }
                }
                ui.add(
                    egui::Button::new(surface::gutter("Open"))
                        .frame(false)
                        .sense(Sense::hover()),
                );
                let r = ui.add(
                    egui::Label::new(egui::RichText::new(format!("{cat} Outputs")).strong())
                        .sense(Sense::click()),
                );
                r.context_menu(|ui| {
                    for (label, enable) in [("Enable All", true), ("Disable All", false)] {
                        if ui.button(label).clicked() {
                            let mut links = f.links.clone();
                            for g in rows.iter().filter(|g| g.compatible(pdf)) {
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
                    ui.menu_button(
                        egui::RichText::new(format!("Add New {cat} Output"))
                            .color(ui.visuals().hyperlink_color),
                        |ui| {
                            for g in all.filter(|g| !rows.contains(g)) {
                                if g == G::SchematicPrints {
                                    ui.menu_button("Schematic Prints", |ui| {
                                        let mut choices = vec![
                                            ("All SCH Documents".to_string(), None, false),
                                            (
                                                "[Project Physical Documents]".to_string(),
                                                None,
                                                true,
                                            ),
                                        ];
                                        for sh in &s.schematic.sheets {
                                            let name = s
                                                .manifest
                                                .documents
                                                .iter()
                                                .find(|d| d.id == s.schematic.file_id(sh))
                                                .map_or(&sh.name, |d| &d.path);
                                            choices.push((name.clone(), Some(sh.id), false));
                                        }
                                        egui::ScrollArea::vertical().max_height(320.).show(
                                            ui,
                                            |ui| {
                                                for (title, id, physical) in choices {
                                                    if ui.button(title).clicked() {
                                                        let print = doc::Print {
                                                            physical: physical
                                                                .then(doc::Expansions::default),
                                                            sheets: id.into_iter().collect(),
                                                            ..Default::default()
                                                        };
                                                        self.apply_output(AddSchematic {
                                                            settings: serde_json::json!(
                                                                doc::PrintSettings::Schematic(
                                                                    print
                                                                )
                                                            ),
                                                        });
                                                        ui.close();
                                                    }
                                                }
                                            },
                                        );
                                    });
                                } else if g == G::Bom {
                                    ui.menu_button("Bill of Materials", |ui| {
                                        if ui.button("[Project]").clicked() {
                                            self.apply_output(Add { generator: g });
                                            ui.close();
                                        }
                                    });
                                } else if g == G::Draftsman {
                                    ui.menu_button("Draftsman", |ui| {
                                        if ui.button("All Draftsman Documents").clicked() {
                                            self.apply_output(Add { generator: g });
                                            ui.close();
                                        }
                                    });
                                } else if ui.button(row(g).1).clicked() {
                                    self.apply_output(Add { generator: g });
                                    ui.close();
                                }
                            }
                        },
                    );
                }
            });
            if folded {
                continue;
            }
            for g in rows {
                let selected = self.output_ui.selected == Some(g);
                let fill = if selected {
                    ui.visuals().selection.bg_fill
                } else {
                    ui.visuals().faint_bg_color
                };
                egui::Frame::new().fill(fill).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let name = row(g).1;
                        let r = ui
                            .add_sized(
                                [name_width, 21.],
                                egui::Button::new((
                                    surface::gutter(if g == G::Draftsman {
                                        "Draftsman Drawing"
                                    } else if g == G::Bom {
                                        "ActiveBOM"
                                    } else {
                                        "Output Job"
                                    }),
                                    name,
                                ))
                                .truncate()
                                .frame(false),
                            )
                            .on_hover_text(format!("{name} · double-click to configure"));
                        if r.clicked() || r.secondary_clicked() {
                            self.output_ui.selected = Some(g);
                        }
                        if options(g) && r.double_clicked() {
                            self.output_ui.configure = Some(g);
                        }
                        r.context_menu(|ui| {
                            if options(g) && ui.button("Configure…    Alt+Enter").clicked() {
                                self.output_ui.configure = Some(g);
                                ui.close();
                            }
                            if pdf && g == G::Bom && ui.button("Preview PDF").clicked() {
                                self.open_print(p, g);
                                ui.close();
                            }
                            if g.removable() && ui.button("Remove Output").clicked() {
                                self.apply_output(Remove { generator: g });
                                ui.close();
                            }
                        });
                        let source = match g {
                            G::Draftsman => match doc::print_settings(p, g) {
                                Ok(doc::PrintSettings::Drawing {
                                    document: Some(id), ..
                                }) => s
                                    .manifest
                                    .documents
                                    .iter()
                                    .find(|d| d.id == id)
                                    .map_or("Missing".into(), |d| d.path.clone()),
                                _ => "All Draftsman Documents".into(),
                            },
                            G::SchematicPrints => match doc::print_settings(p, g) {
                                Ok(doc::PrintSettings::Schematic(v)) if v.physical.is_some() => {
                                    "[Project Physical Documents]".into()
                                }
                                Ok(doc::PrintSettings::Schematic(v)) if v.sheets.is_empty() => {
                                    "All SCH Documents".into()
                                }
                                Ok(doc::PrintSettings::Schematic(v)) => v
                                    .sheets
                                    .iter()
                                    .map(|id| {
                                        s.schematic
                                            .sheets
                                            .iter()
                                            .find(|sh| sh.id == *id)
                                            .map_or("Missing", |sh| sh.name.as_str())
                                    })
                                    .collect::<Vec<_>>()
                                    .join(", "),
                                _ => "Invalid source".into(),
                            },
                            G::Bom
                            | G::Consolidated
                            | G::Variants
                            | G::Pdf
                            | G::Erc
                            | G::CopyFiles => "[Project]".into(),
                            _ => "[PCB Document]".into(),
                        };
                        label(ui, source_width, &source);
                        if !g.compatible(pdf) {
                            ui.weak("—").on_hover_text("Select a compatible container");
                            return;
                        }
                        let position = f.links.iter().position(|k| *k == g);
                        let mut enabled = position.is_some();
                        if ui
                            .checkbox(&mut enabled, "")
                            .on_hover_text("Enabled for this container")
                            .changed()
                        {
                            let mut links = f.links.clone();
                            if enabled {
                                links.push(g)
                            } else {
                                links.retain(|k| *k != g)
                            }
                            self.apply_output(SetLinks { links });
                        }
                        if let Some(i) = position {
                            let ordinal = ui
                                .button(
                                    egui::RichText::new(format!("#{}", i + 1))
                                        .strong()
                                        .color(green),
                                )
                                .on_hover_text("Double-click to change order");
                            ports.push(ordinal.rect.right_center());
                            if ordinal.double_clicked() {
                                self.output_ui.order = self.revision.map(|r| (r, i, i + 1));
                            }
                        }
                    })
                });
                if selected {
                    ui.horizontal_wrapped(|ui| {
                        if options(g) && ui.small_button("Configure…").clicked() {
                            self.output_ui.configure = Some(g);
                        }
                        if pdf && g == G::Bom && ui.small_button("Preview PDF").clicked() {
                            self.open_print(p, g);
                        }
                        if g.removable() && ui.small_button("Remove").clicked() {
                            self.apply_output(Remove { generator: g });
                        }
                        ui.small(if pdf && g.compatible(pdf) {
                            doc::output_name(g).to_string()
                        } else {
                            planned(s, g)
                        });
                    });
                }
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
                        if g == G::Gerber && !j.gerber_layers.iter().any(|l| l.ends_with("_paste"))
                        {
                            ui.label("No paste layers · base artwork");
                        } else if g == G::Gerber && !v.vary_paste {
                            ui.label("Paste variation disabled · base stencil");
                        } else if let Err(e) = eda_engine::variants::check_alternates(s, v) {
                            ui.colored_label(Color32::DARK_RED, e);
                        }
                    }
                }
                if self.output_ui.configure == Some(g) && g == G::CopyFiles {
                    self.output_ui.configure = None;
                    self.prompt_output(ConfigureCopies {
                        files: p.copies.clone(),
                    });
                } else if self.output_ui.configure == Some(g)
                    && matches!(g, G::FabTests | G::AssemblyTests)
                {
                    use eda_engine::testpoints::Stage;
                    self.output_ui.configure = None;
                    self.open_probe_report(
                        if g == G::FabTests {
                            Stage::Fabrication
                        } else {
                            Stage::Assembly
                        },
                        true,
                    );
                } else if self.output_ui.configure == Some(g) && g.print() {
                    self.output_ui.configure = None;
                    self.open_print(p, g);
                } else if self.output_ui.configure == Some(g) && matches!(g, G::PickPlace | G::Bom)
                {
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
                            G::Erc|G::Drc=>{ui.label(if g==G::Drc{"Whole board · current design rules"}else{"Whole project · current electrical rules"});ui.label("Enable for this container to run the check and write JSON. ERC alone cannot pass board validation.");}
                            G::Fabrication => self.fabrication_controls(ui, s),
                            G::Pdf => self.documentation_job(ui, s),
                            _ => (),
                        }
                    });
                }
            }
        }
        ports
    }
    fn output_dialog(&mut self, ui: &mut egui::Ui, p: &Profile, job: &str, s: &ProjectState) {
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
            let adding = matches!(edit, AddPdf { .. });
            let delete = matches!(edit, DeleteJob { .. } | DeleteFolder { .. });
            match &mut edit {
                AddJob { name } | DuplicateJob { name } | RenameJob { name } => {
                    ui.heading("Profile name");
                    ui.text_edit_singleline(name);
                }
                ConfigureCopies { files } => {
                    ui.heading("Copy Files");
                    ui.label("Literal project-relative paths · preserve directories");
                    let mut remove = None;
                    egui::ScrollArea::vertical()
                        .max_height(290.)
                        .show(ui, |ui| {
                            for (i, n) in files.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(n);
                                    if ui.button("Remove").clicked() {
                                        remove = Some(i)
                                    }
                                });
                            }
                        });
                    if let Some(i) = remove {
                        files.remove(i);
                    }
                    if ui.button("Add file").clicked() {
                        files.push(String::new())
                    }
                    if ui.button("Browse…").clicked() {
                        let root = self.client.record.manifest_path.parent().unwrap();
                        if let Some(paths) = rfd::FileDialog::new().set_directory(root).pick_files()
                        {
                            for path in paths {
                                if let Some(n) = path.strip_prefix(root).ok().and_then(Path::to_str)
                                {
                                    files.push(n.replace(std::path::MAIN_SEPARATOR, "/"))
                                } else {
                                    self.output_ui.error =
                                        "Copy external resources into the project first".into()
                                }
                            }
                        }
                    }
                }
                DeleteJob { .. } => {
                    ui.heading(format!("Delete job {job}?"));
                }
                DeleteFolder { .. } => {
                    ui.heading(format!("Delete container {} from job?", f.name));
                }
                AddPdf {
                    name,
                    child,
                    settings,
                }
                | DuplicatePdf {
                    name,
                    child,
                    settings,
                }
                | ChangePdf {
                    name,
                    child,
                    settings,
                } => {
                    let mut draft = f.clone();
                    if adding {
                        draft.links.clear();
                    }
                    draft.name = name.clone();
                    draft.child = child.clone();
                    draft.pdf = Some(settings.clone());
                    pdf_settings(ui, s, &self.output_dir, rev, &mut draft);
                    *name = draft.name;
                    *child = draft.child;
                    *settings = draft.pdf.unwrap();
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

fn pdf_settings(
    ui: &mut egui::Ui,
    s: &ProjectState,
    root: &str,
    rev: ProjectRevision,
    draft: &mut eda_model::outputs::Folder,
) {
    let name = &mut draft.name;
    let child = &mut draft.child;
    let settings = draft.pdf.as_mut().unwrap();
    ui.heading("PDF Settings");
    ui.strong("Output Management");
    ui.label("Container name");
    ui.text_edit_singleline(name);
    ui.horizontal(|ui| {
        ui.selectable_value(&mut settings.release_managed, true, "Release Managed");
        ui.selectable_value(&mut settings.release_managed, false, "Manually Managed");
    });
    ui.label("Subfolder (blank for root)");
    ui.text_edit_singleline(child);
    ui.label("Filename");
    ui.radio_value(
        &mut settings.separate,
        false,
        "Collate outputs into a single file",
    );
    ui.add_enabled(
        !settings.separate,
        egui::TextEdit::singleline(&mut settings.filename),
    );
    ui.radio_value(
        &mut settings.separate,
        true,
        "Separate file for each output using output name",
    );
    ui.small(
        "Use {ProjectName} or {ContainerName}. {VariantName} only in a uniform separate subfolder.",
    );

    if draft.name.trim().is_empty() {
        ui.label("Enter a container name to preview the PDF path.");
        return;
    }
    ui.strong("Preview");
    match doc::pdf_paths(s, draft) {
        Ok((dir, files)) => {
            let mut expanded = draft.clone();
            expanded.child = dir;
            match eda_engine::export::directory(Path::new(root), &expanded, rev) {
                Ok(dir) => {
                    let path = Path::new(root).join(dir);
                    ui.label(path.display().to_string());
                    for file in files {
                        ui.add(
                            egui::Button::new((surface::gutter("PDF"), file))
                                .frame(false)
                                .sense(Sense::hover()),
                        );
                    }
                }
                Err(e) => {
                    ui.colored_label(Color32::LIGHT_RED, e.to_string());
                }
            }
        }
        Err(e) => {
            ui.colored_label(Color32::LIGHT_RED, e.to_string());
        }
    }
}

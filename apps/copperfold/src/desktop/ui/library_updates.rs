use super::*;
use crate::desktop::surface;
use eda_engine::{
    component_library::{Entry, updates::*},
    generic,
};

#[derive(Default)]
pub(super) struct Dialog {
    project: ProjectView,
    revision: Option<ProjectRevision>,
    directory: String,
    scanned: String,
    query: String,
    entries: Vec<Entry>,
    rows: Vec<Row>,
    edits: HashMap<Id, Action>,
    focus: Option<Id>,
    error: String,
    trial: Option<Box<(Review, ProjectState)>>,
    page: usize,
    complete: bool,
}
fn load(directory: &str) -> anyhow::Result<Vec<Entry>> {
    if directory.trim().is_empty() {
        return Ok(vec![]);
    }
    let mut paths = vec![];
    for file in std::fs::read_dir(directory.trim())? {
        let file = file?;
        if file.file_type()?.is_file()
            && file
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("edarev"))
        {
            paths.push(file.path());
        }
    }
    paths.sort();
    paths
        .iter()
        .map(|p| offline::read_entry(p).map_err(|e| anyhow::anyhow!("{} · {e}", p.display())))
        .collect()
}
fn update(entry: usize) -> Action {
    Action::Update {
        entry,
        keep_value: false,
        keep_mode: false,
        keep_ratings: false,
    }
}
impl Dialog {
    fn refresh(&mut self, s: &ProjectState, rev: ProjectRevision) {
        self.revision = Some(rev);
        self.scanned.clone_from(&self.directory);
        self.error.clear();
        self.trial = None;
        self.edits.clear();
        self.entries.clear();
        self.rows.clear();
        self.page = 0;
        match load(&self.directory).and_then(|entries| Ok((scan(s, &entries)?, entries))) {
            Ok((rows, entries)) => {
                self.rows = rows;
                self.entries = entries;
                if !self.rows.iter().any(|r| Some(r.component_id) == self.focus) {
                    self.focus = self.rows.first().map(|r| r.component_id);
                }
            }
            Err(e) => {
                self.focus = None;
                self.error = format!("{e:#}");
            }
        }
    }
    fn plan(&self) -> Plan {
        let mut plan = Plan::default();
        let mut indices = HashMap::new();
        for row in &self.rows {
            let component_id = row.component_id;
            if let Some(mut action) = self.edits.get(&component_id).cloned() {
                if let Action::Update { entry, .. } = &mut action {
                    *entry = *indices.entry(*entry).or_insert_with(|| {
                        plan.entries.push(self.entries[*entry].clone());
                        plan.entries.len() - 1
                    });
                }
                plan.edits.push(Edit {
                    component_id,
                    action,
                });
            }
        }
        plan
    }
    fn select(&mut self, ui: &mut egui::Ui, s: &ProjectState, rev: ProjectRevision) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Library folder");
            let path = ui.add(
                egui::TextEdit::singleline(&mut self.directory)
                    .desired_width(330.)
                    .hint_text("Folder containing .edarev files"),
            );
            let mut rescan = path.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Browse…").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                self.directory = p.display().to_string();
                rescan = true;
            }
            if ui.button("Scan").clicked() || rescan {
                self.refresh(s, rev);
            }
            ui.label(format!(
                "{} revisions · {} instances",
                self.entries.len(),
                self.rows.len()
            ));
        });
        if self.scanned != self.directory {
            ui.label("Scan the new folder to refresh the list and reset your selection.");
            return;
        }
        ui.horizontal_wrapped(|ui|{
            ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Filter sheet, reference or status"));
            if ui.button("Select unmodified updates").on_hover_text("Across all sheets, including filtered rows. Skips missing originals and local edits.").clicked(){
                for r in &self.rows{
                    if !r.modified && r.status=="Update available" && let Some(i)=r.successor {
                        self.edits.entry(r.component_id).or_insert_with(||update(i));
                    }
                }
            }
            if ui.button("Clear selection").clicked(){self.edits.clear();}
            ui.strong(format!("{} selected",self.edits.len()));
        });
        let filter = self.query.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("instances")
            .max_height(215.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("instances").striped(true).show(ui, |ui| {
                    for col in [
                        "Apply",
                        "References",
                        "Sheet",
                        "Revision",
                        "Source status",
                        "Action",
                    ] {
                        ui.strong(col);
                    }
                    ui.end_row();
                    for r in &self.rows {
                        let refs = r.references.join(", ");
                        if !format!("{} {} {}", refs, r.sheet, r.status)
                            .to_lowercase()
                            .contains(&filter)
                        {
                            continue;
                        }
                        let id = r.component_id;
                        let mut selected = self.edits.contains_key(&id);
                        if ui
                            .add_enabled(
                                selected || r.successor.is_some(),
                                egui::Checkbox::without_text(&mut selected),
                            )
                            .changed()
                        {
                            self.focus = Some(id);
                            if let Some(i) = r.successor.filter(|_| selected) {
                                self.edits.insert(id, update(i));
                            } else {
                                self.edits.remove(&id);
                            }
                        }
                        if ui.selectable_label(self.focus == Some(id), refs).clicked() {
                            self.focus = Some(id);
                        }
                        ui.label(&r.sheet);
                        ui.label(r.revision.map_or("—".into(), |n| format!("r{n}")));
                        if r.modified {
                            ui.colored_label(Color32::ORANGE, format!("{} · edited", r.status));
                        } else {
                            ui.label(&r.status);
                        }
                        ui.label(match self.edits.get(&id) {
                            Some(Action::Update { .. }) => "Update",
                            Some(Action::Replace { .. }) => "Replace",
                            None => "—",
                        });
                        ui.end_row();
                    }
                });
            });
        ui.separator();
        if ui
            .add_enabled(!self.edits.is_empty(), egui::Button::new("Review Changes…"))
            .clicked()
        {
            self.error.clear();
            self.page = 0;
            match preview(s, rev, &self.plan()) {
                Ok(t) => self.trial = Some(Box::new(t)),
                Err(e) => self.error = format!("{e:#}"),
            }
        }
        let Some(id) = self.focus else { return };
        let Some(c) = s.schematic.components.iter().find(|c| c.id == id) else {
            return;
        };
        let Some(old) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id) else {
            return;
        };
        ui.strong(format!("{}   {}   {}", c.designator, old.name, c.value));
        if c.package_id.is_some() || c.part_options.lock_part {
            ui.label("Locked and multi-part components require separate package review.");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(i) = self
                .rows
                .iter()
                .find(|r| r.component_id == id)
                .and_then(|r| r.successor)
                && ui
                    .button(format!(
                        "Use r{} · {}",
                        self.entries[i].identity.number, self.entries[i].spec.value
                    ))
                    .clicked()
            {
                self.edits.insert(id, update(i));
            }
            if c.part_options.library_revision.is_none()
                && c.part_options.generic.is_some()
                && !self.entries.is_empty()
            {
                ui.menu_button("Link revision…", |ui| {
                    for (i, e) in self.entries.iter().enumerate() {
                        if ui
                            .button(format!(
                                "{} {} r{} · {}",
                                e.spec.family,
                                e.spec.value,
                                e.identity.number,
                                &e.identity.digest[..8]
                            ))
                            .clicked()
                        {
                            self.edits.insert(id, update(i));
                            ui.close();
                        }
                    }
                });
            }
            ui.menu_button("Replace Component…", |ui| {
                ui.label("Project symbols with matching pin count");
                for sym in &s.symbols.symbols {
                    if sym.unit.is_some() || sym.pins.len() != old.pins.len() {
                        continue;
                    }
                    let Some(src) = sym.import.as_ref() else {
                        continue;
                    };
                    if ui.button(&sym.name).clicked() {
                        self.edits.insert(
                            id,
                            Action::Replace {
                                symbol_id: sym.id,
                                footprint_id: src.footprint_id,
                                value: c.value.clone(),
                                pin_map: old
                                    .pins
                                    .iter()
                                    .map(|p| {
                                        (
                                            p.number.clone(),
                                            sym.pins
                                                .iter()
                                                .find(|q| p.number == q.number)
                                                .map(|q| q.number.clone())
                                                .unwrap_or_default(),
                                        )
                                    })
                                    .collect(),
                            },
                        );
                        ui.close();
                    }
                }
            });
            if self.edits.contains_key(&id) && ui.button("Exclude").clicked() {
                self.edits.remove(&id);
            }
        });
        match self.edits.get_mut(&id) {
            Some(Action::Update {
                entry,
                keep_value,
                keep_ratings,
                keep_mode,
            }) => {
                ui.label(format!(
                    "Proposed r{} · {}",
                    self.entries[*entry].identity.number, self.entries[*entry].spec.value
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.label("Keep local");
                    ui.checkbox(keep_value, "Value");
                    ui.checkbox(keep_ratings, "Ratings");
                    ui.checkbox(keep_mode, "Symbol mode");
                });
            }
            Some(Action::Replace {
                symbol_id,
                footprint_id,
                value,
                pin_map,
            }) => {
                let sym = s
                    .symbols
                    .symbols
                    .iter()
                    .find(|v| v.id == *symbol_id)
                    .unwrap();
                let src = sym.import.as_ref().unwrap();
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&sym.name);
                    ui.label("Value");
                    ui.text_edit_singleline(value);
                    egui::ComboBox::from_label("Footprint")
                        .selected_text(
                            s.footprints
                                .footprints
                                .iter()
                                .find(|v| v.id == *footprint_id)
                                .map_or("Missing", |f| f.name.as_str()),
                        )
                        .show_ui(ui, |ui| {
                            for f in &s.footprints.footprints {
                                if src.footprint_id == f.id
                                    || src.alternate_footprint_ids.contains(&f.id)
                                {
                                    ui.selectable_value(footprint_id, f.id, &f.name);
                                }
                            }
                        });
                });
                ui.label("Confirm old -> new terminal assignments. Replacement clears the library link and part requirements.");
                egui::ScrollArea::vertical()
                    .max_height(115.)
                    .id_salt("mapping")
                    .show(ui, |ui| {
                        for p in &old.pins {
                            let number = pin_map.entry(p.number.clone()).or_default();
                            ui.horizontal(|ui| {
                                ui.label(format!("{} {} ->", p.number, p.name));
                                egui::ComboBox::from_id_salt(p.id)
                                    .selected_text(
                                        sym.pins
                                            .iter()
                                            .find(|q| q.number == *number)
                                            .map_or("Choose pin".into(), |q| {
                                                format!("{} {}", q.number, q.name)
                                            }),
                                    )
                                    .show_ui(ui, |ui| {
                                        for q in &sym.pins {
                                            ui.selectable_value(
                                                number,
                                                q.number.clone(),
                                                format!("{} {}", q.number, q.name),
                                            );
                                        }
                                    });
                            });
                        }
                    });
            }
            None => {
                ui.label("Choose a reference to review an update or replace it from the project library.");
            }
        }
    }
}

fn column(ui: &mut egui::Ui, s: &ProjectState, id: Id, x: &Summary, iec: bool) {
    ui.strong(format!("{} · {}", x.symbol, x.value));
    ui.label(format!("{} · {} · {}", x.footprint, x.orientation, x.mode));
    if let Some(c) = s.schematic.components.iter().find(|c| c.id == id)
        && let Some(sym) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id)
        && let Some(fp) = s
            .footprints
            .footprints
            .iter()
            .find(|v| Some(v.id) == c.footprint_id)
    {
        let display = generic::display_symbol(sym, c.part_options.symbol_mode.iec(iec));
        super::super::library::preview_models(ui, &display, fp, &mut None);
        if display.artwork.is_empty() {
            ui.small("No library artwork · pin positions shown");
        }
    }
    ui.label(&x.models);
    if let Some(r) = &x.ratings {
        ui.label(format!(
            "{} · {} ppm · {} mW · {} mV · {} mA · {} ppm/K (0 unspecified)",
            r.construction, r.tolerance_ppm, r.power_mw, r.voltage_mv, r.current_ma, r.tempco_ppm
        ));
    }
    for (k, v) in &x.parameters {
        ui.label(format!("{k} = {v}"));
    }
    ui.strong("ActiveBOM");
    for line in &x.sourcing {
        ui.label(line);
    }
    ui.strong("Pad · (X, Y) · size · hole in mm");
    for land in &x.lands {
        ui.label(land);
    }
    ui.strong("Pin -> pad");
    for pin in &x.terminals {
        ui.label(pin);
    }
}
impl DesktopApp {
    pub(super) fn open_updates(&mut self, id: Option<Id>) {
        if let Some(rev) = self.revision {
            let mut d = Dialog {
                focus: id,
                directory: if id.is_some() {
                    String::new()
                } else {
                    self.offline.directory.clone()
                },
                ..Default::default()
            };
            let Some(project) = d.project.get(self, rev) else {
                return;
            };
            d.refresh(&project, rev);
            self.library_updates = Some(d);
        }
    }
    pub(super) fn library_update_dialog(&mut self, ctx: &egui::Context) {
        let (Some(mut d), Some(rev)) = (self.library_updates.take(), self.revision) else {
            return;
        };
        let Some(project) = d.project.get(self, rev) else {
            return;
        };
        let s = project.as_ref();
        let mut close = false;
        let mut apply = false;
        let mut eco = false;
        let mut bom = false;
        let modal=surface::dialog(ctx,"library updates").show(ctx,|ui|{
            ui.set_width((ctx.content_rect().width()-80.).clamp(370.,930.));
            if !d.complete {ui.set_height((ctx.content_rect().height()-75.).clamp(300.,640.));}
            ui.horizontal(|ui|{
                ui.heading("Update From Libraries");
                if ui.button(if d.complete{"Close"}else{"Cancel"}).clicked(){close=true;}
            });
            ui.separator();
            if d.revision!=Some(rev){
                ui.label("Project changed. Scan again to rebuild the selection.");
                if ui.button("Rescan").clicked(){d.complete=false;d.refresh(s,rev);}
                return;
            }
            if d.complete{
                ui.label(format!("Updated {} component(s) in one undoable edit. PCB unchanged. Save All to keep the changes.",d.edits.len()));
                ui.horizontal(|ui|{
                    eco=ui.button("Review PCB ECO…").clicked();
                    bom=ui.button("ActiveBOM…").clicked();
                });
                return;
            }
            if !d.error.is_empty(){ui.colored_label(Color32::ORANGE,&d.error);}
            content(ui, &mut d, s, rev, self.preferences.iec_symbols, &mut apply);
        });
        if !d.directory.is_empty() && d.directory == d.scanned && d.error.is_empty() {
            self.offline.directory.clone_from(&d.directory);
        }
        if apply && !close {
            if self.execute_result(Command::UpdateFromLibraries {
                plan: Box::new(d.plan()),
            }) {
                d.complete = true;
                d.trial = None;
                d.revision = self.revision;
            } else {
                d.error = self.status.clone();
            }
        }
        if eco {
            self.propose();
        } else if bom {
            self.bom = Some(Default::default());
        } else if !close && !modal.should_close() {
            self.library_updates = Some(d);
        }
    }
}

fn content(
    ui: &mut egui::Ui,
    d: &mut Dialog,
    s: &ProjectState,
    rev: ProjectRevision,
    iec: bool,
    apply: &mut bool,
) {
    if let Some(t) = &d.trial {
        let (review, trial) = t.as_ref();
        let mut back = false;
        ui.horizontal_wrapped(|ui| {
            back = ui.button("Back").clicked();
            ui.strong(format!("Review {} of {}", d.page + 1, review.changes.len()));
            if ui
                .add_enabled(d.page > 0, egui::Button::new("Previous"))
                .clicked()
            {
                d.page -= 1;
            }
            if ui
                .add_enabled(d.page + 1 < review.changes.len(), egui::Button::new("Next"))
                .clicked()
            {
                d.page += 1;
            }
            *apply = ui.button("Apply Changes").clicked();
        });
        ui.label(format!("Whole project · ERC findings {} -> {} · ECO rows {} -> {} · {} routes at risk · {} wires changed",review.erc_before,review.erc_after,review.eco_before,review.eco_after,review.routes_at_risk.len(),review.changed_wires));
        let change = &review.changes[d.page];
        let id = change.component_id;
        if let Some(r) = d.rows.iter().find(|r| r.component_id == id) {
            ui.strong(format!("{} · {}", r.sheet, r.references.join(", ")));
        }
        egui::ScrollArea::vertical()
            .id_salt(("compare", id))
            .max_height((ui.ctx().content_rect().height() - 240.).max(190.))
            .show(ui, |ui| {
                if let Action::Replace { pin_map, .. } = &d.edits[&id] {
                    ui.label(format!(
                        "Terminal mapping · {}",
                        pin_map
                            .iter()
                            .map(|(a, b)| format!("{a} -> {b}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                for note in &change.notes {
                    ui.label(note);
                }
                ui.columns(2, |cols| {
                    cols[0].heading("Current");
                    cols[1].heading("Proposed");
                    column(&mut cols[0], s, id, &change.before, iec);
                    column(&mut cols[1], trial, id, &change.after, iec);
                });
            });
        if back {
            d.trial = None;
            d.error.clear();
        }
    } else {
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 155.).max(210.))
            .show(ui, |ui| d.select(ui, s, rev));
    }
}

// The editor projects a single sheet into state. Cache the complete project only
// while the modal is open and discard the snapshot on a session revision change.
#[derive(Default)]
pub(super) struct ProjectView(Option<(ProjectRevision, std::sync::Arc<ProjectState>)>);
impl ProjectView {
    pub(super) fn get(
        &mut self,
        app: &DesktopApp,
        rev: ProjectRevision,
    ) -> Option<std::sync::Arc<ProjectState>> {
        if let Some((key, project)) = &self.0
            && *key == rev
        {
            return Some(project.clone());
        }
        let mut project = app.state.clone()?;
        if let Some(full) = &app.documents.full_schematic {
            project.schematic.clone_from(full);
        }
        let project = std::sync::Arc::new(project);
        self.0 = Some((rev, project.clone()));
        Some(project)
    }
}

#[test]
fn library_and_bom_include_the_inactive_sheet() {
    use eda_engine::{Coordinate, Engine};
    use eda_model::Unit;
    let mut e = Engine::new(eda_engine::fixture::empty_project("Review"));
    let parent = e.snapshot().schematic.sheets[0].id;
    let position = Coordinate {
        x: "30".into(),
        y: "45".into(),
        unit: Unit::Millimeter,
    };
    let child = e
        .execute(
            e.revision(),
            Command::AddChildSheet {
                parent,
                name: "Driver".into(),
                position: position.clone(),
            },
        )
        .unwrap()
        .changed_object_ids[0];
    e.execute(
        e.revision(),
        Command::PutGeneric {
            spec: Box::new(generic::family("relay").unwrap().draft()),
            target: generic::Target::Place {
                sheet_id: child,
                designator: "K1".into(),
                position,
                rotation: 0,
                mirrored: false,
                cut_wire: None,
            },
        },
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("review.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.open_updates(None);
    let d = app.library_updates.as_ref().unwrap();
    assert_eq!(d.rows.len(), 1);
    assert_eq!(d.rows[0].sheet, "Driver");
    let project = ProjectView::default()
        .get(&app, app.revision.unwrap())
        .unwrap();
    assert_eq!(eda_engine::assembly::bom_for(&project, None, true).len(), 1);
}

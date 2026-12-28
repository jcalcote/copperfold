mod chooser;
use super::*;
use crate::desktop::surface;
use chooser::Chooser;
use eda_engine::{
    component_library::{Entry, updates::*},
    generic,
};

type TypeKey = (Id, Option<String>);
fn all<T: std::hash::Hash + Eq>(
    ui: &mut egui::Ui,
    selected: &mut HashSet<T>,
    options: impl Iterator<Item = T>,
) -> bool {
    if ui.button("All On").clicked() {
        selected.extend(options);
        ui.close();
        true
    } else if ui.button("All Off").clicked() {
        selected.clear();
        ui.close();
        true
    } else {
        false
    }
}
fn displayed_status(r: &Row) -> std::borrow::Cow<'_, str> {
    if r.modified {
        format!("{} · edited", r.status).into()
    } else {
        r.status.as_str().into()
    }
}
fn matches_filter(r: &Row, filter: &str) -> bool {
    format!(
        "{} {} {} {}",
        r.references.join(", "),
        r.paths.join(" "),
        r.sheet,
        displayed_status(r)
    )
    .to_lowercase()
    .contains(filter)
}
fn restore(entry: usize) -> Action {
    Action::Restore {
        entry,
        keep_value: false,
        keep_mode: false,
        keep_ratings: false,
    }
}
#[derive(Default)]
pub(super) struct Dialog {
    project: ProjectView,
    chooser: Option<Chooser>,
    nets: Option<HashMap<(Id, Id), String>>,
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
    sheets: HashSet<Id>,
    keys: HashMap<Id, TypeKey>,
    placed: HashMap<Id, (String, String)>,
    names: HashMap<TypeKey, String>,
    types: HashSet<TypeKey>,
    captured: HashSet<Id>,
    selected_only: bool,
    restricted: bool,
    refine: bool,
    page: usize,
    complete: bool,
    item_manager: bool,
    approvals: std::collections::BTreeMap<Id, String>,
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
                .is_some_and(|ext| eda_format::native::REVISION.matches(ext))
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
        self.chooser = None;
        self.nets = None;
        self.revision = Some(rev);
        self.scanned.clone_from(&self.directory);
        self.error.clear();
        self.trial = None;
        self.approvals.clear();
        self.edits.clear();
        self.entries.clear();
        self.rows.clear();
        self.page = 0;
        self.query.clear();
        self.keys.clear();
        self.names.clear();
        self.placed.clear();
        self.types.clear();
        self.sheets = s.schematic.sheets.iter().map(|sheet| sheet.id).collect();
        for c in &s.schematic.components {
            let source = c.part_options.library_revision.as_deref();
            let key = (c.symbol_id, source.map(|r| r.digest.clone()));
            let name = s
                .symbols
                .symbols
                .iter()
                .find(|sym| sym.id == c.symbol_id)
                .map_or("Missing", |sym| sym.name.as_str());
            self.names.insert(
                key.clone(),
                format!(
                    "{name} · {}",
                    source.map_or("Project".into(), |r| format!(
                        "{:.8} r{}",
                        r.family_id.to_string(),
                        r.number
                    ))
                ),
            );
            self.placed.insert(c.id, (name.to_owned(), c.value.clone()));
            self.types.insert(key.clone());
            self.keys.insert(c.id, key);
        }
        match load(&self.directory).and_then(|entries| Ok((scan(s, &entries)?, entries))) {
            Ok((rows, entries)) => {
                self.rows = rows;
                self.entries = entries;
                self.retain_scope();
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
    fn allowed(&self, r: &Row) -> bool {
        !self.selected_only || self.captured.contains(&r.component_id)
    }
    fn in_scope(&self, r: &Row) -> bool {
        self.allowed(r)
            && self.sheets.contains(&r.sheet_id)
            && self.types.contains(&self.keys[&r.component_id])
    }
    fn retain_scope(&mut self) {
        let mut edits = std::mem::take(&mut self.edits);
        edits.retain(|id, _| {
            self.rows
                .iter()
                .any(|r| r.component_id == *id && self.in_scope(r))
        });
        self.edits = edits;
        if !self
            .rows
            .iter()
            .any(|r| Some(r.component_id) == self.focus && self.in_scope(r))
        {
            self.focus = self
                .rows
                .iter()
                .find(|r| self.in_scope(r))
                .map(|r| r.component_id);
        }
        self.error.clear();
    }
    fn plan(&self) -> Plan {
        Plan {
            entries: self.entries.clone(),
            edits: self
                .rows
                .iter()
                .filter(|r| self.in_scope(r))
                .filter_map(|r| {
                    let component_id = r.component_id;
                    Some(Edit {
                        component_id,
                        action: self.edits.get(&component_id)?.clone(),
                    })
                })
                .collect(),
        }
    }
    fn scope(&mut self, ui: &mut egui::Ui, s: &ProjectState, rev: ProjectRevision) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Library folder");
            let path = ui.add(
                egui::TextEdit::singleline(&mut self.directory)
                    .id(egui::Id::unique("library updates folder"))
                    .desired_width(350.)
                    .hint_text("Folder containing .cfrev files"),
            );
            let mut rescan = path.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if path.changed() {
                self.edits.clear();
                self.rows.clear();
                self.entries.clear();
                self.revision = None;
                self.error.clear();
            }
            if ui.button("Browse…").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                self.directory = p.display().to_string();
                rescan = true;
            }
            if ui.button("Scan").clicked() || rescan {
                self.refresh(s, rev);
            }
            ui.label(format!("{} source files", self.entries.len()));
        });
        if self.revision.is_none() {
            ui.label("Scan to refresh the list. A new scan clears pending changes.");
            return;
        }
        if self.entries.is_empty() {
            ui.label("No .cfrev sources loaded. Choose a library folder or continue for project replacements.");
        }
        ui.separator();
        let mut changed = false;
        ui.columns(2,|cols|{
            let left=&mut cols[0];
            left.strong("Schematic documents");
            egui::ScrollArea::vertical().id_salt("scope sheets").max_height(200.).auto_shrink([false,true]).show(left,|ui|{
                for sheet in &s.schematic.sheets{
                    let n=self.rows.iter().filter(|r|r.sheet_id==sheet.id&&self.allowed(r)).count();
                    let mut on=self.sheets.contains(&sheet.id);
                    let check=ui.checkbox(&mut on,format!("{}  ({n})",sheet.name)).on_hover_text(sheet.id.to_string());
                    if check.changed(){
                        if on {self.sheets.insert(sheet.id);} else {self.sheets.remove(&sheet.id);}
                        changed=true;
                    }
                    check.context_menu(|ui|changed|=all(ui,&mut self.sheets,s.schematic.sheets.iter().map(|s|s.id)));
                }
            });
            left.separator();
            left.strong("Settings");
            changed|=left.add_enabled(!self.restricted&&!self.captured.is_empty(),egui::Checkbox::new(&mut self.selected_only,format!("Selected Parts Only ({})",self.captured.len()))).changed();
            left.label("Update each shared component once. All physical references on its channels will change.");
            left.label("Right-click a sheet or type for All On / All Off. Narrowing scope removes excluded changes.");
            let mut groups=std::collections::BTreeMap::<_,Vec<_>>::new();
            for r in &self.rows {
                if self.allowed(r)&&self.sheets.contains(&r.sheet_id){
                    let key=self.keys[&r.component_id].clone();
                    groups.entry((&self.names[&key],key)).or_default().push(r);
                }
            }
            let right=&mut cols[1];
            right.strong(format!("Component types and sources ({})",groups.len()));
            egui::ScrollArea::vertical().id_salt("scope types").max_height(305.).auto_shrink([false,true]).show(right,|ui|{
                for ((name,key),rows) in &groups{
                    let mut on=self.types.contains(key);
                    let n=rows.iter().filter(|r|r.successor.is_some()).count();
                    let check=ui.checkbox(&mut on,format!("{name}   ·   {} placed   ·   {n} updates",rows.len())).on_hover_text(format!("Symbol {} · {}",key.0,key.1.as_deref().unwrap_or("Unlinked")));
                    if check.changed(){
                        if on {self.types.insert(key.clone());} else {self.types.remove(key);}
                        changed=true;
                    }
                    check.context_menu(|ui|changed|=all(ui,&mut self.types,groups.keys().map(|(_,key)|key.clone())));
                }
            });
        });
        if changed {
            self.retain_scope();
        }
    }
    fn choose(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui|{
            if ui.button("Select unmodified updates").on_hover_text("All in scope, including filtered rows. Skips missing originals and local edits.").clicked(){
                for r in &self.rows{
                    if self.in_scope(r)&&!r.modified&&r.status=="Update available"&&let Some(i)=r.successor {
                        self.edits.entry(r.component_id).or_insert_with(||update(i));
                    }
                }
                self.error.clear();
            }
            if ui.button("Clear selection").clicked(){self.edits.clear();self.error.clear();}
        });
    }
    fn instances(&mut self, ui: &mut egui::Ui, s: &ProjectState) {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text("Filter sheet, reference or status"),
            );
            self.choose(ui);
        });
        let filter = self.query.to_lowercase();
        let rows = self
            .rows
            .iter()
            .filter(|r| self.in_scope(r) && matches_filter(r, &filter))
            .map(|r| r.component_id)
            .collect::<HashSet<_>>();
        if !self.focus.is_some_and(|id| rows.contains(&id)) {
            self.focus = self
                .rows
                .iter()
                .find(|r| rows.contains(&r.component_id))
                .map(|r| r.component_id);
        }
        egui::ScrollArea::both()
            .id_salt("instances")
            .max_height(200.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("instances").striped(true).show(ui, |ui| {
                    for col in [
                        "Update",
                        "References",
                        "Sheet",
                        "Current Settings",
                        "New Settings",
                        "Source status",
                        "Action",
                    ] {
                        ui.strong(col);
                    }
                    ui.end_row();
                    for r in self.rows.iter().filter(|r| rows.contains(&r.component_id)) {
                        let id = r.component_id;
                        let mut selected = self.edits.contains_key(&id);
                        let default = r.successor.map(update).or_else(|| r.restore.map(restore));
                        if ui
                            .add_enabled(
                                selected || default.is_some(),
                                egui::Checkbox::without_text(&mut selected),
                            )
                            .changed()
                        {
                            self.focus = Some(id);
                            if let Some(a) = default.filter(|_| selected) {
                                self.edits.insert(id, a);
                            } else {
                                self.edits.remove(&id);
                            }
                        }
                        if ui
                            .selectable_label(self.focus == Some(id), r.references.join(", "))
                            .on_hover_text(id.to_string())
                            .clicked()
                        {
                            self.focus = Some(id);
                        }
                        ui.label(if r.paths.len() > 1 {
                            format!("{} · {}", r.sheet, r.paths.join(", "))
                        } else {
                            r.sheet.clone()
                        });
                        let (symbol, value) = &self.placed[&id];
                        ui.label(format!(
                            "{symbol} {value} {}",
                            r.revision.map_or(String::new(), |n| format!("r{n}"))
                        ));
                        let target = match self.edits.get(&id) {
                            Some(Action::Update { entry, .. } | Action::Restore { entry, .. }) => {
                                Some(*entry)
                            }
                            Some(Action::Replace { .. }) => None,
                            None => r.successor.or(r.restore),
                        };
                        ui.label(target.map_or("—".into(), |i| {
                            let e = &self.entries[i];
                            format!("{} {} r{}", e.spec.family, e.spec.value, e.identity.number)
                        }));
                        if r.modified {
                            ui.colored_label(Color32::ORANGE, displayed_status(r).as_ref());
                        } else {
                            ui.label(displayed_status(r).as_ref());
                        }
                        ui.label(match self.edits.get(&id) {
                            Some(Action::Update { .. }) if r.revision.is_none() => "Adopt",
                            Some(Action::Update { .. }) => "Update",
                            Some(Action::Restore { .. }) => "Restore",
                            Some(Action::Replace { .. }) => "Replace",
                            None => "—",
                        });
                        ui.end_row();
                    }
                });
            });
        ui.separator();
        let Some(id) = self.focus else { return };
        let Some(c) = s.schematic.components.iter().find(|c| c.id == id) else {
            return;
        };
        let Some(old) = s.symbols.symbols.iter().find(|v| v.id == c.symbol_id) else {
            return;
        };
        ui.strong(format!("{}   {}   {}", c.designator, old.name, c.value));
        if c.package_id.is_some() || c.part_options.lock_part || c.part_options.locked {
            ui.label("Locked and multi-part components require separate package review.");
            return;
        }
        let row = self.rows.iter().find(|r| r.component_id == id).unwrap();
        match row.status.as_str() {
            "Missing revision" | "Missing step or other branch" | "Conflicting successors" => {
                ui.label("Scan a folder with the original and a single direct successor, or exclude this row.");
            }
            "Update · original missing" => {
                ui.label("Original missing. Check local values manually before selecting.");
            }
            _ => {}
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(i) = row.restore
                && ui
                    .button(format!(
                        "Restore linked r{}",
                        self.entries[i].identity.number
                    ))
                    .clicked()
            {
                self.edits.insert(id, restore(i));
            }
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
                ui.menu_button("Adopt revision…", |ui| {
                    for (i, e) in self.entries.iter().enumerate() {
                        if let Err(err) = e.compare(s, Some(id)) {
                            ui.add_enabled(
                                false,
                                egui::Button::new(format!(
                                    "{} {} · {err}",
                                    e.spec.family, e.spec.value
                                )),
                            );
                            continue;
                        }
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
            if c.part_options.locked {
                ui.label("Unlock this component before replacement.");
            } else if ui
                .button("Choose manually…")
                .on_hover_text("Replace Component from the project library")
                .clicked()
            {
                self.chooser = Some(Chooser::new(s, c, old, false));
            }
            if self.edits.contains_key(&id) && ui.button("Exclude").clicked() {
                self.edits.remove(&id);
            }
        });
        match self.edits.get_mut(&id) {
            Some(
                Action::Restore {
                    entry,
                    keep_value,
                    keep_ratings,
                    keep_mode,
                }
                | Action::Update {
                    entry,
                    keep_value,
                    keep_ratings,
                    keep_mode,
                },
            ) => {
                ui.label(format!(
                    "Proposed r{} · {}",
                    self.entries[*entry].identity.number, self.entries[*entry].spec.value
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.label("Keep local");
                    ui.checkbox(keep_value, "Value");
                    ui.checkbox(keep_ratings, "Ratings");
                    ui.checkbox(keep_mode, "Symbol mode");
                    if ui.button("Reset defaults").clicked() {
                        *keep_mode = false;
                        *keep_value = false;
                        *keep_ratings = false;
                    }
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
                let nets = self.nets.get_or_insert_with(|| terminal_nets(s));
                let fp = |id| s.footprints.footprints.iter().find(|f| f.id == id);
                let title =
                    |f: &eda_model::Footprint| format!("{} · {:.8}", f.name, f.id.to_string());
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&sym.name).strong()).truncate())
                        .on_hover_text(sym.id.to_string());
                    ui.label("Proposed value");
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .desired_width(120.)
                            .id_salt(("value", id)),
                    );
                    egui::ComboBox::from_label("Footprint")
                        .width(180.)
                        .truncate()
                        .selected_text(fp(*footprint_id).map_or("Missing".into(), title))
                        .show_ui(ui, |ui| {
                            for f in chooser::linked(s, sym) {
                                ui.selectable_value(footprint_id, f.id, title(f))
                                    .on_hover_text(f.id.to_string());
                            }
                        });
                });
                ui.label("Confirm each terminal. Replacement clears the instance library link and requirements.");
                egui::ScrollArea::both()
                    .max_height(125.)
                    .id_salt(("mapping", id))
                    .show(ui, |ui| {
                        egui::Grid::new(("pins", id)).striped(true).show(ui, |ui| {
                            for title in ["Original pin", "Net", "Replacement pin", "Model pad"] {
                                ui.strong(title);
                            }
                            ui.end_row();
                            for p in &old.pins {
                                let number = pin_map.entry(p.number.clone()).or_default();
                                ui.label(format!(
                                    "{} {} · {:?}",
                                    p.number, p.name, p.electrical_type
                                ));
                                ui.add_sized(
                                    [180., 20.],
                                    egui::Label::new(
                                        nets.get(&(id, p.id)).map_or("—", String::as_str),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(nets.get(&(id, p.id)).cloned().unwrap_or_default());
                                let label = |q: &eda_model::schematic::Pin| {
                                    format!("{} {} · {:?}", q.number, q.name, q.electrical_type)
                                };
                                egui::ComboBox::from_id_salt((id, p.id))
                                    .selected_text(
                                        sym.pins
                                            .iter()
                                            .find(|q| q.number == *number)
                                            .map_or("Choose pin".into(), label),
                                    )
                                    .show_ui(ui, |ui| {
                                        for q in &sym.pins {
                                            ui.selectable_value(number, q.number.clone(), label(q));
                                        }
                                    });
                                if let Some(q) = sym.pins.iter().find(|q| q.number == *number) {
                                    for n in q.pad_numbers() {
                                        let pads: Vec<_> = fp(*footprint_id)
                                            .into_iter()
                                            .flat_map(|f| &f.pads)
                                            .filter(|pad| pad.number == *n)
                                            .map(|pad| pad.id.to_string())
                                            .collect();
                                        if pads.is_empty() {
                                            ui.colored_label(
                                                Color32::ORANGE,
                                                format!("Missing {n}"),
                                            );
                                        } else {
                                            ui.label(format!("{} · {:.8}", n, pads[0]))
                                                .on_hover_text(pads.join("\n"));
                                        }
                                    }
                                } else {
                                    ui.label("—");
                                }
                                ui.end_row();
                            }
                        });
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
    pub(super) fn update_selection(&self) -> HashSet<Id> {
        let Some(s) = &self.state else {
            return HashSet::new();
        };
        let schematic = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        let ids = self
            .selection
            .ids
            .iter()
            .chain(
                self.documents
                    .selections
                    .iter()
                    .filter(|(tab, _)| tab.is_schematic() && **tab != self.tab)
                    .flat_map(|(_, ids)| ids),
            )
            .copied()
            .collect::<HashSet<_>>();
        schematic
            .components
            .iter()
            .filter(|c| ids.contains(&c.id))
            .map(|c| c.id)
            .collect()
    }
    pub(super) fn item_manager(&mut self) {
        self.start_updates(None, false);
        if let Some(d) = &mut self.library_updates {
            d.refine = true;
            d.item_manager = true;
        }
    }
    pub(super) fn open_updates(&mut self, id: Option<Id>) {
        self.start_updates(id, false);
    }
    pub(super) fn start_updates(&mut self, id: Option<Id>, restricted: bool) {
        if let Some(rev) = self.revision {
            let mut d = Dialog {
                focus: id,
                captured: self.update_selection(),
                restricted,
                selected_only: restricted,
                refine: id.is_some(),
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
            if let Some(id) = id {
                let Some(c) = project.schematic.components.iter().find(|c| c.id == id) else {
                    return;
                };
                if d.focus != Some(id)
                    || c.part_options.locked
                    || c.part_options.lock_part
                    || c.package_id.is_some()
                {
                    self.status = "Replacement needs an unlocked single-part component.".into();
                    return;
                }
                let Some(old) = project.symbols.symbols.iter().find(|v| v.id == c.symbol_id) else {
                    return;
                };
                d.chooser = Some(Chooser::new(&project, c, old, true));
            }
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
        let choosing = d.chooser.is_some();
        let mut stage = None;
        let modal=surface::dialog(ctx,"library updates").show(ctx,|ui|{
            ui.set_width((ctx.content_rect().width()-80.).clamp(370.,930.));
            if !d.complete {ui.set_height((ctx.content_rect().height()-75.).clamp(300.,640.));}
            ui.horizontal(|ui|{
                ui.heading(if choosing{"Replace Component"}else if d.item_manager{"Item Manager"}else if d.restricted{"Update Selected From Libraries"}else{"Update From Libraries"});
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui|if ui.button("×").on_hover_text("Close").clicked(){close=true;});
            });
            ui.separator();
            if d.revision.is_some_and(|r|r!=rev){
                ui.label("Project changed. Scan again to rebuild the selection.");
                if ui.button("Rescan").clicked(){d.complete=false;d.refresh(s,rev);}
                return;
            }
            if let Some(chooser)=&mut d.chooser{
                if let Some(row)=d.rows.iter().find(|r|Some(r.component_id)==d.focus){
                    stage=chooser.show(ui,s,row,self.preferences.iec_symbols,&mut close);
                }
                return;
            }
            if d.complete{
                ui.label(format!("Updated {} component{} in one undoable edit. PCB unchanged. Save All to keep the changes.",d.edits.len(),if d.edits.len()==1{""}else{"s"}));
                egui::ScrollArea::vertical().max_height(200.).show(ui,|ui|{
                    for r in &d.rows{if d.edits.contains_key(&r.component_id){ui.label(format!("Done · {} · {}",r.sheet,r.references.join(", ")));}}
                });
                ui.horizontal(|ui|{
                    eco=ui.button("Review PCB ECO…").clicked();
                    bom=ui.button("ActiveBOM…").clicked();
                });
                return;
            }
            if !d.error.is_empty(){egui::ScrollArea::vertical().id_salt("errors").max_height(52.).show(ui,|ui|{ui.colored_label(Color32::ORANGE,&d.error);});}
            content(ui, &mut d, s, rev, self.preferences.iec_symbols, &mut apply,&mut close);
        });
        if !d.directory.is_empty() && d.directory == d.scanned && d.error.is_empty() {
            self.offline.use_folder(&d.directory);
        }
        close |= modal.should_close();
        if choosing
            && close
            && let Some(chooser) = d.chooser.take()
        {
            close = chooser.direct;
        } else if !close
            && let Some(action) = stage
            && let Some(id) = d.focus
        {
            d.edits.insert(id, action);
            d.chooser = None;
            d.error.clear();
        }
        if apply && !close {
            if self.execute_result(Command::UpdateFromLibraries {
                plan: Box::new(d.plan()),
                function_approvals: std::mem::take(&mut d.approvals),
            }) {
                d.complete = true;
                d.trial = None;
                d.revision = self.revision;
            } else {
                d.trial = None;
                d.error = self.status.clone();
            }
        }
        if eco || bom {
            self.bom = None;
        }
        if eco {
            self.propose();
        } else if bom {
            self.open_bom();
        } else if !close {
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
    close: &mut bool,
) {
    let height = (ui.available_height() - 70.).max(160.);
    if let Some(t) = &d.trial {
        let (review, trial) = t.as_ref();
        ui.strong(format!(
            "Validated {} change{} · PCB unchanged · {} wires changed",
            review.changes.len(),
            if review.changes.len() == 1 { "" } else { "s" },
            review.changed_wires
        ));
        ui.label(format!(
            "Project ERC {} -> {}   ·   PCB ECO rows {} -> {}   ·   {} routes at risk after changes",
            review.erc_before,
            review.erc_after,
            review.eco_before,
            review.eco_after,
            review.routes_at_risk.len()
        ));
        egui::ScrollArea::both()
            .id_salt("validated")
            .max_height(80.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, change) in review.changes.iter().enumerate() {
                    let row = d
                        .rows
                        .iter()
                        .find(|r| r.component_id == change.component_id)
                        .unwrap();
                    ui.selectable_value(
                        &mut d.page,
                        i,
                        format!(
                            "Passed   ·   {}   ·   {}   ·   {} -> {}",
                            row.sheet,
                            change.references.join(", "),
                            change.before.value,
                            change.after.value
                        ),
                    );
                }
            });
        let change = &review.changes[d.page];
        let id = change.component_id;
        egui::ScrollArea::vertical()
            .id_salt(("compare", id))
            .max_height((ui.available_height() - 74.).max(100.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.strong(format!(
                    "{}   ·   {} of {}",
                    change.references.join(", "),
                    d.page + 1,
                    review.changes.len()
                ));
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
                    cols[0].heading("Current Settings");
                    cols[1].heading("New Settings");
                    column(&mut cols[0], s, id, &change.before, iec);
                    column(&mut cols[1], trial, id, &change.after, iec);
                });
                ui.collapsing("Project ERC, PCB ECO and attached routes", |ui| {
                    for (title, state) in [("Before", s), ("After", trial)] {
                        ui.strong(title);
                        for finding in eda_engine::checks::erc(state) {
                            ui.label(format!("{} · {}", finding.rule_id, finding.explanation));
                        }
                        if !state.pcb.id.is_nil() {
                            let proposal = eda_engine::eco::propose(state, rev);
                            for row in &proposal.rows {
                                let (kind, name) = super::eco_dialog::describe(
                                    &row.operation,
                                    &proposal,
                                    Some(state),
                                );
                                ui.label(format!("{kind} · {name}"));
                                let members = |net: &eda_model::Net| {
                                    net.member_pad_ids
                                        .iter()
                                        .map(|id| super::eco_nets::pad_name(state, *id, &proposal))
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                };
                                match &row.operation {
                                    EcoOperation::ReviewNets { change } => {
                                        for (heading, nets) in
                                            [("PCB", &change.before), ("Proposed", &change.after)]
                                        {
                                            for net in nets {
                                                ui.label(format!(
                                                    "{heading} · {} · {}",
                                                    net.name,
                                                    members(net)
                                                ));
                                            }
                                        }
                                    }
                                    EcoOperation::UpsertNet { net } => {
                                        ui.label(format!(
                                            "Proposed · {} · {}",
                                            net.name,
                                            members(net)
                                        ));
                                    }
                                    _ => {}
                                }
                                if let EcoOperation::UpdateFootprint {
                                    affected_route_ids,
                                    footprint_id,
                                    affected_pad_ids,
                                    ..
                                } = &row.operation
                                {
                                    ui.label(format!(
                                        "Footprint {footprint_id} · affected pads {}",
                                        affected_pad_ids
                                            .iter()
                                            .map(|id| super::eco_nets::pad_name(
                                                state, *id, &proposal
                                            ))
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    ));
                                    for id in affected_route_ids {
                                        ui.label(format!("Attached route · {id}"));
                                    }
                                }
                            }
                        }
                    }
                    for id in &review.routes_at_risk {
                        ui.label(format!("Route at risk · {id}"));
                    }
                });
            });
        if let Some(token) = &change.function_approval {
            let mut approved = d.approvals.contains_key(&id);
            if ui
                .checkbox(
                    &mut approved,
                    format!(
                        "I approve the changed pin function or polarity for {}",
                        change.references.join(", ")
                    ),
                )
                .changed()
            {
                if approved {
                    d.approvals.insert(id, token.clone());
                } else {
                    d.approvals.remove(&id);
                }
            }
        }
        let pending = review
            .changes
            .iter()
            .filter(|c| c.function_approval.is_some() && !d.approvals.contains_key(&c.component_id))
            .count();
        ui.separator();
        ui.horizontal(|ui| {
            *close = ui.button("Cancel").clicked() || *close;
            if ui.button("Back").clicked() {
                d.trial = None;
            } else {
                *apply = ui
                    .add_enabled(pending == 0, egui::Button::new("Apply Changes"))
                    .clicked();
                if pending > 0 {
                    ui.colored_label(Color32::ORANGE, format!("{pending} awaiting pin approval"));
                }
            }
        });
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt(("updates", d.refine))
        .max_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if d.refine {
                ui.horizontal_wrapped(|ui| {
                    ui.label(if d.directory.is_empty() {
                        "Library folder · Back to choose a folder".into()
                    } else {
                        format!("Library folder · {}", d.directory)
                    });
                    if ui
                        .button("Rescan")
                        .on_hover_text("Read files again and clear staged choices")
                        .clicked()
                    {
                        d.refresh(s, rev);
                    }
                });
                let before = d.edits.clone();
                d.instances(ui, s);
                if before != d.edits {
                    d.error.clear();
                }
            } else {
                d.scope(ui, s, rev);
                d.choose(ui);
            }
        });
    ui.separator();
    let scope = d.rows.iter().filter(|r| d.in_scope(r)).count();
    let filter = d.query.to_lowercase();
    let selected = d
        .rows
        .iter()
        .filter(|r| d.edits.contains_key(&r.component_id));
    let hidden = selected
        .clone()
        .filter(|r| !matches_filter(r, &filter))
        .count();
    let count: usize = selected.map(|r| r.references.len()).sum();
    ui.strong(format!("{scope} in scope   ·   {} selected   ·   {hidden} hidden by filter   ·   {count} physical references",d.edits.len()));
    ui.horizontal(|ui| {
        *close = ui.button("Cancel").clicked() || *close;
        if ui
            .add_enabled(d.refine, egui::Button::new("Back"))
            .clicked()
        {
            d.refine = false;
        }
        if ui
            .add_enabled(!d.refine && scope > 0, egui::Button::new("Next"))
            .clicked()
        {
            d.refine = true;
        }
        if ui
            .add_enabled(!d.edits.is_empty(), egui::Button::new("Finish"))
            .on_hover_text("Validate and compare before applying")
            .clicked()
        {
            d.error.clear();
            d.page = 0;
            d.approvals.clear();
            match preview(s, rev, &d.plan()) {
                Ok(t) => d.trial = Some(Box::new(t)),
                Err(err) => {
                    d.error =
                        format!("Validation failed · {err:#}. Revise the selection and retry.")
                }
            }
        }
    });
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

#[test]
fn filter_matches_displayed_local_edit_status() {
    let mut row = Row {
        component_id: Id::new_v4(),
        sheet_id: Id::new_v4(),
        sheet: "Power".into(),
        paths: vec![],
        references: vec!["C72".into()],
        revision: Some(1),
        successor: Some(1),
        restore: Some(0),
        modified: true,
        selectable: true,
        status: "Update available".into(),
    };
    assert_eq!(displayed_status(&row), "Update available · edited");
    assert!(matches_filter(&row, "edited"));
    assert!(matches_filter(&row, "update available · edited"));
    row.modified = false;
    assert!(!matches_filter(&row, "edited"));
    assert!(matches_filter(&row, "update available"));
}

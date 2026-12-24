use super::*;
use sim::discovery::{Index, Libraries, Scan, Tier};
use std::{
    sync::{Arc, atomic::Ordering},
    thread::JoinHandle,
};

struct Worker {
    scan: Arc<Scan>,
    handle: Option<JoinHandle<Option<Index>>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.scan.cancel();
    }
}

#[derive(Default)]
pub(in super::super) struct Library {
    pub(in super::super) index: Arc<Index>,
    owner: Option<(Id, Option<ProjectRevision>)>,
    settings: Libraries,
    worker: Option<Worker>,
    requested: bool,
    started: bool,
    pub(in super::super) ready: bool,
    error: Option<String>,
    confirmed: std::collections::BTreeMap<PathBuf, String>,
    preview: Option<PathBuf>,
    revision: Option<Revision>,
    selected: Option<(sim::discovery::Origin, String, String)>,
    saved: Option<String>,
}
impl Dashboard {
    pub(super) fn sync_models(
        &mut self,
        ctx: &egui::Context,
        s: &ProjectState,
        revision: Option<ProjectRevision>,
        libraries: &Libraries,
    ) {
        let lib = &mut self.library;
        let owner = Some((s.symbols.id, revision));
        if lib.owner != owner || lib.settings != *libraries {
            if lib.owner != owner {
                self.review = Default::default();
            } else {
                self.review.supersede();
            }
            lib.owner = owner;
            lib.confirmed.clear();
            lib.settings = libraries.clone();
            lib.index = Default::default();
            if lib.started {
                lib.refresh();
            }
        }
        if lib
            .worker
            .as_ref()
            .is_some_and(|w| w.handle.as_ref().is_some_and(JoinHandle::is_finished))
        {
            let mut w = lib.worker.take().unwrap();
            if !w.scan.cancelled.load(Ordering::Relaxed) {
                match w.handle.take().unwrap().join().ok().flatten() {
                    Some(index) => {
                        lib.index = Arc::new(index);
                        lib.ready = true;
                        self.review.scanned(&lib.index, &self.parts, &self.targets);
                    }
                    None => lib.error = Some("Scan interrupted · Refresh to retry".into()),
                }
            }
        }
        if lib.requested && lib.worker.is_none() {
            lib.requested = false;
            let scan = Arc::new(Scan::default());
            let token = scan.clone();
            let settings = lib.settings.clone();
            let confirmed = lib.confirmed.clone();
            let snapshot = Index::project(&s.symbols.symbols);
            let repaint = ctx.clone();
            match std::thread::Builder::new()
                .name("spice-index".into())
                .spawn(move || {
                    let result = token.run_confirmed(&settings, snapshot, &confirmed);
                    repaint.request_repaint();
                    result
                }) {
                Ok(handle) => {
                    lib.worker = Some(Worker {
                        scan,
                        handle: Some(handle),
                    })
                }
                Err(e) => lib.error = Some(format!("Scan failed · {e}")),
            }
        }
        if lib.worker.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}
impl Library {
    pub(in super::super) fn activate(&mut self, ui: &egui::Ui) {
        if !self.started {
            self.refresh();
            ui.ctx().request_repaint();
        }
    }
    pub(super) fn refresh(&mut self) {
        if let Some(w) = &self.worker {
            w.scan.cancel();
        }
        self.preview = None;
        self.started = true;
        self.ready = false;
        self.error = None;
        self.requested = true;
    }
    pub(super) fn busy(&self) -> bool {
        self.requested
            || self
                .worker
                .as_ref()
                .is_some_and(|w| !w.scan.cancelled.load(Ordering::Relaxed))
    }
    pub(super) fn cancel(&mut self) {
        if let Some(w) = &self.worker {
            w.scan.cancel();
        }
        self.requested = false;
        self.error = Some("Scan canceled · Refresh to retry".into());
    }
    pub(in super::super) fn preferences(&mut self, ui: &mut egui::Ui, settings: &mut Libraries) {
        ui.strong("Model Path");
        ui.label(
            settings
                .folder
                .as_ref()
                .map_or_else(|| "No folder selected".into(), |p| p.display().to_string()),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Browse…").clicked()
                && let Some(p) = rfd::FileDialog::new().pick_folder()
            {
                settings.folder = Some(p);
            }
            if ui.button("Clear").clicked() {
                settings.folder = None;
            }
        });
        ui.checkbox(&mut settings.show, "Show in Components Panel");
        ui.weak("Hiding SPICE Libraries keeps the search path active.");
        ui.separator();
        ui.strong("Installed SPICE libraries");
        settings.installed.retain(|p| {
            ui.horizontal_wrapped(|ui| {
                let remove = ui.small_button("Remove").clicked();
                ui.label(p.display().to_string());
                !remove
            })
            .inner
        });
        if ui.button("Install…").clicked()
            && let Some(paths) = rfd::FileDialog::new()
                .add_filter("SPICE", sim::spice::EXTENSIONS)
                .pick_files()
        {
            for p in paths {
                if !settings.installed.contains(&p) {
                    settings.installed.push(p);
                }
            }
        }
        if settings != &self.settings {
            ui.weak("Apply to refresh these sources. Only host preferences change.");
        } else {
            self.status(ui);
        }
    }
    pub(in super::super) fn status(&mut self, ui: &mut egui::Ui) {
        self.activate(ui);
        ui.horizontal_wrapped(|ui| {
            if self.busy() {
                ui.spinner();
                ui.label(format!(
                    "Scanning · {}",
                    self.worker
                        .as_ref()
                        .map_or(0, |w| w.scan.progress.load(Ordering::Relaxed))
                ));
                if ui.button("Cancel scan").clicked() {
                    self.cancel();
                }
            } else {
                if ui.button("Refresh").clicked() {
                    self.refresh();
                    ui.ctx().request_repaint();
                }
                if let Some(e) = &self.error {
                    ui.colored_label(Color32::ORANGE, e);
                } else {
                    ui.label(format!(
                        "{} files · {} definitions",
                        self.index.inspected,
                        self.index.entries.len()
                    ));
                }
            }
        });
        let index = &self.index;
        if index.incomplete {
            ui.colored_label(
                Color32::ORANGE,
                "Incomplete scan · automatic choice disabled",
            );
        }
        if self.ready && !index.legacy.is_empty() {
            ui.colored_label(
                Color32::ORANGE,
                "Encoding review available in Sources & diagnostics",
            );
        }
        ui.collapsing(
            format!(
                "Sources & diagnostics ({})",
                index.diagnostics.len() + index.omitted
            ),
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height(130.)
                    .show(ui, |ui| {
                        if self.ready {
                            for path in index.legacy.keys() {
                                if ui
                                    .link(format!("Review Windows-1252 · {}", path.display()))
                                    .clicked()
                                {
                                    self.preview = Some(path.clone());
                                }
                            }
                        }
                        for tier in Tier::ALL {
                            ui.label(format!(
                                "{} · {}",
                                tier.label(),
                                index
                                    .entries
                                    .iter()
                                    .filter(|e| e.origin.tier == tier)
                                    .count()
                            ));
                        }
                        for note in &index.diagnostics {
                            ui.colored_label(Color32::ORANGE, note);
                        }
                        if index.omitted > 0 {
                            ui.label(format!("{} additional messages omitted", index.omitted));
                        }
                    });
            },
        );
        if let Some(path) = &self.preview
            && let Some(p) = index.legacy.get(path)
            && let Some(confirm) = crate::desktop::library::encoding_review(ui, p)
        {
            if confirm {
                if !sim::discovery::preview(path).is_ok_and(|current| current.sha256 == p.sha256) {
                    self.error = Some("Source changed · Refresh and review the new bytes".into());
                    self.preview = None;
                    return;
                }
                self.confirmed.insert(path.clone(), p.sha256.clone());
                self.refresh();
                ui.ctx().request_repaint();
            } else {
                self.preview = None;
            }
        }
    }
    pub(in super::super) fn tree(&mut self, ui: &mut egui::Ui, search: &str) -> Option<ModelDrop> {
        if let Some(mut revision) = self.revision.take() {
            if !revision.show(ui, &mut self.saved) {
                self.revision = Some(revision);
            }
            return None;
        }
        self.status(ui);
        if let Some(msg) = &self.saved {
            ui.label(msg);
        }
        if !self.ready {
            return None;
        }
        let q = search.trim().to_lowercase();
        let mut tree = Folder::default();
        for e in &self.index.entries {
            if !e.title().to_lowercase().contains(&q) {
                continue;
            }
            let mut folder = tree
                .children
                .entry(e.origin.tier.label().into())
                .or_default();
            if let Some(path) = &e.origin.path
                && e.origin.tier == Tier::Local
                && let Some(base) = &self.settings.folder
                && let Ok(relative) = path.strip_prefix(base)
                && let Some(parent) = relative.parent()
            {
                for part in parent {
                    folder = folder
                        .children
                        .entry(part.to_string_lossy().into_owned())
                        .or_default();
                }
            }
            let file = if e.origin.tier == Tier::Local {
                &e.asset.source
            } else {
                &e.origin.label
            };
            folder
                .children
                .entry(file.clone())
                .or_default()
                .entries
                .push(e);
        }
        if tree.children.is_empty() {
            ui.weak("No definitions · check Simulation preferences and diagnostics");
        }
        let mut place = None;
        egui::ScrollArea::vertical()
            .max_height(240.)
            .id_salt("definitions")
            .show(ui, |ui| tree.show(ui, &mut self.selected, &mut place));
        let (origin, def, sha) = self.selected.as_ref()?;
        let entry = self.index.entries.iter().find(|e| {
            &e.origin == origin
                && e.asset.definition == *def
                && e.asset.sha256 == *sha
                && e.title().to_lowercase().contains(&q)
        })?;
        let s = match sim::virtual_parts::generate(entry.asset.clone(), None) {
            Ok(s) => s,
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, format!("{e:#}"));
                return None;
            }
        };
        ui.horizontal_wrapped(|ui| {
            let r = ui.button("Place");
            if r.clicked() {
                place = Some(r);
            }
            if ui.button("Create revision…").clicked() {
                self.revision = Some(Revision {
                    parent: entry.asset.clone(),
                    source: models::Source::Indexed(Box::new(entry.origin.clone())),
                    text: entry.asset.contents.clone(),
                    error: String::new(),
                });
            }
        });
        ui.label(entry.title());
        model_place::details(ui, &s);
        Some((s, origin.path.clone().map(|p| (p, sha.clone())), place?))
    }
}
#[derive(Default)]
struct Folder<'a> {
    children: std::collections::BTreeMap<String, Folder<'a>>,
    entries: Vec<&'a sim::discovery::Entry>,
}
type ModelDrop = (eda_model::Symbol, Option<(PathBuf, String)>, egui::Response);
impl Folder<'_> {
    fn show(
        &self,
        ui: &mut egui::Ui,
        selected: &mut Option<(sim::discovery::Origin, String, String)>,
        place: &mut Option<egui::Response>,
    ) {
        for (name, folder) in &self.children {
            ui.push_id(name, |ui| {
                ui.collapsing(name, |ui| folder.show(ui, selected, place));
            });
        }
        for entry in &self.entries {
            let key = (
                entry.origin.clone(),
                entry.asset.definition.clone(),
                entry.asset.sha256.clone(),
            );
            let (r, start) =
                model_place::row(ui, &entry.asset.definition, selected.as_ref() == Some(&key));
            if r.clicked() || start {
                *selected = Some(key)
            }
            if start {
                *place = Some(r)
            }
        }
    }
}
struct Revision {
    parent: sim::spice::SpiceAsset,
    source: models::Source,
    text: String,
    error: String,
}

impl Revision {
    fn show(&mut self, ui: &mut egui::Ui, saved: &mut Option<String>) -> bool {
        ui.strong("Create revision · UTF-8");
        ui.label(format!(
            "Parent {} · {} · SHA-256 {}",
            self.parent.source, self.parent.definition, self.parent.sha256
        ));
        let mut done = false;
        ui.horizontal_wrapped(|ui|{
            if ui.button("Save as new library…").clicked()
                && let Some(path)=rfd::FileDialog::new().add_filter("SPICE",sim::spice::EXTENSIONS)
                .set_file_name(format!("{}-revision.lib",self.parent.definition)).save_file(){
                    match self.source.check(&self.parent).and_then(|()|sim::spice::save_revision(&self.parent,&self.text,&path)){
                        Ok(defs)=>{
                            *saved=Some(format!("Saved {} · {} · SHA-256 {}. Add via Preferences > Simulation > Installed SPICE libraries > Install… then Apply. Edit Model to adopt.",path.display(),defs.iter().map(|d|d.definition.as_str()).collect::<Vec<_>>().join(", "),defs[0].sha256));
                            done=true;
                        }
                        Err(error)=>self.error=format!("{error:#}"),
                    }
                }
            done|=ui.button("Cancel").clicked() || ui.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape));
        });
        if !self.error.is_empty() {
            egui::ScrollArea::vertical()
                .max_height(70.)
                .show(ui, |ui| ui.colored_label(Color32::LIGHT_RED, &self.error));
        }
        ui.weak("Edit the entire library. All definitions are validated together.");
        egui::ScrollArea::both()
            .id_salt("revision source")
            .show(ui, |ui| {
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut self.text)
                            .code_editor()
                            .desired_width(ui.available_width().max(560.))
                            .desired_rows(14),
                    )
                    .changed()
                {
                    self.error.clear();
                }
            });
        done
    }
}

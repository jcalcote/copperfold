//! Session-only local release configuration and staged review.
use super::*;
use eda_engine::release::{self, Config, DataSet, Kind, Report};
use eda_session::ipc::Release;
use std::path::Path;
use std::thread::JoinHandle;

fn request(
    client: &Client,
    expected_revision: ProjectRevision,
    token: Id,
    action: Release,
) -> Result<serde_json::Value, String> {
    let response = client
        .request(Operation::Release {
            expected_revision,
            token,
            action,
        })
        .map_err(|e| e.to_string())?;
    response
        .result
        .ok_or_else(|| response.error_message.unwrap_or_default())
}
pub(super) struct Panel {
    destination: String,
    zip: bool,
    sources: String,
    sets: Vec<(bool, DataSet)>,
    custom: usize,
    revision: ProjectRevision,
    token: Id,
    worker: Option<JoinHandle<Result<Report, String>>>,
    report: Option<Report>,
    published: bool,
    confirm: bool,
    preview: String,
    error: String,
}
impl Panel {
    fn new(s: &ProjectState, path: &Path, revision: ProjectRevision) -> Self {
        let mut sets = vec![];
        let mut add = |kind, variant, child: &str| {
            sets.push((
                false,
                DataSet {
                    kind,
                    variant,
                    child: child.into(),
                    jobs: vec![],
                },
            ))
        };
        add(Kind::Fabrication, None, "Fabrication");
        add(Kind::Assembly, None, "Assembly");
        for id in s.manifest.variants.keys() {
            add(Kind::Assembly, Some(*id), "Assembly [VariantName]");
        }
        Self {
            destination: path
                .parent()
                .unwrap()
                .join("releases/[ProjectName]")
                .display()
                .to_string(),
            zip: false,
            sources: "Sources".into(),
            sets,
            custom: 0,
            revision,
            token: Id::nil(),
            worker: None,
            report: None,
            published: false,
            confirm: false,
            preview: String::new(),
            error: String::new(),
        }
    }
    fn config(&self) -> Config {
        Config {
            destination: self.destination.clone().into(),
            zip: self.zip,
            sources: self.sources.clone(),
            sets: self
                .sets
                .iter()
                .filter(|(on, _)| *on)
                .map(|(_, s)| s.clone())
                .collect(),
        }
    }
    fn configure(&mut self, ui: &mut egui::Ui, s: &ProjectState, path: &Path) {
        ui.horizontal(|ui| {
            let was = self.zip;
            ui.selectable_value(&mut self.zip, false, "Folder");
            ui.selectable_value(&mut self.zip, true, "Zip");
            if was != self.zip {
                if self.zip {
                    self.destination.push_str(".zip")
                } else if let Some(p) = self.destination.strip_suffix(".zip") {
                    self.destination = p.into()
                }
            }
            ui.add(egui::TextEdit::singleline(&mut self.destination).desired_width(380.));
            if ui.button("Browse…").clicked() {
                let p = Path::new(&self.destination);
                let name = p.file_name().unwrap_or_default();
                let picker = rfd::FileDialog::new().set_directory(path.parent().unwrap());
                let chosen = if self.zip {
                    picker
                        .add_filter("Zip", &["zip"])
                        .set_file_name(name.to_string_lossy())
                        .save_file()
                } else {
                    picker
                        .set_title("Choose parent of new release folder")
                        .pick_folder()
                        .map(|p| p.join(name))
                };
                if let Some(p) = chosen {
                    self.destination = p.display().to_string()
                }
            }
        });
        let dest = release::destination(s, &self.config());
        match &dest {
            Ok(p) => {
                ui.label(format!("Destination   {}", p.display()));
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        }
        let preview = |ui: &mut egui::Ui, n: &str, v| match release::child(s, n, v) {
            Ok(dir) => {
                if let Ok(p) = &dest {
                    ui.weak(p.join(dir).display().to_string());
                }
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        };
        ui.horizontal(|ui| {
            ui.strong("Sources · required");
            ui.text_edit_singleline(&mut self.sources);
        });
        preview(ui, &self.sources, None);
        let jobs: Vec<_> = release::profiles(s)
            .into_iter()
            .map(|(p, j)| {
                let path = s
                    .manifest
                    .documents
                    .iter()
                    .find(|d| d.id == j.id)
                    .map_or("?", |d| &d.path);
                (p, format!("{path} · {}", j.name))
            })
            .collect();
        ui.collapsing(
            "Source snapshot · Details",
            |ui| match release::source_names(s, path) {
                Ok(mut names) => {
                    for (p, _) in &jobs {
                        if self
                            .sets
                            .iter()
                            .any(|(on, set)| *on && set.jobs.contains(&p.id))
                            && p.folders.iter().any(|f| {
                                f.managed()
                                    && f.links.contains(&eda_model::outputs::Generator::CopyFiles)
                            })
                        {
                            names.extend(p.copies.iter().cloned());
                        }
                    }
                    for n in names {
                        ui.label(n);
                    }
                }
                Err(e) => {
                    ui.colored_label(Color32::LIGHT_RED, e.to_string());
                }
            },
        );
        let mut remove = None;
        for (index, (on, set)) in self.sets.iter_mut().enumerate() {
            ui.push_id(index, |ui| {
                ui.separator();
                ui.horizontal(|ui| {
                    let label = match set.variant.and_then(|id| s.manifest.variants.get(&id)) {
                        Some(v) => format!("Assembly · {}", v.name),
                        None => format!("{:?}", set.kind),
                    };
                    ui.checkbox(on, label);
                    ui.text_edit_singleline(&mut set.child);
                    if set.kind == Kind::Custom && ui.small_button("Remove").clicked() {
                        remove = Some(index)
                    }
                });
                if !*on {
                    return;
                }
                preview(ui, &set.child, set.variant);
                let mut linked = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label("Output Jobs");
                    for (p, name) in &jobs {
                        let mut assigned = set.jobs.contains(&p.id);
                        if ui.checkbox(&mut assigned, name.as_str()).changed() {
                            if assigned {
                                set.jobs.push(p.id)
                            } else {
                                set.jobs.retain(|id| *id != p.id)
                            }
                        }
                    }
                });
                for (p, name) in jobs.iter().filter(|(p, _)| set.jobs.contains(&p.id)) {
                    let mut containers = vec![];
                    for f in p
                        .folders
                        .iter()
                        .filter(|f| f.managed() && !f.links.is_empty())
                    {
                        linked = true;
                        containers.push(f.name.as_str());
                        if f.links.contains(&eda_model::outputs::Generator::CopyFiles) {
                            ui.label(format!("Copy Files · {}", p.copies.join(", ")));
                        }
                    }
                    ui.weak(format!(
                        "{name} · {}",
                        if containers.is_empty() {
                            "No enabled release output".into()
                        } else {
                            containers.join(", ")
                        }
                    ));
                }
                if !linked {
                    ui.label("Assign at least one linked release-managed container.");
                }
            });
        }
        if let Some(i) = remove {
            self.sets.remove(i);
        }
        if ui.button("Add Custom").clicked() {
            self.custom += 1;
            self.sets.push((
                true,
                DataSet {
                    kind: Kind::Custom,
                    variant: None,
                    child: format!("Custom - {}", self.custom),
                    jobs: vec![],
                },
            ));
        }
    }
    fn prepare(&mut self, client: Client, revision: ProjectRevision, bypass: bool) {
        self.error.clear();
        self.revision = revision;
        let token = Id::new_v4();
        self.token = token;
        let config = self.config();
        self.worker = Some(std::thread::spawn(move || {
            let result = request(
                &client,
                revision,
                token,
                Release::Prepare { config, bypass },
            )?;
            serde_json::from_value(result["report"].clone()).map_err(|e| e.to_string())
        }));
    }
    fn clear(&mut self, client: &Client) {
        if !self.token.is_nil() {
            let _ = request(client, self.revision, self.token, Release::Cancel);
        }
        self.token = Id::nil();
        self.report = None;
        self.worker = None;
        self.confirm = false;
        self.preview.clear();
    }
    fn details(&mut self, ui: &mut egui::Ui, client: &Client) {
        let r = self.report.as_ref().unwrap();
        ui.label(r.stages.join(" · "));
        ui.label(format!(
            "{} · {} files · {}",
            if self.published {
                "Published"
            } else {
                "Staged for"
            },
            r.files.len(),
            r.destination.display()
        ));
        ui.label(format!("Verified SHA-256   {}", r.digest));
        ui.label(format!(
            "{} pending ECO rows · validation {}",
            r.inventory["pending_eco"],
            r.inventory["validation"].as_str().unwrap_or("unchecked")
        ));
        let mut warnings = vec![];
        if let Some(checks) = r.inventory["checks"].as_array() {
            for c in checks {
                let field = |k: &str| c[k].as_str().unwrap_or("");
                ui.label(format!(
                    "{} · {} · {}   {}",
                    field("set"),
                    field("job"),
                    field("check").to_uppercase(),
                    field("status")
                ));
                if let Some(items) = c["findings"].as_array() {
                    for finding in items {
                        if let Ok(finding) = serde_json::from_value(finding.clone()) {
                            warnings.push(release::describe(&finding));
                        }
                    }
                }
            }
        }
        let mut populations = vec![];
        for out in r.inventory["outputs"].as_array().into_iter().flatten() {
            let set = out["set"].as_str().unwrap_or_default();
            for p in out["populations"].as_array().into_iter().flatten() {
                let name = p["name"].as_str().unwrap_or_default();
                let generator = p["generator"]
                    .as_str()
                    .unwrap_or_default()
                    .replace('_', " ");
                populations.push(format!("{set} · {generator} · {name}"));
                for warning in p["warnings"].as_array().into_iter().flatten() {
                    warnings.push(format!(
                        "{set} · {generator} · {}",
                        warning.as_str().unwrap_or_default()
                    ));
                }
            }
        }
        if !warnings.is_empty() {
            ui.collapsing(format!("{} warnings", warnings.len()), |ui| {
                for warning in warnings {
                    ui.label(warning);
                }
            });
        }
        if !populations.is_empty() {
            ui.collapsing("Assembly variants", |ui| {
                for population in populations {
                    ui.label(population);
                }
            });
        }
        let mut group = "";
        for f in &r.files {
            let (dir, name) = f.path.rsplit_once('/').unwrap_or(("Root", &f.path));
            if dir != group {
                ui.separator();
                ui.strong(dir);
                group = dir;
            }
            ui.push_id(&f.path, |ui| {
                ui.horizontal(|ui| {
                    let row = ui.selectable_label(false, name);
                    ui.label(format!("{} bytes", f.size));
                    if ui.small_button("Details").clicked() {
                        self.preview = format!("{}\nSHA-256 {}", f.path, f.sha256);
                    }
                    if !self.published
                        && (ui.small_button("View").clicked() || row.double_clicked())
                    {
                        match request(
                            client,
                            self.revision,
                            self.token,
                            Release::Inspect {
                                path: Some(f.path.clone()),
                            },
                        ) {
                            Ok(v) => {
                                self.preview =
                                    format!("{}\n{}", f.path, v.as_str().unwrap_or_default())
                            }
                            Err(e) => self.error = e,
                        }
                    }
                });
                if self.published {
                    ui.monospace(&f.sha256);
                }
            });
        }
    }
}
impl DesktopApp {
    pub(super) fn release_button(&mut self, ui: &mut egui::Ui) {
        if ui.button("Project Releaser").clicked() {
            if let Some(s) = &self.state
                && let Err(e) = s.manifest.require(&[
                    eda_model::DocumentKind::Schematic,
                    eda_model::DocumentKind::Pcb,
                    eda_model::DocumentKind::OutputJob,
                ])
            {
                self.status = e;
                ui.close();
                return;
            }
            if self.releaser.is_none()
                && self.flush_drawing()
                && let (Some(s), Some(r)) = (&self.state, self.revision)
            {
                self.releaser = Some(Panel::new(s, &self.client.record.manifest_path, r));
            }
            ui.close();
        }
    }
    pub(super) fn release_panel(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.releaser.take() else {
            return;
        };
        let Some(revision) = self.revision.filter(|_| !self.documents.project_closed) else {
            d.clear(&self.client);
            return;
        };
        if d.revision != revision && !d.published {
            d.clear(&self.client);
            d.revision = revision;
            if let Some(s) = self.state.as_ref() {
                let jobs = release::jobs(s);
                d.sets.retain(|(_, set)| {
                    set.variant
                        .is_none_or(|id| s.manifest.variants.contains_key(&id))
                });
                for (_, set) in &mut d.sets {
                    set.jobs.retain(|id| jobs.iter().any(|(p, _)| p.id == *id));
                }
                for &id in s.manifest.variants.keys() {
                    if !d.sets.iter().any(|(_, set)| set.variant == Some(id)) {
                        d.sets.push((
                            false,
                            DataSet {
                                kind: Kind::Assembly,
                                variant: Some(id),
                                child: "Assembly [VariantName]".into(),
                                jobs: vec![],
                            },
                        ));
                    }
                }
            }
            d.error = "Project changed · review assignments and prepare again".into();
        }
        let mut open = true;
        let mut done = false;
        let mut publish = false;
        let mut cancel = false;
        let mut start = None;
        let mut edit = false;
        let mut save = false;
        let mut commit = false;
        surface::tool("Project Releaser")
            .open(&mut open)
            .default_width(685.)
            .show(ctx, |ui| {
                if d.worker.is_some() {
                    ui.heading("Preparing local release");
                    ui.spinner();
                    if let Ok(v) = request(&self.client, d.revision, d.token, Release::Progress) {
                        ui.label(v.as_str().unwrap_or_default());
                    }
                    cancel = ui.button("Stop").clicked();
                    ctx.request_repaint_after(Duration::from_millis(80));
                } else if d.report.is_some() {
                    if d.published {
                        ui.heading("Execution Report");
                        ui.horizontal(|ui| {
                            if ui.button("Explore").clicked() {
                                let dest = &d.report.as_ref().unwrap().destination;
                                let folder = if d.zip { dest.parent().unwrap() } else { dest };
                                let command = if cfg!(windows) {
                                    "explorer.exe"
                                } else if cfg!(target_os = "macos") {
                                    "open"
                                } else {
                                    "xdg-open"
                                };
                                if !folder.is_dir() {
                                    d.error = "Folder unavailable".into()
                                } else if let Err(e) =
                                    std::process::Command::new(command).arg(folder).spawn()
                                {
                                    d.error = e.to_string()
                                }
                            }
                            done = ui.button("Close").clicked();
                        });
                    } else {
                        ui.heading("Review Data");
                        if d.confirm {
                            ui.horizontal(|ui| {
                                ui.label("Discard staged files?");
                                cancel = ui.button("Discard").clicked();
                                if ui.button("Keep reviewing").clicked() {
                                    d.confirm = false
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                publish = ui
                                    .button(if d.zip { "Pack Data" } else { "Publish Folder" })
                                    .clicked();
                                d.confirm = ui.button("Cancel").clicked()
                                    || ui.button("Back to Configure").clicked();
                            });
                        }
                    }
                    let preview = if d.preview.is_empty() {
                        0.
                    } else {
                        if ui.button("Close preview").clicked() {
                            d.preview.clear()
                        }
                        egui::ScrollArea::both()
                            .id_salt("view")
                            .max_height(140.)
                            .show(ui, |ui| {
                                ui.monospace(&d.preview);
                            });
                        170.
                    };
                    egui::ScrollArea::vertical()
                        .id_salt("review")
                        .max_height((ctx.content_rect().height() * 0.66 - preview).max(120.))
                        .show(ui, |ui| d.details(ui, &self.client));
                } else if let Some(s) = &self.state {
                    ui.heading("Configure Local Release");
                    ui.horizontal(|ui| {
                        if ui.button("Prepare").clicked() {
                            start = Some(false)
                        }
                        if ui
                            .button(if d.zip {
                                "Prepare & Pack"
                            } else {
                                "Prepare & Explore"
                            })
                            .on_hover_text("Skip review and publish after all checks")
                            .clicked()
                        {
                            start = Some(true)
                        }
                        save = ui.button("Save All").clicked();
                        commit = ui.button("Commit…").clicked();
                        edit = ui.button("Output Jobs…").clicked();
                        done = ui.button("Cancel").clicked();
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("setup")
                        .max_height(
                            ctx.content_rect().height()
                                * if d.error.is_empty() { 0.54 } else { 0.40 },
                        )
                        .show(ui, |ui| {
                            d.configure(ui, s, &self.client.record.manifest_path)
                        });
                }
                if !d.error.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("error")
                        .max_height(164.)
                        .show(ui, |ui| {
                            ui.colored_label(ui.visuals().error_fg_color, &d.error);
                        });
                }
            });
        if ctx.input(|i| i.viewport().close_requested()) {
            d.clear(&self.client);
            return;
        }
        if !open {
            if d.report.is_some() && !d.published {
                d.confirm = true;
                publish = false
            } else {
                done = true
            }
        }
        if save {
            self.request(Operation::SaveAll);
            d.error = self.status.clone();
        }
        if edit {
            if let Some(id) = self.state.as_ref().and_then(|s| s.manifest.primary_job()) {
                self.select_tab(Tab::OutputJob(id));
            }
            done = true
        }
        if commit {
            self.git.show(0);
            done = true
        }
        if done {
            d.clear(&self.client);
            return;
        }
        if cancel {
            d.clear(&self.client);
            d.error = "Release canceled".into();
        } else if let Some(bypass) = start {
            if self.flush_drawing() {
                d.prepare(self.client.clone(), revision, bypass)
            }
        } else if d.worker.as_ref().is_some_and(|w| w.is_finished()) {
            match d
                .worker
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Preparation interrupted".into()))
            {
                Ok(r) => {
                    publish = r.bypass;
                    d.report = Some(r);
                }
                Err(e) => {
                    d.error = e;
                    d.clear(&self.client);
                }
            }
        }
        if !d.error.is_empty() && d.report.is_some() && !d.published {
            d.clear(&self.client);
            publish = false;
        }
        if publish {
            match request(&self.client, d.revision, d.token, Release::Publish)
                .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))
            {
                Ok(report) => {
                    d.report = Some(report);
                    d.published = true;
                    if let Some(r) = &d.report {
                        self.documents.nav.generated = if r.zip {
                            vec![r.destination.clone()]
                        } else {
                            r.files
                                .iter()
                                .map(|file| r.destination.join(&file.path))
                                .collect()
                        };
                    }
                    d.preview.clear();
                }
                Err(e) => {
                    d.error = e;
                    d.clear(&self.client);
                }
            }
        }
        self.releaser = Some(d);
    }
}

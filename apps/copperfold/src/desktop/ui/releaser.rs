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
// The editor projects the active schematic tab into state. A release
// compares every instance, including children outside that tab.
fn pending_eco(
    state: &ProjectState,
    full: Option<&eda_model::Schematic>,
    revision: ProjectRevision,
) -> Option<usize> {
    let mut project;
    let state = if let Some(full) = full.filter(|s| s.sheets.len() != state.schematic.sheets.len())
    {
        project = state.clone();
        project.schematic.clone_from(full);
        &project
    } else {
        state
    };
    eda_engine::eco::propose(state, revision)
        .pending_count()
        .ok()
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
    selected: String,
    pub(super) hidden: bool,
    focus: bool,
    pending: Option<usize>,
    publishing: bool,
}
impl Panel {
    fn new(
        s: &ProjectState,
        path: &Path,
        revision: ProjectRevision,
        full: Option<&eda_model::Schematic>,
    ) -> Self {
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
            selected: String::new(),
            hidden: false,
            focus: true,
            pending: pending_eco(s, full, revision),
            publishing: false,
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
    fn options(&mut self, ui: &mut egui::Ui, path: &Path) {
        ui.horizontal(|ui| {
            ui.strong("Options");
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
            ui.add(
                egui::TextEdit::singleline(&mut self.destination)
                    .desired_width((ui.available_width() - 76.).max(70.)),
            );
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
    }
    fn configure(&mut self, ui: &mut egui::Ui, s: &ProjectState, path: &Path) {
        let dest = release::destination(s, &self.config());
        let preview = |ui: &mut egui::Ui, n: &str, v| match release::child(s, n, v) {
            Ok(dir) => {
                if let Ok(p) = &dest {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(p.join(dir).display().to_string())
                                .color(ui.visuals().hyperlink_color),
                        )
                        .truncate(),
                    );
                }
            }
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
            }
        };
        band(ui, |ui| {
            ui.add_enabled(
                false,
                egui::Checkbox::new(&mut true, "Include Source Data · required"),
            );
        });
        ui.horizontal(|ui| {
            ui.label("Target Folder");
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
                band(ui, |ui| {
                    let label = match set.variant.and_then(|id| s.manifest.variants.get(&id)) {
                        Some(v) => format!("Assembly · {}", v.name),
                        None => format!("{:?}", set.kind),
                    };
                    ui.checkbox(on, format!("Include {label} Data"));
                    if set.kind == Kind::Custom && ui.small_button("Remove").clicked() {
                        remove = Some(index)
                    }
                });
                if !*on {
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label("Target Folder");
                    ui.text_edit_singleline(&mut set.child);
                });
                preview(ui, &set.child, set.variant);
                let mut linked = false;
                ui.vertical(|ui| {
                    ui.label("Output Jobs · saved project ERC and board DRC");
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
                        containers.push(format!("{} · {:?}", f.name, f.links));
                        if f.links.contains(&eda_model::outputs::Generator::CopyFiles) {
                            ui.label(format!("Copy Files · {}", p.copies.join(", ")));
                        }
                    }
                    use eda_model::outputs::Generator::{Drc, Erc};
                    let status = |g| {
                        if p.rows.contains(&g) {
                            "assigned"
                        } else {
                            "unchecked"
                        }
                    };
                    ui.small(format!("ERC {} · DRC {}", status(Erc), status(Drc)));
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
        self.focus = true;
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
        self.publishing = false;
        self.confirm = false;
        self.preview.clear();
        self.focus = true;
        self.selected.clear();
    }
    fn details(&mut self, ui: &mut egui::Ui, client: &Client) {
        let r = self.report.as_ref().unwrap();
        let inv = &r.inventory;
        ui.label(r.stages.join(" · "));
        for warning in inv["warnings"].as_array().into_iter().flatten() {
            ui.colored_label(Color32::ORANGE, warning.as_str().unwrap_or_default());
        }
        ui.collapsing("Delivery identity and check policy",|ui|{
            ui.label(format!("Git commit · {}",inv["commit"].as_str().unwrap_or("No repository")));
            ui.label(format!("Payload list SHA-256 · {}",r.payload_sha256));
            ui.label(format!("Operation SHA-256 (includes destination and options) · {}",r.digest));
            ui.weak("Compare actual files independently. Hashes provide no signature or manufacturing approval.");
            for j in inv["unassigned"].as_array().into_iter().flatten(){
                ui.label(format!("Unassigned · {} · {}",j["job"],j["job_file_id"]));
            }
        });
        band(ui, |ui| {
            ui.strong("Data Reports");
        });
        let groups = std::iter::once((
            inv["sources"].as_str().unwrap_or("Sources"),
            "Source Data".into(),
        ))
        .chain(inv["groups"].as_array().into_iter().flatten().map(|g| {
            (
                g["set"].as_str().unwrap_or_default(),
                format!("{} · {}", field(g, "kind"), field(g, "population")),
            )
        }))
        .chain(std::iter::once(("", "Inventory".into())));
        for (set, label) in groups {
            let prefix = format!("{set}/");
            let files: Vec<_> = r
                .files
                .iter()
                .filter(|f| {
                    if set.is_empty() {
                        f.path == "release.json"
                    } else {
                        f.path.starts_with(&prefix)
                    }
                })
                .collect();
            ui.push_id(set, |ui| {
                let title = if set.is_empty() {
                    label
                } else {
                    format!("{set} · {label}")
                };
                egui::CollapsingHeader::new(format!("{title}  ({} files)", files.len()))
                    .default_open(true)
                    .show(ui, |ui| {
                        for c in inv["checks"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|c| c["set"] == set)
                        {
                            let status = field(c, "status");
                            let (mark, color) = match status {
                                "passed" => ("OK", success_color(ui)),
                                "unchecked" => ("–", ui.visuals().weak_text_color()),
                                _ => ("!", Color32::ORANGE),
                            };
                            ui.colored_label(
                                color,
                                format!(
                                    "{mark} {} · {} · {}   {status}",
                                    field(&c["job_file"], "path"),
                                    field(c, "job"),
                                    field(c, "check").to_uppercase()
                                ),
                            );
                            if status != "unchecked" {
                                ui.push_id((field(c, "id"), field(c, "check")), |ui| {
                                    for note in c["coverage"].as_array().into_iter().flatten() {
                                        ui.small(note.as_str().unwrap_or_default());
                                    }
                                    for finding in c["findings"].as_array().into_iter().flatten() {
                                        if let Ok(f) = serde_json::from_value(finding.clone()) {
                                            ui.colored_label(
                                                Color32::ORANGE,
                                                release::describe(&f),
                                            );
                                        }
                                    }
                                    ui.collapsing("Check details", |ui| {
                                        ui.label(format!("Profile · {}", field(c, "id")));
                                        ui.monospace(
                                            serde_json::to_string_pretty(&c["policy"])
                                                .unwrap_or_default(),
                                        );
                                    });
                                });
                            }
                        }
                        for o in inv["outputs"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|o| o["set"] == set)
                        {
                            ui.label(format!(
                                "{} · {} → {}",
                                field(&o["job_file"], "path"),
                                field(o, "job"),
                                field(o, "container")
                            ))
                            .on_hover_text(format!(
                                "Profile {} · Container {}",
                                field(o, "id"),
                                field(o, "container_id")
                            ));
                            for p in o["populations"].as_array().into_iter().flatten() {
                                ui.small(format!(
                                    "{} · {}",
                                    field(p, "generator"),
                                    field(p, "name")
                                ));
                                for w in p["warnings"].as_array().into_iter().flatten() {
                                    ui.colored_label(
                                        Color32::ORANGE,
                                        w.as_str().unwrap_or_default(),
                                    );
                                }
                            }
                        }
                        for f in files {
                            ui.push_id(&f.path, |ui| {
                                let kind = Path::new(&f.path)
                                    .extension()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("file")
                                    .to_uppercase();
                                let mut view = false;
                                let mut details = false;
                                ui.horizontal(|ui| {
                                    let available = ui.available_width();
                                    let row = ui
                                        .add_sized(
                                            [(available - 290.).max(44.), 20.],
                                            egui::Button::selectable(
                                                self.selected == f.path,
                                                f.path.strip_prefix(&prefix).unwrap_or(&f.path),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&f.path);
                                    if row.clicked() {
                                        if self.selected != f.path {
                                            self.preview.clear();
                                        }
                                        self.selected = f.path.clone();
                                    }
                                    view = !self.published && row.double_clicked();
                                    row.context_menu(|ui| {
                                        if !self.published && ui.button("View").clicked() {
                                            view = true;
                                            ui.close();
                                        }
                                        if ui.button("Details").clicked() {
                                            details = true;
                                            ui.close();
                                        }
                                    });
                                    ui.add_sized(
                                        [131., 20.],
                                        egui::Label::new(format!("{kind} · {} B", f.size))
                                            .truncate(),
                                    );
                                    let color = success_color(ui);
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(10., 14.),
                                        egui::Sense::hover(),
                                    );
                                    let mid = rect.center();
                                    ui.painter().circle_filled(mid, 3.5, color);
                                    ui.colored_label(
                                        color,
                                        if self.published { "Saved" } else { "Ready" },
                                    );
                                    details |= ui.small_button("Details").clicked();
                                    if !self.published {
                                        view |= ui.small_button("View").clicked();
                                    }
                                });
                                if details || view {
                                    self.selected = f.path.clone();
                                    self.preview = format!(
                                        "{} · {kind} · {} bytes\nSHA-256 {}",
                                        f.path, f.size, f.sha256
                                    );
                                    if view {
                                        match request(
                                            client,
                                            self.revision,
                                            self.token,
                                            Release::Inspect {
                                                path: Some(f.path.clone()),
                                            },
                                        ) {
                                            Ok(v) => {
                                                self.preview.push('\n');
                                                self.preview.push_str(
                                                    v.as_str().unwrap_or("Preview unavailable"),
                                                );
                                            }
                                            Err(e) => {
                                                self.preview.clear();
                                                self.error = e;
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    });
            });
        }
    }
}
fn success_color(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::LIGHT_GREEN
    } else {
        Color32::from_rgb(20, 105, 40)
    }
}
fn field<'a>(v: &'a serde_json::Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}
fn band(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().widgets.inactive.bg_fill)
        .inner_margin(4.)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let boundary = ui.visuals().weak_text_color();
            ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1., boundary);
            ui.horizontal_wrapped(contents);
        });
}
const STAGES: [&str; 6] = [
    "Configure Local Release",
    "Validate Project",
    "Generate Data",
    "Review Data",
    "Pack Data",
    "Execution Report",
];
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
            if let Some(panel) = &mut self.releaser {
                panel.focus = true;
                panel.hidden = false;
            }
            if self.releaser.is_none()
                && self.flush_drawing()
                && let (Some(s), Some(r)) = (&self.state, self.revision)
            {
                self.releaser = Some(Panel::new(
                    s,
                    &self.client.record.manifest_path,
                    r,
                    self.documents.full_schematic.as_ref(),
                ));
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
        if d.hidden {
            self.releaser = Some(d);
            return;
        }
        if d.revision != revision && !d.published {
            d.clear(&self.client);
            d.revision = revision;
            if let Some(s) = self.state.as_ref() {
                d.pending = pending_eco(s, self.documents.full_schematic.as_ref(), revision);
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
        let bounds = (ctx.content_rect().size() - egui::vec2(32., 74.)).max(egui::vec2(420., 300.));
        let progress = if d.worker.is_some() {
            request(&self.client, d.revision, d.token, Release::Progress)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let stage = if d.published {
            5
        } else if d.publishing {
            if d.zip { 4 } else { 3 }
        } else if d.report.is_some() {
            3
        } else if progress.starts_with("Validate") {
            1
        } else if progress.starts_with("Generate") || progress.starts_with("Review") {
            2
        } else {
            0
        };
        let Some(s) = self.state.as_ref() else {
            d.clear(&self.client);
            return;
        };
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        surface::tool("Project Releaser")
            .open(&mut open)
            .default_size(egui::vec2(865., 580.).min(bounds))
            .min_size(egui::vec2(420., 300.))
            .max_size(bounds)
            .show(ctx, |ui| {
                if d.focus {
                    ctx.move_to_top(ui.layer_id());
                }
                ui.spacing_mut().item_spacing = egui::vec2(5., 4.);
                let size = ui.available_size();
                ui.set_min_size(size);
                ui.horizontal_top(|ui| {
                    let rail = if size.x >= 660. { 171. } else { 36. };
                    ui.allocate_ui_with_layout(
                        egui::vec2(rail, size.y),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            for (i, name) in STAGES.iter().enumerate() {
                                let text = if rail > 100. {
                                    format!("{}. {name}", i + 1)
                                } else {
                                    (i + 1).to_string()
                                };
                                let text = if stage == i {
                                    egui::RichText::new(text).strong()
                                } else {
                                    egui::RichText::new(text).weak()
                                };
                                ui.add_sized(
                                    [rail, 32.],
                                    egui::Button::selectable(stage == i, text)
                                        .sense(egui::Sense::hover()),
                                )
                                .on_hover_text(*name);
                            }
                        },
                    );
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        let width = ui.available_width();
                        let rev = d
                            .report
                            .as_ref()
                            .and_then(|r| r.inventory["revision"].as_u64())
                            .unwrap_or(s.manifest.revision);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{}   ·   {}   ·   Rev {rev}",
                                    STAGES[stage], s.manifest.name
                                ))
                                .strong(),
                            )
                            .truncate(),
                        );
                        if d.report.is_none() && d.worker.is_none() && !d.publishing {
                            d.options(ui, &self.client.record.manifest_path);
                        }
                        if let Some(r) = &d.report {
                            if d.published {
                                band(ui, |ui| {
                                    ui.strong("Navigation Links");
                                });
                                ui.horizontal(|ui| {
                                    ui.label(if r.zip {
                                        "Packed File"
                                    } else {
                                        "Output Folder"
                                    });
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                egui::RichText::new(
                                                    r.destination.display().to_string(),
                                                )
                                                .underline()
                                                .color(ui.visuals().hyperlink_color),
                                            )
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                        )
                                        .on_hover_text("Explore destination folder")
                                        .clicked()
                                    {
                                        let folder = if r.zip {
                                            r.destination.parent().unwrap()
                                        } else {
                                            &r.destination
                                        };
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
                                            d.error = e.to_string();
                                        }
                                    }
                                });
                            } else {
                                ui.add(
                                    egui::Label::new(format!(
                                        "Staged for {}",
                                        r.destination.display()
                                    ))
                                    .truncate(),
                                );
                            }
                            let status = if d.published {
                                if r.bypass {
                                    "Published · review bypassed"
                                } else {
                                    "Published · reviewed"
                                }
                            } else if d.publishing {
                                "Publishing"
                            } else {
                                "Awaiting release"
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(format!("{status} · {} files", r.files.len()));
                                let pending =
                                    r.inventory["pending_eco"].as_u64().unwrap_or_default();
                                let checks = r.inventory["checks"].as_array().unwrap();
                                let unchecked =
                                    checks.iter().filter(|c| c["status"] == "unchecked").count();
                                let warnings: usize =
                                    r.inventory["warnings"].as_array().map_or(0, Vec::len)
                                        + checks
                                            .iter()
                                            .filter_map(|c| c["findings"].as_array())
                                            .map(Vec::len)
                                            .sum::<usize>()
                                        + r.inventory["outputs"]
                                            .as_array()
                                            .into_iter()
                                            .flatten()
                                            .flat_map(|o| {
                                                o["populations"].as_array().into_iter().flatten()
                                            })
                                            .filter_map(|p| p["warnings"].as_array())
                                            .map(Vec::len)
                                            .sum::<usize>();
                                let text = if checks.is_empty() {
                                    "validation unchecked".into()
                                } else {
                                    format!("{unchecked} unchecked")
                                };
                                let color = if pending > 0
                                    || warnings > 0
                                    || unchecked > 0
                                    || checks.is_empty()
                                {
                                    Color32::ORANGE
                                } else {
                                    ui.visuals().text_color()
                                };
                                ui.colored_label(
                                    color,
                                    format!("{pending} pending ECO · {warnings} warnings · {text}"),
                                );
                            });
                        } else {
                            match release::destination(s, &d.config()) {
                                Ok(p) => {
                                    ui.add(
                                        egui::Label::new(format!("Destination · {}", p.display()))
                                            .truncate(),
                                    );
                                }
                                Err(e) => {
                                    ui.colored_label(Color32::LIGHT_RED, e.to_string());
                                }
                            }
                            ui.horizontal_wrapped(|ui| {
                                let color = if d.pending == Some(0) {
                                    ui.visuals().text_color()
                                } else {
                                    Color32::ORANGE
                                };
                                ui.colored_label(
                                    color,
                                    d.pending.map_or_else(
                                        || "ECO check unavailable".into(),
                                        |n| format!("{n} pending ECO rows"),
                                    ),
                                );
                                if !self.documents.dirty.is_empty() {
                                    ui.colored_label(
                                        Color32::ORANGE,
                                        "Save changes before preparing",
                                    );
                                }
                            });
                        }
                        if !d.error.is_empty() {
                            egui::ScrollArea::vertical()
                                .id_salt(("error", &d.error))
                                .max_height((size.y * 0.24).min(150.))
                                .show(ui, |ui| {
                                    ui.colored_label(ui.visuals().error_fg_color, &d.error);
                                });
                        }
                        if !d.preview.is_empty() {
                            if ui.small_button("Close preview").clicked() {
                                d.preview.clear();
                            }
                            egui::ScrollArea::both()
                                .id_salt(("view", &d.selected))
                                .max_height((size.y * 0.28).min(165.))
                                .show(ui, |ui| {
                                    ui.monospace(&d.preview);
                                });
                        }
                        let preparing = d.worker.is_some();
                        let reviewing = d.report.is_some();
                        let h =
                            (ui.available_height() - if width < 460. { 66. } else { 40. }).max(42.);
                        egui::ScrollArea::vertical()
                            .id_salt(("data", stage))
                            .max_height(h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if preparing || d.publishing {
                                    ui.spinner();
                                    ui.label(if d.publishing {
                                        "Publishing locally…"
                                    } else {
                                        &progress
                                    });
                                    ctx.request_repaint_after(Duration::from_millis(50));
                                } else if reviewing {
                                    d.details(ui, &self.client);
                                } else {
                                    d.configure(ui, s, &self.client.record.manifest_path);
                                    ui.horizontal_wrapped(|ui| {
                                        edit = ui.button("Output Jobs…").clicked();
                                        save = ui.button("Save All").clicked();
                                        commit = ui.button("Commit…").clicked();
                                    });
                                }
                            });
                        ui.separator();
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
                            |ui| {
                                let action = if preparing {
                                    let stop = ui.button("Stop");
                                    cancel = stop.clicked();
                                    stop
                                } else if d.publishing {
                                    ui.spinner()
                                } else if d.published {
                                    let close = ui.button("Close");
                                    done = close.clicked();
                                    close
                                } else if reviewing {
                                    if d.confirm {
                                        let keep = ui.button("Keep reviewing");
                                        if keep.clicked() {
                                            d.confirm = false;
                                        }
                                        cancel = ui.button("Discard").clicked();
                                        ui.label("Discard staged files?");
                                        keep
                                    } else {
                                        d.confirm = ui.button("Cancel").clicked();
                                        let release = ui.button(if d.zip {
                                            "Release · Pack Data"
                                        } else {
                                            "Release · Publish Folder"
                                        });
                                        publish = release.clicked();
                                        release
                                    }
                                } else {
                                    done = ui.button("Cancel").clicked();
                                    if ui
                                        .button(if d.zip {
                                            "Prepare & Pack"
                                        } else {
                                            "Prepare & Explore"
                                        })
                                        .on_hover_text("Skip review and publish after all checks")
                                        .clicked()
                                    {
                                        start = Some(true);
                                    }
                                    let prepare = ui.button("Prepare");
                                    if prepare.clicked() {
                                        start = Some(false);
                                    }
                                    prepare
                                };
                                if d.focus {
                                    action.request_focus();
                                    d.focus = false;
                                }
                            },
                        );
                    });
                });
            });
        if ctx.input(|i| i.viewport().close_requested()) {
            d.clear(&self.client);
            return;
        }
        if !open || escape {
            start = None;
            if d.worker.is_some() || d.publishing {
                cancel = true;
            } else if d.report.is_some() && !d.published {
                d.confirm = !escape || !d.confirm;
                d.focus = true;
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
            d.hidden = true;
        }
        if commit {
            self.git.show(0);
            d.hidden = true;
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
        } else if d.worker.as_ref().is_some_and(|w| w.is_finished())
            && !ctx.input(|i| i.pointer.primary_down())
        {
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
                    d.focus = true;
                }
                Err(e) => {
                    d.error = e;
                    d.clear(&self.client);
                }
            }
        }
        if !d.error.is_empty() && d.report.is_some() && !d.published {
            d.publishing = false;
            d.clear(&self.client);
            publish = false;
        }
        if publish && d.zip && !d.publishing {
            d.publishing = true;
            d.preview.clear();
            ctx.request_repaint();
        } else if publish || d.publishing {
            d.publishing = false;
            match request(&self.client, d.revision, d.token, Release::Publish)
                .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))
            {
                Ok(report) => {
                    d.report = Some(report);
                    d.published = true;
                    d.focus = true;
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

#[test]
fn release_pending_eco_includes_sheets_outside_the_active_tab() {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules/Dual.kicad_pro");
    let (mut state, _) = eda_engine::kicad_project::convert_project(&source).unwrap();
    let revision = ProjectRevision::new_session();
    let full = state.schematic.clone();
    assert_eq!(pending_eco(&state, None, revision), Some(0));
    state.schematic = full.document(full.id).unwrap();
    assert_ne!(pending_eco(&state, None, revision), Some(0));
    let panel = Panel::new(&state, &source, revision, Some(&full));
    assert_eq!(panel.pending, Some(0));
    let child = full.sheets.iter().find_map(|s| s.file).unwrap().0;
    state.schematic = full.document(child).unwrap();
    assert_eq!(pending_eco(&state, Some(&full), revision), Some(0));
    // A real board difference is still visible from a child tab.
    state.pcb.components[0].designator = "CHANGED1".into();
    assert!(pending_eco(&state, Some(&full), revision).is_some_and(|n| n > 0));
}

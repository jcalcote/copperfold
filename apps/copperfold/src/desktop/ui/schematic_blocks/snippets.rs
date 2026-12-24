//! Session-local folder and disk snapshots. The panel never populates the clipboard.
use super::*;
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone)]
struct Row {
    path: PathBuf,
    description: String,
    digest: Option<[u8; 32]>,
}
fn bytes(path: &Path) -> Result<Vec<u8>> {
    const LIMIT: u64 = 128 * 1024 * 1024;
    ensure!(
        path.symlink_metadata()?.is_file(),
        "Expected a local snippet file"
    );
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= LIMIT, "Snippet exceeds 128 MiB");
    Ok(data)
}
impl Row {
    fn read(path: PathBuf) -> Self {
        #[derive(serde::Deserialize)]
        struct Header {
            #[serde(default)]
            description: String,
        }
        let mut row = Self {
            path,
            description: String::new(),
            digest: None,
        };
        match bytes(&row.path) {
            Ok(data) => {
                row.digest = Some(Sha256::digest(&data).into());
                row.description = serde_json::from_slice::<Header>(&data)
                    .map_or_else(|_| "Invalid snippet".into(), |h| h.description);
            }
            Err(e) => row.description = e.to_string(),
        }
        row
    }
    fn name(&self) -> String {
        self.path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    fn matches(&self, q: &str) -> bool {
        self.name().to_lowercase().contains(q) || self.description.to_lowercase().contains(q)
    }
    fn checked(&self) -> Result<Vec<u8>> {
        let data = bytes(&self.path)?;
        ensure!(
            self.digest == Some(Sha256::digest(&data).into()),
            "Snippet has changed"
        );
        Ok(data)
    }
}
pub(super) struct Item {
    row: Row,
    pub(super) block: Block,
    preview: ProjectState,
}
fn preview(block: &Block) -> Result<ProjectState> {
    ensure!(block.portable(), "Not a portable snippet");
    let anchor = block
        .anchor()
        .ok_or_else(|| anyhow::anyhow!("Empty snippet"))?;
    let mut state = eda_engine::fixture::empty_project("Preview");
    state.symbols.symbols.clear();
    state.footprints.footprints.clear();
    let sheet = state.schematic.sheets[0].id;
    block.clone().paste(
        &mut state,
        sheet,
        Transform {
            anchor,
            destination: anchor,
            rotation: 0,
        },
        true,
    )?;
    // Reset permits intentionally unannotated or duplicate source references.
    // Details still shows exactly the names captured on the original sheet.
    for (copy, source) in state.schematic.components.iter_mut().zip(&block.components) {
        copy.designator.clone_from(&source.designator);
    }
    Ok(state)
}
impl Item {
    fn load(row: Row) -> Result<Self> {
        // Strip only our own metadata. Block rejects unsupported object
        // collections instead of silently placing a subset of the circuit.
        let mut file: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(&row.checked()?)?;
        if let Some(description) = file.remove("description") {
            ensure!(description.is_string(), "Invalid snippet description");
        }
        let block: Block = serde_json::from_value(file.into())?;
        let preview = preview(&block)?;
        Ok(Self {
            row,
            block,
            preview,
        })
    }
    pub(super) fn check(&self) -> Result<()> {
        self.row.checked().map(drop)
    }
    fn details(&self, ui: &mut egui::Ui) {
        ui.strong(self.row.name());
        ui.label(&self.row.description);
        let (symbols, footprints) = self.block.inventory().unwrap_or_default();
        let count = |n: usize, label: &str| format!("{n} {label}{}", if n == 1 { "" } else { "s" });
        ui.label(format!(
            "{} · {}\n{} · {}",
            count(self.block.components.len(), "component"),
            count(self.block.wires.len(), "wire"),
            count(symbols, "symbol"),
            count(footprints, "footprint")
        ));
        path_label(ui, &self.row.path);
        egui::CollapsingHeader::new("Preview")
            .default_open(true)
            .show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 155.),
                    egui::Sense::hover(),
                );
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 3., Color32::from_rgb(255, 254, 251));
                let grid = Stroke::new(0.6, Color32::from_gray(230));
                for x in (0..rect.width() as i32).step_by(15) {
                    p.vline(rect.left() + x as f32, rect.y_range(), grid);
                }
                for y in (0..rect.height() as i32).step_by(15) {
                    p.hline(rect.x_range(), rect.top() + y as f32, grid);
                }
                if let Some(bounds) = schematic_object_bounds(&self.preview) {
                    let view = View {
                        pcb_origin: None,
                        rect,
                        camera: Camera::fit(rect, bounds),
                    };
                    draw_schematic(
                        &p,
                        &self.preview,
                        &view,
                        &Selection::default(),
                        None,
                        (false, &Default::default()),
                        |_| None,
                    );
                }
            });
        for c in self.block.components.iter().take(6) {
            ui.label(format!("{}  {}", c.designator, c.value));
        }
    }
}

fn valid(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(
        !name.is_empty()
            && name.len() <= 100
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || " _-".contains(c)),
        "Use letters, numbers, spaces, underscores or hyphens (1–100 bytes)."
    );
    Ok(name)
}
enum Source {
    Capture {
        revision: Option<ProjectRevision>,
        sheet: Id,
        ids: Vec<Id>,
        block: Box<Block>,
    },
    Edit(Arc<Item>),
}
struct Draft {
    name: String,
    description: String,
    folder: PathBuf,
    source: Source,
    focus: bool,
}
impl Draft {
    fn publish(&self) -> Result<PathBuf> {
        let ext = match &self.source {
            Source::Capture { .. } => eda_format::native::SNIPPET.primary(),
            Source::Edit(item) => item
                .row
                .path
                .extension()
                .and_then(|s| s.to_str())
                .context("Missing snippet extension")?,
        };
        let dest = self.folder.join(format!("{}.{ext}", valid(&self.name)?));
        // Properties changes only metadata. Keep any nested extension fields
        // even when older model readers don't yet interpret them.
        let (mut data, old) = match &self.source {
            Source::Capture { block, .. } => (serde_json::to_value(block)?, None),
            Source::Edit(item) => (serde_json::from_slice(&item.row.checked()?)?, Some(item)),
        };
        data["description"] = self.description.clone().into();
        let mut temp = tempfile::NamedTempFile::new_in(&self.folder)?;
        serde_json::to_writer(&mut temp, &data)?;
        drop(data);
        temp.flush()?;
        temp.as_file().sync_all()?;
        let row = Row::read(temp.path().to_owned());
        Item::load(row)?;
        if let Some(item) = old {
            item.check()?;
            if item.row.path == dest {
                temp.persist(&dest)?;
                return Ok(dest);
            }
        }
        if let Err(e) = temp.persist_noclobber(&dest) {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                anyhow::bail!(
                    "A snippet named “{}” already exists. Choose another name or folder.",
                    self.name.trim()
                );
            }
            return Err(e.into());
        }
        if let Some(item) = old {
            item.check()
                .and_then(|()| Ok(fs::remove_file(&item.row.path)?))
                .map_err(|e| {
                    anyhow::anyhow!(
                        "Saved copy to {}. Original left in place · {e}",
                        dest.display()
                    )
                })?;
        }
        Ok(dest)
    }
}
#[derive(Default)]
pub(in crate::desktop::ui) struct Snippets {
    folder: Option<PathBuf>,
    rows: Vec<Row>,
    pub(super) selected: Option<Arc<Item>>,
    query: String,
    reveal_saved: bool,
    message: String,
    draft: Option<Draft>,
    chooser: Option<Chooser>,
    error: String,
}
struct Chooser {
    path: String,
    child: Option<String>,
}
enum Request {
    Select,
    Place,
    Properties,
}
impl Snippets {
    fn scan(&mut self, folder: PathBuf, choose: Option<&Path>) {
        self.folder = Some(folder.clone());
        self.selected = None;
        self.rows.clear();
        self.message.clear();
        match fs::read_dir(folder) {
            Ok(files) => {
                for f in files {
                    match f {
                        Ok(entry)
                            if entry
                                .path()
                                .extension()
                                .is_some_and(|ext| eda_format::native::SNIPPET.matches(ext)) =>
                        {
                            self.rows.push(Row::read(entry.path()))
                        }
                        Err(e) => self.message = e.to_string(),
                        _ => {}
                    }
                }
                self.rows
                    .sort_by_cached_key(|row| row.name().to_lowercase());
                if let Some(path) = choose
                    && let Some(row) = self.rows.iter().find(|r| r.path == path)
                {
                    self.select(row.clone());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.message =
                    "Folder not found. Save in the default folder or choose another path.".into()
            }
            Err(e) => self.message = e.to_string(),
        }
    }
    fn select(&mut self, row: Row) {
        self.selected = None;
        match Item::load(row) {
            Ok(item) => {
                self.selected = Some(Arc::new(item));
                self.message.clear();
            }
            Err(e) => self.message = format!("Cannot open snippet · {e} · Refresh (F5)"),
        }
    }
    fn choose(&mut self, folder: &Path) {
        self.error.clear();
        self.chooser = Some(Chooser {
            path: folder.display().to_string(),
            child: None,
        });
    }
}
fn path_label(ui: &mut egui::Ui, path: &Path) {
    let path = path.display().to_string();
    ui.add(egui::Label::new(egui::RichText::new(&path).weak()).truncate())
        .on_hover_text(path);
}
fn menu(ui: &mut egui::Ui, editable: bool, request: &mut Option<Request>) {
    if ui
        .add_enabled(editable, egui::Button::new("Place"))
        .clicked()
    {
        *request = Some(Request::Place);
        ui.close();
    }
    if ui.button("Properties…").clicked() {
        *request = Some(Request::Properties);
        ui.close();
    }
}
fn row_ui(ui: &mut egui::Ui, row: &Row, selected: bool, editable: bool) -> Option<Request> {
    let mut request = None;
    let (rect, r) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.), egui::Sense::click());
    let p = ui.painter();
    if selected || r.hovered() {
        p.rect_filled(
            rect,
            0.,
            if selected {
                Color32::from_rgb(87, 125, 161)
            } else {
                ui.visuals().widgets.hovered.bg_fill
            },
        );
    }
    let center = rect.left_center() + Vec2::new(19., 0.);
    p.rect_filled(
        Rect::from_center_size(center, Vec2::splat(28.)),
        1.,
        Color32::from_rgb(253, 220, 125),
    );
    surface::document_icon(p, center, "Schematic", Color32::from_rgb(132, 98, 32));
    let text = p.with_clip_rect(
        Rect::from_min_max(rect.min, rect.max - Vec2::new(28., 0.)).intersect(ui.clip_rect()),
    );
    for (y, label) in [
        (12., row.name()),
        (
            30.,
            row.description
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned(),
        ),
    ] {
        text.text(
            rect.min + Vec2::new(40., y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(12.),
            if selected {
                Color32::WHITE
            } else {
                ui.visuals().text_color()
            },
        );
    }
    if r.clicked() || r.secondary_clicked() {
        request = Some(Request::Select);
    }
    r.context_menu(|ui| menu(ui, editable, &mut request));
    let more = ui.put(
        Rect::from_center_size(
            rect.right_center() - Vec2::new(14., 0.),
            Vec2::new(25., 24.),
        ),
        egui::Button::new("…").frame(false),
    );
    if more.clicked() {
        request = Some(Request::Select);
    }
    egui::Popup::menu(&more).show(|ui| menu(ui, editable, &mut request));
    request
}
impl DesktopApp {
    fn snippet_target(&self) -> Option<Id> {
        if !self.tab.is_schematic()
            || self.documents.hierarchy.compiled.is_some()
            || !self.documents.tabs.contains(&self.tab)
        {
            return None;
        }
        Some(self.state.as_ref()?.schematic.sheets.first()?.id)
    }
    fn snippet_folder(&mut self) -> Option<PathBuf> {
        if self.free.snippet_folder.is_none() {
            match preferences::Preferences::path() {
                Ok(path) => self.free.snippet_folder = Some(path.with_file_name("Snippets")),
                Err(e) => {
                    self.status = e.to_string();
                    return None;
                }
            }
        }
        self.free.snippet_folder.clone()
    }
    pub(in crate::desktop::ui) fn snippet_create_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(
                self.snippet_target().is_some(),
                egui::Button::new("Create Snippet from selected objects"),
            )
            .clicked()
        {
            ui.close();
            self.create_snippet();
        }
    }
    fn create_snippet(&mut self) {
        let Some(sheet) = self.snippet_target() else {
            return;
        };
        self.reveal(PanelTab::Reuse);
        if self.clipboard_block().is_none() {
            self.snippets.message = self.status.clone();
            return;
        }
        let Some(folder) = self.snippet_folder() else {
            return;
        };
        let ids = self.selection.ids.clone();
        match Block::snippet(self.state.as_ref().unwrap(), &ids) {
            Ok(block) => {
                self.snippets.error.clear();
                self.snippets.draft = Some(Draft {
                    name: String::new(),
                    description: String::new(),
                    folder,
                    source: Source::Capture {
                        revision: self.revision,
                        sheet,
                        ids,
                        block: Box::new(block),
                    },
                    focus: true,
                });
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(in crate::desktop::ui) fn reuse_panel(&mut self, ui: &mut egui::Ui, mut refresh: bool) {
        let Some(folder) = self.snippet_folder() else {
            return;
        };
        let target = self.snippet_target();
        let editable = target.is_some();
        let d = &mut self.snippets;
        let mut capture = false;
        ui.horizontal(|ui| {
            let label = format!(
                "Local  ›  {}",
                folder.file_name().unwrap_or_default().to_string_lossy()
            );
            if ui
                .add_sized(
                    [(ui.available_width() - 65.).max(20.), 24.],
                    egui::Button::new(label).truncate(),
                )
                .on_hover_text(folder.display().to_string())
                .clicked()
            {
                d.choose(&folder);
            }
            capture = ui
                .add_enabled(editable, egui::Button::new("+"))
                .on_hover_text("Create Snippet from selected objects")
                .clicked();
            let (_, rect) = ui.allocate_space(Vec2::splat(20.));
            let gear = panel_tools::icon_button(
                ui,
                rect,
                "Snippets Folders and Refresh",
                |p, center, stroke| {
                    p.circle_stroke(center, 4., stroke);
                    for i in 0..8 {
                        let axis = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.);
                        p.line_segment([center + axis * 3.8, center + axis * 6.], stroke);
                    }
                },
            );
            egui::Popup::menu(&gear).show(|ui| {
                if ui.button("Snippets Folders…").clicked() {
                    d.choose(&folder);
                    ui.close();
                }
                if ui.button("Refresh    F5").clicked() {
                    refresh = true;
                    ui.close();
                }
            });
        });
        if refresh || d.folder.as_ref() != Some(&folder) {
            let path = d.selected.as_ref().map(|i| i.row.path.clone());
            d.scan(folder.clone(), path.as_deref());
        }
        panel_tools::search(ui, &mut d.query);
        let query = d.query.to_lowercase();
        if d.selected.as_ref().is_some_and(|i| !i.row.matches(&query)) {
            d.selected = None;
        }
        let sort = ui.label("Name").rect.right_center() + Vec2::new(10., 0.);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                sort - Vec2::Y * 3.,
                sort + Vec2::new(-4., 2.),
                sort + Vec2::new(4., 2.),
            ],
            ui.visuals().weak_text_color(),
            Stroke::NONE,
        ));
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("snippet rows")
            .max_height((ui.available_height() * 0.35).clamp(95., 240.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut found = false;
                for row in d.rows.iter().filter(|r| r.matches(&query)) {
                    found = true;
                    let selected = d.selected.as_ref().is_some_and(|i| i.row.path == row.path);
                    let rendered = ui.push_id((&row.path, row.digest), |ui| {
                        row_ui(ui, row, selected, editable)
                    });
                    if selected && d.reveal_saved {
                        rendered.response.scroll_to_me(Some(egui::Align::Center));
                        d.reveal_saved = false;
                    }
                    if let Some(req) = rendered.inner {
                        action = Some((row.clone(), req));
                    }
                }
                if !found {
                    ui.weak(if d.rows.is_empty() {
                        "No local snippets"
                    } else {
                        "No matching snippets"
                    });
                }
            });
        let mut request = None;
        if let Some((row, req)) = action {
            d.select(row);
            request = Some(req);
        }
        ui.separator();
        if !editable {
            ui.weak("Activate an editable schematic to place a snippet.");
        }
        if !d.message.is_empty() {
            ui.label(&d.message);
        }
        if let Some(item) = &d.selected {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(editable, egui::Button::new("Place"))
                    .clicked()
                {
                    request = Some(Request::Place);
                }
                if ui.button("Properties…").clicked() {
                    request = Some(Request::Properties);
                }
            });
            egui::CollapsingHeader::new("Details")
                .default_open(true)
                .show(ui, |ui| item.details(ui));
        }
        if capture {
            self.create_snippet();
        } else if let Some(req @ (Request::Place | Request::Properties)) = request
            && let Some(item) = d.selected.clone()
        {
            if let Err(e) = item.check() {
                d.message = format!("{e} · Refresh (F5)");
                d.selected = None;
            } else if matches!(req, Request::Properties) {
                d.error.clear();
                d.draft = Some(Draft {
                    name: item.row.name(),
                    description: item.row.description.clone(),
                    folder,
                    source: Source::Edit(item),
                    focus: true,
                });
            } else if let Some(sheet) = target {
                self.reset_editor_interaction();
                self.begin_block(Action::Snippet { sheet });
                ui.memory_mut(|m| m.stop_text_input());
                ui.ctx().send_viewport_cmd_to(
                    self.free.windows.destination(),
                    egui::ViewportCommand::Focus,
                );
            }
        }
    }
    pub(in crate::desktop::ui) fn snippet_dialog(&mut self, ctx: &egui::Context) {
        if self.snippets.draft.is_none() && self.snippets.chooser.is_none() {
            return;
        }
        let target = self.snippet_target();
        let whole = self.whole_schematic_selection();
        let default = preferences::Preferences::path()
            .ok()
            .map(|p| p.with_file_name("Snippets"));
        let d = &mut self.snippets;
        if let Some(chooser) = &mut d.chooser {
            let mut accepted = None;
            let mut ok = false;
            let mut back = false;
            let modal = surface::dialog(ctx, "snippet path").show(ctx, |ui| {
                surface::title(
                    ui,
                    if chooser.child.is_some() {
                        "Folder Properties"
                    } else if d.draft.is_some() {
                        "Choose Snippet Folder"
                    } else {
                        "Available Snippets Folders"
                    },
                    surface::Size::Form,
                );
                if let Some(child) = &mut chooser.child {
                    ui.label("Name");
                    ui.add(egui::TextEdit::singleline(child).desired_width(f32::INFINITY));
                    ui.label("Parent Folder");
                } else {
                    ui.label("Open a local folder containing schematic snippets.");
                    ui.label("Path");
                }
                ui.add(egui::TextEdit::singleline(&mut chooser.path).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    if ui.button("Open Folder…").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_directory(&chooser.path)
                            .pick_folder()
                    {
                        chooser.path = path.display().to_string();
                    }
                    if chooser.child.is_none() && ui.button("New Folder…").clicked() {
                        chooser.child = Some(String::new());
                        d.error.clear();
                    }
                });
                ui.label(&d.error);
                (ok, back) = buttons(ui, "OK");
            });
            if ok {
                let result = (|| -> Result<_> {
                    let mut path = PathBuf::from(&chooser.path);
                    if default.as_ref() == Some(&path) {
                        fs::create_dir_all(&path)?;
                    }
                    ensure!(
                        path.is_absolute() && path.is_dir(),
                        "Choose an existing folder using an absolute path."
                    );
                    if let Some(child) = &chooser.child {
                        path.push(valid(child)?);
                        fs::create_dir(&path)?;
                    }
                    fs::read_dir(&path)?;
                    Ok(path)
                })();
                match result {
                    Ok(path) => accepted = Some(path),
                    Err(e) => d.error = e.to_string(),
                }
            }
            if let Some(path) = accepted {
                d.chooser = None;
                d.error.clear();
                if let Some(draft) = &mut d.draft {
                    draft.folder = path;
                } else {
                    self.free.snippet_folder = Some(path.clone());
                    d.query.clear();
                    d.scan(path, None);
                    self.reveal(PanelTab::Reuse);
                }
            } else if back || modal.should_close() {
                d.error.clear();
                if chooser.child.take().is_none() {
                    d.chooser = None;
                }
            }
            return;
        }
        let Some(draft) = &mut d.draft else {
            return;
        };
        let creating = matches!(draft.source, Source::Capture { .. });
        let mut choose = false;
        let mut ok = false;
        let mut back = false;
        let modal = surface::dialog(ctx, "snippet properties").show(ctx, |ui| {
            let title = if creating {
                "New Schematic Snippet"
            } else {
                "Snippet Properties"
            };
            surface::title(ui, title, surface::Size::Form);
            ui.label("Name");
            let name =
                ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(f32::INFINITY));
            if std::mem::take(&mut draft.focus) {
                name.request_focus();
            }
            ui.label("Description");
            egui::ScrollArea::vertical().max_height(72.).show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut draft.description)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
            });
            if creating {
                ui.label("Save to");
                ui.add_enabled(
                    false,
                    egui::Button::new("Local").min_size(Vec2::new(ui.available_width(), 22.)),
                );
            }
            ui.label("Path");
            ui.horizontal(|ui| {
                ui.allocate_ui(
                    Vec2::new((ui.available_width() - 34.).max(20.), 22.),
                    |ui| path_label(ui, &draft.folder),
                );
                choose = ui.button("…").clicked();
            });
            ui.weak(concat!(
                "Includes referenced libraries and embedded assets. ",
                "Check redistribution rights before sharing."
            ));
            if !d.error.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &d.error);
            }
            (ok, back) = buttons(ui, if creating { "Create" } else { "OK" });
        });
        if modal.should_close() || back {
            d.draft = None;
        } else if choose {
            let path = draft.folder.clone();
            d.choose(&path);
        } else if ok {
            if let Source::Capture {
                revision,
                sheet,
                ids,
                ..
            } = &draft.source
                && (self.revision != *revision
                    || target != Some(*sheet)
                    || self.selection.ids != *ids
                    || !whole)
            {
                self.snippets.error =
                    "Selection or drawing changed. Cancel and select the objects again.".into();
                return;
            }
            let result = (|| -> Result<_> {
                valid(&draft.name)?;
                if default.as_ref() == Some(&draft.folder) {
                    fs::create_dir_all(&draft.folder)?;
                }
                draft.publish()
            })();
            match result {
                Ok(path) => {
                    let folder = draft.folder.clone();
                    self.free.snippet_folder = Some(folder.clone());
                    d.draft = None;
                    d.query.clear();
                    d.scan(folder, Some(&path));
                    d.reveal_saved = d.selected.is_some();
                    self.reveal(PanelTab::Reuse);
                    self.status = format!("Saved {}", path.display());
                }
                Err(e) => d.error = e.to_string(),
            }
        }
    }
}
fn buttons(ui: &mut egui::Ui, primary: &str) -> (bool, bool) {
    ui.separator();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let back = ui
            .add_sized([74., 24.], egui::Button::new("Cancel"))
            .clicked();
        let ok = ui
            .add_sized([74., 24.], egui::Button::new(primary))
            .clicked();
        (ok, back)
    })
    .inner
}

#[test]
fn snippets_preserve_legacy_and_stale_sources_and_never_clobber_neighbors() {
    let s = eda_engine::fixture::power_io();
    let c = &s.schematic.components[0];
    let block = Block::snippet(&s, &[c.id]).unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("Legacy.edasnip");
    let mut data = serde_json::to_value(&block).unwrap();
    data["dependencies"]["version"] = 1.into();
    data["dependencies"]
        .as_object_mut()
        .unwrap()
        .remove("counts");
    let bytes = serde_json::to_vec(&data).unwrap();
    fs::write(&path, &bytes).unwrap();
    let item = Arc::new(Item::load(Row::read(path.clone())).unwrap());
    assert_eq!(item.preview.schematic.components[0].value, c.value);
    assert_eq!(
        item.preview.schematic.components[0].designator,
        c.designator
    );
    let damaged = root.path().join("Out of range.edasnip");
    data["ports"] = serde_json::json!([{"name":"VCC"}]);
    fs::write(&damaged, serde_json::to_vec(&data).unwrap()).unwrap();
    assert!(Item::load(Row::read(damaged.clone())).is_err());
    data.as_object_mut().unwrap().remove("ports");
    data["components"][0]["position"]["x"] = i64::MAX.into();
    fs::write(&damaged, serde_json::to_vec(&data).unwrap()).unwrap();
    assert!(Item::load(Row::read(damaged)).is_err());
    let mut draft = Draft {
        name: "Existing".into(),
        description: "Sensor\nfeedback".into(),
        folder: root.path().to_owned(),
        source: Source::Edit(item.clone()),
        focus: false,
    };
    let other = root.path().join("Existing.edasnip");
    fs::write(&other, b"damaged").unwrap();
    assert!(Item::load(Row::read(other.clone())).is_err());
    assert!(
        draft
            .publish()
            .unwrap_err()
            .to_string()
            .contains("Choose another name or folder")
    );
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(fs::read(&other).unwrap(), b"damaged");
    draft.name = "Legacy".into();
    assert_eq!(draft.publish().unwrap(), path);
    assert!(item.check().is_err());
    assert!(draft.publish().is_err());
    let saved = Item::load(Row::read(path.clone())).unwrap();
    assert!(saved.row.matches("feedback"));
    assert!(saved.row.matches("sensor"));
    assert_eq!(item.block, saved.block);
    draft.source = Source::Edit(Arc::new(saved));
    draft.name = "Renamed".into();
    draft.folder = root.path().join("Child");
    assert!(draft.publish().is_err());
    assert!(path.exists());
    fs::create_dir(&draft.folder).unwrap();
    let new_path = draft.publish().unwrap();
    assert!(!path.exists());
    assert_eq!(Item::load(Row::read(new_path)).unwrap().block, item.block);
    for invalid in ["", "   ", "../test", "/path", "x\\y"] {
        assert!(valid(invalid).is_err());
    }
}

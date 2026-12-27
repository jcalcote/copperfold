//! Free views never receive a project client. A tab key denotes one snapshot,
//! independent of native IDs which are often shared by copied designs.
use super::navigation::{EditorView::*, Navigation};
use super::preferences::Preferences;
use super::*;
use anyhow::{Context, Result, ensure};
use eda_format::{cfb, model_codec as codec};
use egui::Key;
use same_file::Handle;
use std::path::{Path, PathBuf};

// Keep file identity handles and writer reservations through replacement.
// On Windows tempfile uses MoveFileEx alone. Rust's rename also supports
// FileRenameInfoEx for an open destination that permits delete sharing.
pub(super) fn replace_saved(temp: tempfile::NamedTempFile, path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let mut staged = temp.into_temp_path();
        winsafe::SetFileAttributes(
            staged.to_str().context("Invalid staging path")?,
            winsafe::co::FILE_ATTRIBUTE::NORMAL,
        )?;
        std::fs::rename(&staged, path)?;
        staged.disable_cleanup(true);
    }
    #[cfg(not(windows))]
    temp.persist(path)?;
    Ok(())
}

pub(super) const TYPES: [(eda_format::native::Suffix, &str); 8] = [
    (eda_format::native::SHEET, "Schematic"),
    (eda_format::native::BOARD, "PCB"),
    (eda_format::native::SYMBOLS, "Schematic Library"),
    (eda_format::native::FOOTPRINTS, "PCB Library"),
    (eda_format::native::BOM, "ActiveBOM"),
    (eda_format::native::DRAWING, "Draftsman Drawing"),
    (eda_format::native::JOB, "Output Job"),
    (
        eda_format::native::REPORT,
        "Design Rule Verification Report",
    ),
];

pub(super) fn pick() -> Vec<PathBuf> {
    let mut extensions = eda_format::native::PROJECT.0.to_vec();
    extensions.extend(eda_format::native::GROUP.0);
    extensions.extend(TYPES.into_iter().flat_map(|(suffix, _)| suffix.0));
    let mut picker = crate::desktop::file_dialog()
        .set_title("Open")
        .add_filter("Supported files", &extensions)
        .add_filter("Project group", &eda_format::native::GROUP.0)
        .add_filter("Copperfold project", &eda_format::native::PROJECT.0);
    for (ext, name) in TYPES {
        picker = picker.add_filter(name, &ext.0);
    }
    picker
        .add_filter("All files", &["*"])
        .pick_files()
        .unwrap_or_default()
}
// egui's consume_key deliberately ignores extra Shift/Alt. Match the
// individual event (including modifiers released in the same frame).
pub(super) fn exact_key(ui: &egui::Ui, key: Key, accept: impl Fn(egui::Modifiers) -> bool) -> bool {
    ui.input_mut(|i|{
        let count=i.events.len();
        i.events.retain(|e|!matches!(e,egui::Event::Key{key:k,pressed:true,modifiers:m,..} if *k==key && !m.mac_cmd && accept(*m)));
        count!=i.events.len()
    })
}
fn ctrl(ui: &egui::Ui, key: Key) -> bool {
    exact_key(ui, key, |m| m.ctrl && !m.shift && !m.alt)
}
pub(super) fn shortcut(ui: &mut egui::Ui) -> bool {
    ctrl(ui, Key::O)
}
pub(super) fn quick(ui: &mut egui::Ui) -> bool {
    surface::quick(ui, "Open", "Open file (Ctrl+O)", true)
}
pub(super) fn menu(ui: &mut egui::Ui) -> bool {
    if ui
        .add(egui::Button::new((surface::gutter("Open"), "Open…")).shortcut_text("Ctrl+O"))
        .clicked()
    {
        ui.close();
        true
    } else {
        false
    }
}

pub(super) use eda_session::lease::Lease;
use eda_session::lease::normalized;
mod edit;
mod parts;
mod place;
use edit::*;
pub(super) use edit::{Action, save_menu};

#[derive(Default)]
pub(super) struct Files {
    pub snippet_folder: Option<PathBuf>,
    pub storage: history::Manager,
    pub docks: DockState,
    pub windows: windows::Windows,
    pub workspace: group::saved::Workspace,
    pub review: Option<Box<group::Review>>,
    pub exit_layout: Option<startup::Layout>,
    pub cancelled: bool,
    pub new_project: bool,
    tabs: Vec<Snapshot>,
    pub active: Option<Id>,
    pub focus: Option<Id>,
    pub requests: Vec<PathBuf>,
    pub pending: Vec<PathBuf>,
    pub members: Vec<(Id, Lease)>,
    progress: Option<(usize, std::time::Instant)>,
}
pub(super) struct Snapshot {
    key: Id,
    lease: Lease,
    kind: usize,
    data: Content,
    draft: Option<Draft>,
    settings_digest: Option<[u8; 32]>,
}
enum Content {
    Library(Box<parts::Library>),
    Design(Vec<(String, Design)>, usize),
    Settings(String, f32),
}
impl Snapshot {
    fn read(path: &Path) -> Result<Self> {
        Self::read_reserved(path, None)
    }
    pub(super) fn read_reserved(path: &Path, held: Option<Lease>) -> Result<Self> {
        let kind = TYPES
            .iter()
            .position(|(ext, _)| path.extension().is_some_and(|x| ext.matches(x)))
            .context("Unsupported type. Choose a native Copperfold file.")?;
        // Inspection can fall back to opening a read-only handle without a
        // lease. Do not block that path on a named pipe in an external drop.
        ensure!(!special_file(path), "Expected a regular file");
        let lease = if let Some(l) = held {
            l
        } else if kind < 2 {
            Lease::inspect(path)?
        } else {
            Lease::acquire(path, false)?
        };
        let file = lease.identity.as_ref().context("File not found")?.as_file();
        ensure!(
            file.metadata()?.len() <= 256 * 1024 * 1024,
            "File exceeds the 256 MiB inspection limit"
        );
        let bytes = std::fs::read(&lease.path)?;
        ensure!(
            Handle::from_path(&lease.path)? == **lease.identity.as_ref().unwrap(),
            "File changed during open"
        );
        use sha2::Digest;
        let settings_digest = (kind >= 4).then(|| sha2::Sha256::digest(&bytes).into());
        let mut draft = None;
        let data = match kind {
            0 => {
                let doc = cfb::read_bytes(&bytes)?;
                let sch = codec::decode_schematic(&doc)?;
                ensure!(!sch.sheets.is_empty(), "Missing sheet");
                let mut pages = vec![];
                for sheet in &sch.sheets {
                    pages.push((sheet.name.clone(), Design::sheet(&sch, sheet)?));
                }
                let mut state = eda_engine::fixture::project_only("");
                state.schematic = sch;
                let mut d = Draft::open(path, &lease, bytes, state, false);
                d.restore(&doc);
                for (i, (_, page)) in pages.iter_mut().enumerate() {
                    d.details(page, i)?;
                }
                draft = Some(d);
                Content::Design(pages, 0)
            }
            1 => {
                let mut state = eda_engine::fixture::project_only("");
                state.pcb = codec::decode_pcb(&cfb::read_bytes(&bytes)?)?;
                let d = Design::board(&state.pcb)?;
                draft = Some(Draft::open(path, &lease, bytes, state, true));
                Content::Design(vec![("PCB".into(), d)], 0)
            }
            2 | 3 => {
                // The library browser reads only the supplied library and its peer.
                // Keep the peer inactive, even for copied records with identical IDs.
                let mut state = eda_engine::fixture::project_only("");
                let native = cfb::read_bytes(&bytes)?;
                if kind == 2 {
                    state.symbols = codec::decode_symbols(&native)?;
                } else {
                    state.footprints = codec::decode_footprints(&native)?;
                }
                let mut d = Draft::open(path, &lease, bytes, state, false);
                d.library(kind == 3, &native);
                draft = Some(d);
                Content::Library(Default::default())
            }
            _ => {
                use std::fmt::Write;
                let mut text = String::new();
                match kind {
                    7 => {
                        text = std::str::from_utf8(&bytes)?.to_owned();
                    }
                    4 => {
                        let bom = eda_format::project_io::parse_bom(&bytes)?;
                        writeln!(
                            text,
                            "Production quantity   {}\nShow not fitted   {}\n\nColumns",
                            bom.settings.quantity, bom.settings.show_not_fitted
                        )?;
                        for c in &bom.settings.current.columns {
                            writeln!(
                                text,
                                "  {:?}   {}   {}   {} px",
                                c.key,
                                c.alias,
                                if c.visible { "Shown" } else { "Hidden" },
                                c.width
                            )?;
                        }
                        write!(
                            text,
                            "\nSaved settings\n{}",
                            serde_json::to_string_pretty(&bom)?
                        )?;
                    }
                    5 => {
                        let doc: eda_model::project::DrawingFile = serde_json::from_slice(&bytes)?;
                        let drawing: eda_engine::publishing::Drawing =
                            serde_json::from_value(doc.content.clone())?;
                        ensure!(
                            !doc.id.is_nil() && doc.id == drawing.id && !drawing.sheets.is_empty(),
                            "Invalid drawing definition"
                        );
                        drawing.check()?;
                        writeln!(
                            text,
                            "{}   {}   {}\nSource   {}",
                            drawing.title, drawing.number, drawing.author, drawing.source
                        )?;
                        for sheet in &drawing.sheets {
                            writeln!(
                                text,
                                "\nSheet   {}   {} × {} mm",
                                sheet.name, sheet.size[0], sheet.size[1]
                            )?;
                            for item in &sheet.items {
                                writeln!(
                                    text,
                                    "  {:?}   ({}, {}) mm",
                                    item.kind, item.at[0], item.at[1]
                                )?;
                            }
                        }
                        write!(
                            text,
                            "\nSaved definition\n{}",
                            serde_json::to_string_pretty(&doc)?
                        )?;
                    }
                    _ => {
                        let job =
                            eda_format::manifest::parse_output_job(std::str::from_utf8(&bytes)?)?;
                        writeln!(
                            text,
                            "{}\nGerber layers   {}\nDrill enabled   {}\nDRC enabled   {}",
                            job.name,
                            job.gerber_layers.join(", "),
                            job.drill_enabled,
                            job.drc_enabled
                        )?;
                        if let Some(layout) = &job.layout {
                            writeln!(text, "Active outputs   {:?}", layout.active.rows)?;
                            for folder in &layout.active.folders {
                                writeln!(text, "  {}   {:?}", folder.name, folder.links)?;
                            }
                        }
                        write!(
                            text,
                            "\nSaved settings\n{}",
                            serde_json::to_string_pretty(&job)?
                        )?;
                    }
                }
                Content::Settings(text, 14.)
            }
        };
        Ok(Self {
            key: Id::new_v4(),
            kind,
            lease,
            data,
            draft,
            settings_digest,
        })
    }
    fn label(&self) -> String {
        let path = &self.lease.path;
        format!(
            "{}{} · {}",
            if self.dirty() { "* " } else { "" },
            path.file_name().unwrap_or_default().to_string_lossy(),
            path.parent().unwrap_or(path).display()
        )
    }
    fn show(&mut self, ui: &mut egui::Ui) -> bool {
        let mut open = false;
        ui.horizontal_wrapped(|ui| {
            if let Some(d) = &self.draft {
                d.header(ui);
            } else {
                ui.strong(format!("{} · Read-only snapshot", TYPES[self.kind].1));
            }
            open = ui
                .button("Open Project…")
                .on_hover_text("Select the owning project to resolve references and edit")
                .clicked();
            ui.label("Close and reopen to refresh disk changes.");
        });
        ui.label(match self.kind{
 0=>"Embedded symbols are unbound. ? requires the owning project. Decorative graphics, notes and directives are omitted.",
 1=>"Unresolved footprints marked ? at their saved locations. Land geometry and computed fills require the owning project. Only outline, copper boundaries, routes, vias and placement anchors shown.",
 2|3=>"External models and paired links unresolved. Free sheet placements are unbound.",
 _=>"Saved definition only. Project references unresolved. Open the owning project to calculate or export."
 });
        ui.separator();
        ui.push_id(self.key, |ui| match &mut self.data {
            Content::Design(pages, index) => {
                if pages.len() > 1 {
                    egui::ComboBox::from_label("Sheet")
                        .selected_text(&pages[*index].0)
                        .show_ui(ui, |ui| {
                            for (i, (name, _)) in pages.iter().enumerate() {
                                ui.selectable_value(index, i, name);
                            }
                        });
                }
                let draft = self.draft.as_mut().unwrap();
                pages[*index].1.show(ui, draft, &mut self.lease, *index);
            }
            Content::Library(lib) => lib.show(
                ui,
                self.draft.as_mut().unwrap(),
                &mut self.lease,
                self.kind == 3,
            ),
            Content::Settings(text, size) => {
                ui.horizontal(|ui| {
                    if ui.button("Fit").clicked() {
                        *size = 14.;
                    }
                    ui.add(egui::Slider::new(size, 9.0..=28.0).text("Text size"));
                });
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(&*text).monospace().size(*size))
                    });
            }
        });
        open
    }
}

struct Design {
    objects: Vec<Shape>,
    extents: Vec<Point>,
    properties: String,
    camera: Option<Camera>,
    selected: Option<usize>,
}
struct Shape {
    route: Option<Id>,
    path: Vec<Point>,
    label: String,
    color: Color32,
    width: i64,
    info: String,
}
impl Design {
    fn new(properties: String) -> Self {
        Self {
            objects: vec![],
            extents: vec![],
            properties,
            camera: None,
            selected: None,
        }
    }
    fn add(
        &mut self,
        path: &[Point],
        label: String,
        color: Color32,
        width: i64,
        item: &impl serde::Serialize,
    ) -> Result<()> {
        ensure!(
            path.iter()
                .all(|p| p.x.unsigned_abs() < 1 << 60 && p.y.unsigned_abs() < 1 << 60),
            "Out of range geometry"
        );
        if !path.is_empty() {
            self.objects.push(Shape {
                route: None,
                path: path.into(),
                label,
                color,
                width,
                info: serde_json::to_string(item)?,
            });
        }
        Ok(())
    }
    fn sheet(s: &eda_model::Schematic, page: &eda_model::Sheet) -> Result<Self> {
        let mut d = Self::new(format!(
            "{}\n{}\n{}\n{} ports · {} blocks\n{} buses",
            page.name,
            page.id,
            s.id,
            page.ports.len(),
            page.symbols.len(),
            page.buses.len()
        ));
        for b in &page.buses {
            d.add(&b.vertices, String::new(), Color32::LIGHT_BLUE, 0, b)?;
        }
        for t in &page.ports {
            d.add(&[t.position], t.name.clone(), Color32::GOLD, 0, t)?;
        }
        for block in &page.symbols {
            let a = block.position;
            let size = block.dimensions();
            let b = Point::new(a.x.saturating_add(size.x), a.y.saturating_add(size.y));
            d.add(
                &[a, Point::new(b.x, a.y), b, Point::new(a.x, b.y), a],
                "? Sheet".into(),
                Color32::LIGHT_BLUE,
                0,
                block,
            )?;
        }
        for w in s.wires.iter().filter(|record| record.sheet_id == page.id) {
            d.add(&w.vertices, String::new(), Color32::LIGHT_GREEN, 0, w)?;
            if w.vertices.len() > 1 {
                d.objects.last_mut().unwrap().route = Some(w.id);
            }
        }
        for j in s
            .junctions
            .iter()
            .filter(|record| record.sheet_id == page.id)
        {
            d.add(&[j.position], String::new(), Color32::LIGHT_GREEN, 0, j)?;
        }
        for l in s.labels.iter().filter(|record| record.sheet_id == page.id) {
            d.add(&[l.position], l.name.clone(), Color32::LIGHT_BLUE, 0, l)?;
        }
        for c in s
            .components
            .iter()
            .filter(|record| record.sheet_id == page.id)
        {
            d.add(
                &[c.position],
                format!("? {}", c.designator),
                Color32::YELLOW,
                0,
                c,
            )?;
        }
        Ok(d)
    }
    fn board(b: &eda_model::Pcb) -> Result<Self> {
        let mut d = Self::new(format!(
            "PCB {}\n{} components · {} pads\n{} nets · {} routes · {} vias\n{} copper layers",
            b.id,
            b.components.len(),
            b.pads.len(),
            b.nets.len(),
            b.tracks.len(),
            b.vias.len(),
            b.board.copper_layers
        ));
        let mut outline = b.board.outline.clone();
        if let Some(&p) = outline.first() {
            outline.push(p);
        }
        d.add(&outline, String::new(), Color32::WHITE, 0, &b.board.outline)?;
        for f in &b.board.fixed_copper {
            let mut points = f.vertices.clone();
            if let Some(&p) = points.first() {
                points.push(p);
            }
            d.add(&points, String::new(), Color32::LIGHT_RED, 0, f)?;
        }
        for f in &b.board.pours.polygons {
            let mut points = f.outline.clone();
            if let Some(&p) = points.first() {
                points.push(p);
            }
            d.add(&points, String::new(), Color32::DARK_GRAY, 0, f)?;
        }
        for t in &b.tracks {
            d.add(
                &t.vertices,
                String::new(),
                if t.layer == Layer::TopCopper {
                    Color32::LIGHT_RED
                } else {
                    Color32::LIGHT_BLUE
                },
                t.width,
                t,
            )?;
            if t.vertices.len() > 1 {
                d.objects.last_mut().unwrap().route = Some(t.id);
            }
        }
        for v in &b.vias {
            d.add(&[v.position], String::new(), Color32::GOLD, v.diameter, v)?;
        }
        let mut lands = HashMap::<_, Vec<_>>::new();
        for pad in &b.pads {
            lands.entry(pad.component_id).or_default().push(pad);
        }
        for c in &b.components {
            let pads = lands.remove(&c.id).unwrap_or_default();
            d.add(
                &[c.position],
                format!("? {}", c.designator),
                Color32::YELLOW,
                0,
                &(c, pads),
            )?;
        }
        Ok(d)
    }
    fn show(&mut self, ui: &mut egui::Ui, draft: &mut Draft, lease: &mut Lease, index: usize) {
        draft.controls(ui, lease, index);
        egui::Panel::right("snapshot_props")
            .resizable(false)
            .exact_size(280.)
            .show(ui, |ui| {
                ui.heading("Properties");
                if ui.button("Document summary").clicked() {
                    self.selected = None;
                }
                ui.small("Coordinates in native units");
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(i) = self.selected {
                            let info = &self.objects[i].info;
                            let text = serde_json::from_str::<serde_json::Value>(info)
                                .and_then(|v| serde_json::to_string_pretty(&v));
                            ui.monospace(text.as_deref().unwrap_or(info));
                        } else {
                            ui.label(&self.properties);
                        }
                    });
            });
        ui.horizontal(|ui| {
            if ui.button("Fit").clicked() {
                self.camera = None;
            }
            ui.label(format!(
                "Grid {} mil · Drag background to pan",
                draft.grid(index) as f64 / 1e4
            ));
            ui.add(egui::Label::new(&draft.message).truncate())
                .on_hover_text(&draft.message);
        });
        let (r, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = r.rect;
        p.rect_filled(rect, 0., Color32::from_rgb(21, 30, 41));
        let cam = self.camera.get_or_insert_with(|| {
            let mut points = self
                .objects
                .iter()
                .flat_map(|o| &o.path)
                .chain(&self.extents);
            let mut lo = points.next().copied().unwrap_or(Point::new(0, 0));
            let mut hi = lo;
            for q in points {
                lo.x = lo.x.min(q.x);
                lo.y = lo.y.min(q.y);
                hi.x = hi.x.max(q.x);
                hi.y = hi.y.max(q.y);
            }
            if !draft.pcb && self.objects.is_empty() {
                let sheet = &draft.current().schematic.sheets[index];
                hi = Point::new(
                    sheet.width.clamp(1, 1 << 50),
                    sheet.height.clamp(1, 1 << 50),
                );
                if draft.placing.is_some() {
                    // Start close enough to see pins. Fit after Escape shows the page.
                    hi.x = hi.x.min(30_000_000);
                    hi.y = hi.y.min(20_000_000);
                }
            }
            let pad = egui::vec2(
                (rect.width() * 0.15).clamp(0., 92.),
                (rect.height() * 0.12).clamp(0., 25.),
            );
            let mut camera = Camera::fit(rect.shrink2(pad), (lo, hi));
            if draft.pcb {
                camera.vertical = -1.;
            }
            camera
        });

        if let Some(pos) = r.hover_pos() {
            cam.zoom_at(
                rect,
                pos,
                (ui.input(|i| i.smooth_scroll_delta.y) * 0.002).exp(),
            );
        }
        let v = View {
            pcb_origin: None,
            rect,
            camera: *cam,
        };
        let pan_id = r.id.with("pan");
        if draft.placing.is_none()
            && ui.is_enabled()
            && r.contains_pointer()
            && ui.input(|i| i.pointer.primary_pressed())
            && let Some(pos) = ui.input(|i| i.pointer.press_origin())
        {
            let pan = !draft.pick(self, &v, pos, ui.input(|i| i.modifiers.ctrl));
            ui.data_mut(|d| d.insert_temp(pan_id, pan));
        }
        if r.dragged() && ui.data(|d| d.get_temp::<bool>(pan_id) == Some(true)) {
            self.camera.as_mut().unwrap().pan(r.drag_delta());
        }
        let mut hit = None;
        let mut best = 9.;
        for (i, o) in self.objects.iter().enumerate() {
            let color = if self.selected == Some(i) {
                Color32::WHITE
            } else {
                o.color
            };
            let width = (o.width as f32 / NATIVE_PER_MM * v.camera.scale).max(1.5);
            let start = v.screen(o.path[0]);
            if o.path.len() == 1 {
                p.circle_filled(start, (width / 2.).max(3.), color);
            }
            if !o.label.is_empty() {
                p.text(
                    start + egui::vec2(4., 0.),
                    egui::Align2::LEFT_BOTTOM,
                    &o.label,
                    egui::FontId::proportional(13.),
                    color,
                );
            }
            let mut last = start;
            let pointer = r.interact_pointer_pos().filter(|_| r.clicked());
            let mut distance = pointer.map_or(f32::INFINITY, |q| q.distance(start));
            for point in o.path.iter().skip(1) {
                let next = v.screen(*point);
                p.line_segment([last, next], (width, color));
                if let Some(q) = pointer {
                    let delta = next - last;
                    let t = ((q - last).dot(delta) / delta.length_sq().max(0.00001)).clamp(0., 1.);
                    distance = distance.min(q.distance(last + delta * t));
                }
                last = next;
            }
            if distance <= best {
                best = distance;
                hit = Some(i);
            }
        }
        draft.draw_components(&v, &p, index);
        if draft.placing.is_some() {
            if draft.float(&v, &p, &r, index, lease)
                && let Err(e) = draft.refresh(self, index)
            {
                draft.message = format!("{e:#}");
            }
            return;
        }
        if r.clicked() {
            self.selected = hit;
            draft.pickup = None;
        }
        if draft.preview(ui, &v, &p, lease, index)
            && let Err(e) = draft.refresh(self, index)
        {
            draft.message = e.to_string();
        }
    }
}

impl Files {
    pub fn label(&self, id: Id) -> String {
        self.tabs
            .iter()
            .find(|s| s.key == id)
            .map(Snapshot::label)
            .unwrap_or_default()
    }
    pub fn short_label(&self, id: Id) -> String {
        let Some(tab) = self.tabs.iter().find(|s| s.key == id) else {
            return String::new();
        };
        let path = &tab.lease.path;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut suffix = PathBuf::from(&*name);
        for dir in path.components().rev().skip(1) {
            if !self
                .tabs
                .iter()
                .any(|s| s.key != id && s.lease.path.ends_with(&suffix))
                && !self.members.iter().any(|(_, l)| l.path.ends_with(&suffix))
            {
                break;
            }
            suffix = Path::new(dir.as_os_str()).join(suffix);
        }
        let name = format!("{}{}", if tab.dirty() { "* " } else { "" }, name);
        if let Some(dir) = suffix.parent().filter(|d| !d.as_os_str().is_empty()) {
            format!("{} · {}", name, dir.display())
        } else {
            name
        }
    }
    pub fn views(&self) -> impl Iterator<Item = EditorView> + '_ {
        self.tabs.iter().map(|s| Free(s.key))
    }
    pub(super) fn source_lease(&self, path: &Path) -> Result<Option<Lease>> {
        let Some(tab) = self.tabs.iter().find(|s| s.lease.matches(path)) else {
            return Ok(None);
        };
        ensure!(
            !tab.dirty(),
            "Save {} separately and retry Add to Project",
            path.display()
        );
        if let Some(d) = &tab.draft {
            d.check_source(&tab.lease)?;
        } else {
            use sha2::Digest;
            ensure!(
                tab.settings_digest == Some(sha2::Sha256::digest(std::fs::read(path)?).into())
                    && Handle::from_path(path).ok().as_ref() == tab.lease.identity.as_deref(),
                "Source changed · reopen {}",
                path.display()
            );
        }
        Ok(Some(tab.lease.clone()))
    }
    pub(super) fn detached(&mut self, mut file: Snapshot) -> Id {
        if let Some(d) = &mut file.draft {
            d.released(&file.lease);
        }
        let id = file.key;
        self.tabs.push(file);
        id
    }
    pub fn existing(&self, path: &Path) -> Option<Id> {
        self.tabs
            .iter()
            .find(|s| s.lease.identity.is_some() && s.lease.matches(path))
            .map(|s| s.key)
    }
    pub fn remove(&mut self, key: Id) {
        self.tabs.retain(|s| s.key != key);
        if self.active == Some(key) {
            self.active = None;
        }
        if self.focus == Some(key) {
            self.focus = None;
        }
    }
    pub(super) fn content(&mut self, ui: &mut egui::Ui) -> bool {
        if let Some((count, at)) = self.progress {
            if at.elapsed() < Duration::from_millis(750) {
                ui.add(egui::ProgressBar::new(1.).text(format!("Opened {count} documents")));
                ui.ctx().request_repaint();
            } else {
                self.progress = None;
            }
        }
        self.tabs
            .iter_mut()
            .find(|s| Some(s.key) == self.active)
            .is_some_and(|s| s.show(ui))
    }
    fn tree(
        &mut self,
        ui: &mut egui::Ui,
        search: &str,
        prefs: &Preferences,
        project: Option<&str>,
    ) -> Tree {
        let mut action = Tree::None;
        let mut request = None;
        let mut focus = self.focus;
        if self.tabs.is_empty() {
            return action;
        }
        let root = project_row::folder(ui, "Free Documents", search, true, |ui| {
            for (kind, (_, name)) in TYPES.iter().enumerate() {
                let items = self
                    .tabs
                    .iter()
                    .filter(|s| s.kind == kind)
                    .collect::<Vec<_>>();
                let visible = items
                    .iter()
                    .filter(|s| {
                        format!("{} {name}", s.label())
                            .to_lowercase()
                            .contains(search)
                    })
                    .collect::<Vec<_>>();
                if visible.is_empty() {
                    continue;
                }
                let header = project_row::folder(ui, name, search, true, |ui| {
                    for s in visible {
                        let label = self.short_label(s.key);
                        let r = project_row::indent(ui, s.key, |ui| {
                            project_row::Row {
                                kind: name,
                                name: label.strip_prefix("* ").unwrap_or(&label),
                                open: true,
                                dirty: s.dirty(),
                                selected: self.active == Some(s.key),
                                ..Default::default()
                            }
                            .show(ui, ui.make_persistent_id(s.key))
                        });
                        let icon = insight::icon(&r);
                        if prefs.previews[1] && self.insight(s.key, &r, icon).is_some() {
                            action = Tree::Open(vec![s.key]);
                        }
                        if prefs.files.paths
                            && !ui
                                .input(|i| i.pointer.hover_pos().is_some_and(|p| icon.contains(p)))
                        {
                            r.clone().on_hover_text(s.label());
                        }
                        if r.clicked() || r.secondary_clicked() {
                            focus = Some(s.key);
                            action = Tree::Focus;
                        }
                        if r.double_clicked() || r.clicked() && prefs.click_mode != 0 {
                            action = Tree::Open(vec![s.key]);
                        }
                        if focus == Some(s.key) {
                            ui.painter().rect_stroke(
                                r.rect,
                                2.,
                                (1., ui.visuals().strong_text_color()),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if project.is_some() {
                            r.dnd_set_drag_payload(Transfer(s.key));
                        }
                        r.context_menu(|ui| {
                            ui.menu_button("History & Version Control", |ui| {
                                if let Some(legacy) = history::entries(ui) {
                                    request = Some((s.lease.path.clone(), legacy));
                                }
                            });
                            if let Some(name) = project {
                                ui.menu_button("Add to Project", |ui| {
                                    if ui.button(name).clicked() {
                                        action = Tree::Add(s.key);
                                        ui.close();
                                    }
                                });
                            }
                            if let Some(a) = save_menu(ui, s.draft.is_some()) {
                                action = Tree::Save(s.key, a);
                            }
                            if ui.button("Open").clicked() {
                                action = Tree::Open(vec![s.key]);
                                ui.close();
                            }
                            if ui.button("Close").clicked() {
                                action = Tree::Close(vec![s.key]);
                                ui.close();
                            }
                        });
                    }
                });
                header.context_menu(|ui| {
                    action = category(ui, items.into_iter().map(|s| s.key).collect())
                });
            }
        });
        root.context_menu(|ui| action = category(ui, self.tabs.iter().map(|s| s.key).collect()));
        if request.is_some() {
            self.storage.request = request;
        }
        self.focus = focus;
        action
    }
}
struct Transfer(Id);
enum Tree {
    Add(Id),
    None,
    Focus,
    Open(Vec<Id>),
    Close(Vec<Id>),
    Save(Id, Action),
    SaveAll(Vec<Id>),
}
fn category(ui: &mut egui::Ui, ids: Vec<Id>) -> Tree {
    if ui.button("Open All").clicked() {
        ui.close();
        Tree::Open(ids)
    } else if ui.button("Save All").clicked() {
        ui.close();
        Tree::SaveAll(ids)
    } else if ui.button("Close All").clicked() {
        ui.close();
        Tree::Close(ids)
    } else {
        Tree::None
    }
}

impl DesktopApp {
    fn can_activate_free(&mut self) -> bool {
        if self.tool != Tool::Select || self.dragging {
            self.open_feedback(
                "Finish or cancel the current command before switching documents.".into(),
            );
            return false;
        }
        if self.free.active.is_none() && !self.can_activate() {
            self.open_feedback(self.status.clone());
            return false;
        }
        true
    }
    pub(super) fn activate_free(&mut self, key: Id) {
        if self.can_activate_free() {
            self.select_free(key);
        }
    }
    fn select_free(&mut self, key: Id) {
        self.free.cancel_drag();
        self.flow.active = None;
        self.free.active = Some(key);
        self.free.windows.reveal(Free(key));
        self.documents.nav.panel.attachment = None;
        self.free.workspace.focused = false;
        self.free.focus = Some(key);
        self.documents.focus = None;
        self.documents.nav.constraint_focus = false;
        self.sync_navigation();
    }
    pub(super) fn free_symbols(&self) -> bool {
        self.free
            .tabs
            .iter()
            .any(|s| Some(s.key) == self.free.active && s.kind == 2)
    }
    pub(super) fn free_footprint(&self) -> bool {
        self.free
            .tabs
            .iter()
            .any(|s| Some(s.key) == self.free.active && s.kind == 3)
    }
    pub(super) fn drop_free(&mut self, r: &egui::Response) {
        if !self.documents.project_closed && r.dnd_hover_payload::<Transfer>().is_some() {
            r.ctx.layer_painter(r.layer_id).rect_stroke(
                r.rect,
                2.,
                (2., Color32::LIGHT_BLUE),
                egui::StrokeKind::Inside,
            );
            if let Some(transfer) = r.dnd_release_payload::<Transfer>() {
                if self.group.inactive {
                    self.documents.nav.panel.free_drop = Some(transfer.0);
                    self.group.raise = Some(self.session());
                } else {
                    self.transfer_free(transfer.0);
                }
            }
        }
    }
    pub(super) fn transfer_free(&mut self, id: Id) {
        if let Some(tab) = self.free.tabs.iter().find(|s| s.key == id) {
            if tab.dirty() {
                self.open_feedback(
                    "Save the Free Document separately and retry Add to Project.".into(),
                );
                return;
            }
            use eda_engine::commands::attachments::{Addition, Change};
            let result =
                Addition::review(&self.client.record.manifest_path, tab.lease.path.clone())
                    .map(|item| Change::Add(vec![item]));
            self.review_membership(result);
        }
    }
    pub(super) fn free_tree(&mut self, ui: &mut egui::Ui, search: &str) {
        let project = format!(
            "{} · {}",
            self.state.as_ref().map_or("", |s| &s.manifest.name),
            self.owner_suffix(self)
        );
        let action = self.free.tree(
            ui,
            search,
            &self.preferences,
            self.state
                .as_ref()
                .filter(|_| !self.documents.project_closed)
                .map(|_| project.as_str()),
        );
        if !matches!(action, Tree::None) {
            self.documents.nav.panel.attachment = None;
            self.documents.focus = None;
            self.documents.nav.constraint_focus = false;
        }
        match action {
            Tree::Add(id) => self.transfer_free(id),
            Tree::Open(ids) => {
                if ids.len() > 1 {
                    self.free.progress = Some((ids.len(), std::time::Instant::now()));
                }
                for id in ids {
                    if !self.activate(Free(id)) {
                        break;
                    }
                }
            }
            Tree::Save(id, a) => self.free_action(id, a),
            Tree::SaveAll(ids) => self.free.save_selected(&ids),
            Tree::Close(ids) => {
                if self
                    .free
                    .dirty_files()
                    .iter()
                    .any(|(id, _)| ids.contains(id))
                {
                    self.group.review = Some(group::Review::loose(
                        &self.free,
                        ids,
                        false,
                        group::Scope::Documents(None),
                    ));
                } else {
                    for id in ids {
                        self.remove_free(id);
                    }
                }
            }
            _ => {}
        }
    }
    pub(super) fn reserve_members(&mut self) -> Result<()> {
        let root = self
            .client
            .record
            .manifest_path
            .parent()
            .context("Project folder missing")?;
        let state = self.state.as_ref().context("Project unavailable")?;
        let mut members = vec![];
        for d in &state.manifest.documents {
            let path = root.join(&d.path);
            let lease = if let Some((_, lease)) = self.free.members.iter().find(|(id, l)| {
                *id == d.id
                    && l.path == normalized(&path)
                    && l.identity.as_deref() == Handle::from_path(&path).ok().as_ref()
            }) {
                lease.clone()
            } else {
                Lease::member(&path)
                    .with_context(|| format!("Cannot reserve {}", path.display()))?
            };
            members.push((d.id, lease));
        }
        self.free.members = members;
        Ok(())
    }
    pub(super) fn owner(&self, path: &Path) -> Option<EditorView> {
        let id = self.free.members.iter().find(|(_, l)| l.matches(path))?.0;
        self.members()
            .into_iter()
            .find(|m| m.id == id)
            .map(|m| m.view)
    }
    pub(super) fn conflicting_draft(&self, files: &Files) -> bool {
        files
            .tabs
            .iter()
            .any(|s| s.dirty() && s.lease.identity.is_some() && self.owner(&s.lease.path).is_some())
    }
    pub(super) fn adopt(&mut self, mut files: Files) {
        files.cancel_drag();
        let mut promote = vec![];
        files.tabs.retain(|s| {
            if !s.dirty()
                && let Some(v) = self.owner(&s.lease.path)
            {
                promote.push(v);
                false
            } else {
                true
            }
        });
        files.members = std::mem::take(&mut self.free.members);
        files.active = None;
        files.focus = None;
        self.free = files;
        for view in promote {
            self.activate(view);
        }
        self.sync_navigation();
    }
    pub(super) fn can_open_files(&self, ui: &egui::Ui) -> bool {
        !self.stack_ui.deciding()
            && !self.new_project_open
            && !self.closing()
            && self.resolve.is_none()
            && self.picker.is_none()
            && !self.documents.exiting
            && self.component_editor.is_none()
            && !self.library_busy()
            && self.styles.is_none()
            && self.preferences_dialog.draft.is_none()
            && !self.show_project_options
            && !self.import_wizard.open
            && ui.memory(|m| m.top_modal_layer().is_none())
            && !self.dragging
    }
    pub(super) fn pick_files(&mut self) {
        if self.dragging {
            self.open_feedback("Finish or cancel the active command before opening files.".into());
            return;
        }
        self.free.requests = pick();
    }
    pub(super) fn free_ui(&mut self, ui: &mut egui::Ui) {
        if ui.is_enabled() && !self.closing() && ui.memory(|m| m.top_modal_layer().is_none()) {
            if self.free.windows.main_editor_input(ui) {
                self.free.shortcuts(ui)
            }
            self.navigation_keys(ui);
        } else {
            self.free.cancel_drag();
        }
        if !self.free.windows.main_full() {
            egui::Panel::top("menu").show(ui, |ui| {
                ui.horizontal(|ui| {
                    self.free.quick_save(ui, true);
                    if surface::quick(ui, "Save All", "Save All Documents", true) {
                        self.group.close = Some(group::Scope::Save)
                    }
                    self.quick_open(ui);
                });
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        self.group_file_menu(ui);
                        self.free.file_menu(ui, true);
                        self.group_save_button(ui);
                        if menu(ui) {
                            self.pick_files();
                        }
                        if ui
                            .button((surface::gutter("Open Project"), "Open Project…"))
                            .clicked()
                        {
                            self.picker = Some(project_picker::Picker::recent(Some(
                                &self.client.record.manifest_path,
                            )));
                            ui.close();
                        }
                        self.import_wizard.menu(ui);
                        if ui
                            .button((surface::gutter(""), "Close Document    Ctrl+F4"))
                            .clicked()
                            && let Some(id) = self.free.active
                        {
                            self.close_view(ui.ctx(), Free(id));
                            ui.close();
                        }
                        if ui.button((surface::gutter(""), "Close Project")).clicked() {
                            self.group.close = Some(group::Scope::Project(self.session()));
                            ui.close();
                        }
                    });
                    self.free.edit_menu(ui);
                    ui.menu_button("View", |ui| {
                        self.full_button(ui);
                        ui.menu_button("Panels", |ui| self.panel_entries(ui));
                        ui.menu_button("Desktop Layouts", |ui| self.free.docks.layouts_menu(ui));
                        ui.checkbox(&mut self.free.docks.layout.status, "Status Bar");
                    });
                    ui.menu_button("Project", |ui| {
                        self.project_documents_button(ui);
                        self.membership_buttons(ui);
                        self.free.storage_project(ui);
                        self.project_close_menu(ui);
                    });
                    self.window_documents(ui);
                    startup::updates::help(ui);
                });
            });
            if let Some(message) = &self.open_notice {
                let dismiss = egui::Panel::bottom("project_feedback")
                    .show(ui, |ui| {
                        startup::notice(ui, message);
                        ui.button("Dismiss").clicked()
                    })
                    .inner;
                if dismiss {
                    self.open_notice = None;
                }
            }
            if self.free.docks.layout.status {
                egui::Panel::bottom("status_bar").show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("Panels", |ui| self.panel_entries(ui));
                    });
                });
            }
        }
        self.history_dialog(ui.ctx());
        self.panel_frame(ui);
        self.free.docks.save_layout_dialog(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| {
            self.design_space(ui);
        });
        self.remove_report(ui.ctx());
        if let Some((key, p)) = self.free.requested(&self.documents.nav) {
            self.select_free(key);
            self.free.start(p)
        }

        self.naming_dialog(ui.ctx());
        self.requirement_prompts(ui.ctx());
    }
}

// same_file opens a handle, which may block indefinitely on a FIFO. Keep
// missing paths in the normal pipeline for the existing recovery behavior.
fn special_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| !m.is_file())
}

pub(super) fn reject_special_files(paths: &mut Vec<PathBuf>, errors: &mut Vec<String>) {
    paths.retain(|path| {
        if special_file(path) {
            errors.push(format!("{} · Expected a regular file", path.display()));
            false
        } else {
            true
        }
    });
}

pub(super) fn split(paths: &mut Vec<PathBuf>) -> Result<Option<PathBuf>> {
    let manifest = paths
        .iter()
        .position(|p| project_picker::manifest(p))
        .map(|i| paths.remove(i));
    Ok(manifest)
}
pub(super) struct Batch(std::thread::JoinHandle<Vec<(PathBuf, Result<Snapshot>)>>);
impl Batch {
    pub fn start(paths: Vec<PathBuf>) -> Self {
        Self(std::thread::spawn(move || {
            paths
                .into_iter()
                .map(|path| {
                    let result = Snapshot::read(&path);
                    (path, result)
                })
                .collect()
        }))
    }
    pub fn ready(&self) -> bool {
        self.0.is_finished()
    }
    pub fn finish(
        self,
        mut editor: Option<&mut DesktopApp>,
        files: &mut Files,
        nav: &mut Navigation,
    ) -> String {
        let Ok(rows) = self.0.join() else {
            return "File reader stopped. Retry Open.".into();
        };
        let mut errors = vec![];
        if let Some(app) = editor.as_mut() {
            for a in app.group.parked.values_mut() {
                a.refresh();
                if let Err(e) = a.reserve_members() {
                    return format!("{e:#}");
                }
            }
            app.refresh();
            if let Err(e) = app.reserve_members() {
                return format!("{e:#}");
            }
            if !app.can_activate() {
                return app.status.clone();
            }
        }
        for (path, result) in rows {
            // Recheck before looking for an already open owner. A file may
            // have been replaced while the worker was reading another peer.
            if special_file(&path) {
                errors.push(format!("{} · Expected a regular file", path.display()));
                continue;
            }
            let owned = editor.as_ref().and_then(|app| {
                app.owner(&path).or_else(|| {
                    app.group
                        .parked
                        .values()
                        .find_map(|a| a.owner(&path).map(|v| v.owned(a.session())))
                })
            });
            let current = editor
                .as_deref_mut()
                .map_or(&mut *files, |app| &mut app.free);
            let target = if let Some(v) = owned {
                v
            } else if let Some(id) = current.existing(&path) {
                Free(id)
            } else {
                match result {
                    Ok(s) => {
                        if normalized(&path) != s.lease.path
                            || Handle::from_path(&path).ok().as_ref() != s.lease.identity.as_deref()
                        {
                            errors.push(format!(
                                "{} · File changed during open. Retry.",
                                path.display()
                            ));
                            continue;
                        }
                        let key = s.key;
                        current.tabs.push(s);
                        Free(key)
                    }
                    Err(e) => {
                        errors.push(format!("{} · {e:#}", path.display()));
                        continue;
                    }
                }
            };
            if let Some(app) = editor.as_mut() {
                if !app.activate(target) {
                    errors.push(format!("{} · {}", path.display(), app.status));
                    break;
                }
                app.finish_activation();
            } else if let Free(id) = target {
                files.select(nav, id);
            }
        }
        errors.join("\n")
    }
}

impl Files {
    pub(super) fn select(&mut self, nav: &mut Navigation, id: Id) {
        self.cancel_drag();
        self.active = Some(id);
        self.windows.reveal(Free(id));
        self.workspace.focused = false;
        self.focus = Some(id);
        nav.sync(self.views().collect(), Some(Free(id)));
    }
    pub(super) fn close(&mut self, nav: &mut Navigation, prefs: &Preferences, id: Id) {
        if !self.close_selection(vec![id], false) {
            self.remove_tab(nav, prefs, id);
        }
    }
    pub(super) fn close_selection(&mut self, ids: Vec<Id>, exit: bool) -> bool {
        let membership = ids.len() == self.tabs.len() && self.workspace.dirty(&[]);
        if membership || self.tabs.iter().any(|s| ids.contains(&s.key) && s.dirty()) {
            self.review = Some(Box::new(group::Review::loose(
                self,
                ids,
                membership,
                if exit {
                    group::Scope::Exit
                } else {
                    group::Scope::Documents(None)
                },
            )));
            true
        } else {
            false
        }
    }
    pub(super) fn finish_tabs(&mut self, nav: &mut Navigation, prefs: &Preferences, ids: Vec<Id>) {
        for id in ids {
            self.remove_tab(nav, prefs, id);
        }
    }
    fn remove_tab(&mut self, nav: &mut Navigation, prefs: &Preferences, id: Id) {
        let was = self.active == Some(id);
        let next = prefs
            .previous_close
            .then(|| nav.previous(Free(id)))
            .flatten()
            .or_else(|| {
                let i = nav.order.iter().position(|v| *v == Free(id))?;
                nav.order
                    .get(i + 1)
                    .or_else(|| i.checked_sub(1).and_then(|j| nav.order.get(j)))
                    .copied()
            });
        self.remove(id);
        if was && let Some(Free(key)) = next {
            self.select(nav, key);
        }
        nav.sync(self.views().collect(), self.active.map(Free));
    }
    fn close_matching(&mut self, nav: &mut Navigation, prefs: &Preferences, kind: Option<&str>) {
        let ids = self
            .tabs
            .iter()
            .filter(|s| kind.is_none_or(|k| k == TYPES[s.kind].1))
            .map(|s| s.key)
            .collect::<Vec<_>>();
        if !self.close_selection(ids.clone(), false) {
            for id in ids {
                self.remove_tab(nav, prefs, id);
            }
        }
    }
    pub fn standalone(
        &mut self,
        ui: &mut egui::Ui,
        nav: &mut Navigation,
        prefs: &Preferences,
        open: &mut bool,
        error: &str,
        wizard: &mut import_wizard::ImportWizard,
    ) {
        self.docks.load_layouts(prefs.panels.autosave);
        self.docks.keys(ui, panel_groups::Editor::Free);
        self.standalone_storage(ui.ctx(), prefs.navigation_dim);
        nav.sync(self.views().collect(), self.active.map(Free));
        self.windows.keys(ui, Id::nil());
        self.standalone_keys(ui, nav, prefs);
        if !self.windows.main_full() {
            egui::Panel::top("standalone").show(ui, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("File", |ui| {
                        ui.menu_button((surface::gutter(""), "New"), |ui| {
                            if ui.button((surface::gutter(""), "Project…")).clicked() {
                                self.new_project = true;
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .button((surface::gutter("Group"), "Design Project Group"))
                                .clicked()
                            {
                                self.close_matching(nav, prefs, None);
                                ui.close();
                            }
                        });
                        self.standalone_menu(ui);
                        self.file_menu(ui, false);
                        if menu(ui) {
                            self.requests = pick();
                        }
                        if ui
                            .button((surface::gutter("Open Project"), "Open Project…"))
                            .clicked()
                        {
                            *open = true;
                            ui.close();
                        }
                        wizard.menu(ui);
                        if ui
                            .button((surface::gutter(""), "Close Document    Ctrl+F4"))
                            .clicked()
                            && let Some(id) = self.active
                        {
                            self.close(nav, prefs, id);
                            ui.close();
                        }
                    });
                    self.edit_menu(ui);
                    self.storage_menus(ui, false);
                    ui.menu_button("Window", |ui| {
                        self.windows.menu(ui);
                        for name in ["Close Documents", "Close All"] {
                            if ui.button(name).clicked() {
                                self.close_matching(nav, prefs, None);
                                ui.close();
                            }
                        }
                        let order = nav.order.clone();
                        let mut rows = |ui: &mut egui::Ui, start, end| {
                            for (i, v) in order.iter().enumerate().take(end).skip(start) {
                                if let Free(id) = *v
                                    && ui
                                        .selectable_label(
                                            self.active == Some(id),
                                            format!("{}  {}", i + 1, self.label(id)),
                                        )
                                        .clicked()
                                {
                                    self.select(nav, id);
                                    ui.close();
                                }
                            }
                        };
                        rows(ui, 0, 9);
                        if order.len() > 9 {
                            ui.menu_button("More Windows…", |ui| {
                                egui::ScrollArea::vertical().show(ui, |ui| rows(ui, 9, order.len()))
                            });
                        }
                    });
                    startup::updates::help(ui);
                    self.quick_save(ui, false);
                    if quick(ui) {
                        self.requests = pick();
                    }
                });
                if !error.is_empty() {
                    startup::notice(ui, error);
                }
            });
            if self.docks.layout.status {
                egui::Panel::bottom("status_bar").show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("Panels", |ui| {
                            self.docks.entries(ui, panel_groups::Editor::Free)
                        });
                    });
                });
            }
        }
        let mut docks = std::mem::take(&mut self.docks);
        docks.full = self.windows.main_full();
        docks.document_window = Some(self.windows.destination());
        docks.owner = panel_groups::BodyOwner::free(self.active);
        docks.show(
            ui,
            &prefs.panels,
            panel_groups::Editor::Free,
            false,
            |ui, t, refresh| {
                if t != PanelTab::Projects {
                    self.history_body(ui, t, refresh);
                    return;
                }
                ui.horizontal(|ui| {
                    if self.workspace.focused && self.focus.is_none() {
                        if project_row::action(ui, "Save", "Save Project Group") {
                            self.workspace.save = Some(false);
                        }
                    } else {
                        self.project_button(ui);
                    }
                    if project_row::action(ui, "Save All", "Save All") {
                        self.save_all();
                    }
                });
                panel_tools::search(ui, &mut nav.search);
                let group = self.workspace.row(ui, &[]);
                if group.clicked() || group.secondary_clicked() {
                    self.focus = None;
                }
                group.context_menu(|ui| {
                    self.workspace.rename_menu(ui);
                    self.workspace.menu(ui, &mut self.requests);
                    if ui.button("Add Existing Project…").clicked() {
                        *open = true;
                        ui.close();
                    }
                    if ui.button("Save All").clicked() {
                        self.save_all();
                        ui.close();
                    }
                });
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.tree(ui, &nav.search.trim().to_lowercase(), prefs, None) {
                            Tree::Open(ids) => {
                                if ids.len() > 1 {
                                    self.progress = Some((ids.len(), std::time::Instant::now()));
                                }
                                for id in ids {
                                    self.select(nav, id);
                                }
                            }
                            Tree::Save(id, a) => {
                                if self.execute(id, a) && a == Action::As {
                                    self.select(nav, id);
                                }
                            }
                            Tree::SaveAll(ids) => self.save_selected(&ids),
                            Tree::Close(ids) => {
                                if self.close_selection(ids.clone(), false) {
                                    return;
                                }
                                for id in ids {
                                    self.remove_tab(nav, prefs, id);
                                }
                            }
                            _ => {}
                        }
                    });
            },
        );
        self.docks = docks;
        if std::mem::take(&mut self.docks.close_document)
            && let Some(id) = self.active
        {
            self.close(nav, prefs, id)
        }
        self.docks.save_layout_dialog(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| {
            self.design_space(ui, nav, prefs, open);
            if let Some((key, p)) = self.requested(nav) {
                self.select(nav, key);
                self.start(p)
            }
        });
    }
}

impl Files {
    pub(super) fn standalone_keys(
        &mut self,
        ui: &mut egui::Ui,
        nav: &mut Navigation,
        prefs: &Preferences,
    ) {
        let editor =
            ui.ctx().viewport_id() != egui::ViewportId::ROOT || self.windows.main_editor_input(ui);
        if editor {
            self.shortcuts(ui)
        }
        if ui.is_enabled()
            && ui.memory(|m| m.top_modal_layer().is_none())
            && let Some(id) = self.active
        {
            let event = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key {
                        key: Key::Tab | Key::F4 | Key::ArrowLeft | Key::ArrowRight,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some(*modifiers),
                    _ => None,
                })
            });
            if let Some(m) = event {
                let key = |k| exact_key(ui, k, |mods| mods == m);
                if editor
                    && !ui.ctx().text_edit_focused()
                    && m.ctrl
                    && !m.alt
                    && !m.shift
                    && key(Key::F4)
                {
                    self.close(nav, prefs, id);
                } else if !ui.ctx().text_edit_focused() && !ui.input(|i| i.pointer.any_down()) {
                    if m.ctrl && !m.alt && key(Key::Tab) {
                        let next = nav.cycle(Free(id), m.shift, prefs.last_tab);
                        if let Some(Free(next)) = next {
                            self.select(nav, next);
                        }
                    } else if m.alt
                        && !m.ctrl
                        && !m.shift
                        && !self.tabs.iter().any(|s| s.key == id && s.kind == 3)
                    {
                        let index = if key(Key::ArrowLeft) {
                            nav.cursor.saturating_sub(1)
                        } else if key(Key::ArrowRight) {
                            nav.cursor + 1
                        } else {
                            nav.cursor
                        };
                        if let Some(&Free(next)) = nav.history.get(index) {
                            nav.cursor = index;
                            self.select(nav, next);
                        }
                    }
                }
            }
        }
    }
    pub(super) fn file_path(&self, id: Id) -> Option<&Path> {
        self.tabs
            .iter()
            .find(|t| t.key == id)
            .map(|t| t.lease.path.as_path())
    }
    pub(super) fn passive(&mut self, ui: &mut egui::Ui, id: Id) {
        ui.disable();
        if let Some(t) = self.tabs.iter_mut().find(|t| t.key == id) {
            t.show(ui);
        }
    }
}
impl Files {
    pub(super) fn kind(&self, id: Id) -> &'static str {
        self.tabs
            .iter()
            .find(|s| s.key == id)
            .map_or("Free Document", |s| TYPES[s.kind].1)
    }
    pub(super) fn dirty_files(&self) -> Vec<(Id, String)> {
        self.tabs
            .iter()
            .filter(|s| s.dirty())
            .map(|s| (s.key, s.lease.path.display().to_string()))
            .collect()
    }
}

impl Files {
    pub(super) fn with_request(path: PathBuf) -> Self {
        Self {
            requests: vec![path],
            ..Default::default()
        }
    }
    pub(super) fn named(&self, id: Id) -> Option<&Lease> {
        self.tabs
            .iter()
            .find(|s| s.key == id && s.lease.identity.is_some())
            .map(|s| &s.lease)
    }
}
impl Files {
    pub(super) fn insight(&self, id: Id, r: &egui::Response, rect: Rect) -> Option<EditorView> {
        let tab = self.tabs.iter().find(|s| s.key == id)?;
        let index = match &tab.data {
            Content::Design(_, i) => *i,
            _ => 0,
        };
        let revision = tab.draft.as_ref().map_or(0, Draft::generation);
        let item = if let Content::Library(lib) = &tab.data {
            lib.browser.current_id()
        } else {
            None
        };
        insight::trigger(
            r,
            rect,
            (id, index, item, &tab.lease.path),
            revision,
            &tab.lease.path.display().to_string(),
            1,
            |_| {
                let drawing = tab.draft.as_ref().and_then(|d| {
                    let s = d.current();
                    match tab.kind {
                        0 => s
                            .schematic
                            .sheets
                            .get(index)
                            .map(|p| insight::Drawing::Sheet(&s.schematic, p)),
                        1 => Some(insight::Drawing::Board(&s.pcb)),
                        2 | 3 => insight::library(s, item, tab.kind == 3),
                        _ => None,
                    }
                });
                insight::Tile {
                    name: drawing.as_ref().and_then(|d| d.name()).map_or_else(
                        || self.short_label(id),
                        |name| format!("{} · {name}", self.short_label(id)),
                    ),
                    file: None,
                    view: drawing.is_some().then_some(Free(id)),
                    message: if drawing.is_none() {
                        format!("{} · Preview unavailable", self.kind(id))
                    } else {
                        String::new()
                    },
                    drawing,
                }
            },
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_hierarchical")
    }
    #[test]
    fn delivered_drop_reports_missing_middle_path_then_accepts_retry() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let [first, middle, last] =
            ["first.edasch", "missing.edasch", "last.edasch"].map(|name| temp.path().join(name));
        for file in [&first, &last] {
            fs::copy(fixture().join("IO.edasch"), file)?;
        }
        let mut files = Files::default();
        let mut nav = Navigation::default();
        let errors = Batch::start(vec![first.clone(), middle.clone(), last.clone()])
            .finish(None, &mut files, &mut nav);
        assert!(errors.contains("missing.edasch"));
        assert_eq!(files.tabs.len(), 2);
        assert_eq!(files.tabs[0].lease.path, first.canonicalize()?);
        assert_eq!(files.tabs[1].lease.path, last.canonicalize()?);
        assert_ne!(files.existing(&first), files.existing(&last));
        assert_eq!(files.active, files.existing(&last));
        fs::copy(&first, &middle)?;
        assert!(
            Batch::start(vec![middle.clone()])
                .finish(None, &mut files, &mut nav)
                .is_empty()
        );
        assert_eq!(files.tabs.len(), 3);
        assert_eq!(files.active, files.existing(&middle));
        Ok(())
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn open_batch_rejects_special_files_before_dispatch_and_owner_lookup() -> Result<()> {
        use rustix::fs::{CWD, Mode, mkfifoat};
        let dir = tempfile::tempdir()?;
        let pipe = dir.path().join("blocked.cfsch");
        mkfifoat(CWD, &pipe, Mode::RUSR | Mode::WUSR)?;
        let project = pipe.with_extension("cfproj");
        let group = pipe.with_extension("cfgroup");
        std::os::unix::fs::symlink(&pipe, &project)?;
        std::os::unix::fs::symlink(&pipe, &group)?;
        let first = dir.path().join("first.edasch");
        let last = dir.path().join("last.edasch");
        for p in [&first, &last] {
            fs::copy(fixture().join("IO.edasch"), p)?;
        }
        let mut paths = vec![first.clone(), pipe.clone(), project, group, last.clone()];
        let mut problems = vec![];
        reject_special_files(&mut paths, &mut problems);
        assert_eq!(paths, [first.clone(), last.clone()]);
        assert_eq!(problems.len(), 3);

        // Simulate a regular path replaced after the initial routing check.
        let mut files = Files::default();
        let errors = Batch::start(vec![first, pipe, last.clone()]).finish(
            None,
            &mut files,
            &mut Navigation::default(),
        );
        assert!(errors.contains("blocked.cfsch"));
        assert_eq!(files.tabs.len(), 2);
        assert_eq!(files.active, files.existing(&last));
        Ok(())
    }

    #[test]
    fn open_batch_keeps_order_identity_and_failures() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let a = temp.path().join("IO.edasch");
        let b = temp.path().join("other/IO.edasch");
        fs::create_dir(b.parent().unwrap())?;
        fs::copy(fixture().join("IO.edasch"), &a)?;
        fs::copy(&a, &b)?;
        let alias = temp.path().join("link.edasch");
        fs::hard_link(&a, &alias)?;
        let wrong = a.with_extension("edapcb");
        fs::copy(&a, &wrong)?;
        let missing = temp.path().join("missing.edasch");
        let mut paths = vec![
            a.clone(),
            wrong.clone(),
            fixture().join("power_io.edaproj"),
            b.clone(),
            missing,
            alias,
        ];
        assert_eq!(split(&mut paths)?, Some(fixture().join("power_io.edaproj")));
        let mut files = Files::default();
        let errors = Batch::start(paths).finish(None, &mut files, &mut Navigation::default());
        assert_eq!(files.tabs.len(), 2);
        assert_eq!(files.active, files.existing(&a));
        assert_ne!(files.active, files.existing(&b));
        assert_eq!(errors.lines().count(), 2, "{errors}");
        assert!(errors.find("IO.edapcb").unwrap() < errors.find("missing.edasch").unwrap());
        assert!(
            files
                .short_label(files.existing(&b).unwrap())
                .contains("other")
        );
        assert_eq!(
            split(&mut vec!["A.edaproj".into(), "B.edaproj".into()])?,
            Some("A.edaproj".into())
        );
        Ok(())
    }
    #[test]
    fn free_library_reservation_survives_replacement_and_rejects_unknown_required_records()
    -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("symbols.edaschlib");
        let alias = temp.path().join("other.edaschlib");
        fs::copy(fixture().join("symbols.edaschlib"), &path)?;
        let snapshot = Snapshot::read(&path)?;
        fs::rename(&path, &alias)?;
        fs::copy(&alias, &path)?;
        for p in [&path, &alias] {
            assert!(Lease::acquire(p, true).is_err());
        }
        drop(snapshot);
        let owner = Lease::acquire(&path, true)?;
        assert!(Snapshot::read(&path).is_err());
        drop(owner);
        let mut doc = cfb::read(&path)?;
        doc.streams
            .get_mut("Symbols/Data")
            .unwrap()
            .push(cfb::Record {
                tag: 65000,
                required: true,
                id: Id::new_v4(),
                fields: vec![],
            });
        cfb::write(&path, &doc)?;
        assert!(
            Snapshot::read(&path)
                .err()
                .unwrap()
                .to_string()
                .contains("unsupported required")
        );
        Ok(())
    }
    #[test]
    fn previous_tab_after_multidrop_and_project_close() -> Result<()> {
        let paths =
            ["power_io.edasch", "power_io.edapcb", "IO.edasch"].map(|name| fixture().join(name));
        let mut files = Files::default();
        let mut nav = Navigation::default();
        let errors = Batch::start(paths.to_vec()).finish(None, &mut files, &mut nav);
        assert!(errors.is_empty(), "{errors}");
        let [a, b, c] = paths.map(|p| files.existing(&p).unwrap());
        let ctx = egui::Context::default();
        let prefs = Preferences {
            last_tab: true,
            ..Default::default()
        };
        let press = |files: &mut Files, nav: &mut Navigation| {
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                files.standalone(ui, nav, &prefs, &mut false, "", &mut Default::default())
            })
            .textures_delta
            .clear();
        };
        assert_eq!(files.active, Some(c));
        press(&mut files, &mut nav);
        assert_eq!(files.active, Some(b));
        press(&mut files, &mut nav);
        assert_eq!(files.active, Some(c));
        let mut mixed = nav.order.clone();
        mixed.push(Document(Tab::Pcb));
        nav.sync(mixed, Some(Document(Tab::Pcb)));
        files.active = None;
        let mut nav = nav.into_standalone(&mut files);
        assert_eq!(files.active, Some(c));
        assert!(nav.history.iter().all(|v| matches!(v, Free(_))));
        press(&mut files, &mut nav);
        assert_eq!(files.active, Some(b));
        let mut fresh = Navigation::default();
        press(&mut files, &mut fresh);
        assert_eq!(files.active, Some(c));
        press(&mut files, &mut fresh);
        assert_eq!(files.active, Some(b));
        assert_ne!(files.active, Some(a));
        Ok(())
    }
    #[test]
    fn seven_intrinsic_views_and_standalone_navigation() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        for name in [
            "power_io.edasch",
            "power_io.edapcb",
            "symbols.edaschlib",
            "footprints.edapcblib",
            "fabrication.edaoutjob",
        ] {
            fs::copy(fixture().join(name), root.join(name))?;
        }
        let state = eda_format::project_io::load_project(&fixture().join("power_io.edaproj"))?;
        let drawing = eda_engine::publishing::Drawing::new(&state, "Production");
        fs::write(
            root.join("Production.edadwf"),
            serde_json::to_vec(&eda_model::project::DrawingFile {
                id: drawing.id,
                revision: 1,
                content: serde_json::to_value(drawing)?,
            })?,
        )?;
        fs::write(
            root.join("BOM.edabom"),
            serde_json::to_vec(&eda_model::bom::Document {
                id: Id::new_v4(),
                revision: 1,
                format_version: 1,
                settings: Default::default(),
            })?,
        )?;
        let mut files = Files::default();
        let errors = Batch::start(fs::read_dir(root)?.map(|p| p.unwrap().path()).collect()).finish(
            None,
            &mut files,
            &mut Navigation::default(),
        );
        assert!(errors.is_empty(), "{errors}");
        assert_eq!(files.tabs.len(), 7);
        let ctx = egui::Context::default();
        let mut nav = Navigation::default();
        let prefs = Preferences::default();
        for item in files.views().collect::<Vec<_>>() {
            let Free(id) = item else { unreachable!() };
            files.select(&mut nav, id);
            ctx.run_ui(Default::default(), |ui| {
                files.standalone(
                    ui,
                    &mut nav,
                    &prefs,
                    &mut false,
                    "",
                    &mut Default::default(),
                )
            })
            .textures_delta
            .clear();
        }
        let active = files.active;
        let other = files
            .tabs
            .iter()
            .find(|t| Some(t.key) != active)
            .unwrap()
            .key;
        files.close(&mut nav, &prefs, other);
        assert_eq!(files.active, active);
        Ok(())
    }
}

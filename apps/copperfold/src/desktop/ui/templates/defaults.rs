//! Local registrations live only in Preferences. A default is a reviewed
//! snapshot reference, never a link from the destination project.
use super::super::sheet_page::PageFormat;
use super::*;
#[path = "drawing.rs"]
mod drawing;
pub(in crate::desktop::ui) use drawing::DrawingReview;
pub(super) use drawing::drawing;
use eda_model::schematic::SheetDefaults;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Registry {
    registered: BTreeSet<PathBuf>,
    schematic: Option<Source>,
    pcb: Option<Source>,
    job: Option<Source>,
    bom: Option<Source>,
    symbol: Option<Source>,
    footprint: Option<Source>,
    drawing: Option<Source>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Source {
    path: PathBuf,
    fingerprint: String,
}

impl Settings {
    pub(in super::super) fn local_pages(&self, ui: &egui::Ui) -> Vec<PathBuf> {
        if self.visibility == Visibility::Server {
            return vec![];
        }
        let mut paths = self.registry.registered.clone();
        if self.enabled() {
            let id = egui::Id::unique("page option catalog");
            let now = ui.input(|i| i.time);
            let mut cached = ui.data(|d| d.get_temp::<(String, f64, Vec<PathBuf>)>(id));
            if cached
                .as_ref()
                .is_none_or(|(folder, time, _)| folder != &self.folder || now - *time > 5.)
            {
                cached = Some((
                    self.folder.clone(),
                    now,
                    storage::discover(Path::new(&self.folder)).sheets,
                ));
                ui.data_mut(|d| d.insert_temp(id, cached.clone().unwrap()));
            }
            paths.extend(cached.unwrap().2);
        }
        paths.into_iter().filter(|p| page_file(p)).collect()
    }
}
fn page_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| eda_format::native::PAGE_TEMPLATE.matches(e))
}
pub(super) fn schematic(path: &Path) -> bool {
    page_file(path)
        || path
            .extension()
            .is_some_and(|e| eda_format::native::SHEET.matches(e))
}

pub(super) fn pcb(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| eda_format::native::BOARD.matches(e))
}

pub(super) fn job(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| eda_format::native::JOB.matches(e))
}
pub(in super::super) struct JobReview {
    source: Source,
    snapshot: storage::Snapshot,
    pub(in super::super) job: eda_model::OutputJob,
}

impl JobReview {
    fn read(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute() && path.to_str().is_some() && job(path),
            "Choose a local .cfoutjob with an absolute UTF-8 path"
        );
        let snapshot = storage::Snapshot::read(path, &mut (128 * 1024 * 1024))?;
        let source = Source {
            path: path.into(),
            fingerprint: snapshot.fingerprint()?,
        };
        let job = eda_engine::job_default::read(&snapshot.bytes)?;
        Ok(Self {
            source,
            snapshot,
            job,
        })
    }

    pub(in super::super) fn verify(&self) -> Result<()> {
        let settings = Settings::load()?;
        ensure!(
            settings.visibility != Visibility::Server
                && settings.registry.job.as_ref() == Some(&self.source),
            "Output Job default changed. Review Preferences and retry."
        );
        self.snapshot.verify(&self.source.path)
    }

    pub(in super::super) fn map_layers(
        &mut self,
        ui: &mut egui::Ui,
        s: &eda_model::ProjectState,
    ) -> bool {
        if s.manifest.has(eda_model::DocumentKind::Pcb) {
            let stack = s
                .pcb
                .board
                .stackup()
                .iter()
                .enumerate()
                .map(|(i, l)| format!("L{} {} ({})", i + 1, l.name, l.layer.gerber()))
                .collect::<Vec<_>>()
                .join(", ");
            ui.label(format!("Destination stack · {stack}"));
        } else {
            ui.label("PCB pending · top_copper and bottom_copper. All copper includes future inner layers.");
        }
        ui.label("Match by layer key. PCB print layers stay fixed. Confirm the mapping against your design before adding.");
        let mut ready = true;
        let j = &mut self.job;
        let mut l = j.layout.take().unwrap();
        for (p, job) in std::iter::once((&mut l.active, &*j))
            .chain(l.inactive.iter_mut().map(|(p, j)| (p, &*j)))
        {
            let omitted = s
                .pcb
                .board
                .layers()
                .iter()
                .map(|k| k.gerber())
                .filter(|k| !job.gerber_layers.contains(k))
                .collect::<Vec<_>>();
            ui.strong(format!("{} · {}", job.name, job.gerber_layers.join(", ")));
            if !omitted.is_empty() {
                ui.label(format!("Explicit list omits {}", omitted.join(", ")));
            }
            if eda_engine::job_default::both_outer(job) {
                ui.horizontal(|ui| {
                    ui.radio_value(&mut p.all_copper, Some(true), "All destination copper");
                    ui.radio_value(&mut p.all_copper, Some(false), "Explicit list only");
                });
                ready &= p.all_copper.is_some();
            }
            for (g, v) in &p.prints {
                ui.label(format!("{g:?} · {v}"));
            }
            if let Some(raw) = job
                .extensions
                .get("extension.documentation")
                .and_then(|section| section.get("book"))
                && let Ok(json) = serde_json::from_str::<String>(raw)
                && let Ok(book) = serde_json::from_str::<eda_engine::publishing::Book>(&json)
            {
                ui.label(format!(
                    "Documentation PCB print · {}",
                    book.board.layers.join(", ")
                ));
            }
        }
        j.layout = Some(l);
        self.summary(ui);
        ready
    }

    pub(in super::super) fn summary(&self, ui: &mut egui::Ui) {
        ui.strong("Review Output Job File");
        ui.label(self.source.path.display().to_string());
        ui.label("Use destination documents and Base population. No files, results, IDs or output destination copied. Add missing sources before generating linked outputs.");
        for (i, (p, j)) in eda_engine::job_default::profiles(&self.job).enumerate() {
            ui.separator();
            ui.strong(format!(
                "{}{}",
                j.name,
                if i == 0 { " · active" } else { "" }
            ));
            ui.label(format!("Generators in order · {:?}", p.rows));
            for f in &p.folders {
                ui.label(format!(
                    "{}{} · {} · {} · linked {:?}{}",
                    f.name,
                    if p.selected == f.id {
                        " (selected)"
                    } else {
                        ""
                    },
                    if f.child.is_empty() { "root" } else { &f.child },
                    if f.managed() { "release" } else { "manual" },
                    f.links,
                    f.pdf.as_ref().map_or_else(String::new, |pdf| format!(
                        " · PDF {} · separate {}",
                        pdf.filename, pdf.separate
                    ))
                ));
            }
            ui.label(format!(
                "Gerber · {} · {}\nGerber and NC · {:?}",
                j.gerber_layers.join(", "),
                match p.all_copper {
                    Some(true) => "all copper",
                    Some(false) => "explicit",
                    None if eda_engine::job_default::both_outer(j) => "choose at addition",
                    None => "explicit",
                },
                j.registration.unwrap_or_default()
            ));
            ui.collapsing(format!("Settings · {}",j.name), |ui|{
                ui.label(format!("Population and reports · {:?}\nPrints · {:?}\nAssembly, fabrication and documentation · {:?}",p.publication,p.prints,j.extensions));
            });
        }
    }
}

struct BoardReview {
    source: Source,
    snapshot: storage::Snapshot,
    board: eda_model::Board,
    omitted: String,
}
impl BoardReview {
    fn read(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute() && path.to_str().is_some() && pcb(path),
            "Choose a local .cfpcb with an absolute UTF-8 path"
        );
        let snapshot = storage::Snapshot::read(path, &mut (128 * 1024 * 1024))?;
        let source = Source {
            path: path.into(),
            fingerprint: snapshot.fingerprint()?,
        };
        let doc = eda_format::cfb::read_bytes(&snapshot.bytes)?;
        let pcb=eda_format::model_codec::decode_pcb_template(&doc)
            .context("Check native PCB data, stack and references. Clear plane assignments in a copy before reuse.")?;
        let b = &pcb.board;
        let board = eda_engine::board_default::configuration(b)?;
        let omitted = format!(
            "Excluded · Components {} · Component pads {} · Nets {} · Tracks {} · Vias {} · Pours with local voids {} · Fixed copper objects {} · Other primitives {}",
            pcb.components.len(),
            pcb.pads.len(),
            pcb.nets.len(),
            pcb.tracks.len(),
            pcb.vias.len(),
            b.pours.polygons.len() - board.pours.polygons.len(),
            b.fixed_copper.len(),
            b.primitives.len() - board.primitives.len()
        );
        Ok(Self {
            source,
            snapshot,
            board,
            omitted,
        })
    }

    fn summary(&self, ui: &mut egui::Ui) {
        let b = &self.board;
        let extent = |axis: fn(&eda_model::Point) -> i64| {
            let values = b.outline.iter().map(axis);
            (values.clone().max().unwrap() - values.min().unwrap()) as f64 * 0.00000254
        };
        ui.strong(format!(
            "Review PCB default · {}",
            self.source.path.file_stem().unwrap().to_string_lossy()
        ));
        ui.label(self.source.path.display().to_string());
        ui.label(format!(
            "{} bytes · {:.4} × {:.4} mm · {} outline vertices · {} copper layers",
            self.snapshot.bytes.len(),
            extent(|p| p.x),
            extent(|p| p.y),
            b.outline.len(),
            b.copper_layers
        ));
        ui.label(
            b.stackup()
                .iter()
                .map(|l| format!("{} ({})", l.name, l.layer.key()))
                .collect::<Vec<_>>()
                .join(", "),
        );
        ui.label(format!("Keep exact coordinates, stack, via types and mask settings. Via tenting (top / bottom) {:?} · Mounting holes {} · Slots and cutouts {} · Keepouts {} · Polygon restrictions {}",b.via_tenting,b.mounting_holes.len(),b.primitives.iter().filter(|o|o.cut()).count(),b.primitives.iter().filter(|o|o.keepout()).count(),b.pours.polygons.len()));
        ui.label(&self.omitted);
        ui.label("Also omit BOM, footprints, pad holes, graphics, text, global, scoped and imported rules, placement, routing, signal and timing settings. Destination rules, grid, units and origin remain. Use a project template for the whole design.");
    }
}
impl Source {
    fn load_board(&self) -> Result<eda_model::Board> {
        let review = BoardReview::read(&self.path)?;
        ensure!(
            review.source == *self,
            "PCB default changed. Review it again in Preferences."
        );
        Ok(review.board)
    }
}

struct Review {
    source: Source,
    page: SheetDefaults,
    snapshot: storage::Snapshot,
}
impl Review {
    fn read(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute() && path.to_str().is_some() && schematic(path),
            "Choose a local .cftemplate or .cfsch with an absolute UTF-8 path"
        );
        let snapshot = storage::Snapshot::read(path, &mut (128 * 1024 * 1024))?;
        let page = if page_file(path) {
            PageFormat::decode(&snapshot.bytes)?.template().defaults()
        } else {
            let doc = eda_format::cfb::read_bytes(&snapshot.bytes)?;
            let sheet = eda_format::model_codec::decode_sheet_template(&doc)?;
            let mut page = PageFormat::from(&sheet).template().defaults();
            if !page.style.drawn_by.starts_with('=') {
                page.style.drawn_by.clear();
            }
            page.graphics = sheet.graphics;
            page.notes = sheet.notes;
            page
        };
        ensure!(page.valid(), "Invalid schematic page, note or graphic");
        let source = Source {
            path: path.into(),
            fingerprint: snapshot.fingerprint()?,
        };
        Ok(Self {
            source,
            page,
            snapshot,
        })
    }
    fn summary(&self, ui: &mut egui::Ui) {
        let p = &self.page;
        let style = &p.style;
        ui.strong("Review schematic default");
        ui.label(self.source.path.display().to_string());
        ui.label(format!(
            "{:.2} × {:.2} mm · {} × {} zones ({:?}) · title block {}",
            p.width as f64 * 127. / 50_000_000.,
            p.height as f64 * 127. / 50_000_000.,
            style.columns,
            style.rows,
            style.origin,
            if style.title_block { "on" } else { "off" }
        ));
        ui.label(format!(
            "Title {:?} · Number {:?} · Revision {:?} · Drawn By {:?}",
            style.title, style.document_number, style.revision, style.drawn_by
        ));
        ui.label(format!("{} editable graphics, {} notes. Literal notes may include confidential source information.",p.graphics.len(),p.notes.len()));
        ui.label("Excludes electrical objects, hierarchy, component data, literal title, number and revision. Expressions use destination parameters.");
        if page_file(&self.source.path) {
            ui.label("Page templates retain literal Drawn By.");
        }
    }
}

impl Source {
    fn load(&self) -> Result<SheetDefaults> {
        let review = Review::read(&self.path)?;
        ensure!(
            review.source == *self,
            "Default changed. Review it again in Preferences."
        );
        Ok(review.page)
    }
}

impl Settings {
    pub(in super::super) fn validate_change(&self, saved: &Self) -> Result<()> {
        if let Some(source) = &self.registry.bom
            && saved.registry.bom.as_ref() != Some(source)
        {
            ensure!(
                BomReview::read(&source.path)?.source == *source,
                "ActiveBOM Document default changed. Review it again."
            );
        }
        if let Some(source) = &self.registry.symbol
            && saved.registry.symbol.as_ref() != Some(source)
        {
            ensure!(
                SymbolReview::read(&source.path)?.source == *source,
                "Symbol default changed. Review it again."
            );
        }
        if let Some(source) = &self.registry.footprint
            && saved.registry.footprint.as_ref() != Some(source)
        {
            ensure!(
                FootprintReview::read(&source.path)?.source == *source,
                "Footprint default changed. Review it again."
            );
        }
        if let Some(source) = &self.registry.drawing
            && saved.registry.drawing.as_ref() != Some(source)
        {
            ensure!(
                DrawingReview::read(&source.path)?.source == *source,
                "Draftsman default changed. Review it again."
            );
        }
        if let Some(source) = &self.registry.job
            && saved.registry.job.as_ref() != Some(source)
        {
            ensure!(
                JobReview::read(&source.path)?.source == *source,
                "Output Job default changed. Review it again."
            );
        }
        if let Some(source) = &self.registry.pcb
            && saved.registry.pcb.as_ref() != Some(source)
        {
            source.load_board()?;
        }
        if let Some(source) = &self.registry.schematic
            && saved.registry.schematic.as_ref() != Some(source)
        {
            source.load()?;
        }
        Ok(())
    }
    pub(in super::super) fn new_job(&self) -> Result<Option<JobReview>> {
        if self.visibility != Visibility::Server
            && let Some(source) = &self.registry.job
        {
            let review = JobReview::read(&source.path)
                .with_context(|| format!("Cannot use {}", source.path.display()))?;
            ensure!(
                review.source == *source,
                "Output Job default changed. Review it again in Preferences."
            );
            return Ok(Some(review));
        }
        Ok(None)
    }
    pub(in super::super) fn new_board(&self) -> Result<Option<eda_model::Board>> {
        if self.visibility == Visibility::Server {
            return Ok(None);
        }
        self.registry
            .pcb
            .as_ref()
            .map(|s| {
                s.load_board()
                    .with_context(|| format!("Cannot use {}", s.path.display()))
            })
            .transpose()
    }
    pub(in super::super) fn new_schematic(&self, standard: &PageFormat) -> Result<SheetDefaults> {
        if self.visibility != Visibility::Server
            && let Some(source) = &self.registry.schematic
        {
            return source
                .load()
                .with_context(|| format!("Cannot use {}", source.path.display()));
        }
        Ok(standard.defaults())
    }
}

#[derive(Default)]
pub(super) struct Editor {
    board: Option<BoardReview>,
    job: Option<JobReview>,
    bom: Option<BomReview>,
    symbol: Option<SymbolReview>,
    footprint: Option<FootprintReview>,
    drawing: Option<DrawingReview>,
    preview: Option<Review>,
    reveal: bool,
    delete: Option<Review>,
    error: String,
}

enum Action {
    Pick,
    PickBoard,
    PickJob,
    PickBom,
    RevokeBom,
    PickSymbol,
    RevokeSymbol,
    PickFootprint,
    RevokeFootprint,
    PickDrawing,
    RevokeDrawing,
    RevokeJob,
    RevokeBoard,
    Set(PathBuf),
    Revoke,
    Forget(PathBuf),
    Delete(PathBuf),
}

fn add(ui: &mut egui::Ui, choice: &mut Option<Action>) {
    ui.menu_button("Add", |ui| {
        ui.menu_button("From File", |ui| {
            if ui.button("ActiveBOM Document…").clicked() {
                *choice = Some(Action::PickBom);
                ui.close();
            }
            if ui.button("Symbol…").clicked() {
                *choice = Some(Action::PickSymbol);
                ui.close();
            }
            if ui.button("Footprint…").clicked() {
                *choice = Some(Action::PickFootprint);
                ui.close();
            }
            if ui.button("Draftsman Document…").clicked() {
                *choice = Some(Action::PickDrawing);
                ui.close();
            }
            if ui.button("PCB…").clicked() {
                *choice = Some(Action::PickBoard);
                ui.close();
            }
            if ui.button("Output Job File…").clicked() {
                *choice = Some(Action::PickJob);
                ui.close();
            }
            if ui.button("Schematic…").clicked() {
                *choice = Some(Action::Pick);
                ui.close();
            }
        });
    });
}

impl Editor {
    pub(super) fn pending(&self) -> bool {
        self.bom.is_some()
            || self.symbol.is_some()
            || self.footprint.is_some()
            || self.drawing.is_some()
            || self.job.is_some()
            || self.board.is_some()
            || self.preview.is_some()
            || self.delete.is_some()
    }
    fn act(&mut self, action: Action, s: &mut Settings) -> Result<()> {
        self.error.clear();
        match action {
            Action::PickBom => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("ActiveBOM Document", &eda_format::native::BOM.0)
                    .pick_file()
                {
                    self.bom = Some(BomReview::read(&path)?);
                }
            }
            Action::RevokeBom => s.registry.bom = None,
            Action::PickSymbol => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Symbol", &eda_format::native::SYMBOLS.0)
                    .pick_file()
                {
                    self.symbol = Some(SymbolReview::read(&path)?);
                }
            }
            Action::RevokeSymbol => s.registry.symbol = None,
            Action::PickFootprint => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Footprint", &eda_format::native::FOOTPRINTS.0)
                    .pick_file()
                {
                    self.footprint = Some(FootprintReview::read(&path)?);
                }
            }
            Action::RevokeFootprint => s.registry.footprint = None,
            Action::Set(path) if footprint(&path) => {
                self.footprint = Some(FootprintReview::read(&path)?)
            }
            Action::PickDrawing => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Draftsman Document",
                        &eda_format::native::DRAWING_TEMPLATE.0,
                    )
                    .pick_file()
                {
                    self.drawing = Some(DrawingReview::read(&path)?);
                }
            }
            Action::RevokeDrawing => s.registry.drawing = None,
            Action::Set(path) if drawing(&path) => self.drawing = Some(DrawingReview::read(&path)?),
            Action::PickJob => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Output Job File", &eda_format::native::JOB.0)
                    .pick_file()
                {
                    self.job = Some(JobReview::read(&path)?);
                }
            }
            Action::RevokeJob => s.registry.job = None,
            Action::Set(path) if job(&path) => self.job = Some(JobReview::read(&path)?),
            Action::PickBoard => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PCB", &eda_format::native::BOARD.0)
                    .pick_file()
                {
                    self.board = Some(BoardReview::read(&path)?);
                }
            }
            Action::RevokeBoard => s.registry.pcb = None,
            Action::Pick => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Schematic",
                        &["cftemplate", "edatemplate", "cfsch", "edasch"],
                    )
                    .pick_file()
                {
                    self.preview = Some(Review::read(&path)?);
                }
            }
            Action::Set(path) => self.preview = Some(Review::read(&path)?),
            Action::Revoke => s.registry.schematic = None,
            Action::Forget(path) => {
                s.registry.registered.remove(&path);
            }
            Action::Delete(path) => self.delete = Some(Review::read(&path)?),
        }
        Ok(())
    }

    fn review(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut Settings,
        saved: &Settings,
        browser: Option<&mut Browser>,
    ) -> Result<()> {
        if let Some(review) = &self.bom {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            review.summary(ui);
            if ui.button("Confirm default").clicked() {
                review.snapshot.verify(&review.source.path).context(
                    "ActiveBOM changed or unavailable. Refresh preview and review again.",
                )?;
                let review = self.bom.take().unwrap();
                s.registry.registered.insert(review.source.path.clone());
                s.registry.bom = Some(review.source);
                self.error.clear();
            } else if ui.button("Refresh preview").clicked() {
                self.bom = Some(BomReview::read(&review.source.path)?);
                self.error.clear();
                self.reveal = true;
            } else if ui.button("Cancel preview").clicked() {
                self.error.clear();
                self.bom = None;
            }
            return Ok(());
        }
        if let Some(review) = &self.symbol {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            review.summary(ui);
            if ui.button("Confirm default").clicked() {
                let review = self.symbol.take().unwrap();
                review.snapshot.verify(&review.source.path)?;
                s.registry.registered.insert(review.source.path.clone());
                s.registry.symbol = Some(review.source);
                self.error.clear();
            } else if ui.button("Cancel preview").clicked() {
                self.symbol = None;
            }
            return Ok(());
        }
        if let Some(review) = &self.footprint {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            review.summary(ui);
            if ui.button("Confirm default").clicked() {
                let review = self.footprint.take().unwrap();
                review.snapshot.verify(&review.source.path)?;
                s.registry.registered.insert(review.source.path.clone());
                s.registry.footprint = Some(review.source);
                self.error.clear();
            } else if ui.button("Cancel preview").clicked() {
                self.footprint = None;
            }
            return Ok(());
        }
        if let Some(review) = &self.drawing {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            review.summary(ui);
            if ui.button("Confirm default").clicked() {
                let review = self.drawing.take().unwrap();
                review.snapshot.verify(&review.source.path)?;
                s.registry.registered.insert(review.source.path.clone());
                s.registry.drawing = Some(review.source);
                self.error.clear();
            } else if ui.button("Cancel preview").clicked() {
                self.drawing = None;
            }
            return Ok(());
        }
        if let Some(review) = &self.job {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            review.summary(ui);
            if ui.button("Confirm default").clicked() {
                let review = self.job.take().unwrap();
                review.snapshot.verify(&review.source.path)?;
                s.registry.registered.insert(review.source.path.clone());
                s.registry.job = Some(review.source);
                self.error.clear();
            } else if ui.button("Cancel preview").clicked() {
                self.job = None;
            }
            return Ok(());
        }
        if let Some(review) = &self.board {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            review.summary(ui);
            if ui.button("Confirm default").clicked() {
                let review = self.board.take().unwrap();
                review.snapshot.verify(&review.source.path)?;
                s.registry.registered.insert(review.source.path.clone());
                s.registry.pcb = Some(review.source);
                self.error.clear();
            } else if ui.button("Cancel preview").clicked() {
                self.board = None;
            }
            return Ok(());
        }
        if let Some(review) = &self.preview {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            review.summary(ui);
            if ui.button("Confirm default").clicked() {
                let review = self.preview.take().unwrap();
                review.snapshot.verify(&review.source.path)?;
                s.registry.registered.insert(review.source.path.clone());
                s.registry.schematic = Some(review.source);
                self.error.clear();
            } else if ui.button("Cancel preview").clicked() {
                self.preview = None;
            }
            return Ok(());
        }
        if browser.is_none() {
            self.delete = None;
        }
        if let Some(review) = &self.delete {
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            ui.strong("Permanently delete this page template? Cancel cannot undo deletion.");
            ui.label(review.source.path.display().to_string());
            if ui.button("Confirm Delete").clicked() {
                let review = self.delete.take().unwrap();
                let path = &review.source.path;
                ensure!(
                    s == saved
                        && page_file(path)
                        && path.starts_with(&s.folder)
                        && !storage::project_directory(path.parent().unwrap()),
                    "Apply settings and isolate the page template first"
                );
                s.require_current(Settings::load)?;
                review.snapshot.verify(path)?;
                std::fs::remove_file(path)?;
                if let Some(b) = browser {
                    b.refresh(s);
                }
                self.error.clear();
            } else if ui.button("Cancel Delete").clicked() {
                self.delete = None;
            }
            return Ok(());
        }

        let mut action = None;
        let default = s.registry.schematic.as_ref().map(|x| &x.path);
        if let Some(browser) = browser {
            let local = &browser.catalog.sheets;
            let mut paths = s.registry.registered.clone();
            paths.extend(local.iter().cloned());

            if paths.is_empty() {
                ui.weak("Use Defaults > Add for files outside the folder or inside projects.");
            }
            for (label, default, matches_type) in [
                ("Schematic", default, schematic as fn(&Path) -> bool),
                (
                    "Output Job File",
                    s.registry.job.as_ref().map(|s| &s.path),
                    job,
                ),
                (
                    "Footprint",
                    s.registry.footprint.as_ref().map(|s| &s.path),
                    footprint,
                ),
                (
                    "Draftsman Document",
                    s.registry.drawing.as_ref().map(|s| &s.path),
                    drawing,
                ),
            ] {
                ui.strong(format!("Local · {label}"));
                for path in paths.iter().filter(|path| matches_type(path)) {
                    ui.push_id(path, |ui| {
                        let active = default == Some(path);
                        let registered = s.registry.registered.contains(path);
                        let source = if local.contains(path) {
                            "Folder"
                        } else {
                            "Registered"
                        };
                        let row = ui.horizontal_top(|ui| {
                            let size = egui::vec2(104., ui.spacing().interact_size.y);
                            let hover = ui.rect_contains_pointer(egui::Rect::from_min_size(
                                ui.next_widget_position(),
                                size,
                            ));
                            let caption = if hover {
                                "Set as Default"
                            } else if active {
                                "My Default"
                            } else {
                                "Default"
                            };
                            let button = ui.add_sized(size, egui::Button::new(caption));
                            if button.clicked() {
                                action = Some(Action::Set(path.clone()));
                            }
                            button.union(
                                ui.add(
                                    egui::Label::new(format!("{source} · {}", path.display()))
                                        .wrap()
                                        .sense(egui::Sense::click()),
                                ),
                            )
                        });
                        row.inner.context_menu(|ui| {
                            if ui.button("Set as Default").clicked() {
                                action = Some(Action::Set(path.clone()));
                            }
                            if registered
                                && !active
                                && ui
                                    .button("Remove registration")
                                    .on_hover_text("Keep the source file")
                                    .clicked()
                            {
                                action = Some(Action::Forget(path.clone()));
                            }
                            if !registered
                                && page_file(path)
                                && s == saved
                                && ui.button("Delete…").clicked()
                            {
                                action = Some(Action::Delete(path.clone()));
                            }
                            if action.is_some() {
                                ui.close();
                            }
                        });
                    });
                }
            }
            for (label, predicate, source) in [
                ("PCB", pcb as fn(&Path) -> bool, &s.registry.pcb),
                ("ActiveBOM Document", bom, &s.registry.bom),
                ("Symbol", symbol, &s.registry.symbol),
            ] {
                let boards = paths.extract_if(.., |p| predicate(p)).collect::<Vec<_>>();
                if !boards.is_empty() {
                    ui.strong(format!(
                        "Local · {label} · choose via Defaults > Add > From File"
                    ));
                }
                for path in boards {
                    let registered = s.registry.registered.contains(&path);
                    let active = source.as_ref().is_some_and(|s| s.path == path);
                    let origin = if local.contains(&path) {
                        "Folder"
                    } else {
                        "Registered"
                    };
                    ui.push_id(&path, |ui| {
                        let row = ui.add(
                            egui::Label::new(format!(
                                "{}{} · {}",
                                if active { "My Default · " } else { "" },
                                origin,
                                path.display()
                            ))
                            .wrap()
                            .sense(egui::Sense::click()),
                        );
                        if registered && !active {
                            row.context_menu(|ui| {
                                if ui
                                    .button("Remove registration")
                                    .on_hover_text("Keep the source file")
                                    .clicked()
                                {
                                    action = Some(Action::Forget(path.clone()));
                                    ui.close();
                                }
                            });
                        }
                    });
                }
            }
        } else {
            ui.strong("Local · Document defaults");
            let menu = ui.horizontal(|ui| add(ui, &mut action));
            menu.response.context_menu(|ui| add(ui, &mut action));
            for (label, path, pick, revoke, empty) in [
                (
                    "Schematic",
                    default,
                    Action::Pick,
                    Action::Revoke,
                    "No default · use saved sheet settings",
                ),
                (
                    "PCB",
                    s.registry.pcb.as_ref().map(|s| &s.path),
                    Action::PickBoard,
                    Action::RevokeBoard,
                    "No PCB default · standard 6 × 4 inch board",
                ),
                (
                    "Output Job File",
                    s.registry.job.as_ref().map(|s| &s.path),
                    Action::PickJob,
                    Action::RevokeJob,
                    "No Output Job default · standard settings",
                ),
                (
                    "ActiveBOM Document",
                    s.registry.bom.as_ref().map(|s| &s.path),
                    Action::PickBom,
                    Action::RevokeBom,
                    "No ActiveBOM default · Production Quantity 1",
                ),
                (
                    "Symbol",
                    s.registry.symbol.as_ref().map(|s| &s.path),
                    Action::PickSymbol,
                    Action::RevokeSymbol,
                    "No Symbol default · imperial 100 mil",
                ),
                (
                    "Footprint",
                    s.registry.footprint.as_ref().map(|s| &s.path),
                    Action::PickFootprint,
                    Action::RevokeFootprint,
                    "No Footprint default · library settings",
                ),
                (
                    "Draftsman Document",
                    s.registry.drawing.as_ref().map(|s| &s.path),
                    Action::PickDrawing,
                    Action::RevokeDrawing,
                    "No Draftsman default · blank A4",
                ),
            ] {
                let mut replace = false;
                let mut remove = false;
                ui.push_id(label, |ui| {
                    if let Some(path) = path {
                        let row = ui.add(
                            egui::Label::new(format!("{label} · {}", path.display()))
                                .wrap()
                                .sense(egui::Sense::click()),
                        );
                        row.context_menu(|ui| {
                            add(ui, &mut action);
                            if ui.button("Replace…").clicked() {
                                replace = true;
                            }
                            if ui.button("Revoke").clicked() {
                                remove = true;
                            }
                            if replace || remove || action.is_some() {
                                ui.close();
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui
                                .button("Replace…")
                                .on_hover_text(format!("Replace {label} default from file"))
                                .clicked()
                            {
                                replace = true;
                            }
                            if ui.button("× Revoke").clicked() {
                                remove = true;
                            }
                        });
                    } else {
                        ui.add(egui::Label::new(empty).sense(egui::Sense::click()))
                            .context_menu(|ui| add(ui, &mut action));
                    }
                });
                if replace {
                    action = Some(pick);
                } else if remove {
                    action = Some(revoke);
                }
            }
            ui.weak("Apply or OK saves changes. Revoking keeps the registered file.");
        }
        if let Some(action) = action {
            self.act(action, s)?;
            self.reveal = self.pending();
        }
        Ok(())
    }
    pub(super) fn controls(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut Settings,
        saved: &Settings,
        browser: Option<&mut Browser>,
    ) {
        let result = self.review(ui, s, saved, browser);
        let reveal_error = result.is_err();
        if let Err(e) = result {
            self.error = format!("{e:#}");
        }
        if !self.error.is_empty() {
            let error = ui.colored_label(ui.visuals().error_fg_color, &self.error);
            if reveal_error {
                error.scroll_to_me(Some(egui::Align::Center));
            }
        }
    }
}

use eda_model::footprint_view::{Profile, STANDARD};
pub(super) fn symbol(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| eda_format::native::SYMBOLS.matches(x))
}
fn bom(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| eda_format::native::BOM.matches(x))
}
pub(in super::super) struct BomReview {
    source: Source,
    snapshot: storage::Snapshot,
    pub(in super::super) settings: eda_model::bom::Settings,
}
impl BomReview {
    fn read(path: &Path) -> Result<Self> {
        ensure!(
            bom(path) && path.is_absolute() && path.to_str().is_some(),
            "Choose a local .cfbom"
        );
        let snapshot = storage::Snapshot::read(path, &mut (8 * 1024 * 1024))?;
        let settings = eda_format::project_io::parse_bom(&snapshot.bytes)?.settings;
        Ok(Self {
            source: Source {
                path: path.into(),
                fingerprint: snapshot.fingerprint()?,
            },
            snapshot,
            settings,
        })
    }
    pub(in super::super) fn verify(&self) -> Result<()> {
        let s = Settings::load()?;
        ensure!(
            s.visibility != Visibility::Server && s.registry.bom.as_ref() == Some(&self.source),
            "ActiveBOM default changed. Review Preferences and retry."
        );
        self.snapshot.verify(&self.source.path)
    }
    pub(in super::super) fn summary(&self, ui: &mut egui::Ui) {
        ui.strong(format!(
            "ActiveBOM · Production Quantity {}",
            self.settings.quantity
        ));
        ui.label(self.source.path.display().to_string());
        ui.label(format!(
            "Show Not Fitted: {} · {} BOM Sets",
            self.settings.show_not_fitted,
            self.settings.sets.len()
        ));
        ui.label("Copies layout and order quantity only. Uses this project's components, variant and sourcing. Review literal names and aliases.");
        for (name, l) in std::iter::once(("Current", &self.settings.current)).chain(
            self.settings
                .sets
                .iter()
                .map(|s| (s.name.as_str(), &s.layout)),
        ) {
            ui.collapsing(name, |ui| {
                for c in &l.columns {
                    ui.label(format!(
                        "{:?} · {} · {} px · {}",
                        c.key,
                        c.title(),
                        c.width,
                        if c.visible { "visible" } else { "hidden" }
                    ));
                }
                for sort in &l.sort {
                    ui.label(format!(
                        "Sort {:?} {}",
                        sort.key,
                        if sort.descending {
                            "Descending"
                        } else {
                            "Ascending"
                        }
                    ));
                }
            });
        }
    }
}
impl Settings {
    pub(in super::super) fn bom_default(&self) -> Result<Option<BomReview>> {
        if self.visibility == Visibility::Server {
            return Ok(None);
        }
        let Some(source) = &self.registry.bom else {
            return Ok(None);
        };
        let r = BomReview::read(&source.path)
            .with_context(|| format!("Cannot use {}", source.path.display()))?;
        ensure!(
            r.source == *source,
            "ActiveBOM default changed. Review it again in Preferences."
        );
        Ok(Some(r))
    }
}
struct SymbolReview {
    source: Source,
    snapshot: storage::Snapshot,
    profile: SymbolOptions,
}
impl SymbolReview {
    fn read(path: &Path) -> Result<Self> {
        ensure!(
            symbol(path) && path.is_absolute() && path.to_str().is_some(),
            "Choose a local .cfschlib"
        );
        let snapshot = storage::Snapshot::read(path, &mut (128 * 1024 * 1024))?;
        let doc = eda_format::cfb::read_bytes(&snapshot.bytes)?;
        let profile = eda_format::model_codec::editable_symbols(&doc)?.view.context("Open this library and apply Tools → Document Options, then Save As before registration")?;
        Ok(Self {
            source: Source {
                path: path.into(),
                fingerprint: snapshot.fingerprint()?,
            },
            snapshot,
            profile,
        })
    }
    fn summary(&self, ui: &mut egui::Ui) {
        ui.strong("Symbol · General library options only");
        ui.label(self.source.path.display().to_string());
        ui.label("New schematic libraries and project component drafts. No IDs, pins, graphics, models or catalog data copied.");
        let o = self.profile;
        ui.label(format!("Snap {} · Visible {} · Border {} {:?} · Paper {:?} · Designator {} · Comment {} · Show Hidden Pins {}",crate::desktop::ui::symbol_library::spacing(o,o.snap_step,o.snap),crate::desktop::ui::symbol_library::spacing(o,o.visible_step,o.visible),o.border,o.border_color,o.paper,o.designator,o.comment,o.hidden));
    }
}
use eda_model::symbol_view::Options as SymbolOptions;
pub(super) fn footprint(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| eda_format::native::FOOTPRINTS.matches(x))
}
struct FootprintReview {
    source: Source,
    snapshot: storage::Snapshot,
    profile: Profile,
}
impl FootprintReview {
    fn read(path: &Path) -> Result<Self> {
        ensure!(
            footprint(path) && path.is_absolute() && path.to_str().is_some(),
            "Choose a local .cfpcblib"
        );
        let snapshot = storage::Snapshot::read(path, &mut (128 * 1024 * 1024))?;
        let doc = eda_format::cfb::read_bytes(&snapshot.bytes)?;
        let profile = eda_format::model_codec::decode_footprint_template(&doc)?;
        Ok(Self {
            source: Source {
                path: path.into(),
                fingerprint: snapshot.fingerprint()?,
            },
            snapshot,
            profile,
        })
    }
    fn summary(&self, ui: &mut egui::Ui) {
        ui.strong("Footprint · library default only");
        ui.label(self.source.path.display().to_string());
        ui.label(
            "Layer names, types, colors and visibility. No footprints, pads or models copied.",
        );
        let mut row = |name: String, s: eda_model::footprint_view::Style| {
            ui.label(format!(
                "{name} · {} · #{:02X}{:02X}{:02X}",
                if s.visible { "visible" } else { "hidden" },
                s.color[0],
                s.color[1],
                s.color[2]
            ));
        };
        for (name, s) in STANDARD.into_iter().zip(self.profile.standard) {
            row(name.into(), s)
        }
        for m in &self.profile.mechanical {
            for (side, l) in std::iter::once(&m.first).chain(&m.bottom).enumerate() {
                row(
                    format!(
                        "{} {} {} · {}",
                        m.role,
                        if m.bottom.is_none() {
                            ""
                        } else if side == 0 {
                            "Top"
                        } else {
                            "Bottom"
                        },
                        l.number,
                        l.name
                    ),
                    l.style,
                )
            }
        }
    }
}
impl Settings {
    pub(in crate::desktop::ui) fn symbol_default(&self) -> Result<Option<SymbolOptions>> {
        let settings = Self::load()?;
        ensure!(
            settings.registry.symbol == self.registry.symbol
                && settings.visibility == self.visibility,
            "Preferences changed. Reopen Preferences."
        );
        if self.visibility == Visibility::Server {
            return Ok(None);
        }
        let Some(source) = &self.registry.symbol else {
            return Ok(None);
        };
        let review = SymbolReview::read(&source.path)
            .with_context(|| format!("Cannot use {}", source.path.display()))?;
        ensure!(
            source == &review.source,
            "Symbol default changed · review {} again",
            source.path.display()
        );
        Ok(Some(review.profile))
    }
}

impl Settings {
    pub(in crate::desktop::ui) fn footprint_default(&self) -> Result<Option<Profile>> {
        let settings = Self::load()?;
        ensure!(
            settings.registry.footprint == self.registry.footprint
                && settings.visibility == self.visibility,
            "Preferences changed. Reopen Preferences."
        );
        if self.visibility == Visibility::Server {
            return Ok(None);
        }
        let Some(source) = &self.registry.footprint else {
            return Ok(None);
        };
        let review = FootprintReview::read(&source.path)
            .with_context(|| format!("Cannot use {}", source.path.display()))?;
        ensure!(
            source == &review.source,
            "Footprint default changed · review {} again",
            source.path.display()
        );
        Ok(Some(review.profile))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_engine::{Command, Coordinate, Engine, fixture, publishing};
    use eda_format::{cfb, model_codec, project_io};
    use eda_model::{
        DocumentKind, Point, Unit,
        parameters::Parameter,
        schematic::{DrawingKind, SheetGraphic, SymbolText, TextAnchor, ZoneOrigin},
    };
    use std::fs;

    #[test]
    fn symbol_library_default_registration() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("A.edaschlib");
        let mut lib = fixture::power_io().symbols;
        cfb::write(&path, &model_codec::encode_symbols(&lib)?)?;
        assert!(SymbolReview::read(&path).is_err());
        let v = SymbolOptions {
            snap_step: 123456,
            ..Default::default()
        };
        lib.view = Some(v);
        lib.symbols[0].view = Some(Default::default());
        cfb::write(&path, &model_codec::encode_symbols(&lib)?)?;
        let review = SymbolReview::read(&path)?;
        assert_eq!(review.profile, v);
        let mut s = Settings::default();
        s.registry.registered.insert(path.clone());
        s.registry.symbol = Some(review.source);
        s.validate_change(&Settings::default())?;
        let mut restored: Settings = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        lib.view.as_mut().unwrap().cycle(true);
        cfb::write(&path, &model_codec::encode_symbols(&lib)?)?;
        assert!(restored.validate_change(&Settings::default()).is_err());
        Editor::default().act(Action::RevokeSymbol, &mut restored)?;
        assert!(restored.registry.registered.contains(&path) && path.exists());
        let mut doc = model_codec::encode_symbols(&lib)?;
        let header = &mut doc.streams.get_mut("Symbols/Data").unwrap()[0];
        let mut json = serde_json::to_value(v)?;
        json["snap_step"] = 0.into();
        header.fields[0].bytes = serde_json::to_vec(&json)?;
        cfb::write(&path, &doc)?;
        assert!(SymbolReview::read(&path).is_err());
        cfb::write(
            &path,
            &model_codec::encode_footprints(&fixture::power_io().footprints)?,
        )?;
        assert!(SymbolReview::read(&path).is_err());
        Ok(())
    }

    #[test]
    fn footprint_registration_uses_persisted_library_default() -> Result<()> {
        use eda_format::{cfb, model_codec};
        let tmp = tempfile::tempdir()?;
        let a = tmp.path().join("Default.edapcblib");
        let b = tmp.path().join("other/Default.edapcblib");
        fs::create_dir(b.parent().unwrap())?;
        let mut lib = fixture::power_io().footprints;
        cfb::write(&a, &model_codec::encode_footprints(&lib)?)?;
        assert!(FootprintReview::read(&a).is_err());
        let mut v = Profile::default();
        v.standard[0].color = [4, 5, 6];
        lib.profile = Some(v.clone());
        lib.footprints[0].details.view = Some(Profile::default());
        for path in [&a, &b] {
            cfb::write(path, &model_codec::encode_footprints(&lib)?)?;
        }
        assert_eq!(storage::discover(tmp.path()).sheets, [a.clone(), b.clone()]);
        let r = FootprintReview::read(&a)?;
        assert_eq!(r.profile, v);
        let mut s = Settings::default();
        s.registry.registered.insert(a.clone());
        s.registry.footprint = Some(r.source.clone());
        s.validate_change(&Settings::default())?;
        let mut restored: Settings = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        fs::remove_file(&a)?;
        fs::copy(b, &a)?;
        assert!(restored.validate_change(&Settings::default()).is_err());
        Editor::default().act(Action::RevokeFootprint, &mut restored)?;
        assert!(restored.registry.registered.contains(&a) && a.exists());
        let mut doc = model_codec::encode_footprints(&lib)?;
        let header = &mut doc.streams.get_mut("Footprints/Data").unwrap()[0];
        header.fields[0].bytes = br#"{"new_version":true}"#.to_vec();
        cfb::write(&a, &doc)?;
        assert!(FootprintReview::read(&a).is_err());
        Ok(())
    }

    #[test]
    fn draft_registration_checks_type_identity_review_and_registry() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let a = tmp.path().join("Assembly.edadtemplate");
        let b = tmp.path().join("second/Assembly.edadtemplate");
        fs::create_dir(b.parent().unwrap())?;
        let sheet = a.with_extension("edastemplate");
        let src = fixture::power_io();
        let bytes = publishing::Drawing::standard(&src).template()?;
        for path in [&a, &b, &sheet] {
            fs::write(path, &bytes)?;
        }
        assert_eq!(storage::discover(tmp.path()).sheets, [a.clone(), b.clone()]);
        assert!(DrawingReview::read(&sheet).is_err());
        let mut settings = Settings::default();
        let r = DrawingReview::read(&a)?;
        settings.registry.registered.insert(a.clone());
        settings.registry.drawing = Some(r.source.clone());
        let mut saved: Settings = serde_json::from_str(&serde_json::to_string(&settings)?)?;
        saved.validate_change(&Settings::default())?;
        fs::rename(&a, a.with_extension("previous"))?;
        fs::write(&a, &bytes)?;
        assert!(r.snapshot.verify(&a).is_err());
        assert!(saved.review_drawing(&a).is_err());
        assert!(saved.validate_change(&Settings::default()).is_err());
        assert!(saved.review_drawing(&b).is_ok());
        Editor::default().act(Action::RevokeDrawing, &mut saved)?;
        assert!(saved.registry.registered.contains(&a));
        assert_eq!(fs::read(&a)?, bytes);
        fs::write(&a, b"broken")?;
        assert!(saved.review_drawing(&a).is_err());
        Ok(())
    }
    #[test]
    fn job_registration_survives_revoke_but_not_source_substitution() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("Fab.edaoutjob");
        let original = eda_format::manifest::write_output_job(&fixture::power_io().output_job)?;
        fs::write(&path, &original)?;
        assert_eq!(
            storage::discover(tmp.path()).sheets,
            std::slice::from_ref(&path)
        );
        fs::write(tmp.path().join("Board.edaproj"), "broken")?;
        assert!(storage::discover(tmp.path()).sheets.is_empty());
        let mut s = Settings::default();
        s.registry.registered.insert(path.clone());
        s.registry.job = Some(JobReview::read(&path)?.source);
        s.validate_change(&Settings::default())?;
        let mut s: Settings = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        let r = s.new_job()?.unwrap();
        s.visibility = Visibility::Server;
        assert!(s.new_job()?.is_none());
        s.visibility = Visibility::Local;
        fs::rename(&path, path.with_extension("old"))?;
        fs::write(&path, &original)?;
        assert!(r.snapshot.verify(&path).is_err());
        assert!(s.new_job().is_err());
        s.registry.job = Some(JobReview::read(&path)?.source);
        fs::write(&path, format!("{original}\n# changed"))?;
        assert!(s.new_job().is_err());
        Editor::default().act(Action::RevokeJob, &mut s)?;
        let s: Settings = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        assert!(s.registry.registered.contains(&path));
        assert!(s.new_job()?.is_none());
        assert!(path.exists());
        Ok(())
    }

    #[test]
    fn replacement_visibility_and_restart() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut format = PageFormat::default();
        format.style.title = "=Owner".into();
        format.style.drawn_by = "Literal".into();
        format.style.revision = "SECRET".into();
        format.style.margins = [100, 200, 300, 400];
        format.style.origin = ZoneOrigin::BottomRight;
        let saved = serde_json::to_vec(&format.template())?;
        let a = tmp.path().join("A/Sheet.edatemplate");
        let b = tmp.path().join("B/Sheet.edatemplate");
        for path in [&a, &b] {
            fs::create_dir(path.parent().unwrap())?;
            fs::write(path, &saved)?;
        }
        assert_eq!(storage::discover(tmp.path()).sheets, [a.clone(), b.clone()]);
        let mut s = Settings::default();
        for path in [&a, &b] {
            let r = Review::read(path)?;
            assert_eq!(r.page, format.template().defaults());
            assert_eq!(r.page.style.title, "=Owner");
            assert!(r.page.style.revision.is_empty());
            s.registry.registered.insert(path.clone());
            s.registry.schematic = Some(r.source);
        }
        let standard = PageFormat::default();
        let mut s: Settings = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        assert_eq!(s.new_schematic(&standard)?, format.template().defaults());
        s.visibility = Visibility::Server;
        assert_eq!(s.new_schematic(&standard)?, standard.defaults());
        s.visibility = Visibility::Both;
        let old = Review::read(&b)?;
        fs::rename(&b, b.with_extension("old"))?;
        assert!(s.new_schematic(&standard).is_err());
        fs::write(&b, &saved)?;
        assert!(old.snapshot.verify(&b).is_err());
        assert!(s.new_schematic(&standard).is_err());
        s.registry.schematic = Some(Review::read(&b)?.source);
        fs::write(&b, serde_json::to_vec(&standard)?)?;
        assert!(s.validate_change(&Settings::default()).is_err());
        assert!(s.new_schematic(&standard).is_err());
        let mut invalid = standard.clone();
        invalid.style.drawn_by = "An\0Author".into();
        fs::write(&b, serde_json::to_vec(&invalid)?)?;
        assert!(Review::read(&b).is_err());
        invalid.style.drawn_by = "Aurélie 李".into();
        fs::write(&b, serde_json::to_vec(&invalid)?)?;
        assert_eq!(
            Review::read(&b)?.page.style.drawn_by,
            invalid.style.drawn_by
        );
        let mut newer = serde_json::to_value(&standard)?;
        newer["style"]["new_field"] = true.into();
        fs::write(&b, serde_json::to_vec(&newer)?)?;
        assert!(Review::read(&b).is_err());
        fs::write(&b, b"{}")?;
        assert!(s.new_schematic(&standard).is_err());
        Editor::default().act(Action::Revoke, &mut s)?;
        assert_eq!(s.registry.registered.len(), 2);
        assert_eq!(s.new_schematic(&standard)?, standard.defaults());
        Editor::default().act(Action::Forget(b.clone()), &mut s)?;
        assert!(b.exists());
        Ok(())
    }

    #[test]
    fn populated_sheet_owns_only_its_destination_decoration() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let source = tmp.path().join("source");
        fs::create_dir(&source)?;
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_hierarchical");
        for entry in fs::read_dir(fixture)? {
            let e = entry?;
            if e.file_type()?.is_file() {
                fs::copy(e.path(), source.join(e.file_name()))?;
            }
        }
        let path = source.join("power_io.edasch");
        assert!(storage::discover(&source).sheets.is_empty());
        let mut model = model_codec::decode_schematic(&cfb::read(&path)?)?;
        assert!(!model.components.is_empty() && !model.wires.is_empty());
        let sheet = &mut model.sheets[0];
        assert!(!sheet.symbols.is_empty());
        let original = sheet.id;
        sheet.page.title = "=Title".into();
        sheet.page.document_number = "EXCLUDE".into();
        sheet.page.revision = "SECRET".into();
        sheet.page.drawn_by = "=Author".into();
        sheet.page.origin = ZoneOrigin::BottomLeft;
        sheet.page.rows = 6;
        sheet.page.columns = 11;
        sheet.page.margins = [1_200_000; 4];
        sheet.graphics = [
            DrawingKind::Line,
            DrawingKind::Rectangle,
            DrawingKind::Ellipse,
        ]
        .map(|kind| SheetGraphic {
            kind,
            start: Point::new(2_000_000, 5_000_000),
            end: Point::new(9_000_000, 8_000_000),
            width_um: 200,
            color: [10, 40, 80],
            ..Default::default()
        })
        .to_vec();
        sheet.notes = vec![SymbolText {
            sheet: None,
            value: "Literal note".into(),
            position: Point::new(8_000_000, 9_000_000),
            height: 800_000,
            rotation: 0,
            horizontal: TextAnchor::Start,
            vertical: TextAnchor::Start,
            spans: vec![],
            bold: false,
            italic: false,
        }];
        let mut invalid = model.clone();
        invalid.sheets[0].notes[0].value.push('\u{ffff}');
        cfb::write(&path, &model_codec::encode_schematic(&invalid)?)?;
        assert!(Review::read(&path).is_err());
        let doc = model_codec::encode_schematic(&model)?;
        cfb::write(&path, &doc)?;
        let bytes = fs::read(&path)?;
        let review = Review::read(&path)?;
        let settings = review.source.load()?;
        assert!(settings.style.document_number.is_empty() && settings.style.revision.is_empty());
        assert_eq!(settings.graphics, model.sheets[0].graphics);
        let mut project = fixture::project_only("Destination");
        project
            .manifest
            .set_parameters(&[
                Parameter {
                    name: "Title".into(),
                    value: "NewDesign".into(),
                },
                Parameter {
                    name: "Author".into(),
                    value: "Target".into(),
                },
            ])
            .unwrap();
        let dest = tmp.path().join("Destination.edaproj");
        project_io::save_all(&dest, &project)?;
        let mut engine = Engine::new(project);
        let stale = engine.revision();
        let mut bad = settings.clone();
        bad.graphics[2].width_um = 0;
        assert!(
            engine
                .add_document(&dest, DocumentKind::Schematic, None, Some(bad.clone()))
                .is_err()
        );
        assert!(engine.pending().is_empty());
        let root =
            engine.add_document(&dest, DocumentKind::Schematic, None, Some(settings.clone()))?;
        assert!(engine.pending()[&root.id]);
        engine.resolve_pending(
            &dest,
            &[root.id],
            &[],
            &[(root.id, "UniqueNewName".into())].into(),
        )?;
        let parent = engine.snapshot().schematic.sheets[0].id;
        assert_ne!(original, parent);
        let child = |page| Command::AddFormattedChildSheet {
            parent,
            name: "Child".into(),
            position: Coordinate {
                x: "25".into(),
                y: "30".into(),
                unit: Unit::Millimeter,
            },
            page: Box::new(page),
        };
        assert!(engine.execute(stale, child(settings.clone())).is_err());
        assert!(engine.execute(engine.revision(), child(bad)).is_err());
        assert_eq!(engine.snapshot().schematic.sheets.len(), 1);
        engine.execute(engine.revision(), child(settings.clone()))?;
        let id = engine.snapshot().schematic.sheets[1].id;
        engine.execute(
            engine.revision(),
            Command::SetSheetDrawing {
                sheet_id: id,
                notes: vec![],
                graphics: vec![],
            },
        )?;
        assert_eq!(
            engine.snapshot().schematic.sheets[0].graphics,
            settings.graphics
        );
        let transaction_id = engine.undo_tip().unwrap();
        engine.execute(engine.revision(), Command::Undo { transaction_id })?;
        engine.execute(engine.revision(), Command::Redo { transaction_id })?;
        assert!(engine.snapshot().schematic.sheets[1].notes.is_empty());
        engine.execute(engine.revision(), Command::Undo { transaction_id })?;
        project_io::save_all(&dest, engine.snapshot())?;
        assert_eq!(fs::read(&path)?, bytes);
        drop(review); // Release the template file before taking its directory offline.
        fs::rename(&source, tmp.path().join("moved"))?;
        let state = project_io::load_project(&dest)?;
        assert!(
            state.schematic.components.is_empty()
                && state.schematic.wires.is_empty()
                && state.schematic.bindings.is_empty()
        );
        assert_eq!(state.schematic.sheets.len(), 2);
        for sheet in &state.schematic.sheets {
            assert_eq!(sheet.page, settings.style);
            assert_eq!(sheet.graphics, settings.graphics);
            assert_eq!(sheet.notes, settings.notes);
            assert_eq!(state.manifest.resolved_page(&sheet.page).drawn_by, "Target");
        }
        let pages = publishing::schematics(&state, &Default::default())?;
        for page in &pages {
            for text in ["NewDesign", "Target", "Literal note", "<ellipse"] {
                assert!(page.svg.contains(text), "{text}");
            }
        }
        assert!(pages[0].svg.contains("UniqueNewName.cfsch"));
        assert!(pages[1].svg.contains("Child.cfsch"));
        assert!(publishing::pdf(&pages)?.starts_with(b"%PDF"));
        let mut state = state;
        state.schematic.sheets[0].page.title.clear();
        state.schematic.sheets[0].page.document_number = "ExplicitNumber".into();
        let page = publishing::schematic_page(&state, &Default::default(), 0)?;
        assert!(page.svg.contains("Sheet1"));
        assert!(page.svg.contains("ExplicitNumber"));
        assert!(!page.svg.contains("UniqueNewName.cfsch"));
        Ok(())
    }
    #[test]
    fn reject_wrong_kind_multiple_sheets_and_unknown_payloads() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("source.edasch");
        fs::write(&path, b"broken")?;
        assert!(Review::read(&path).is_err());
        let mut project = fixture::empty_project("Test");
        cfb::write(&path, &model_codec::encode_pcb(&project.pcb)?)?;
        assert!(Review::read(&path).is_err());
        let mut new = model_codec::encode_schematic(&project.schematic)?;
        new.extra_streams.insert("Future".into(), vec![1]);
        cfb::write(&path, &new)?;
        assert!(Review::read(&path).is_err());
        let mut extra = project.schematic.sheets[0].clone();
        extra.id = eda_model::Id::new_v4();
        project.schematic.sheets.push(extra);
        cfb::write(&path, &model_codec::encode_schematic(&project.schematic)?)?;
        assert!(Review::read(&path).is_err());
        Ok(())
    }

    #[test]
    fn simultaneous_defaults_and_substituted_pcb() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("Board.edapcb");
        let sheet = tmp.path().join("Page.edatemplate");
        fs::write(
            &sheet,
            serde_json::to_vec(&PageFormat::default().template())?,
        )?;
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edapcb"),
            &path,
        )?;
        let review = BoardReview::read(&path)?;
        assert!(review.omitted.contains("Components 17"));
        let mut s = Settings {
            folder: tmp.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        s.registry.schematic = Some(Review::read(&sheet)?.source);
        s.registry.pcb = Some(review.source);
        s.registry.registered.extend([sheet.clone(), path.clone()]);
        s.validate_change(&Settings::default())?;
        let mut applied: Settings = serde_json::from_slice(&serde_json::to_vec(&s)?)?;
        assert_eq!(applied.new_board()?, Some(review.board));
        assert!(applied.new_schematic(&PageFormat::default()).is_ok());
        let mut changed = s.clone();
        Editor::default().act(Action::RevokeBoard, &mut changed)?;
        assert!(s.require_current(|| Ok(changed.clone())).is_err());
        fs::rename(&path, path.with_extension("old"))?;
        assert!(applied.new_board().is_err());
        fs::copy(path.with_extension("old"), &path)?;
        assert!(review.snapshot.verify(&path).is_err());
        assert!(s.validate_change(&Settings::default()).is_err());
        assert!(applied.new_board().is_err());
        applied.visibility = Visibility::Server;
        assert!(applied.new_board()?.is_none());
        applied.visibility = Visibility::Local;
        Editor::default().act(Action::RevokeBoard, &mut applied)?;
        let mut restart: Settings = serde_json::from_slice(&serde_json::to_vec(&applied)?)?;
        assert!(restart.new_board()?.is_none());
        assert!(restart.registry.registered.contains(&path));
        Editor::default().act(Action::Forget(path.clone()), &mut restart)?;
        assert!(path.is_file());
        assert_eq!(restart.registry.schematic, s.registry.schematic);
        Ok(())
    }
}

#[test]
fn seven_defaults_are_independent_and_bom_is_reviewed() -> Result<()> {
    use eda_engine::{Engine, fixture, publishing};
    use eda_format::{cfb, model_codec, project_io};
    use std::fs;
    let root = tempfile::tempdir()?;
    let dir = root.path();
    let project = dir.join("Order.edaproj");
    let mut s = fixture::power_io();
    s.symbols.view = Some(SymbolOptions {
        snap_step: 123456,
        ..Default::default()
    });
    let mut view = Profile::default();
    view.standard[0].color = [4, 5, 6];
    s.footprints.profile = Some(view);
    s.schematic.sheets[0]
        .graphics
        .push(eda_model::schematic::SheetGraphic {
            kind: eda_model::schematic::DrawingKind::Line,
            start: eda_model::Point::new(2_000_000, 5_000_000),
            end: eda_model::Point::new(9_000_000, 8_000_000),
            width_um: 200,
            color: [10, 40, 80],
            ..Default::default()
        });
    project_io::save_all(&project, &s)?;
    let drawing = dir.join("Order.edadtemplate");
    fs::write(&drawing, publishing::Drawing::standard(&s).template()?)?;
    let mut settings = eda_model::bom::Settings {
        quantity: 25,
        ..Default::default()
    };
    settings.current.columns[0].alias = "Positions".into();
    settings.sets.push(eda_model::bom::Set {
        name: "Purchase".into(),
        layout: settings.current.clone(),
    });
    settings.current.columns.reverse();
    settings.sets.push(eda_model::bom::Set {
        name: "Review".into(),
        layout: settings.current.clone(),
    });
    settings.current.columns[1].width = 227;
    let path = dir.join("Order.cfbom");
    let new = Engine::new(s.clone()).add_bom(&project, "Order", settings.clone())?;
    assert!(!storage::discover(dir).sheets.contains(&path));
    let find = |kind| {
        dir.join(
            &s.manifest
                .documents
                .iter()
                .find(|r| r.kind == kind)
                .unwrap()
                .path,
        )
    };
    use eda_model::DocumentKind::*;
    let mut prefs = Settings::default();
    let r = &mut prefs.registry;
    r.schematic = Some(Review::read(&find(Schematic))?.source);
    r.pcb = Some(BoardReview::read(&find(Pcb))?.source);
    r.job = Some(JobReview::read(&find(OutputJob))?.source);
    r.symbol = Some(SymbolReview::read(&find(SymbolLibrary))?.source);
    r.footprint = Some(FootprintReview::read(&find(FootprintLibrary))?.source);
    r.drawing = Some(DrawingReview::read(&drawing)?.source);
    r.bom = Some(BomReview::read(&path)?.source);
    for source in [
        &r.schematic,
        &r.pcb,
        &r.job,
        &r.symbol,
        &r.footprint,
        &r.drawing,
        &r.bom,
    ] {
        r.registered.insert(source.as_ref().unwrap().path.clone());
    }
    prefs.validate_change(&Settings::default())?;
    let bytes = serde_json::to_vec(&prefs)?;
    for (action, key) in [
        (Action::Revoke, "schematic"),
        (Action::RevokeBoard, "pcb"),
        (Action::RevokeJob, "job"),
        (Action::RevokeSymbol, "symbol"),
        (Action::RevokeFootprint, "footprint"),
        (Action::RevokeDrawing, "drawing"),
        (Action::RevokeBom, "bom"),
    ] {
        let mut restarted: Settings = serde_json::from_slice(&bytes)?;
        Editor::default().act(action, &mut restarted)?;
        let mut expected = serde_json::to_value(&prefs)?;
        expected["registry"][key] = serde_json::Value::Null;
        assert_eq!(serde_json::to_value(&restarted)?, expected);
        assert!(restarted.registry.registered.iter().all(|p| p.is_file()));
        // Replacing this one registration from a different directory with the
        // same stem must leave the other six fingerprints unchanged.
        let before = serde_json::to_value(&prefs)?;
        let from = Path::new(before["registry"][key]["path"].as_str().unwrap());
        let other = dir.join("Replacement").join(from.file_name().unwrap());
        fs::create_dir_all(other.parent().unwrap())?;
        fs::copy(from, &other)?;
        let source = match key {
            "schematic" => Review::read(&other)?.source,
            "pcb" => BoardReview::read(&other)?.source,
            "job" => JobReview::read(&other)?.source,
            "symbol" => SymbolReview::read(&other)?.source,
            "footprint" => FootprintReview::read(&other)?.source,
            "drawing" => DrawingReview::read(&other)?.source,
            "bom" => BomReview::read(&other)?.source,
            _ => unreachable!(),
        };
        expected["registry"][key] = serde_json::to_value(source)?;
        let mut replaced: Settings = serde_json::from_value(expected)?;
        replaced.registry.registered.insert(other);
        replaced.folder = dir.join("Unrelated").display().to_string();
        replaced.validate_change(&prefs)?;
        let roundtrip: Settings = serde_json::from_slice(&serde_json::to_vec(&replaced)?)?;
        assert_eq!(roundtrip, replaced);
        assert_eq!(roundtrip.bom_default()?.unwrap().settings, settings);
        assert!(replaced.require_current(|| Ok(prefs.clone())).is_err());
    }
    let preview = prefs.bom_default()?.unwrap();
    assert_eq!(preview.settings, settings);
    for name in ["First", "Second"] {
        let dest = dir.join(name).join("Dest.edaproj");
        let empty = fixture::project_only(name);
        project_io::save_all(&dest, &empty)?;
        let mut e = Engine::new(empty);
        let d = e.add_bom(&dest, "Order", prefs.bom_default()?.unwrap().settings)?;
        assert_ne!(d.id, new.id);
        assert_eq!(
            project_io::load_project(&dest)?
                .active_bom
                .unwrap()
                .settings,
            settings
        );
    }
    let original = fs::read(&path)?;
    let mut doc = project_io::parse_bom(&original)?;
    doc.settings.quantity = 24;
    fs::write(&path, serde_json::to_vec(&doc)?)?;
    assert!(preview.snapshot.verify(&path).is_err());
    assert!(prefs.bom_default().is_err());
    doc.settings.sets[1].layout.columns[0].width = 0;
    fs::write(&path, serde_json::to_vec(&doc)?)?;
    assert!(BomReview::read(&path).is_err());
    let mut bad = serde_json::from_slice::<serde_json::Value>(&original)?;
    bad["settings"]["rows"] = serde_json::json!(["R1"]);
    fs::write(&path, serde_json::to_vec(&bad)?)?;
    assert!(BomReview::read(&path).is_err());
    cfb::write(&path, &model_codec::encode_symbols(&s.symbols)?)?;
    assert!(BomReview::read(&path).is_err());
    fs::remove_file(&path)?;
    assert!(prefs.bom_default().is_err());
    prefs.visibility = Visibility::Server;
    assert!(prefs.bom_default()?.is_none());
    Ok(())
}

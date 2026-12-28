//! Each editor owns one immutable source snapshot. A single preview slot
//! coalesces changes while a page is running. Only explicit exports queue I/O.
use super::*;
use pubdoc::Print;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(in crate::desktop::ui) struct Job<T>(Receiver<Result<T>>);
impl<T: Send + 'static> Job<T> {
    pub(in crate::desktop::ui) fn start(work: impl FnOnce() -> Result<T> + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        Self(rx)
    }
    pub(in crate::desktop::ui) fn poll(&self, ctx: &egui::Context) -> Option<Result<T>> {
        match self.0.try_recv() {
            Ok(v) => Some(v),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
                None
            }
            Err(TryRecvError::Disconnected) => {
                Some(Err(anyhow::anyhow!("Rendering worker stopped")))
            }
        }
    }
}
pub(super) fn standard(s: Arc<ProjectState>) -> Job<Drawing> {
    Job::start(move || Ok(Drawing::standard(&s)))
}
pub(super) fn loading(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(text);
    });
}
pub(super) enum Content<'a> {
    Board(&'a Print),
    Schematic(&'a Print),
    Drawing(&'a Drawing, &'a pubdoc::DrawingOutput),
    Editor(&'a Drawing),
}
pub(super) type Labels = std::collections::BTreeMap<eda_model::Id, egui::TextureHandle>;
type PageTask = Box<dyn FnOnce(&ProjectState) -> Result<(Page, Labels)> + Send>;
impl Content<'_> {
    fn key(&self) -> Vec<u8> {
        match self {
            Self::Board(p) => serde_json::to_vec(&(0, p)),
            Self::Schematic(p) => serde_json::to_vec(&(1, p)),
            Self::Editor(d) => serde_json::to_vec(&(3, d)),
            Self::Drawing(d, p) => serde_json::to_vec(&(2, d, p)),
        }
        .expect("serializable page settings")
    }
    fn count(&self, s: &ProjectState) -> usize {
        match self {
            Self::Board(_) => 1,
            Self::Schematic(p) if p.sheets.is_empty() => s.schematic.sheets.len(),
            Self::Schematic(p) => p.sheets.len(),
            Self::Editor(d) | Self::Drawing(d, _) => d.sheets.len(),
        }
    }
    fn start(
        &self,
        s: Arc<ProjectState>,
        index: usize,
        features: bool,
        ctx: egui::Context,
        schematic: Arc<std::sync::Mutex<pubdoc::SchematicPreview>>,
    ) -> Job<Rendered> {
        let sheet = match self {
            Self::Editor(d) => Some(Arc::new(d.sheets[index].clone())),
            _ => None,
        };
        let render: PageTask = match *self {
            Self::Editor(d) => {
                let d = d.clone();
                let ctx = ctx.clone();
                Box::new(move |s| {
                    let (page, images) = d.editor_layers(s, index)?;
                    let labels = images
                        .into_iter()
                        .map(|(id, image)| {
                            let img = egui::ColorImage::from_rgba_premultiplied(
                                [image.width() as usize, image.height() as usize],
                                image.data(),
                            );
                            (
                                id,
                                ctx.load_texture("dimension", img, egui::TextureOptions::LINEAR),
                            )
                        })
                        .collect();
                    Ok((page, labels))
                })
            }
            Self::Drawing(d, p) => {
                let p = (*p).clone();
                let d = d.clone();
                Box::new(move |s| Ok((p.page(&d, s, index)?, Labels::new())))
            }
            Self::Board(p) => {
                let p = p.clone();
                Box::new(move |s| {
                    pubdoc::pages(s, "pcb", &p)?
                        .pop()
                        .map(|page| (page, Labels::new()))
                        .ok_or_else(|| anyhow::anyhow!("No PCB page"))
                })
            }
            Self::Schematic(p) => {
                let p = p.clone();
                let source = s.clone();
                Box::new(move |_| {
                    Ok((
                        schematic
                            .lock()
                            .map_err(|_| anyhow::anyhow!("Preview unavailable. Reopen Print."))?
                            .page(&source, &p, index)?,
                        Labels::new(),
                    ))
                })
            }
        };
        let reduce = matches!(self, Self::Schematic(_) | Self::Board(_));
        Job::start(move || {
            let (page, labels) = render(&s)?;
            let resolution = ctx.input(|i| i.max_texture_side.min(2150)) as u32;
            let (w, h, data) = pubdoc::preview(&page, resolution)?;
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
            let texture = ctx.load_texture("paper", img, egui::TextureOptions::LINEAR);
            // Linear filtering samples only adjacent pixels. At Fit a wire can
            // fall entirely between samples, so average ink on the worker.
            let mut reduced = Vec::new();
            if reduce {
                let mut pixels = image::RgbaImage::from_raw(w, h, data).expect("RGBA page");
                for _ in 0..3 {
                    pixels = image::imageops::thumbnail(
                        &pixels,
                        (pixels.width() / 2).max(1),
                        (pixels.height() / 2).max(1),
                    );
                    let img = egui::ColorImage::from_rgba_unmultiplied(
                        [pixels.width() as usize, pixels.height() as usize],
                        &pixels,
                    );
                    reduced.push(ctx.load_texture("preview", img, egui::TextureOptions::LINEAR));
                }
            }
            let preview = Preview {
                reduced,
                sheet,
                captions: Arc::new(page.captions),
                titles: Arc::new(page.titles),
                labels: Arc::new(labels),
                view_scales: Arc::new(page.view_scales),
                board_extents: Arc::new(page.board_extents),
                annotations: Arc::new(page.annotations),
                texture,
                size: page.size,
                warnings: page.warnings,
            };
            Ok(Rendered {
                preview,
                features: features.then(|| pubdoc::features(&s)),
            })
        })
    }
}
struct Rendered {
    preview: Preview,
    features: Option<Vec<Feature>>,
}
struct Pending {
    key: Vec<u8>,
    index: usize,
    job: Job<Rendered>,
}
impl Preview {
    // The static texture excludes linear dimensions. Move their hit geometry
    // along with the overlay while a fresh page checks publication bounds.
    fn follow_dimensions(&mut self, current: &DrawingSheet) {
        let Some(sheet) = self.sheet.as_mut() else {
            return;
        };
        // Keep the retained board and its annotations in the same frame
        // until the new board texture arrives, including undo and redo.
        if sheet
            .items
            .iter()
            .zip(&current.items)
            .any(|(a, b)| a.kind.planar() && (a.id != b.id || a.at != b.at))
        {
            return;
        }
        let old = Arc::make_mut(sheet);
        for (before, after) in old.items.iter_mut().zip(&current.items) {
            if before.id == after.id && self.titles.contains_key(&before.id) {
                before.title.clone_from(&after.title);
            }
            if before.id != after.id
                || before.at == after.at
                || !self.labels.contains_key(&before.id)
            {
                continue;
            }
            let Some(a) = Arc::make_mut(&mut self.annotations).get_mut(&before.id) else {
                continue;
            };
            let Some(linear) = a.linear else {
                continue;
            };
            for pt in &mut a.bounds {
                for (i, v) in pt.iter_mut().enumerate() {
                    *v += after.at[i] - before.at[i];
                }
            }
            a.lines = linear.segments(after.at);
            before.at = after.at;
        }
    }
}
#[derive(Default)]
pub(super) struct Renderer {
    physical: bool,
    schematic: Arc<std::sync::Mutex<pubdoc::SchematicPreview>>,
    // Schematic output ordinals can change for the same source and vice versa.
    displayed_sheet: Option<Id>,
    retained: Option<Preview>,
    displayed: Option<usize>,
    key: Vec<u8>,
    pages: Vec<(usize, Result<Preview>)>,
    pending: Option<Pending>,
}
const LIMIT: usize = 4;
fn priority(index: usize, count: usize) -> impl Iterator<Item = usize> {
    std::iter::once(index)
        .chain(
            (1..LIMIT)
                .flat_map(move |offset| [Some(index + offset), index.checked_sub(offset)])
                .flatten()
                .filter(move |i| *i < count),
        )
        .take(LIMIT)
}
impl Renderer {
    pub(super) fn board_ready(&self, p: &Print) -> bool {
        self.key == Content::Board(p).key()
            && self.pages.iter().any(|(i, page)| *i == 0 && page.is_ok())
    }
    /// A new project revision can change the board even when the drawing
    /// settings are identical. Bridge only the page already on screen.
    pub(super) fn carry_display(&mut self, old: &mut Self, index: usize) {
        if old.displayed != Some(index) {
            return;
        }
        self.displayed = Some(index);
        self.displayed_sheet = old.displayed_sheet;
        self.retained = old
            .retained
            .take()
            .or_else(|| old.pages.drain(..).find(|p| p.0 == index)?.1.ok());
        // Keep one worker slot through rapid undo/redo. An empty key can
        // never match serialized settings from the replacement snapshot.
        self.pending = old.pending.take();
        if let Some(job) = &mut self.pending {
            job.key.clear();
        }
    }
    pub(super) fn forget_display(&mut self) {
        self.retained = None;
        self.displayed = None;
        self.displayed_sheet = None;
    }
    fn forget_display_on_error(&mut self, ui: &mut Ui, index: usize, message: String) {
        self.forget_display();
        ui.colored_label(Color32::LIGHT_RED, message);
        if ui.button("Retry rendering").clicked() {
            self.pages.retain(|p| p.0 != index);
            ui.ctx().request_repaint();
        }
    }
    pub(super) fn refreshing(&self) -> bool {
        self.retained.is_some()
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        s: &Arc<ProjectState>,
        content: Content<'_>,
        index: usize,
        dragging: bool,
        features: &mut Option<Vec<Feature>>,
    ) -> Option<&Preview> {
        let sheet = match content {
            Content::Schematic(p) if p.sheets.is_empty() => {
                let mut sheets = s.schematic.sheets.iter().collect::<Vec<_>>();
                sheets.sort_by_key(|sh| sh.file.is_some());
                sheets.get(index).map(|sh| sh.id)
            }
            Content::Schematic(p) => p.sheets.get(index).copied(),
            Content::Editor(d) => Some(d.sheets[index].id),
            _ => None,
        };
        if sheet.is_none() || sheet != self.displayed_sheet {
            self.forget_display();
        }
        if dragging {
            return self
                .pages
                .iter()
                .find(|v| v.0 == index)
                .and_then(|v| v.1.as_ref().ok())
                .or(self.retained.as_ref());
        }
        let key = content.key();
        if self.key != key {
            if let Content::Schematic(p) = content {
                if self.physical || p.physical.is_some() {
                    self.forget_display();
                }
                self.physical = p.physical.is_some();
            }
            if let Some(previous) = self.displayed {
                if let Some((_, Ok(v))) = self.pages.drain(..).find(|v| v.0 == previous) {
                    self.retained = Some(v);
                }
                if let Content::Editor(d) = content
                    && let Some(v) = &mut self.retained
                {
                    v.follow_dimensions(&d.sheets[index]);
                }
            }
            self.key = key;
            self.pages.clear();
        }
        let count = content.count(s);
        self.pages
            .retain(|(i, _)| priority(index, count).any(|j| j == *i));
        if let Some(p) = &self.pending
            && let Some(result) = p.job.poll(ui.ctx())
        {
            if p.key == self.key && priority(index, count).any(|j| j == p.index) {
                self.pages.push((
                    p.index,
                    result.map(|r| {
                        if r.features.is_some() {
                            *features = r.features;
                        }
                        r.preview
                    }),
                ));
            }
            self.pending = None;
        }
        if self.pending.is_none()
            && let Some(next) =
                priority(index, count).find(|j| !self.pages.iter().any(|(i, _)| i == j))
        {
            self.pending = Some(Pending {
                key: self.key.clone(),
                index: next,
                job: content.start(
                    s.clone(),
                    next,
                    features.is_none() && matches!(content, Content::Editor(_)),
                    ui.ctx().clone(),
                    self.schematic.clone(),
                ),
            });
            ui.ctx().request_repaint();
        }
        if let Some((_, Err(e))) = self.pages.iter().find(|p| p.0 == index) {
            self.forget_display_on_error(ui, index, e.to_string());
            return None;
        }
        match self.pages.iter().find(|p| p.0 == index).map(|p| &p.1) {
            Some(Ok(v)) => {
                self.retained = None;
                self.displayed_sheet = sheet;
                self.displayed = (sheet.is_some() || v.sheet.is_some()).then_some(index);
                Some(v)
            }
            Some(Err(_)) => unreachable!(),
            None => {
                if let Some(v) = &self.retained {
                    return Some(v);
                }
                loading(ui, &format!("Rendering page {} of {count}…", index + 1));
                None
            }
        }
    }
}

impl Editor {
    pub(super) fn refresh_job(source: Arc<ProjectState>, mut d: Drawing) -> Job<String> {
        Job::start(move || {
            d.refresh(&source);
            Ok(d.source)
        })
    }
    pub(super) fn poll_jobs(&mut self, ctx: &egui::Context) {
        if let Some(j) = &self.refreshing
            && let Some(result) = j.poll(ctx)
        {
            self.refreshing = None;
            match result {
                Ok(stamp) => {
                    self.book.documents[self.doc].source = stamp;
                    self.error = "Views updated. Check annotations before export.".into();
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if let Some(j) = &self.output
            && let Some(result) = j.poll(ctx)
        {
            self.output = None;
            self.error = result.unwrap_or_else(|e| format!("Last output attempt failed · {e:#}"));
        }
    }
    pub(super) fn publish(&mut self, print: Option<printer::Request>) {
        if self.output.is_some() {
            return;
        }
        let name = match self.mode {
            Mode::Board => "PCB.pdf",
            Mode::Drawing => "Drawings.pdf",
            Mode::Schematic => "Schematics.pdf",
        };
        let path = if print.is_some() && cfg!(unix) {
            None
        } else {
            let Some(mut path) = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_file_name(name)
                .save_file()
            else {
                self.error = "Export canceled".into();
                return;
            };
            path.set_extension("pdf");
            Some(path)
        };
        let range = self.range;
        let (s, mode, mut book, doc) =
            (self.source.clone(), self.mode, self.book.clone(), self.doc);
        // File → Export uses the editor's native page sizes. A print dialog
        // already has its own private setup and range.
        if self.editable {
            book.drawing_output = Default::default();
        }
        self.error.clear();
        self.output = Some(Job::start(move || {
            let pages = match mode {
                Mode::Schematic => pubdoc::schematics(&s, &book.schematic).map_err(|error| {
                    let selected = &book.schematic.sheets;
                    let set = if selected.is_empty() {
                        "All Pages".to_string()
                    } else {
                        selected
                            .iter()
                            .filter_map(|id| s.schematic.sheets.iter().find(|sh| sh.id == *id))
                            .map(|sh| sh.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    #[cfg(unix)]
                    let destination = print.as_ref().map_or("PDF", |r| r.queue.as_str());
                    #[cfg(not(unix))]
                    let destination = "PDF";
                    anyhow::anyhow!("{destination} · {set} · {error:#}")
                })?,
                Mode::Board => pubdoc::pages(&s, "pcb", &book.board)?,
                Mode::Drawing => {
                    book.drawing_output
                        .print_pages(&book.documents[doc], &s, range)?
                }
            };
            let names = pages
                .iter()
                .map(|p| p.title.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            if let Some(path) = path {
                pubdoc::save_pdf(&pages, &path).map_err(|e| {
                    anyhow::anyhow!(
                        "{names} · {} · {e}. Choose a new filename in a writable folder.",
                        path.display()
                    )
                })?;
                #[cfg(windows)]
                if print.is_some() {
                    std::process::Command::new("explorer.exe")
                        .arg(&path)
                        .spawn()?;
                }
                return Ok(format!(
                    "Saved {} {} · {names} · {}",
                    pages.len(),
                    if pages.len() == 1 { "page" } else { "pages" },
                    path.display()
                ));
            }
            #[cfg(unix)]
            if let Some(request) = print {
                return request
                    .submit(&pages)
                    .map(|msg| format!("{msg} · {names}"))
                    .map_err(|e| {
                        anyhow::anyhow!(
                            "{e} · {names}. Check the printer and retry or use Export PDF."
                        )
                    });
            }
            anyhow::bail!("Missing PDF destination")
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_page_precedes_neighbors_and_cache_is_bounded() {
        assert_eq!(priority(3, 8).collect::<Vec<_>>(), [3, 4, 2, 5]);
        assert_eq!(priority(1, 2).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(priority(0, 800).count(), LIMIT);
    }
    #[test]
    fn redraw_retains_only_the_displayed_sheet_and_repositions_dimensions() {
        let ctx = egui::Context::default();
        let s = Arc::new(eda_engine::fixture::power_io());
        let mut d = Drawing::standard(&s);
        let content = Content::Editor(&d);
        let page = content
            .start(s.clone(), 0, false, ctx.clone(), Default::default())
            .0
            .recv()
            .unwrap()
            .unwrap()
            .preview;
        let texture = page.texture.id();
        let dim = d.sheets[0]
            .items
            .iter()
            .position(|o| o.kind == Kind::Vertical)
            .unwrap();
        let id = d.sheets[0].items[dim].id;
        let original = page.annotations[&id].bounds;
        let key = content.key();
        // Keep the worker pending across edits, just as on a slow machine.
        let (_tx, rx) = mpsc::channel();
        let mut renderer = Renderer {
            key: key.clone(),
            pages: vec![(0, Ok(page))],
            pending: Some(Pending {
                index: 1,
                key,
                job: Job(rx),
            }),
            ..Default::default()
        };
        let mut features = None;
        ctx.run_ui(Default::default(), |ui| {
            let content = Content::Editor(&d);
            assert!(
                renderer
                    .show(ui, &s, content, 0, false, &mut features)
                    .is_some()
            );
            for i in 1..=2 {
                d.sheets[0].items[dim].at[0] += 1.;
                let current = renderer
                    .show(ui, &s, Content::Editor(&d), 0, false, &mut features)
                    .unwrap();
                assert_eq!(current.texture.id(), texture);
                let a = &current.annotations[&id];
                assert!((a.bounds[0][0] - original[0][0] - i as f64).abs() < 1e-6);
                assert_eq!(
                    a.lines,
                    a.linear.unwrap().strokes(d.sheets[0].items[dim].at)
                );
                assert_eq!(current.sheet.as_deref(), Some(&d.sheets[0]));
                assert!(renderer.refreshing());
                assert!(
                    renderer
                        .show(ui, &s, Content::Editor(&d), 0, true, &mut features)
                        .is_some()
                );
            }
            d.sheets[0].items[0].at[0] += 2.;
            let previous = renderer
                .show(ui, &s, Content::Editor(&d), 0, false, &mut features)
                .unwrap();
            assert_ne!(previous.sheet.as_deref(), Some(&d.sheets[0]));
            // The same ordinal can now contain an entirely different page.
            d.sheets.swap(0, 1);
            assert!(
                renderer
                    .show(ui, &s, Content::Editor(&d), 0, false, &mut features)
                    .is_none()
            );
            assert!(!renderer.refreshing());
            assert!(
                renderer
                    .show(ui, &s, Content::Editor(&d), 1, false, &mut features)
                    .is_none()
            );
            assert!(!renderer.refreshing());
        })
        .textures_delta
        .clear();
    }
    #[test]
    fn printing_retains_source_across_ordinal_changes_only() {
        let ctx = egui::Context::default();
        let mut state = eda_engine::fixture::power_io();
        let mut child = state.schematic.sheets[0].clone();
        child.id = Id::new_v4();
        child.file = Some((Id::new_v4(), 0));
        let id = child.id;
        state.schematic.sheets.push(child);
        let s = Arc::new(state);
        let mut p = Print::default();
        let content = Content::Schematic(&p);
        let page = content
            .start(s.clone(), 1, false, ctx.clone(), Default::default())
            .0
            .recv()
            .unwrap()
            .unwrap()
            .preview;
        assert!(!page.reduced.is_empty());
        let texture = page.texture.id();
        let (_tx, rx) = mpsc::channel();
        let mut renderer = Renderer {
            key: content.key(),
            pages: vec![(1, Ok(page))],
            pending: Some(Pending {
                index: 0,
                key: content.key(),
                job: Job(rx),
            }),
            ..Default::default()
        };
        ctx.run_ui(Default::default(), |ui| {
            let mut show = |p: &Print, i| {
                renderer
                    .show(ui, &s, Content::Schematic(p), i, false, &mut None)
                    .map(|page| page.texture.id())
            };
            assert_eq!(show(&p, 1), Some(texture));
            p.sheets = vec![id];
            assert_eq!(show(&p, 0), Some(texture));
            p.margin = 1.;
            assert_eq!(show(&p, 0), Some(texture));
            p.sheets = vec![s.schematic.sheets[0].id];
            assert_eq!(show(&p, 0), None);
        })
        .textures_delta
        .clear();
    }
    #[test]
    fn failed_page_stays_visible_until_retry_and_then_renders_again() {
        use egui::{Event, Modifiers, PointerButton, RawInput};
        let ctx = egui::Context::default();
        let s = Arc::new(eda_engine::fixture::power_io());
        let drawing = Drawing::new(&s, "Retry");
        let mut renderer = Renderer {
            key: Content::Editor(&drawing).key(),
            pages: vec![(0, Err(anyhow::anyhow!("Render interrupted")))],
            ..Default::default()
        };
        let mut features = None;
        let mut frame = |events| {
            let mut ready = false;
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ready = renderer
                        .show(ui, &s, Content::Editor(&drawing), 0, false, &mut features)
                        .is_some();
                },
            );
            output.textures_delta.clear();
            let text = |label| {
                output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
            };
            (ready, text("Render interrupted"), text("Retry rendering"))
        };
        for _ in 0..2 {
            let (ready, error, retry) = frame(vec![]);
            assert!(!ready && error.is_some() && retry.is_some());
        }
        let pos = frame(vec![]).2.unwrap();
        for pressed in [true, false] {
            frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }
        let start = std::time::Instant::now();
        loop {
            let (ready, error, retry) = frame(vec![]);
            assert!(error.is_none() && retry.is_none());
            if ready {
                break;
            }
            assert!(start.elapsed().as_secs() < 15);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    #[test]
    fn stale_completion_cannot_replace_current_preview() {
        let ctx = egui::Context::default();
        let s = Arc::new(eda_engine::fixture::empty_project("Print"));
        let mut render = Renderer::default();
        let mut features = None;
        let mut profile = Print::default();
        let (tx, rx) = mpsc::channel();
        render.pending = Some(Pending {
            key: Content::Schematic(&profile).key(),
            index: 0,
            job: Job(rx),
        });
        profile.margin = 2.;
        ctx.run_ui(Default::default(), |ui| {
            assert!(
                render
                    .show(
                        ui,
                        &s,
                        Content::Schematic(&profile),
                        0,
                        false,
                        &mut features
                    )
                    .is_none()
            );
        })
        .textures_delta
        .clear();
        tx.send(Err(anyhow::anyhow!("obsolete"))).unwrap();
        ctx.run_ui(Default::default(), |ui| {
            render.show(
                ui,
                &s,
                Content::Schematic(&profile),
                0,
                false,
                &mut features,
            );
        })
        .textures_delta
        .clear();
        assert!(
            render
                .pages
                .iter()
                .all(|(_, v)| v.as_ref().err().is_none_or(|e| e.to_string() != "obsolete"))
        );
        assert_eq!(render.key, Content::Schematic(&profile).key());
    }
}

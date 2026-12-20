//! Each editor owns one immutable source snapshot. A single preview slot
//! coalesces changes while a page is running. Only explicit exports queue I/O.
use super::*;
use pubdoc::Print;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) struct Job<T>(Receiver<Result<T>>);
impl<T: Send + 'static> Job<T> {
    pub(super) fn start(work: impl FnOnce() -> Result<T> + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        Self(rx)
    }
    pub(super) fn poll(&self, ctx: &egui::Context) -> Option<Result<T>> {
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
    Drawing(&'a Drawing),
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
            Self::Drawing(d) => serde_json::to_vec(&(2, d)),
        }
        .expect("serializable page settings")
    }
    fn count(&self, s: &ProjectState) -> usize {
        match self {
            Self::Board(_) => 1,
            Self::Schematic(p) if p.sheets.is_empty() => s.schematic.sheets.len(),
            Self::Schematic(p) => p.sheets.len(),
            Self::Editor(d) | Self::Drawing(d) => d.sheets.len(),
        }
    }
    fn start(
        &self,
        s: Arc<ProjectState>,
        index: usize,
        features: bool,
        ctx: egui::Context,
    ) -> Job<Rendered> {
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
            Self::Drawing(d) => {
                let d = d.clone();
                Box::new(move |s| Ok((d.render(s, index)?, Labels::new())))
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
                Box::new(move |s| Ok((pubdoc::schematic_page(s, &p, index)?, Labels::new())))
            }
        };
        Job::start(move || {
            let (page, labels) = render(&s)?;
            let (w, h, data) = pubdoc::preview(&page, 2150)?;
            let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &data);
            let texture = ctx.load_texture("paper", img, egui::TextureOptions::LINEAR);
            let preview = Preview {
                labels: Arc::new(labels),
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
#[derive(Default)]
pub(super) struct Renderer {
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
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        s: &Arc<ProjectState>,
        content: Content<'_>,
        index: usize,
        dragging: bool,
        features: &mut Option<Vec<Feature>>,
    ) -> Option<&Preview> {
        if dragging {
            return self.pages.iter().find(|v| v.0 == index)?.1.as_ref().ok();
        }
        let key = content.key();
        if self.key != key {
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
                ),
            });
            ui.ctx().request_repaint();
        }
        match self.pages.iter().find(|p| p.0 == index).map(|p| &p.1) {
            Some(Ok(v)) => Some(v),
            Some(Err(e)) => {
                ui.colored_label(Color32::LIGHT_RED, e.to_string());
                None
            }
            None => {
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
        if let Some(j) = &self.creating
            && let Some(result) = j.poll(ctx)
        {
            self.creating = None;
            match result {
                Ok(d) => {
                    self.reset();
                    self.doc = self.book.documents.len();
                    self.book.documents.push(d);
                }
                Err(e) => {
                    self.error = e.to_string();
                }
            }
        }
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
            self.error = result.unwrap_or_else(|e| format!("Cannot publish · {e:#}"));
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
        let (s, mode, book, doc) = (self.source.clone(), self.mode, self.book.clone(), self.doc);
        self.error.clear();
        self.output = Some(Job::start(move || {
            let pages = match mode {
                Mode::Schematic => pubdoc::schematics(&s, &book.schematic)?,
                Mode::Board => pubdoc::pages(&s, "pcb", &book.board)?,
                Mode::Drawing => {
                    let d = &book.documents[doc];
                    {
                        let (a, b) = range.unwrap_or((1, d.sheets.len()));
                        a - 1..b
                    }
                    .map(|i| d.render(&s, i))
                    .collect::<Result<Vec<_>>>()?
                }
            };
            if let Some(path) = path {
                pubdoc::save_pdf(&pages, &path)?;
                #[cfg(windows)]
                if print.is_some() {
                    std::process::Command::new("explorer.exe")
                        .arg(&path)
                        .spawn()?;
                }
                return Ok(format!("Saved {} pages · {}", pages.len(), path.display()));
            }
            #[cfg(unix)]
            if let Some(request) = print {
                return request.submit(&pages);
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

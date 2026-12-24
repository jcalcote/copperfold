use super::*;
use eda_engine::publishing::Drawing;
pub(in super::super) fn drawing(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| eda_format::native::DRAWING_TEMPLATE.matches(e))
}
pub(in crate::desktop::ui) struct DrawingReview {
    pub(super) source: Source,
    pub(super) snapshot: storage::Snapshot,
    summary: String,
}
impl DrawingReview {
    pub(in crate::desktop::ui) fn read(path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute() && path.to_str().is_some() && drawing(path),
            "Choose a local .cfdtemplate with an absolute UTF-8 path"
        );
        let snapshot = storage::Snapshot::read(path, &mut (128 * 1024 * 1024))?;
        let d = Drawing::read_template(&snapshot.bytes)?;
        let count = |n: usize, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
        let summary = format!(
            "{} · {} with All · {}. Literal notes and manual content are retained and may include confidential information. Reattach board features.",
            count(d.sheets.len(), "sheet"),
            d.sheets.iter().filter(|sh| sh.repeated()).count(),
            count(
                d.sheets.iter().map(|sh| sh.items.len()).sum::<usize>(),
                "object"
            )
        );
        Ok(Self {
            source: Source {
                path: path.into(),
                fingerprint: snapshot.fingerprint()?,
            },
            snapshot,
            summary,
        })
    }
    pub(in crate::desktop::ui) fn summary(&self, ui: &mut egui::Ui) {
        ui.strong("Review Draftsman Document");
        ui.label(self.source.path.display().to_string());
        ui.label(&self.summary);
    }
    pub(in crate::desktop::ui) fn verify(&self, settings: &Settings) -> Result<()> {
        ensure!(
            settings.visibility != Visibility::Server && Settings::load()? == *settings,
            "Template settings changed. Reopen Templates… and review."
        );
        self.snapshot.verify(&self.source.path)
    }
    pub(in crate::desktop::ui) fn create(
        &self,
        s: &eda_model::ProjectState,
        classes: [bool; 4],
    ) -> Result<Drawing> {
        Drawing::from_template_layers(s, &self.snapshot.bytes, classes)
    }
}
impl Settings {
    pub(in crate::desktop::ui) fn drawings() -> Result<(Self, BTreeSet<PathBuf>, Option<PathBuf>)> {
        let s = Self::load()?;
        if s.visibility == Visibility::Server {
            return Ok((s, BTreeSet::new(), None));
        }
        let mut paths = s
            .registry
            .registered
            .iter()
            .filter(|p| drawing(p))
            .cloned()
            .collect::<BTreeSet<_>>();
        if s.enabled() {
            paths.extend(
                storage::discover(Path::new(&s.folder))
                    .sheets
                    .into_iter()
                    .filter(|p| drawing(p)),
            );
        }
        let active = s.registry.drawing.as_ref().map(|v| v.path.clone());
        Ok((s, paths, active))
    }
    pub(in crate::desktop::ui) fn drawings_visible(&self) -> bool {
        self.visibility != Visibility::Server
    }
    pub(in crate::desktop::ui) fn review_drawing(&self, path: &Path) -> Result<DrawingReview> {
        let r = DrawingReview::read(path)?;
        if let Some(active) = &self.registry.drawing
            && active.path == path
        {
            ensure!(
                *active == r.source,
                "Draftsman default changed. Review it again in Templates…"
            );
        }
        Ok(r)
    }
}

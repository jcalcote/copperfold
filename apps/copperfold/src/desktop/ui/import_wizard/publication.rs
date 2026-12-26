//! Common preflight for interactive and headless jobs.
use super::*;
use eda_engine::kicad_project::batch;
use serde::Serialize;

impl Preview {
    pub(super) fn group(
        source: Option<&Path>,
        board: Option<&Path>,
        only: bool,
        libraries: &[PathBuf],
        prior: Prior<'_>,
    ) -> Result<Self> {
        let (state, report) = batch::convert(source, board, only, libraries, prior)?;
        crate::imported_manifest_filename(&state.manifest.name)?;
        let link = (!only && report.drc_count == 1)
            .then(|| suggested_link(&state))
            .flatten();
        Ok(Self {
            state,
            report,
            link,
        })
    }
}

#[derive(Clone, Serialize, PartialEq, Eq)]
pub(super) struct Target {
    pub folder: PathBuf,
    parent_id: u64,
}
impl Target {
    pub fn new(folder: &Path) -> Result<Self> {
        ensure!(
            folder.file_name().is_some() && !folder.as_os_str().as_encoded_bytes().contains(&0),
            "Enter a valid new project folder"
        );
        let folder = std::path::absolute(folder)?;
        let parent = folder
            .parent()
            .context("Missing parent")?
            .canonicalize()
            .context("Choose an existing parent directory")?;
        ensure!(parent.is_dir(), "Choose an existing parent directory");
        let parent_id = eda_session::ipc::file_identity(&same_file::Handle::from_path(&parent)?);
        let name = folder.file_name().context("Missing directory name")?;
        ensure!(
            folder
                .to_string_lossy()
                .trim_end_matches(std::path::MAIN_SEPARATOR)
                .ends_with(name.to_string_lossy().as_ref()),
            "Use a directory name, not a trailing . or .."
        );
        Ok(Self {
            folder: parent.join(name),
            parent_id,
        })
    }
    pub fn available(&self) -> Result<()> {
        ensure!(
            self == &Self::new(&self.folder)?,
            "Output directory changed. Review the destination again."
        );
        destination(&self.folder)?;
        eda_engine::release::available(&self.folder)?;
        Ok(())
    }
}

#[derive(Clone)]
pub(super) struct Plan {
    pub index: usize,
    pub target: Target,
    pub preview: Arc<Preview>,
    pub repair: bool,
    pub options: record::Options,
}
impl Plan {
    pub fn preflight(&self) -> Result<()> {
        self.target.available()?;
        self.preview.report.verify_sources()?;
        let mut state = self.preview.state.clone();
        let label = self
            .repair
            .then(|| self.preview.link.as_ref().map(|(l, _)| l.as_str()))
            .flatten();
        ensure!(
            !self.repair || label.is_some(),
            "No proposed repair available"
        );
        record::attach(&mut state, &self.preview.report, &self.options, label)?;
        Ok(())
    }
    pub fn publish(&self) -> Result<Destination> {
        self.target.available()?;
        self.preview
            .save_with(&self.target.folder, self.repair, &self.options)
    }
}
pub(super) fn separate(plans: &[Plan]) -> Result<()> {
    for (i, p) in plans.iter().enumerate() {
        let folder = &p.target.folder;
        for other in &plans[..i] {
            ensure!(
                !eda_engine::release::overlaps(folder, &other.target.folder),
                "Overlapping output folders {} and {}. Choose unique destinations.",
                folder.display(),
                other.target.folder.display()
            );
        }
        for source in plans
            .iter()
            .flat_map(|other| other.preview.report.dependencies())
        {
            ensure!(
                !eda_engine::release::overlaps(folder, source),
                "Output {} intersects source dependency {}. Choose another location.",
                folder.display(),
                source.display()
            );
        }
    }
    Ok(())
}

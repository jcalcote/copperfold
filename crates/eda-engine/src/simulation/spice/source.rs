//! A preview never authorizes a different revision. File callers re-open on
//! confirmation and compare the new preview against the one shown.
use super::*;
pub use eda_format::spice::{LIMIT, original_bytes};
pub use eda_model::schematic::SpiceEncoding;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub source: String,
    pub encoding: SpiceEncoding,
    pub contents: String,
    pub sha256: String,
}

impl Preview {
    pub fn decode(source: &str, bytes: &[u8]) -> Result<Self> {
        ensure!(!source.trim().is_empty(), "Missing SPICE source");
        let (encoding, contents) = eda_format::spice::decode(bytes)?;
        Ok(Self {
            source: source.into(),
            encoding,
            contents,
            sha256: format!("{:x}", Sha256::digest(bytes)),
        })
    }
    pub fn read(source: &str, file: fs::File) -> Result<Self> {
        ensure!(file.metadata()?.is_file(), "Expected a regular model file");
        let mut bytes = Vec::new();
        file.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
        Self::decode(source, &bytes)
    }
    pub fn discover(&self, confirmed: Option<&str>) -> Result<Vec<SpiceAsset>> {
        if let Some(digest) = confirmed {
            ensure!(
                digest == self.sha256,
                "Source changed · reload and review again"
            );
        } else {
            ensure!(
                self.encoding.is_utf8(),
                "Encoding requires Windows-1252 confirmation · open Import from File or Edit Model -> Load SPICE file"
            );
        }
        let mut asset = SpiceAsset {
            pin_hints: Default::default(),
            source: self.source.clone(),
            contents: self.contents.clone(),
            sha256: self.sha256.clone(),
            encoding: self.encoding,
            definition: "preview".into(),
        };
        original_bytes(&asset)?;
        let defs =
            parse(&self.contents).with_context(|| format!("Cannot parse {}", self.source))?;
        Ok(defs
            .into_iter()
            .map(|d| {
                asset.definition = d.name;
                asset.clone()
            })
            .collect())
    }
}

pub fn read(path: &Path) -> Result<Vec<SpiceAsset>> {
    Preview::read(
        path.file_name()
            .and_then(|s| s.to_str())
            .context("Missing model filename")?,
        fs::File::open(path)?,
    )?
    .discover(None)
}
pub fn discover(source: &str, text: &str) -> Result<Vec<SpiceAsset>> {
    Preview::decode(source, text.as_bytes())?.discover(None)
}
pub fn siblings(asset: &SpiceAsset) -> Result<Vec<SpiceAsset>> {
    let bytes = original_bytes(asset)?;
    Preview::decode(&asset.source, &bytes)?.discover(Some(&asset.sha256))
}
pub fn definition(asset: &SpiceAsset) -> Result<Definition> {
    original_bytes(asset)?;
    parse(&asset.contents)?
        .into_iter()
        .find(|d| d.name == asset.definition)
        .context("Model definition missing")
}

/// Scoped to one part import. An unattended caller gets an actionable notice
/// and retains any other usable attachments. Desktop retries from fresh bytes.
#[derive(Default)]
pub struct SourceReview {
    pub pending: Option<Preview>,
    confirmed: BTreeMap<String, String>,
}
impl SourceReview {
    pub fn confirm(&mut self) {
        if let Some(p) = self.pending.take() {
            self.confirmed.insert(p.source, p.sha256);
        }
    }
    pub(crate) fn collect(&mut self, preview: Preview) -> Result<Vec<SpiceAsset>> {
        let digest = self.confirmed.get(&preview.source).map(String::as_str);
        let result = preview.discover(digest);
        if !preview.encoding.is_utf8() && digest != Some(&preview.sha256) && self.pending.is_none()
        {
            self.pending = Some(preview);
        }
        result
    }
}

/// Write a new, independently portable UTF-8 library. The lineage comment
/// travels with every sibling even after installation or an offline move.
pub fn save_revision(parent: &SpiceAsset, text: &str, path: &Path) -> Result<Vec<SpiceAsset>> {
    use std::io::Write;
    original_bytes(parent)?;
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("Choose a model filename")?;
    ensure!(
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| EXTENSIONS.iter().any(|s| s.eq_ignore_ascii_case(ext))),
        "Choose a supported extension such as .lib"
    );
    let contents = format!(
        "* Copperfold parent SHA-256 {} · {}\n{}",
        parent.sha256,
        parent.definition,
        text.trim_start_matches('\u{feff}')
    );
    let assets = discover(file, &contents)?;
    ensure!(
        assets[0].sha256 != parent.sha256,
        "Choose a distinct revision"
    );
    let mut new = tempfile::NamedTempFile::new_in(path.parent().context("Missing folder")?)?;
    new.write_all(contents.as_bytes())?;
    new.as_file().sync_all()?;
    new.persist_noclobber(path)
        .context("Cannot create revision · choose a new filename")?;
    Ok(assets)
}

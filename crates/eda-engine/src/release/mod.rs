//! Offline release. The reviewed payload stays private to the project session.
//! All disk inputs and repository identity must match again at publication.
use crate::{checks, export, outputs, publishing, vcs};
use anyhow::{Context, Result, ensure};
use eda_model::{
    Finding, Id, ProjectRevision, ProjectState, Severity,
    outputs::{Generator as G, Profile},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
mod paths;
mod validation;
pub(crate) use paths::check_copies;
pub use paths::{available, check_names, child, destination, overlaps};
pub(crate) use validation::validate;
type Tree = BTreeMap<String, Vec<u8>>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub destination: PathBuf,
    pub zip: bool,
    pub sources: String,
    pub sets: Vec<DataSet>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Fabrication,
    Assembly,
    Custom,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DataSet {
    pub kind: Kind,
    pub variant: Option<Id>,
    pub child: String,
    pub jobs: Vec<Id>,
}

pub fn jobs(s: &ProjectState) -> Vec<(Profile, &str)> {
    profiles(s)
        .into_iter()
        .map(|(p, j)| (p, j.name.as_str()))
        .collect()
}
pub fn profiles(s: &ProjectState) -> Vec<(Profile, &eda_model::OutputJob)> {
    let mut list = vec![];
    for j in s.jobs() {
        list.push((outputs::profile_for(s, j), j));
        if let Some(l) = &j.layout {
            list.extend(l.inactive.iter().map(|(p, j)| (p.clone(), j)))
        }
    }
    list
}
pub fn source_names(s: &ProjectState, path: &Path) -> Result<BTreeSet<String>> {
    let mut names = vcs::files(s, path)?;
    for e in fs::read_dir(path.parent().context("Missing project directory")?)? {
        let e = e?;
        if e.path()
            .extension()
            .is_some_and(|x| eda_format::native::SIMULATION.matches(x))
        {
            names.insert(
                e.file_name()
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("Invalid setup name"))?,
            );
        }
    }
    check_copies(&names.iter().cloned().collect::<Vec<_>>())?;
    Ok(names)
}
pub fn direct(
    s: &ProjectState,
    path: &Path,
    revision: ProjectRevision,
    out: &Path,
) -> Result<export::OutputManifest> {
    let profile = outputs::profile(s);
    let mut copies = Tree::new();
    if profile
        .folder()
        .is_some_and(|f| f.links.contains(&G::CopyFiles))
    {
        check_copies(&profile.copies)?;
        for n in &profile.copies {
            copies.insert(n.clone(), paths::read(path.parent().unwrap(), n, true)?);
        }
    }
    Ok(export::generate_set(s, revision, out, None, Some(&copies))?)
}
pub fn describe(f: &Finding) -> String {
    let id = f.object_ids.first().unwrap_or(&f.document_id);
    let where_ = f
        .position
        .map(|p| format!(" · ({}, {})", p.x, p.y))
        .unwrap_or_default();
    format!(
        "{:?} · {} · {} · {id}{where_}",
        f.severity, f.rule_id, f.explanation
    )
}
pub(crate) fn status(findings: &[Finding]) -> &'static str {
    if findings.iter().any(|f| f.severity != Severity::Warning) {
        "failed"
    } else if findings.is_empty() {
        "passed"
    } else {
        "warnings"
    }
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn entries(files: &Tree) -> Vec<export::GeneratedFile> {
    files
        .iter()
        .map(|(n, b)| export::GeneratedFile {
            path: n.clone(),
            sha256: digest(b),
            size: b.len(),
        })
        .collect()
}
#[derive(PartialEq)]
struct Inputs {
    files: Tree,
    sources: BTreeSet<String>,
    git: Option<(String, String)>,
}
impl Inputs {
    fn read(s: &ProjectState, path: &Path, copies: &BTreeSet<String>) -> Result<Self> {
        let sources = source_names(s, path)?;
        let mut files = Tree::new();
        let root = path.parent().unwrap();
        for n in sources.union(copies) {
            files.insert(n.clone(), paths::read(root, n, copies.contains(n))?);
        }
        check_names(&files.keys().cloned().collect::<Vec<_>>())?;
        let git = vcs::Repo::new(path).release_identity(&files)?;
        Ok(Self {
            files,
            sources,
            git,
        })
    }
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Report {
    pub destination: PathBuf,
    pub zip: bool,
    pub bypass: bool,
    pub stages: Vec<String>,
    pub inventory: Value,
    pub files: Vec<export::GeneratedFile>,
    pub digest: String,
    pub payload_sha256: String,
}
pub struct Prepared {
    anchor: paths::Anchor,
    revision: ProjectRevision,
    config: Config,
    inputs: Inputs,
    copies: BTreeSet<String>,
    files: Tree,
    report: Report,
}
fn managed(p: &Profile) -> impl Iterator<Item = &eda_model::outputs::Folder> {
    p.folders
        .iter()
        .filter(|f| f.managed() && !f.links.is_empty())
}
/// The manifest stores non-drawing members as UUID-keyed sections. Adding a
/// job appends it in memory. Compare in file order, preserving drawing order,
/// display_order, addition_order, primary job and all document contents.
pub(crate) fn matches_saved(saved: &ProjectState, live: &ProjectState) -> bool {
    if live.manifest.documents == saved.manifest.documents {
        return saved == live;
    }
    let mut canonical = live.clone();
    canonical.manifest.documents.sort_by_key(|d| {
        if d.kind == eda_model::DocumentKind::Drawing {
            (true, Id::nil())
        } else {
            (false, d.id)
        }
    });
    &canonical == saved
}

fn model_warnings(s: &ProjectState) -> Vec<String> {
    let symbols =
        s.symbols.symbols.iter().filter_map(|symbol| {
            Some((&symbol.name, symbol.import.as_ref()?.step_model.as_ref()?))
        });
    let footprints = s
        .footprints
        .footprints
        .iter()
        .filter_map(|f| Some((&f.name, f.details.step.as_ref()?)));
    symbols
        .chain(footprints)
        .filter_map(|(name, m)| {
            let missing = (0..m.count())
                .filter(|i| {
                    m.asset(m.binding(*i).asset)
                        .is_none_or(|(_, data)| data.is_none())
                })
                .count();
            (missing > 0).then(|| {
                format!("{name} · {missing} missing 3D model occurrence(s) · placeholder only")
            })
        })
        .collect()
}

fn check_drawing_models(
    s: &ProjectState,
    p: &Profile,
    links: &[G],
    variant: Option<Id>,
) -> Result<()> {
    use publishing::{Book, Kind, PrintSettings, print_settings};
    if !links.contains(&G::Pdf) && !links.contains(&G::Draftsman) {
        return Ok(());
    }
    let book = Book::read(s)?;
    let settings = links
        .contains(&G::Draftsman)
        .then(|| print_settings(p, G::Draftsman))
        .transpose()?;
    let mut isometric = false;
    for d in &book.documents {
        let pdf = links.contains(&G::Pdf) && book.drawing_pdf && book.drawing_output.includes(d.id);
        for sheet in &d.sheets {
            let print = matches!(&settings,Some(PrintSettings::Drawing{document,sheets,..}) if document.is_none_or(|id|id==d.id) && (sheets.is_empty()||sheets.contains(&sheet.id)));
            if !(pdf || print) {
                continue;
            }
            ensure!(
                d.variant == variant,
                "Match drawing {} to the data set variant · different variant selected",
                d.title
            );
            for item in sheet.items.iter().filter(|o| o.kind == Kind::Isometric) {
                ensure!(
                    item.iso_variant.or(variant).filter(|id| !id.is_nil()) == variant,
                    "Match isometric view in {} to the data set variant",
                    d.title
                );
                isometric = true;
            }
        }
    }
    if isometric {
        let scene = crate::mechanical::Scene::build(s, variant)?;
        for part in &scene.parts {
            ensure!(
                !part.fitted
                    || !part
                        .bodies
                        .iter()
                        .any(|b| !b.hidden && (b.missing || b.error.is_some())),
                "Isometric view · repair missing or invalid 3D model for {}",
                part.name
            );
        }
    }
    Ok(())
}
fn select(
    s: &ProjectState,
    owner: Id,
    p: &Profile,
    variant: Option<Id>,
    folder: Id,
) -> Result<ProjectState> {
    use outputs::Edit::*;
    let mut state = s.job_view(owner).map_err(anyhow::Error::msg)?;
    if outputs::profile(&state).id != p.id {
        outputs::edit(&mut state, SelectJob { id: p.id }).map_err(anyhow::Error::msg)?;
    }
    if p.selected != folder {
        outputs::edit(&mut state, SelectFolder { id: folder }).map_err(anyhow::Error::msg)?;
    }
    let j = &mut state.output_job;
    j.variant_id = variant;
    if let Some(l) = &mut j.layout {
        l.active.publication.separate = false;
    }
    let f = p.folders.iter().find(|f| f.id == folder).unwrap();
    check_drawing_models(&state, p, &f.links, variant)?;
    Ok(state)
}
fn seal(c: &Config, files: &Tree) -> Result<String> {
    check_names(&files.keys().cloned().collect::<Vec<_>>())?;
    Ok(digest(&serde_json::to_vec(&(c, entries(files)))?))
}
fn insert(files: &mut Tree, n: String, bytes: Vec<u8>) -> Result<()> {
    ensure!(!files.contains_key(&n), "Duplicate output {n}");
    files.insert(n, bytes);
    Ok(())
}
/// Validate embedded resources for both release and local project copies.
/// Simulation setups are inspected as data without running a simulation.
pub fn check_source_assets<'a>(
    s: &ProjectState,
    setups: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<()> {
    for (n, bytes) in setups {
        let setup: crate::simulation::Setup = serde_json::from_slice(bytes)
            .with_context(|| format!("Invalid simulation setup {n}"))?;
        for part in setup.parts {
            if let crate::simulation::Model::Spice(a) = part.model {
                crate::simulation::spice::definition(&a.asset)
                    .with_context(|| format!("Missing or damaged model in {n}"))?;
            }
        }
    }
    for symbol in &s.symbols.symbols {
        if let Some(i) = &symbol.import {
            ensure!(
                i.datasheet_pdf.is_empty() || i.datasheet_pdf.starts_with(b"%PDF-"),
                "Damaged embedded PDF for {}",
                symbol.name
            );
            ensure!(
                i.step_model
                    .as_ref()
                    .is_none_or(|m| (m.missing || !m.contents.trim().is_empty())
                        && m.assets.iter().all(|a| a
                            .contents
                            .as_ref()
                            .is_none_or(|data| !data.trim().is_empty())))
                    && i.spice_models
                        .iter()
                        .all(|m| eda_format::spice::original_bytes(m).is_ok()),
                "Missing or damaged embedded model for {}",
                symbol.name
            );
        }
    }
    for f in &s.footprints.footprints {
        ensure!(
            f.details
                .step
                .as_ref()
                .is_none_or(|m| (m.missing || !m.contents.trim().is_empty())
                    && m.assets.iter().all(|a| a
                        .contents
                        .as_ref()
                        .is_none_or(|data| !data.trim().is_empty()))),
            "Missing STEP model for {}",
            f.name
        );
    }
    Ok(())
}

pub fn prepare(
    s: &ProjectState,
    path: &Path,
    revision: ProjectRevision,
    config: Config,
    bypass: bool,
    mut progress: impl FnMut(&str) -> Result<()>,
) -> Result<Prepared> {
    if let Some(issue) =
        crate::eco::terminal_blocker(s).or_else(|| crate::simulation::virtual_parts::blocker(s))
    {
        anyhow::bail!("{issue}")
    }
    s.manifest
        .require(&[
            eda_model::DocumentKind::Schematic,
            eda_model::DocumentKind::Pcb,
            eda_model::DocumentKind::OutputJob,
        ])
        .map_err(anyhow::Error::msg)?;
    let stable = ProjectRevision {
        session_id: Id::nil(),
        sequence: s.manifest.revision,
    };
    let pending = crate::eco::propose(s, stable).pending_count()?;
    progress("Prepare · checking saved project and destination")?;
    let dest = destination(s, &config)?;
    paths::available_release(&dest)?;
    let anchor = paths::Anchor::new(&dest)?;
    let source = child(s, &config.sources, None)?;
    let mut dirs = vec![source.clone(), "release.json".into()];
    let mut assignments = vec![];
    let mut groups = vec![];
    let mut copies = BTreeSet::new();
    ensure!(
        s.unavailable_jobs.is_empty(),
        "Repair unavailable job files before release"
    );
    let jobs = profiles(s);
    for set in &config.sets {
        ensure!(
            set.kind == Kind::Assembly || set.variant.is_none(),
            "Only assembly can select a variant"
        );
        let dir = child(s, &set.child, set.variant)?;
        dirs.push(dir.clone());
        let population = set
            .variant
            .map_or("Base", |v| &s.manifest.variants[&v].name);
        groups
            .push(json!({"set":dir,"kind":set.kind,"variant":set.variant,"population":population}));
        let mut seen = BTreeSet::new();
        let mut enabled = false;
        for id in &set.jobs {
            ensure!(seen.insert(id), "Duplicate job in {dir}");
            let (p, job) = jobs
                .iter()
                .find(|(p, _)| p.id == *id)
                .context("Select an existing job")?;
            ensure!(
                jobs.iter().filter(|(p, _)| p.id == *id).count() == 1,
                "Ambiguous output profile"
            );
            let file = s
                .manifest
                .documents
                .iter()
                .find(|d| d.id == job.id)
                .context("Missing job file")?;
            let name = job.name.as_str();
            ensure!(
                managed(p).all(|f| f.links.iter().all(|g| p.rows.contains(g))),
                "{dir} · {} · {name} · linked generator missing from profile",
                file.path
            );
            let output = managed(p).next().is_some();
            enabled |= output;
            ensure!(
                output || p.rows.iter().any(|g| matches!(g, G::Erc | G::Drc)),
                "{dir} · {name} has no enabled release output or validation"
            );
            if set.kind == Kind::Fabrication && managed(p).any(|f| f.links.contains(&G::Gerber)) {
                let layers = &job.gerber_layers;
                ensure!(
                    s.pcb
                        .board
                        .layers()
                        .iter()
                        .all(|l| layers.contains(&l.gerber()))
                        && layers.iter().any(|l| l == "board_outline"),
                    "{dir} · {name} · include every copper layer and board outline in this fabrication job"
                );
            }
            if managed(p).any(|f| f.links.contains(&G::CopyFiles)) {
                check_copies(&p.copies)?;
                copies.extend(p.copies.iter().cloned());
            }
            assignments.push((dir.clone(), set, p, name, file));
        }
        ensure!(
            enabled,
            "{dir} · no enabled release output. Assign a job with a linked managed container"
        );
    }
    check_names(&dirs)?;
    let inputs = Inputs::read(s, path, &copies)?;
    ensure!(
        matches_saved(&eda_format::project_io::load_project(path)?, s),
        "Project differs from disk · save or reopen"
    );
    check_source_assets(
        s,
        inputs
            .sources
            .iter()
            .filter(|n| eda_format::native::SIMULATION.accepts(n))
            .map(|n| (n.as_str(), inputs.files[n].as_slice())),
    )?;
    let recheck = || -> Result<()> {
        anchor.verify(&dest)?;
        ensure!(
            inputs == Inputs::read(s, path, &copies)?,
            "Sources or Git changed · prepare again"
        );
        Ok(())
    };
    recheck()?;
    let mut checks = vec![];
    let mut failures = Vec::new();
    let mut summaries = Vec::new();
    for (dir, set, p, name, file) in &assignments {
        for g in [G::Erc, G::Drc] {
            let label = format!("{dir} · {} · {name}", file.path);
            let mut coverage = Vec::new();
            let mut result = "unchecked";
            let mut findings = vec![];
            let mut policy = Value::Null;
            if p.rows.contains(&g) {
                progress(&format!("Validate Project · {label} · {g:?}"))?;
                let check = validate(s, g);
                result = check.status();
                coverage = check.coverage;
                findings = check.findings;
                policy = check.policy;
                if check.incomplete {
                    result = "incomplete";
                    failures.push(format!(
                        "{label} · incomplete DRC · {}",
                        coverage.join(" · ")
                    ));
                }
                if status(&findings) == "failed" {
                    let count = findings
                        .iter()
                        .filter(|f| f.severity != Severity::Warning)
                        .count();
                    failures.push(format!(
                        "{label} · {} failed · {count} error(s)",
                        format!("{g:?}").to_uppercase()
                    ));
                    failures.extend(
                        findings
                            .iter()
                            .filter(|f| f.severity != Severity::Warning)
                            .map(describe),
                    );
                }
            }
            summaries.push(format!("{label} · {g:?} · {result}"));
            summaries.extend(coverage.iter().cloned());
            summaries.extend(
                findings
                    .iter()
                    .filter(|f| f.severity == Severity::Warning)
                    .map(describe),
            );
            checks.push(json!({"set":dir,"variant":set.variant,"job":name,"id":p.id,"job_file":file,"check":g,"policy":policy,"coverage":coverage,"status":result,"findings":findings}));
        }
    }
    ensure!(
        failures.is_empty(),
        "Validate Project failed · {}\nRepair before generating · {pending} pending ECO rows\n{}",
        failures.join("\n"),
        summaries.join("\n")
    );
    progress("Generate Data · snapshot sources")?;
    recheck()?;
    let mut files = Tree::new();
    for n in inputs.sources.union(&copies) {
        insert(&mut files, format!("{source}/{n}"), inputs.files[n].clone())?;
    }
    let mut outputs = vec![];
    for (dir, set, p, name, file) in assignments {
        for f in managed(p) {
            progress(&format!(
                "Generate Data · {dir} · {} · {name} · {}",
                file.path, f.name
            ))?;
            let state = select(s, file.id, p, set.variant, f.id)
                .with_context(|| format!("{dir} · {} · {name} · {}", file.path, f.name))?;
            let tmp = tempfile::tempdir()?;
            // Resolve the system temp alias (e.g. macOS /var) before checking
            // internal staging paths. User-selected destinations remain literal.
            let root = tmp.path().canonicalize()?.join("build");
            let m = export::generate_set(&state, stable, &root, None, Some(&inputs.files))
                .with_context(|| format!("{dir} · {} · {name} · {}", file.path, f.name))?;
            ensure!(
                m.job_file_id == file.id && m.job_id == p.id,
                "Unexpected job for {dir} · {}",
                file.path
            );
            for (g, key) in [(G::Erc, "erc"), (G::Drc, "drc")] {
                if f.links.contains(&g) {
                    let expected = checks
                        .iter()
                        .find(|c| {
                            c["set"] == dir && c["id"] == p.id.to_string() && c["check"] == key
                        })
                        .and_then(|c| c["status"].as_str())
                        .context("Missing assigned validation")?;
                    ensure!(
                        matches!(expected, "passed" | "warnings")
                            && m.checks.get(key).is_some_and(|v| v == expected),
                        "{dir} · {} · {name} · missing or inconsistent {key} report",
                        file.path
                    );
                }
            }
            let mut prefix = dir.clone();
            if let Some(c) = &m.container
                && !c.directory.as_os_str().is_empty()
            {
                prefix.push('/');
                prefix.push_str(c.directory.to_str().context("Invalid folder name")?);
            }
            let mut members = vec![];
            for entry in &m.files {
                let n = format!("{prefix}/{}", entry.path);
                let bytes = fs::read(
                    root.join(
                        m.container
                            .as_ref()
                            .map(|c| c.directory.clone())
                            .unwrap_or_default(),
                    )
                    .join(&entry.path),
                )?;
                ensure!(
                    digest(&bytes) == entry.sha256,
                    "Generated file changed · {n}"
                );
                insert(&mut files, n.clone(), bytes)?;
                members.push(n);
            }
            outputs.push(json!({"set":dir,"variant":set.variant,"job":name,"id":p.id,"job_file":file,"container_id":f.id,"container":f.name,"generators":f.links,"members":members,"populations":m.populations}));
        }
    }
    progress("Review Data · verifying files")?;
    recheck()?;
    let unassigned: Vec<_> = jobs
        .iter()
        .filter(|(p, _)| !config.sets.iter().any(|set| set.jobs.contains(&p.id)))
        .map(|(p, j)| json!({"id":p.id,"job":j.name,"job_file_id":j.id}))
        .collect();
    let manifest = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("Invalid manifest name")?;
    let inventory = json!({
        "generator":{"name":"copperfold","version":env!("CARGO_PKG_VERSION"),"format":2},
        "project":s.manifest.name,"id":s.manifest.id,"revision":s.manifest.revision,"manifest":manifest,
        "commit":inputs.git.as_ref().map(|g|&g.0),"branch":inputs.git.as_ref().map(|g|&g.1),
        "recipe":{"sources":config.sources,"sets":config.sets},
        "sources":source,"copies":copies,"sets":config.sets,"groups":groups,
        "warnings":model_warnings(s),"unassigned":unassigned,"outputs":outputs,"checks":checks,
        "validation":if checks.iter().any(|c|c["status"]!="unchecked"){"see individual checks"}else{"unchecked"},
        "pending_eco":pending,"files":entries(&files)
    });
    insert(
        &mut files,
        "release.json".into(),
        serde_json::to_vec_pretty(&inventory)?,
    )?;
    let report = Report {
        destination: dest,
        zip: config.zip,
        bypass,
        stages: vec![
            "Prepare".into(),
            "Validate Project".into(),
            "Generate Data".into(),
            if bypass {
                "Review bypassed"
            } else {
                "Review Data"
            }
            .into(),
        ],
        inventory,
        files: entries(&files),
        digest: seal(&config, &files)?,
        payload_sha256: digest(&serde_json::to_vec(&entries(&files))?),
    };
    Ok(Prepared {
        anchor,
        revision,
        config,
        inputs,
        copies,
        files,
        report,
    })
}
impl Prepared {
    pub fn verify(&self, s: &ProjectState, path: &Path, revision: ProjectRevision) -> Result<()> {
        ensure!(
            revision == self.revision,
            "Revision changed · prepare again"
        );
        self.anchor.verify(&self.report.destination)?;
        ensure!(
            self.inputs == Inputs::read(s, path, &self.copies)?,
            "Sources or Git changed · prepare again"
        );
        ensure!(
            self.report.digest == seal(&self.config, &self.files)?,
            "Staging changed · prepare again"
        );
        Ok(())
    }
    pub fn report(&self) -> &Report {
        &self.report
    }
    pub fn view(&self, name: &str) -> Result<String> {
        let data = self.files.get(name).context("Select a reviewed file")?;
        let part = &data[..data.len().min(32768)];
        let mut text = match std::str::from_utf8(part) {
            Ok(t) if !t.contains('\0') => t.to_owned(),
            _ => part.chunks(16).map(|row| format!("{row:02x?}\n")).collect(),
        };
        if part.len() < data.len() {
            text.push_str("\n… preview truncated")
        }
        Ok(text)
    }
    pub fn publish(
        mut self,
        s: &ProjectState,
        path: &Path,
        revision: ProjectRevision,
    ) -> Result<Report> {
        self.verify(s, path, revision)?;
        let dest = &self.report.destination;
        let parent = dest.parent().context("Missing destination parent")?;
        self.anchor.create_parents(dest)?;
        paths::available_release(dest)?;
        let temp = tempfile::tempdir_in(parent)?;
        let item = temp.path().join("payload");
        let mut archive = None;
        if self.report.zip {
            self.report.stages.push("Pack Data".into());
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)
                .last_modified_time(zip::DateTime::default())
                .unix_permissions(0o644);
            for (n, b) in &self.files {
                writer.start_file(n, opts.large_file(b.len() >= u32::MAX as usize))?;
                writer.write_all(b)?;
            }
            let bytes = writer.finish()?.into_inner();
            archive = Some(digest(&bytes));
            let mut file = fs::File::create_new(&item)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
        } else {
            fs::create_dir(&item)?;
            for (n, b) in &self.files {
                let file = item.join(n);
                fs::create_dir_all(file.parent().unwrap())?;
                let mut f = fs::File::create_new(file)?;
                f.write_all(b)?;
                f.sync_all()?;
            }
        }
        self.verify(s, path, revision)?;
        if let Some(hash) = archive {
            ensure!(
                digest(&paths::read(temp.path(), "payload", false)?) == hash,
                "Archive changed during publication"
            );
        } else {
            paths::verify_tree(&item, &self.files)?;
        }
        self.anchor.verify(dest)?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use rustix::fs::{RenameFlags, renameat_with};
            let from = fs::File::open(temp.path())?;
            renameat_with(
                from,
                "payload",
                self.anchor.handle.as_file(),
                dest.file_name().unwrap(),
                RenameFlags::NOREPLACE,
            )?;
        }
        #[cfg(windows)]
        {
            // Windows rename cannot replace a directory, but can replace files.
            if self.report.zip {
                fs::hard_link(&item, dest)?;
            } else {
                fs::rename(&item, dest)?;
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        anyhow::bail!("Atomic release is unavailable on this platform");
        self.report.stages.push("Published locally".into());
        Ok(self.report)
    }
}

#[cfg(test)]
mod tests;

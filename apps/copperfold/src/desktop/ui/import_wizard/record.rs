//! The manifest binds the portable text history to one import. It is
//! deliberately separate from current diagnostics, revision and undo.
use super::*;
use eda_engine::kicad_project::portable_notice as portable;
use eda_model::{Id, Manifest};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read};

pub(in crate::desktop::ui) const SECTION: &str = "extension.kicad_import";
const LIMIT: usize = 16 << 20;
const MAX_ROWS: usize = 100_000;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Options {
    pub errors: bool,
    pub warnings: bool,
    pub events: bool,
    pub name: String,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            errors: true,
            warnings: true,
            events: false,
            name: LOG.into(),
        }
    }
}

pub(super) fn check_name(name: &str, m: &Manifest) -> Result<()> {
    ensure!(
        name.len() <= 512
            && name.to_ascii_lowercase().ends_with(".txt")
            && name.split('/').all(|p| !p.starts_with('.')
                && !matches!(
                    p.to_ascii_lowercase().as_str(),
                    "outputs" | "releases" | "release.json" | "output_manifest.json"
                )),
        "Choose a project-relative .txt report outside generated folders."
    );
    let mut paths = vec![name.to_owned(), crate::imported_manifest_filename(&m.name)?];
    paths.extend(m.documents.iter().map(|d| d.path.clone()));
    eda_engine::release::check_names(&paths)
}

#[derive(Clone)]
pub(in crate::desktop::ui) struct Row {
    pub class: String,
    pub document: String,
    pub target: Option<Id>,
    pub text: String,
}
impl Row {
    fn new(class: &str, doc: &str, text: &str) -> Self {
        Self {
            class: class.into(),
            document: portable(doc),
            target: None,
            text: if matches!(class, "Terminal" | "Group" | "Site") {
                text.replace(['\r', '\n', '\t'], " ")
            } else {
                portable(text)
            },
        }
    }
    pub fn summary(&self) -> &str {
        self.text
            .strip_prefix(&self.document)
            .and_then(|v| v.strip_prefix(" · "))
            .unwrap_or(&self.text)
    }
    pub fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}",
            self.class,
            self.document,
            self.target.map_or_else(|| "-".into(), |id| id.to_string()),
            self.text
        )
    }
}

fn severity(r: &Conversion, note: &str) -> &'static str {
    match r
        .validation_rows
        .get(note)
        .and_then(|&i| r.validation.get(i))
        .map(|f| f.severity)
    {
        Some(eda_model::Severity::Fatal) => "Fatal",
        Some(eda_model::Severity::Error) => "Error",
        _ => "Warning",
    }
}

pub(super) fn classified(r: &Conversion, note: &str) -> String {
    let class = severity(r, note);
    format!("{class} · {note}")
}

fn counts(r: &Conversion) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::from([("Project".into(), 0)]);
    for p in r.inputs.keys() {
        map.insert(p.display().to_string(), 0);
    }
    for note in &r.notices {
        if let Some(files) = r.notice_sources.get(note).filter(|f| !f.is_empty()) {
            for p in files {
                *map.entry(p.display().to_string()).or_default() += 1;
            }
        } else {
            *map.get_mut("Project").unwrap() += 1;
        }
    }
    map
}

pub(super) fn rows(
    s: &ProjectState,
    r: &Conversion,
    options: &Options,
    repair: Option<&str>,
) -> Vec<Row> {
    let mut rows = vec![];
    for note in &r.notices {
        let source = r
            .notice_sources
            .get(note)
            .map(|f| {
                f.iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "Project".into());
        let mut row = Row::new(severity(r, note), &source, &format!("{source} · {note}"));
        if let Some(&i) = r.validation_rows.get(note) {
            if let [id] = r.validation[i].object_ids.as_slice() {
                row.target = Some(*id);
            }
        } else if let Some((reference, _)) = note.split_once(" · ") {
            let mut owners = s
                .pcb
                .components
                .iter()
                .filter(|c| c.designator == reference);
            if let Some(c) = owners.next()
                && owners.next().is_none()
            {
                row.target = Some(c.id);
            }
        }
        rows.push(row);
    }
    let mut details = |class: &str, doc: &str, text: &str| {
        rows.extend(
            text.lines()
                .filter(|t| !t.is_empty())
                .map(|t| Row::new(class, doc, t)),
        )
    };
    details("Info", "Project", &summary(r, repair));
    details("Info", "Project", &context_lines(r).join("\n"));
    for (file, n) in counts(r) {
        details(
            "Info",
            &file,
            &format!("{file} · 0 conversion errors · {n} source notices"),
        );
    }
    for t in &r.membership.terminals {
        details("Terminal", "Schematic", t);
    }
    for t in &r.membership.sites {
        details("Site", "PCB", t);
    }
    for group in &r.nets {
        details(
            "Group",
            "Schematic",
            &group
                .iter()
                .map(|(r, n)| format!("{r}.{n}"))
                .collect::<Vec<_>>()
                .join(" + "),
        );
    }
    rows.extend(optional_rows(r, options));
    for c in &s.pcb.components {
        let mut row = Row::new(
            "Placement",
            "PCB",
            &format!(
                "{} · {} side · {}° · ({}, {}) native units",
                c.designator,
                if c.bottom { "Bottom" } else { "Top" },
                c.rotation,
                c.position.x,
                c.position.y
            ),
        );
        row.target = Some(c.id);
        rows.push(row);
    }
    rows
}

pub(super) fn attach(
    s: &mut ProjectState,
    r: &Conversion,
    options: &Options,
    repair: Option<&str>,
) -> Result<Vec<u8>> {
    check_name(&options.name, &s.manifest)?;
    let rows = rows(s, r, options, repair);
    let mut text = format!(
        "KiCad import · {}\nImport history 1 · {}\n",
        crate::imported_manifest_filename(&s.manifest.name)?,
        s.manifest.id
    );
    ensure!(
        rows.len() <= MAX_ROWS,
        "Too many import records. Reduce optional detail and retry."
    );
    for row in rows {
        text.push_str(&row.line());
        text.push('\n');
        ensure!(
            text.len() <= LIMIT,
            "Import report exceeds 16 MiB. Reduce optional detail and retry."
        );
    }
    let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
    s.manifest.extensions.insert(
        SECTION.into(),
        BTreeMap::from([
            ("name".into(), serde_json::to_string(&options.name)?),
            ("sha256".into(), serde_json::to_string(&digest)?),
        ]),
    );
    Ok(text.into_bytes())
}

pub(in crate::desktop::ui) fn read(manifest: &Path, m: &Manifest) -> Result<Vec<Row>> {
    let meta = m.extensions.get(SECTION);
    let name = match meta {
        Some(v) => {
            serde_json::from_str::<String>(v.get("name").context("Missing import record name")?)?
        }
        None => LOG.into(),
    };
    let name = name.as_str();
    check_name(name, m)?;
    let root = manifest
        .parent()
        .context("Missing project directory")?
        .canonicalize()?;
    let mut path = root;
    for segment in name.split('/') {
        path.push(segment);
        ensure!(
            !path
                .symlink_metadata()
                .context("Missing import record. Restore the original file.")?
                .is_symlink(),
            "Report link refused"
        );
    }
    let metadata = path.symlink_metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() <= LIMIT as u64 && path.canonicalize()? == path,
        "Unsafe or excessive import report"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(metadata.nlink() == 1, "Linked report refused");
    }
    let mut text = String::new();
    fs::File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_string(&mut text)?;
    ensure!(text.len() <= LIMIT, "Import record too large");
    let mut lines = text.lines();
    ensure!(
        lines.next()
            == Some(&format!(
                "KiCad import · {}",
                crate::imported_manifest_filename(&m.name)?
            )),
        "Foreign import report"
    );
    let Some(meta) = meta else {
        ensure!(
            !text.contains("\nImport history ") && text.lines().count() <= MAX_ROWS,
            "Unbound or excessive report"
        );
        let mut rows = vec![Row::new(
            "Warning",
            "Project",
            "Legacy text · origin and completeness unverified",
        )];
        rows.extend(lines.map(|s| Row::new("Legacy", "Project", s)));
        return Ok(rows);
    };
    ensure!(
        meta.get("sha256")
            == Some(&serde_json::to_string(&format!(
                "{:x}",
                Sha256::digest(text.as_bytes())
            ))?)
            && lines.next() == Some(&format!("Import history 1 · {}", m.id)),
        "Changed, stale or foreign history. Restore the original import report."
    );
    let mut rows = vec![];
    for line in lines {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [class, doc, id, text] = fields.as_slice() else {
            anyhow::bail!("Damaged import row")
        };
        ensure!(
            rows.len() < MAX_ROWS
                && matches!(
                    *class,
                    "Warning"
                        | "Info"
                        | "Event"
                        | "Detail"
                        | "Terminal"
                        | "Site"
                        | "Group"
                        | "Placement"
                        | "Error"
                        | "Fatal"
                ),
            "Invalid or excessive import history"
        );
        rows.push(Row {
            class: class.to_string(),
            document: doc.to_string(),
            target: if *id == "-" { None } else { Some(id.parse()?) },
            text: text.to_string(),
        });
    }
    ensure!(
        !rows.is_empty(),
        "Empty history. Restore the original report."
    );
    Ok(rows)
}

fn optional_rows(r: &Conversion, options: &Options) -> Vec<Row> {
    let mut rows = vec![];
    if options.events {
        for file in r.inputs.keys() {
            rows.push(Row::new(
                "Event",
                &file.display().to_string(),
                &format!("Read and analyzed {}", file.display()),
            ));
        }
    }
    if options.warnings {
        for (file, n) in counts(r).into_iter().filter(|(_, n)| *n > 0) {
            let affected = r.membership.outstanding.len();
            let examples = r
                .notices
                .iter()
                .filter(|k| {
                    r.notice_sources
                        .get(*k)
                        .filter(|v| !v.is_empty())
                        .map_or(file == "Project", |files| {
                            files.iter().any(|p| p.to_string_lossy() == file)
                        })
                })
                .filter_map(|k| k.split_once(" · ").map(|(prefix, _)| prefix))
                .filter(|name| name.len() <= 50 && !name.contains(['/', '\\']))
                .take(4)
                .collect::<Vec<_>>()
                .join(", ");
            let review = if examples.is_empty() {
                "Review the source notices before using these results.".to_owned()
            } else {
                format!("Review {examples}.")
            };
            rows.push(Row::new("Detail",&file,&format!("Warning context · {n} source notices. {review} {affected} unmapped terminals in design.")));
        }
    }
    for f in &r.validation {
        let class = format!("{:?}", f.severity);
        let enabled = if f.severity == eda_model::Severity::Warning {
            options.warnings
        } else {
            options.errors
        };
        if enabled {
            let mut row = Row::new(
                &class,
                "PCB",
                &format!(
                    "Validation detail · {} · {} · measured {:?} · required {:?} (native units). Recheck in DRC.",
                    f.rule_id, f.explanation, f.measured, f.required
                ),
            );
            if let [id] = f.object_ids.as_slice() {
                row.target = Some(*id);
            }
            rows.push(row);
        }
    }
    rows
}

pub(super) fn optional(ui: &mut egui::Ui, r: &Conversion, options: &Options) {
    for (file, n) in counts(r) {
        ui.label(format!("{file} · 0 conversion errors · {n} source notices"));
    }
    let details = optional_rows(r, options);
    if !details.is_empty() {
        egui::CollapsingHeader::new(format!("Optional detail ({})", details.len()))
            .default_open(details.len() <= 20)
            .show(ui, |ui| {
                for row in details {
                    ui.label(format!("{} · {} · {}", row.class, row.document, row.text));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn preview() -> Preview {
        Preview::analyze(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/kicad_rules/Dual.kicad_pro"),
            false,
        )
        .unwrap()
    }
    #[test]
    fn paths_reject_nonportable_and_generated_names_before_staging() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let p = preview();
        let folder = tmp.path().join("out");
        for name in [
            "../report.txt",
            "/path.txt",
            "C:\\out.txt",
            "a/../f.txt",
            "a/./b.txt",
            "a//b.txt",
            "CON.txt",
            "LPT1.txt",
            ".eda/report.txt",
            "PCB1.CFPCB/report.txt",
            "OutPuts/test.txt",
            "Dual.Cfproj/report.txt",
            "a.txt ",
        ] {
            let options = Options {
                name: name.into(),
                ..Default::default()
            };
            assert!(p.save_with(&folder, false, &options).is_err(), "{name}");
            assert_eq!(fs::read_dir(tmp.path())?.count(), 0);
        }
        Ok(())
    }
    #[test]
    fn selective_details_survive_relocation_and_record_damage_is_explicit() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut p = preview();
        p.report.validation.push(eda_model::Finding {
            rule_id: "DRC_CLEARANCE".into(),
            severity: eda_model::Severity::Error,
            document_id: p.state.manifest.id,
            object_ids: vec![],
            position: None,
            measured: Some(1),
            required: Some(3),
            explanation: "Clearance below required".into(),
            width_owner: None,
            dimensions_pm: None,
            foil: None,
            probe_rule: None,
            targets: vec![],
        });
        let dir = tmp.path().join("destination");
        let mut prior = None;
        for mask in 0..8 {
            let options = Options {
                errors: mask & 1 != 0,
                warnings: mask & 2 != 0,
                events: mask & 4 != 0,
                name: "Import review/first pass.txt".into(),
            };
            let staged = p.save_with(&dir, false, &options)?;
            let record = dir.join(&options.name);
            let text = fs::read_to_string(&record)?;
            assert_eq!(text.contains("Warning context"), options.warnings);
            assert_eq!(text.contains("Read and analyzed"), options.events);
            assert!(text.contains("Review custom rule Unsupported pair"));
            assert!(text.contains("0 conversion errors"));
            assert!(!text.contains(tmp.path().to_str().unwrap()));
            let moved = tmp.path().join(format!("Moved {mask}"));
            let manifest = moved.join(staged.path.file_name().unwrap());
            // Finish releases the identity handle. Windows prevents relocating
            // the directory while its manifest is still open.
            drop(staged);
            fs::rename(&dir, &moved)?;
            let project = eda_format::project_io::load_project(&manifest)?;
            let rows = read(&manifest, &project.manifest)?;
            assert!(
                rows.iter()
                    .any(|r| r.class == "Placement" && r.target.is_some())
            );
            let errors = rows
                .iter()
                .filter(|r| r.class == "Error" && r.text.starts_with("Validation detail"))
                .count();
            assert_eq!(
                errors,
                if options.errors {
                    p.report
                        .validation
                        .iter()
                        .filter(|f| f.severity == eda_model::Severity::Error)
                        .count()
                } else {
                    0
                }
            );
            if let Some(previous) = prior {
                fs::write(moved.join(&options.name), previous)?;
                assert!(read(&manifest, &project.manifest).is_err());
            }
            prior = Some(text);
            fs::remove_file(moved.join(&options.name))?;
            assert!(read(&manifest, &project.manifest).is_err());
            eda_format::project_io::load_project(&manifest)?;
        }
        Ok(())
    }
    #[test]
    fn general_options_survive_back_and_do_not_start_a_worker() {
        let mut w = ImportWizard {
            page: Page::Libraries,
            source: "Pair.kicad_pro".into(),
            ..Default::default()
        };
        w.next();
        assert_eq!(w.page, Page::General);
        assert!(w.pending.is_none() && w.options.errors && w.options.warnings && !w.options.events);
        w.options.errors = false;
        w.options.events = true;
        w.back();
        w.next();
        assert!(!w.options.errors && w.options.events);
    }

    #[test]
    fn external_paths_and_repeated_sources_in_portable_log() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
        for entry in fs::read_dir(src)? {
            let file = entry?;
            fs::copy(file.path(), dir.path().join(file.file_name()))?;
        }
        let path = dir.path().join("Dual.kicad_pro");
        let mut settings: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
        let key = "clearance|123|456|304fc99a-e966-424a-aa18-8f4ed2a59e08|7b74e9a6-cd80-4f45-8212-5d2e13bf04d1";
        settings["board"]["design_settings"]["drc_exclusions"] = serde_json::json!([
            [key, "/home/fictional/Customer Files/Bracket.step"],
            [key, "/docs/My Project.step"],
            [key, "/home/fictional/Customer's files/private/Bracket.step"],
            [
                key,
                "Quote \"C:\\My Files\\a.step\" and confidential suffix"
            ],
            [key, ""],
            [
                key,
                "See (C:\\Draft Files\\Private.svg) and file:///tmp/Other.part"
            ],
            [key, "Ordinary note on clearance, recheck before assembly"]
        ]);
        fs::write(&path, serde_json::to_vec(&settings)?)?;
        let sheet = path.with_file_name("Channel.kicad_sch");
        fs::write(
            &sheet,
            fs::read_to_string(&sheet)?.replace("Anode", "unmapped terminal"),
        )?;
        let p = Preview::analyze(&path, false)?;
        assert_eq!(
            p.report.evidence()?["outstanding_terminals"],
            serde_json::json!([])
        );
        let out = dir.path().join("Output");
        let staged = p.save(&out, false)?;
        let text = fs::read_to_string(out.join(LOG))?;
        let cli = p.report.evidence()?.to_string();
        assert_eq!(text.matches(key).count(), 7);
        assert_eq!(text.matches("[external path]").count(), 5);
        assert!(text.contains(&format!(r#"["{key}",""]"#)));
        assert!(text.contains("Ordinary note on clearance, recheck before assembly"));
        for forbidden in [
            "fictional",
            "Project.step",
            "Customer's",
            "files/private",
            "confidential suffix",
            "Bracket.step",
            "Customer Files",
            "Draft Files",
            "Other.part",
            "Private.svg",
            "Review .",
            "1 unmapped terminals",
        ] {
            assert!(
                !text.contains(forbidden) && !cli.contains(forbidden),
                "{forbidden}"
            );
        }
        assert_eq!(
            Row::new("Site", "PCB", "D2.A · /USB_C.D_P").text,
            "D2.A · /USB_C.D_P"
        );
        let state = eda_format::project_io::load_project(&staged.path)?;
        let rows = read(&staged.path, &state.manifest)?;
        for reference in ["D1", "D2"] {
            let row = rows
                .iter()
                .find(|r| {
                    r.summary()
                        .starts_with(&format!("{reference} · Schematic hint"))
                })
                .unwrap();
            assert_eq!(row.document, "Channel.kicad_sch");
        }
        assert!(
            rows.iter()
                .any(|r| r.text.contains("0 source fill comparisons")
                    && r.text.contains("2 comparisons unavailable"))
        );
        Ok(())
    }

    #[test]
    fn logging_off_keeps_each_native_diagnostic() -> Result<()> {
        let p = Preview::analyze(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/kicad_rules/Dual.kicad_pcb"),
            false,
        )?;
        let opts = Options {
            warnings: false,
            errors: false,
            events: false,
            ..Default::default()
        };
        let entries = rows(&p.state, &p.report, &opts, None);
        let widths = entries
            .iter()
            .filter(|r| r.summary().starts_with("DRC_TRACK_WIDTH ·"))
            .collect::<Vec<_>>();
        assert_eq!(widths.len(), 3);
        assert!(
            widths.iter().all(|r| r.class == "Error"
                && r.text.contains("native units")
                && r.target.is_some())
        );
        assert_eq!(
            widths
                .iter()
                .map(|r| r.target)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            3
        );
        assert!(
            entries
                .iter()
                .all(|r| !r.text.starts_with("Validation detail"))
        );
        Ok(())
    }
}

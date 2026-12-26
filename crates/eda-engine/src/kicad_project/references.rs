//! Resolve only explicitly referenced documents while analyzing a selected
//! design. A retained source link is never itself a simulation candidate.
use super::*;
use crate::simulation::spice;
use eda_model::{
    Symbol,
    schematic::{ImportOrigin, SourceLink},
};
use sha2::{Digest, Sha256};
use std::io::Read;
mod embedded;

type Fields = BTreeMap<String, String>;
const FILES: [&str; 3] = ["Sim.Library", "Spice_Lib_File", "Sim_Library"];
const NAMES: [&str; 3] = ["Sim.Name", "Spice_Model", "Sim_Name"];
const EMBED: &str = "kicad-embed://";
const RECOVERY: &str = "Correct the project-relative or embedded reference and rescan.";

pub(crate) fn relevant(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    k == "datasheet"
        || k.starts_with("sim.")
        || k.starts_with("sim_")
        || k.starts_with("spice")
        || k.starts_with("ibis")
}
fn set(value: &str) -> bool {
    !matches!(value.trim(), "" | "~")
}

/// Each level overrides aliases as a group, even when it explicitly clears
/// the inherited value. Keep competing declarations at the same level.
pub(crate) fn overlay(fields: &mut Fields, layer: Fields) {
    for aliases in [FILES, NAMES] {
        if aliases.iter().any(|k| layer.contains_key(*k)) {
            for key in aliases {
                fields.remove(key);
            }
        }
    }
    fields.extend(layer);
}

pub(crate) struct Scope<'a> {
    pub root: &'a Path,
    pub embedded: Vec<&'a Node>,
    pub reference: &'a str,
    pub exclude: bool,
    pub placements: Option<(&'a PlacedSymbol, &'a BTreeMap<String, PlacedSymbol>)>,
}

impl Source {
    pub(super) fn scope<'a>(&'a self, part: &'a PlacedSymbol, def: &'a Node) -> Scope<'a> {
        let mut embedded = vec![def, &self.sheets[&part.sheet_file]];
        let root = &self.report.sheets[0].file;
        if *root != part.sheet_file {
            embedded.push(&self.sheets[root]);
        }
        Scope {
            root: &self.root,
            embedded,
            reference: &part.reference,
            exclude: def.scalar("exclude_from_sim").ok() == Some("yes"),
            placements: Some((part, &self.report.symbols)),
        }
    }
}

impl Scope<'_> {
    // Resolve relative includes without canonicalizing a path through an
    // untrusted link. Check every intermediate component BEFORE consuming
    // a subsequent "..", and use the normalized name for cycle detection.
    fn dependency_path(&self, from: &str, target: &str) -> Result<String> {
        let target = target.replace('\\', "/");
        ensure!(
            target.len() <= 4096 && !target.is_empty() && !target.contains(char::is_control),
            "Invalid dependency name"
        );
        if target.starts_with(EMBED) {
            return Ok(target);
        }
        ensure!(
            !target.starts_with('/') && !target.contains(':'),
            "Expected a relative dependency"
        );
        if from.starts_with(EMBED) {
            ensure!(
                !target.contains(['/', '$']),
                "Dependency outside embedded scope"
            );
            return Ok(format!("{EMBED}{target}"));
        }
        let (mut path, relative) = if let Some(local) = target.strip_prefix("${KIPRJMOD}/") {
            (PathBuf::new(), local)
        } else {
            (
                Path::new(from).parent().unwrap_or(Path::new("")).to_owned(),
                target.as_str(),
            )
        };
        ensure!(
            !relative.contains('$') && !relative.starts_with('/'),
            "Unsupported dependency variable"
        );
        let mut items = relative.split('/').peekable();
        while let Some(item) = items.next() {
            match item {
                "." | "" => continue,
                ".." => ensure!(
                    path.pop(),
                    "Dependency outside selected folder · unsafe traversal"
                ),
                _ => {
                    path.push(item);
                    if items.peek().is_some() {
                        let info = self
                            .root
                            .join(&path)
                            .symlink_metadata()
                            .context("Missing dependency folder")?;
                        ensure!(
                            info.is_dir() && !info.is_symlink(),
                            "Unsafe dependency folder or link"
                        );
                    }
                }
            }
        }
        Ok(path
            .to_str()
            .context("Invalid dependency path")?
            .replace('\\', "/"))
    }

    fn read(&self, locator: &str, pdf: bool) -> Result<(String, Vec<u8>)> {
        if web(locator) {
            bail!("Web reference only · no download");
        }
        let limit = if pdf { 16 << 20 } else { spice::LIMIT };
        ensure!(
            locator.len() <= 4096 && !locator.contains(char::is_control),
            "Invalid locator"
        );
        let normalized = locator.replace('\\', "/");
        let embedded = normalized.strip_prefix(EMBED);
        let file = embedded
            .or_else(|| normalized.strip_prefix("${KIPRJMOD}/"))
            .unwrap_or(&normalized);
        let path = Path::new(file);
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        ensure!(
            if pdf {
                ext == "pdf"
            } else {
                spice::EXTENSIONS.contains(&ext.as_str())
                    || matches!(ext.as_str(), "ibs" | "ibis" | "inc")
            },
            "Unsupported file format"
        );
        ensure!(
            !file.starts_with("//") && !file.contains('$') && !file.split('/').any(|s| s == ".."),
            "Unresolved variable or unsafe traversal"
        );
        let (name, bytes) = if embedded.is_some() {
            (
                locator.to_owned(),
                embedded::read(&self.embedded, file, pdf, limit)?,
            )
        } else {
            let target = self.root.join(path);
            let name = target
                .strip_prefix(self.root)
                .context("Outside the selected folder")?
                .to_str()
                .context("Invalid source path")?
                .replace('\\', "/");
            ensure!(!name.contains(':'), "Unsafe path");
            legacy::inside(self.root, &target)
                .map_err(|_| anyhow::anyhow!("Unsafe source path or link"))?;
            if !target.exists() {
                super::batch::missing(&target);
            }
            ensure!(target.is_file(), "Missing local file");
            let target = target.canonicalize()?;
            ensure!(target.starts_with(self.root), "Outside the selected folder");
            let mut bytes = vec![];
            fs::File::open(&target)?
                .take(limit as u64 + 1)
                .read_to_end(&mut bytes)?;
            super::batch::observe(&target, &bytes);
            (name, bytes)
        };
        ensure!(
            !bytes.is_empty() && bytes.len() <= limit,
            "Empty file or exceeds {limit} bytes"
        );
        if pdf {
            ensure!(bytes.starts_with(b"%PDF-"), "Invalid PDF signature");
        }
        Ok((name, bytes))
    }

    pub(crate) fn attach(
        &self,
        units: &mut [Symbol],
        mut fields: Fields,
        review: &mut spice::SourceReview,
    ) -> Result<Vec<String>> {
        let mut notes = vec![];
        let pins: BTreeSet<_> = units
            .iter()
            .filter(|s| s.unit.is_none_or(|u| u.style == 1))
            .flat_map(|s| s.pins.iter().map(|p| p.number.clone()))
            .collect();

        let mut cleared = vec![];
        fields.retain(|k, v| {
            if !set(v) {
                cleared.push(k.clone());
                return false;
            }
            true
        });
        let reference = self.reference;
        // Repeated placement must use the effective reference fields, even
        // when all inherited defaults were deliberately cleared.
        for unit in units.iter_mut() {
            for field in unit.display.fields.iter_mut().filter(|f| relevant(&f.key)) {
                field.value = fields.get(&field.key).cloned().unwrap_or_default();
            }
        }
        // The library family represents one physical device. A simulation
        // mask belongs to a numbered unit, across all its body styles.
        let mut masks = BTreeMap::new();
        if let Some((current, placements)) = self.placements {
            if units.len() == 1 {
                masks.insert(current.unit, current.exclude_from_sim);
            } else {
                for part in placements.values().filter(|p| p.reference == reference) {
                    ensure!(
                        masks
                            .insert(part.unit, part.exclude_from_sim)
                            .is_none_or(|old| old == part.exclude_from_sim),
                        "{reference} unit {} · conflicting simulation exclusion",
                        part.unit
                    );
                }
            }
        }
        let excluded = |unit: &Symbol| {
            masks
                .get(&unit.unit.map_or(1, |u| u32::from(u.number)))
                .copied()
                .unwrap_or(self.exclude)
        };
        let any_excluded = units.iter().any(excluded);
        let (first, other) = units.split_first_mut().context("No symbol units")?;
        let first_excluded = excluded(first);
        if !fields.keys().any(|k| relevant(k)) && !any_excluded && first.import.is_none() {
            return Ok(notes);
        }
        let origin = first.import.get_or_insert_with(|| ImportOrigin {
            provider: "kicad-symbol".into(),
            device_key: first.name.clone(),
            revision: first.id.to_string(),
            prefix: property(self.embedded[0], "Reference")
                .unwrap_or("U")
                .into(),
            footprint_id: Id::nil(),
            parameters: Default::default(),
            references: Default::default(),
            datasheet_pdf: vec![],
            bodies: vec![],
            spice_models: vec![],
            step_model: None,
            alternate_footprint_ids: vec![],
            source_notice: None,
        });
        origin.references.exclude_from_sim = first_excluded;
        let links = &mut origin.references.links;
        if let Some(value) = fields.get("Datasheet") {
            let status = if web(value) {
                origin.source_notice = Some(format!("Datasheet: {value}"));
                "Web address only · Copy URL to use externally".into()
            } else {
                match self.read(value, true) {
                    Ok((_, bytes)) => {
                        let size = bytes.len();
                        origin.datasheet_pdf = bytes;
                        format!("Project PDF · {size} bytes · Save copy…")
                    }
                    Err(e) => {
                        notes.push(format!(
                            "{reference}: local datasheet unavailable or unsupported: {value}"
                        ));
                        format!("Unavailable · {e:#}. {RECOVERY}")
                    }
                }
            };
            links.push(SourceLink {
                name: "Datasheet".into(),
                locator: value.clone(),
                status,
                source: vec![],
            });
        }
        let files: BTreeSet<_> = FILES.iter().filter_map(|k| fields.get(*k)).collect();
        let names: BTreeSet<_> = NAMES.iter().filter_map(|k| fields.get(*k)).collect();
        let sim: Vec<_> = fields
            .iter()
            .filter(|(k, _)| relevant(k) && *k != "Datasheet")
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let unsupported: Vec<_> = fields
            .keys()
            .filter(|k| {
                relevant(k)
                    && !matches!(
                        k.as_str(),
                        "Datasheet"
                            | "Sim_Name"
                            | "Sim_Library"
                            | "Sim.Name"
                            | "Spice_Model"
                            | "Sim.Pins"
                            | "Spice_Lib_File"
                            | "Sim.Library"
                    )
            })
            .collect();
        if files.is_empty() && !sim.is_empty() {
            links.push(SourceLink {
                name: "Simulation".into(),
                locator: sim.join(" · "),
                status: format!("Unbound · No external library for these settings. {RECOVERY}"),
                source: vec![],
            });
        }
        let mut tree = Sources::default();
        for locator in &files {
            let index = links.len();
            let name = if files.len() > 1 {
                fields
                    .iter()
                    .find(|(k, v)| FILES.contains(&k.as_str()) && *v == *locator)
                    .unwrap()
                    .0
                    .as_str()
            } else {
                "Simulation"
            };
            let result = tree.collect(self, name, locator, links);
            let bind = || -> Result<spice::SpiceAsset> {
                let preview = result?;
                ensure!(
                    files.len() == 1 && names.len() <= 1,
                    "Conflicting simulation fields"
                );
                ensure!(
                    unsupported.is_empty(),
                    "Unsupported simulation settings {unsupported:?}"
                );
                ensure!(
                    !any_excluded,
                    "Excluded from simulation on one or more units"
                );
                ensure!(
                    !names.is_empty() || !cleared.iter().any(|k| NAMES.contains(&k.as_str())),
                    "Explicitly cleared model name"
                );
                ensure!(
                    !preview.source.to_ascii_lowercase().ends_with(".ibs")
                        && !preview.source.to_ascii_lowercase().ends_with(".ibis"),
                    "IBIS execution unsupported"
                );
                ensure!(
                    links.len() == index + 1,
                    "External dependencies require review"
                );
                let mapping = fields.get("Sim.Pins").map(String::as_str);
                let mut models = kicad::associated_models(
                    review.collect(preview)?,
                    names.first().map(|s| s.as_str()),
                    mapping,
                )?;
                ensure!(
                    models.len() == 1,
                    "Missing model name · choose one definition"
                );
                let model = models.remove(0);
                let n = spice::definition(&model)?.terminals.len();
                ensure!(
                    n == pins.len()
                        && (mapping.is_none()
                            || model.pin_hints.len() == n
                                && model.pin_hints.values().all(|p| pins.contains(p))),
                    "Check Sim.Pins · missing or incorrect terminal mapping"
                );
                Ok(model)
            };
            match bind() {
                Ok(model) => {
                    links[index].status = format!(
                        "Imported source · {}{} · review definition and pin mapping before simulation",
                        model.definition,
                        if names.is_empty() {
                            " (no name specified · sole candidate)"
                        } else {
                            ""
                        }
                    );
                    origin.spice_models = vec![model];
                }
                Err(e) => {
                    if !links[index].source.is_empty() {
                        links[index].status = format!(
                            "Source retained · Unbound · {e:#}. Review manually or correct and rescan."
                        );
                    }
                }
            }
        }
        if !sim.is_empty() {
            notes.push(format!(
                "{reference} · Simulation fields · {}",
                sim.join(" · ")
            ));
        }
        for link in links.iter() {
            notes.push(format!(
                "{reference} · {} · {} · {}",
                link.name, link.locator, link.status
            ));
        }
        origin.parameters = fields;
        // Include the source content in tracking even when a replacement
        // preserves the filename, definition and terminal names.
        if !links.is_empty() {
            let mut revision = Sha256::new();
            revision.update(origin.revision.as_bytes());
            revision.update(serde_json::to_vec(&origin.parameters)?);
            for link in links.iter() {
                revision.update(Sha256::digest(&link.source));
            }
            revision.update(Sha256::digest(&origin.datasheet_pdf));
            revision.update([u8::from(first_excluded)]);
            for unit in other.iter() {
                revision.update([u8::from(excluded(unit))]);
            }
            origin.revision = format!("{:x}", revision.finalize());
        }
        let copies = other.len() + 1;
        let (pdf, source) = sizes(origin);
        budget(pdf * copies, source * copies)?;
        for unit in other {
            let mask = excluded(unit);
            let o = unit.import.get_or_insert_with(|| origin.clone());
            o.revision.clone_from(&origin.revision);
            o.references.clone_from(&origin.references);
            o.references.exclude_from_sim = mask;
            o.parameters.clone_from(&origin.parameters);
            o.source_notice.clone_from(&origin.source_notice);
            o.datasheet_pdf.clone_from(&origin.datasheet_pdf);
            o.spice_models.clear();
        }
        Ok(notes)
    }
}

fn sizes(origin: &ImportOrigin) -> (usize, usize) {
    (
        origin.datasheet_pdf.len(),
        origin.references.links.iter().map(|l| l.source.len()).sum(),
    )
}
fn budget(pdf: usize, source: usize) -> Result<()> {
    ensure!(
        pdf <= 128 << 20 && source <= 8 << 20,
        "Component references exceed 128 MiB of PDFs or 8 MiB of simulation sources. Reduce the selection and retry."
    );
    Ok(())
}
pub(crate) fn check_collection(symbols: &[Symbol]) -> Result<()> {
    let mut pdf = 0;
    let mut source = 0;
    for origin in symbols.iter().filter_map(|s| s.import.as_ref()) {
        let (p, s) = sizes(origin);
        pdf += p;
        source += s;
        budget(pdf, source)?;
    }
    Ok(())
}

fn web(s: &str) -> bool {
    s.split_once("://").is_some_and(|(proto, host)| {
        !host.is_empty()
            && (proto.eq_ignore_ascii_case("https") || proto.eq_ignore_ascii_case("http"))
    })
}

#[derive(Default)]
struct Sources {
    visiting: BTreeSet<String>,
    seen: BTreeSet<String>,
    bytes: usize,
}

impl Sources {
    fn collect(
        &mut self,
        scope: &Scope<'_>,
        name: &str,
        locator: &str,
        links: &mut Vec<SourceLink>,
    ) -> Result<spice::Preview> {
        let i = links.len();
        links.push(SourceLink {
            name: name.into(),
            locator: locator.into(),
            status: String::new(),
            source: vec![],
        });
        let read = || -> Result<_> {
            ensure!(
                i < 64 && self.visiting.len() < 16,
                "Source dependency limit exceeded"
            );
            let (file, bytes) = scope.read(locator, false)?;
            ensure!(!self.visiting.contains(&file), "Dependency cycle");
            let preview = spice::Preview::decode(&file, &bytes)?;
            ensure!(!preview.contents.trim().is_empty(), "Empty source");
            ensure!(
                self.bytes + preview.contents.len() <= 2 << 20,
                "Simulation sources exceed 2 MiB"
            );
            Ok((preview, bytes))
        };
        let (preview, bytes) = read().inspect_err(|e| {
            links[i].status = format!("Unavailable · Unbound · {e:#}. {RECOVERY}")
        })?;
        self.bytes += preview.contents.len();
        links[i].source = bytes;
        links[i].status = "Dependency retained · Unbound · Review source manually".into();
        self.seen.insert(preview.source.clone());
        self.visiting.insert(preview.source.clone());
        let mut control = false;
        for line in preview.contents.lines() {
            let keyword = line.split_whitespace().next().unwrap_or("");
            if keyword.eq_ignore_ascii_case(".control") {
                control = true;
            }
            if keyword.eq_ignore_ascii_case(".endc") {
                control = false;
            }
            if control {
                continue;
            }
            let Some(target) = dependency(line) else {
                continue;
            };
            if links.len() >= 64 {
                links[i]
                    .status
                    .push_str(" · Dependency count exceeded. Split the library and rescan.");
                bail!("Dependency count exceeded");
            }
            match scope.dependency_path(&preview.source, target) {
                Ok(path) if !self.seen.contains(&path) || self.visiting.contains(&path) => {
                    let _ = self.collect(scope, "Dependency", &path, links);
                }
                Ok(_) => (),
                Err(e) => links.push(SourceLink {
                    name: "Dependency".into(),
                    locator: target.into(),
                    status: format!("Unavailable · {e:#}. {RECOVERY}"),
                    source: vec![],
                }),
            }
        }
        self.visiting.remove(&preview.source);
        Ok(preview)
    }
}

// A single static filename, never a command, expression or directory search.
fn dependency(line: &str) -> Option<&str> {
    let (keyword, tail) = line.trim().split_once(char::is_whitespace)?;
    let lib = keyword.eq_ignore_ascii_case(".lib");
    if !lib && !keyword.eq_ignore_ascii_case(".include") && !keyword.eq_ignore_ascii_case(".inc") {
        return None;
    }
    let tail = tail.trim_start();
    let (file, rest) = match tail.chars().next()? {
        q @ ('"' | '\'') => tail[1..].split_once(q)?,
        _ => tail.split_once(char::is_whitespace).unwrap_or((tail, "")),
    };
    (!lib || !rest.trim().is_empty()).then_some(file)
}

//! The wizard reads individual files. Never search siblings or resolve a
//! Footprint property against the design, the catalog or a different library.
use super::*;
use crate::kicad_project::{
    Conversion, Input, Prior, convert_design_selection, convert_sheet_selection, legacy,
    parameters, references,
};
use eda_model::{DocumentKind, DocumentRef, Footprint, ProjectState};
use std::{
    collections::{BTreeSet, HashSet},
    path::PathBuf,
};

pub fn library_kind(path: &Path) -> Result<DocumentKind> {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("lib") if path.is_file() => {
            let mut header = [0; 32];
            let n = fs::File::open(path)?.read(&mut header)?;
            ensure!(
                String::from_utf8_lossy(&header[..n])
                    .trim_start_matches('\u{feff}')
                    .starts_with("EESchema-LIBRARY Version "),
                "Expected an EESchema-LIBRARY header. Select a KiCad symbol library."
            );
            Ok(DocumentKind::SymbolLibrary)
        }
        Some("kicad_sym") => Ok(DocumentKind::SymbolLibrary),
        Some("kicad_mod") => Ok(DocumentKind::FootprintLibrary),
        Some("lib" | "mod") => bail!(
            "Select an existing KiCad .lib symbol library. For legacy .mod, save in modern KiCad first."
        ),
        _ => bail!(
            "Choose a .kicad_sym, .lib or .kicad_mod file. Open .pretty folders to select individual footprints."
        ),
    }
}

fn libraries_only(path: &Path) -> Result<(ProjectState, Conversion)> {
    let mut state = crate::fixture::project_only(
        path.file_stem()
            .and_then(|s| s.to_str())
            .context("Invalid library name")?,
    );
    let mut report = Conversion {
        input: Input::Libraries,
        ..Default::default()
    };
    state.symbols.id = Id::new_v4();
    state.footprints.id = Id::new_v4();
    for (kind, id, path) in [
        (
            DocumentKind::SymbolLibrary,
            state.symbols.id,
            "symbols.cfschlib",
        ),
        (
            DocumentKind::FootprintLibrary,
            state.footprints.id,
            "footprints.cfpcblib",
        ),
    ] {
        state.manifest.documents.push(DocumentRef {
            kind,
            id,
            path: path.into(),
            format_version: 1,
        });
        report.generated.push(path.into());
    }
    state.manifest.update_membership();
    Ok((state, report))
}

fn count(n: usize, noun: &str) -> String {
    let suffix = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{suffix}")
}

fn numbers(values: BTreeSet<String>) -> String {
    values.into_iter().collect::<Vec<_>>().join(", ")
}

struct Model {
    source: PathBuf,
    revision: String,
    nickname: Option<String>,
    definition: Footprint,
    linked: bool,
}

struct Batch<'a> {
    state: &'a mut ProjectState,
    report: &'a mut Conversion,
    models: BTreeMap<String, Model>,
    names: BTreeMap<String, PathBuf>,
    linked: usize,
}

// KiCad permits nested metadata after identifiers. Reading only the first
// value would silently accept a second, contradictory terminal or model.
fn check_metadata(field: &Node, first_option: usize) -> Result<()> {
    ensure!(
        field
            .items()
            .iter()
            .skip(first_option)
            .all(|n| n.atom(0).is_ok()),
        "Unexpected value after {} {}",
        field.atom(0)?,
        field.atom(1)?
    );
    Ok(())
}

fn check_fields(node: &Node, ids: &mut HashSet<Id>) -> Result<()> {
    for field in node.items() {
        if let Ok(tag) = field.atom(0) {
            match tag {
                "uuid" => {
                    let id = node.scalar("uuid")?.parse::<Id>()?;
                    ensure!(
                        !id.is_nil() && ids.insert(id),
                        "Missing or duplicate UUID {id}"
                    );
                }
                "pad" => {
                    ensure!(field.one("size")?.items().len() == 3, "Malformed pad size");
                    let mut seen = HashSet::new();
                    for item in field.items().iter().skip(4) {
                        let key = item.atom(0)?;
                        ensure!(seen.insert(key), "Duplicate pad {key}");
                    }
                }
                "pin" if field.items().len() > 2 => {
                    for tag in ["number", "name"] {
                        check_metadata(field.one(tag)?, 2)?;
                    }
                    ensure!(
                        field
                            .items()
                            .iter()
                            .skip(3)
                            .all(|n| n.atom(0).is_ok() || matches!(n,Node::Atom(s) if s=="hide")),
                        "Unexpected pin option"
                    );
                    ensure!(
                        field.one("at")?.items().len() == 4
                            && geometry::mm(field.scalar("length")?)? >= 0,
                        "Invalid pin geometry"
                    );
                }
                _ => (),
            }
            check_fields(field, ids)?;
        }
    }
    Ok(())
}

impl Batch<'_> {
    fn notice(&mut self, path: &Path, text: String) {
        self.report
            .notice_sources
            .entry(text.clone())
            .or_default()
            .insert(path.into());
        self.report.notices.insert(text);
    }

    fn provenance(&mut self, id: Id, source: &Path, revision: &str) -> Result<()> {
        self.state
            .manifest
            .extensions
            .entry("extension.kicad_libraries".into())
            .or_default()
            .insert(
                id.to_string(),
                serde_json::to_string(&format!("{} · {revision}", source.display()))?,
            );
        Ok(())
    }

    fn footprint(&mut self, path: &Path, source: &Path, revision: &str, node: &Node) -> Result<()> {
        ensure!(node.atom(0)? == "footprint", "Expected a modern footprint");
        let name = node.atom(1)?;
        ensure!(
            !name.trim().is_empty() && !name.contains(':'),
            "Invalid footprint name {name}"
        );
        node.scalar("layer")?;
        if let Some(existing) = self.models.get(name) {
            bail!(
                "Duplicate footprint {name} in {}. Remove one source.",
                existing.source.display()
            );
        }
        ensure!(
            !self
                .state
                .footprints
                .footprints
                .iter()
                .any(|f| f.name.rsplit(':').next() == Some(name)),
            "Footprint {name} already occurs in the design. Remove or rename the independent footprint."
        );
        let mut notes = vec![];
        let owner = format!("wizard-footprint/{revision}");
        let mounting = node
            .children("pad")
            .all(|p| p.atom(2).ok() == Some("np_thru_hole"));
        let mut fp = footprint::footprint(node, &owner, &mut notes, mounting, None)?;
        ensure!(
            !fp.pads.is_empty() || (mounting && !fp.holes.is_empty()),
            "Footprint {name} has no supported electrical lands"
        );
        ensure!(
            fp.valid_process_geometry()
                && fp
                    .keepouts
                    .iter()
                    .all(|k| crate::board_shape::valid_outline(&k.polygon)),
            "Invalid footprint geometry"
        );
        for pad in &fp.pads {
            ensure!(
                !pad.number.trim().is_empty()
                    && pad.drill <= pad.width.min(pad.height)
                    && pad.valid_apertures(),
                "Invalid land or drill on pad {}",
                pad.number
            );
        }
        let (model, warnings) =
            local_models(node, None, path.parent().context("No library directory")?)?;
        if let Some(m) = &model {
            let other = self
                .models
                .values()
                .filter_map(|m| m.definition.details.step.as_ref());
            crate::mechanical::collection_bytes(
                self.state,
                other.chain([m]).map(crate::mechanical::attachment_bytes),
            )?;
        }
        fp.details.step = model;
        notes.extend(warnings);
        for note in notes {
            self.notice(source, note);
        }
        if source.file_stem().and_then(|s| s.to_str()) != Some(name) {
            self.notice(source,format!("File stem differs from footprint {name}. Automatic linking disabled. Check the definition before assigning it."));
        }
        self.provenance(fp.id, source, revision)?;
        if let Some(nickname) = source
            .parent()
            .filter(|p| p.extension().is_some_and(|ext| ext == "pretty"))
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
        {
            fp.details.kicad_id = Some(format!("{nickname}:{name}"));
        }
        self.models.insert(
            name.into(),
            Model {
                source: source.into(),
                revision: revision.into(),
                nickname: source
                    .parent()
                    .and_then(|p| p.file_stem())
                    .and_then(|p| p.to_str())
                    .map(str::to_owned),
                definition: fp,
                linked: false,
            },
        );
        Ok(())
    }

    fn symbol(
        &mut self,
        source: &Path,
        revision: &str,
        folder: &Path,
        pkg: &Package,
        key: &str,
    ) -> Result<String> {
        ensure!(!key.trim().is_empty(), "Missing symbol name");
        if let Some(previous) = self.names.insert(key.into(), source.into()) {
            bail!(
                "Duplicate symbol {key} in {}. Remove one source.",
                previous.display()
            );
        }
        let chain = pkg.lineage(key)?;
        let attr = |name: &str| chain.iter().find_map(|(_, node)| property(node, name));
        let prefix = attr("Reference").context("Missing Reference property")?;
        ensure!(!prefix.trim().is_empty(), "Empty Reference property");
        let hint = attr("Footprint").unwrap_or("");
        let owner = format!("wizard-symbol/{revision}/{key}");
        let mut name = key.to_owned();
        if self.state.symbols.symbols.iter().any(|s| s.name == key) {
            name = format!("{key} [KiCad]");
            ensure!(
                !self.state.symbols.symbols.iter().any(|s| s.name == name),
                "Conflicting symbol {name}"
            );
            self.notice(
                source,
                format!("Design symbol {key} unchanged. Independent definition named {name}."),
            );
        }
        let (_, body) = chain.last().context("Missing symbol body")?;
        let (mut units, notes) = embedded_symbols(body, &name, &owner, true)?;
        super::fields::derived(&mut units, &chain)?;
        for note in notes {
            self.notice(source, note);
        }
        let mut terminals = BTreeMap::new();
        for unit in &mut units {
            // Unit zero contributes common pins to all parts. A flattened
            // single part has no sibling with which it can share a terminal.
            if unit.unit.is_none() {
                for pin in &mut unit.pins {
                    pin.shared = false;
                }
            } else if let Some(slot) = unit.unit {
                for pin in &unit.pins {
                    if let Some(shared) =
                        terminals.insert((slot.style, pin.number.trim().to_owned()), pin.shared)
                    {
                        ensure!(
                            unit.display.pin_connections.duplicates.is_some()
                                || shared && pin.shared,
                            "Pin {} appears on two units in the same display mode",
                            pin.number
                        );
                    }
                }
            }
            crate::free_symbols::Definition::new(
                self.state.symbols.id,
                self.output(DocumentKind::SymbolLibrary),
                unit,
            )
            .validate()
            .context("Cannot place this library symbol on a free schematic")?;
            self.provenance(unit.id, source, revision)?;
        }
        let (nickname, local) = hint
            .split_once(':')
            .map_or((None, hint), |(n, l)| (Some(n), l));
        let candidate = self.models.get_mut(local).filter(|m| {
            (nickname.is_none() || nickname == m.nickname.as_deref())
                && m.source.file_stem().and_then(|s| s.to_str()) == Some(local)
        });
        let status = if let Some(model) = candidate {
            let fp = &model.definition;
            let pins: BTreeSet<_> = units
                .iter()
                .filter(|u| u.unit.is_none_or(|u| u.style == 1))
                .flat_map(|s| s.pins.iter().map(|p| p.number.clone()))
                .collect();
            let pads: BTreeSet<_> = fp.pads.iter().map(|p| p.number.clone()).collect();
            if pins == pads {
                let origin = ImportOrigin {
                    provider: "kicad-library".into(),
                    device_key: key.into(),
                    revision: format!("{revision}/{}", model.revision),
                    prefix: prefix.into(),
                    footprint_id: fp.id,
                    source_notice: Some(format!(
                        "{} · {}",
                        source.display(),
                        model.source.display()
                    )),
                    parameters: Default::default(),
                    references: Default::default(),
                    datasheet_pdf: vec![],
                    bodies: vec![],
                    spice_models: vec![],
                    step_model: None,
                    alternate_footprint_ids: vec![],
                };
                for symbol in &mut units {
                    symbol.import = Some(origin.clone());
                }
                LibraryPart {
                    symbol: units[0].clone(),
                    other_units: units[1..].to_vec(),
                    footprint: fp.clone(),
                    alternates: vec![],
                    notices: vec![],
                }
                .validate()?;
                model.linked = true;
                self.linked += 1;
                format!("Linked {hint} · pins {}", numbers(pins))
            } else {
                format!(
                    "Unbound · incompatible {hint} · pins {} · pads {}",
                    numbers(pins),
                    numbers(pads)
                )
            }
        } else if hint.is_empty() {
            "Unbound · no Footprint property value".into()
        } else {
            format!("Unbound · no selected match for {hint}")
        };
        if units[0].import.is_none() {
            self.notice(
                source,
                format!("{name} · {status}. Assign a compatible footprint in Properties."),
            );
        }
        for unit in &units {
            let mut record = |field: &str, value: &str| -> Result<()> {
                self.state
                    .manifest
                    .extensions
                    .entry(field.into())
                    .or_default()
                    .insert(unit.id.to_string(), serde_json::to_string(value)?);
                Ok(())
            };
            record("extension.kicad_footprint_hints", hint)?;
            if unit.import.is_none() {
                record("extension.kicad_prefixes", prefix)?;
            }
        }
        let mut fields = BTreeMap::new();
        let mut exclude = false;
        for (_, node) in chain.iter().rev() {
            references::overlay(&mut fields, parameters(node));
            if node.children("exclude_from_sim").next().is_some() {
                exclude = match node.scalar("exclude_from_sim")? {
                    "yes" => true,
                    "no" => false,
                    _ => bail!("Invalid exclude_from_sim"),
                };
            }
        }
        let scope = references::Scope {
            root: folder,
            embedded: chain.iter().map(|(_, n)| *n).collect(),
            reference: &name,
            exclude,
            placements: None,
        };
        for note in scope.attach(&mut units, fields, &mut Default::default())? {
            self.notice(source, note);
        }
        let list = units
            .iter()
            .map(|s| {
                s.unit
                    .map_or("1".into(), |u| format!("{} (style {})", u.number, u.style))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let label = if units.len() == 1 { "unit" } else { "units" };
        self.state.symbols.symbols.extend(units);
        references::check_collection(&self.state.symbols.symbols)?;
        Ok(format!("{name} · {label} {list} · {status}"))
    }

    fn read(&mut self, path: &Path, kind: DocumentKind, source: &Path) -> Result<()> {
        let mut pkg = Package::default();
        ensure!(path.is_file(), "Expected a regular file");
        let file = source.to_str().context("Non-UTF-8 library filename")?;
        let (root, revision) = if legacy::ext(path, "lib") {
            let data = self.report.snapshot.capture(path)?;
            (
                legacy::library(&data)?,
                format!("{:x}", Sha256::digest(&data)),
            )
        } else {
            pkg.read(file, fs::File::open(path)?)?;
            let data = &pkg.files[file];
            crate::kicad_project::batch::observe(path, data.as_bytes());
            (Node::parse(data)?, format!("{:x}", Sha256::digest(data)))
        };
        check_fields(&root, &mut HashSet::new())?;
        if kind == DocumentKind::FootprintLibrary {
            return self.footprint(path, source, &revision, &root);
        }
        ensure!(
            root.atom(0)? == "kicad_symbol_lib",
            "Expected a modern symbol library"
        );
        for field in root.items().iter().skip(1) {
            match field.atom(0)? {
                "version" | "generator" | "generator_version" => (),
                "symbol" => {
                    check_metadata(field, 2)?;
                    let mut units = HashSet::new();
                    let mut numbers = BTreeSet::new();
                    for block in field.children("symbol") {
                        let identifier = block.atom(1)?;
                        let parent = field.atom(1)?;
                        let (number, style) = geometry::unit_style(block)?;
                        ensure!(
                            identifier.rsplitn(3, '_').nth(2) == Some(parent),
                            "Unit {identifier} does not belong to symbol {parent}"
                        );
                        if number != 0 {
                            numbers.insert(number);
                        }
                        ensure!(
                            units.insert((number, style)),
                            "Duplicate unit {}",
                            block.atom(1)?
                        );
                    }
                    ensure!(
                        numbers
                            .iter()
                            .enumerate()
                            .all(|(index, n)| usize::from(*n) == index + 1),
                        "Missing unit in symbol {}",
                        field.atom(1)?
                    );
                    ensure!(
                        field.children("pin").next().is_none(),
                        "Pin outside a unit on {}",
                        field.atom(1)?
                    );
                    let mut properties = HashSet::new();
                    for prop in field.children("property") {
                        ensure!(
                            properties.insert(prop.atom(1)?.to_ascii_lowercase()),
                            "Conflicting property {} on {}",
                            prop.atom(1)?,
                            field.atom(1)?
                        );
                        prop.atom(2)?;
                        check_metadata(prop, 3)?;
                    }
                    if field.children("extends").next().is_some() {
                        field.scalar("extends")?;
                    }
                }
                other => bail!("Unexpected library member {other}"),
            }
        }
        if let Node::List(fields) = root {
            for sym in fields
                .into_iter()
                .filter(|s| s.atom(0).ok() == Some("symbol"))
            {
                let name = sym.atom(1)?.to_owned();
                ensure!(
                    pkg.symbols
                        .insert(name.clone(), (file.into(), sym))
                        .is_none(),
                    "ambiguous symbol {name}"
                );
            }
        }
        ensure!(!pkg.symbols.is_empty(), "Expected a nonempty KiCad library");
        let path = path.canonicalize()?;
        let folder = path.parent().context("Missing library folder")?;
        let mut entries = vec![];
        for key in pkg.symbols.keys() {
            entries.push(
                self.symbol(source, &revision, folder, &pkg, key)
                    .with_context(|| format!("Symbol {key}"))?,
            );
        }
        self.report.inputs.insert(
            source.into(),
            format!(
                "{} · Output {}\n{}",
                count(entries.len(), "symbol"),
                self.output(DocumentKind::SymbolLibrary),
                entries.join("\n")
            ),
        );
        Ok(())
    }

    fn output(&self, kind: DocumentKind) -> &str {
        &self
            .state
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == kind)
            .expect("project library pair")
            .path
    }

    fn finish(mut self) {
        self.report.library_summary = Some(format!(
            "Consolidated project libraries · {} · {} linked · {}{}",
            count(self.names.len(), "symbol"),
            self.linked,
            count(self.models.len(), "footprint"),
            if self.report.input == Input::Libraries {
                ""
            } else {
                " · Existing placements unchanged"
            }
        ));
        for (_, model) in std::mem::take(&mut self.models) {
            let fp = model.definition;
            let status = if model.linked {
                "Linked"
            } else {
                self.notice(
                    &model.source,
                    format!("{} · Unmatched footprint available in Properties", fp.name),
                );
                "Unmatched"
            };
            self.report.inputs.insert(
                model.source,
                format!(
                    "{} · {} · {status} · Output {}",
                    fp.name,
                    count(fp.pads.len(), "land"),
                    self.output(DocumentKind::FootprintLibrary)
                ),
            );
            self.state.footprints.footprints.push(fp);
        }
    }
}

pub fn convert_selection(
    design: Option<&Path>,
    schematics_only: bool,
    files: &[PathBuf],
) -> Result<(ProjectState, Conversion)> {
    convert_selection_with_prior(design, schematics_only, files, Prior::Automatic)
}
pub fn convert_selection_with_prior(
    design: Option<&Path>,
    schematics_only: bool,
    files: &[PathBuf],
    prior: Prior<'_>,
) -> Result<(ProjectState, Conversion)> {
    convert_group(design, None, schematics_only, files, prior)
}
pub(crate) fn convert_group(
    design: Option<&Path>,
    pair: Option<&Path>,
    schematics_only: bool,
    files: &[PathBuf],
    prior: Prior<'_>,
) -> Result<(ProjectState, Conversion)> {
    let (mut state, mut report) = match design {
        Some(path) if schematics_only && Input::detect(path)? == Input::Project => {
            convert_sheet_selection(path, prior, files, None)?
        }
        Some(path) => convert_design_selection(path, prior, files, pair)?,
        None => libraries_only(files.first().context("Choose a design or library")?)?,
    };
    if files.is_empty() {
        return Ok((state, report));
    }
    if design.is_some_and(legacy::old) || files.iter().any(|f| legacy::ext(f, "lib")) {
        for file in files.iter().filter(|f| !legacy::ext(f, "lib")) {
            report
                .snapshot
                .capture(file)
                .with_context(|| format!("Check {} and retry", file.display()))?;
        }
    }
    let mut batch = Batch {
        state: &mut state,
        report: &mut report,
        models: Default::default(),
        names: Default::default(),
        linked: 0,
    };
    let mut sources = BTreeMap::new();
    let mut selected = vec![];
    for path in files {
        let kind = library_kind(path).with_context(|| path.display().to_string())?;
        let name = path.file_name().context("Invalid library path")?;
        if let Some(previous) = sources.insert(name, path) {
            bail!(
                "Duplicate library filename in {} and {}. Remove one or rename it.",
                previous.display(),
                path.display()
            );
        }
        let parent = path
            .parent()
            .filter(|p| p.extension().is_some_and(|e| e == "pretty"))
            .and_then(Path::file_name);
        let source = parent.map_or_else(|| PathBuf::from(name), |p| Path::new(p).join(name));
        selected.push((kind, path, source));
    }
    selected.sort_by_key(|(kind, _, _)| *kind == DocumentKind::SymbolLibrary);
    for (kind, path, source) in selected {
        batch
            .read(path, kind, &source)
            .with_context(|| format!("Check {} or remove it", path.display()))?;
    }
    batch.finish();
    crate::mechanical::check_placements(&state)?;
    eda_format::project_io::validate_project(&state)
        .context("Check independent library definitions")?;
    Ok((state, report))
}

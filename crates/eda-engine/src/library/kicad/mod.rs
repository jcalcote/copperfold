//! Local modern KiCad symbol and footprint packages.
pub(crate) mod drawing;
mod footprint;
pub(crate) use footprint::drop_settings;
mod models;
pub(crate) mod protection;
pub(crate) use models::{local_models, supported as supported_model};
pub(crate) mod fields;
mod geometry;
pub(crate) mod power;
pub(crate) mod selection;
pub(crate) mod silk;
use super::{LibraryEntry, LibraryPart, LibrarySource, sexpr::Node};
use crate::simulation::spice;
use anyhow::{Context, Result, bail, ensure};
use eda_model::{
    Id, Symbol,
    schematic::{ImportOrigin, StepModel},
};
pub(crate) use geometry::{annotation_spans, unit_style};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

const FILE_LIMIT: u64 = 8 * 1024 * 1024;
#[derive(Default)]
pub(super) struct Package {
    files: BTreeMap<String, String>,
    local_models: Option<(Option<StepModel>, Vec<String>)>,
    local_root: Option<std::path::PathBuf>,
    spice_files: BTreeMap<String, Result<spice::Preview, String>>,
    spice_size: u64,
    symbols: BTreeMap<String, (String, Node)>,
    footprints: BTreeMap<String, Vec<(String, Node)>>,
    size: u64,
    external_owner: Option<String>,
    placement: Option<(f64, bool)>,
}
fn property<'a>(symbol: &'a Node, name: &str) -> Option<&'a str> {
    symbol
        .children("property")
        .find(|p| p.atom(1).ok() == Some(name))
        .and_then(|p| p.atom(2).ok())
}
fn id(owner: &str, kind: &str, key: &str) -> Id {
    // This namespace is part of the identity of already-placed pins and pads.
    let digest = Sha256::digest(format!("copperfold/snapmagic/{owner}\0{kind}\0{key}"));
    uuid::Builder::from_custom_bytes(digest[..16].try_into().unwrap()).into_uuid()
}
impl Package {
    pub fn open(locator: &str) -> Result<Self> {
        let path = Path::new(locator);
        let mut pkg = Self::default();
        if path.is_dir() {
            pkg.local_root = Some(path.canonicalize()?);
            let mut dirs = vec![path.to_owned()];
            let mut count = 0;
            while let Some(dir) = dirs.pop() {
                for entry in fs::read_dir(dir)? {
                    let e = entry?;
                    count += 1;
                    ensure!(count <= 4096, "too many package entries");
                    let ty = e.file_type()?;
                    ensure!(!ty.is_symlink(), "symlink in package");
                    if ty.is_dir() {
                        dirs.push(e.path());
                    } else if ty.is_file() {
                        let entry_path = e.path();
                        let name = entry_path
                            .strip_prefix(path)?
                            .to_str()
                            .context("non-UTF-8 filename")?
                            .replace(std::path::MAIN_SEPARATOR, "/");
                        pkg.read(&name, fs::File::open(entry_path)?)?;
                    }
                }
            }
        } else {
            let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
            ensure!(zip.len() <= 4096, "too many package entries");
            for i in 0..zip.len() {
                let entry = zip.by_index(i)?;
                let name = entry.name()?.into_owned();
                ensure!(
                    entry.enclosed_name().is_some()
                        && !name.contains(['\\', ':'])
                        && !name.split('/').any(|p| p == ".."),
                    "unsafe ZIP entry {name}"
                );
                if entry.is_file() {
                    pkg.read(&name, entry)?;
                }
            }
        }
        pkg.index()
    }

    pub(super) fn from_catalog(owner: String, files: &[(&str, &[u8])]) -> Result<Self> {
        let mut pkg = Self {
            external_owner: Some(owner),
            ..Self::default()
        };
        for &(name, data) in files {
            pkg.read(name, data)?;
        }
        pkg.index()
    }

    fn index(mut self) -> Result<Self> {
        for (path, data) in &self.files {
            if path.ends_with(".kicad_sym") {
                let root = Node::parse(data)?;
                ensure!(
                    root.atom(0)? == "kicad_symbol_lib",
                    "invalid symbol library"
                );
                if let Node::List(nodes) = root {
                    for sym in nodes
                        .into_iter()
                        .filter(|n| n.atom(0).ok() == Some("symbol"))
                    {
                        let name = sym.atom(1)?.to_owned();
                        ensure!(
                            self.symbols
                                .insert(name.clone(), (path.clone(), sym))
                                .is_none(),
                            "ambiguous symbol {name}"
                        );
                    }
                }
            } else if path.ends_with(".kicad_mod") {
                let fp = Node::parse(data)?;
                ensure!(
                    matches!(fp.atom(0)?, "module" | "footprint"),
                    "invalid footprint in {path}"
                );
                self.footprints
                    .entry(fp.atom(1)?.to_owned())
                    .or_default()
                    .push((path.clone(), fp));
            }
        }
        ensure!(
            !self.symbols.is_empty(),
            "choose a modern KiCad export containing a .kicad_sym file"
        );
        Ok(self)
    }
    fn read(&mut self, name: &str, reader: impl Read) -> Result<()> {
        if name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| spice::EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        {
            // Optional sidecars never prevent CAD acquisition. Do not follow paths from a symbol.
            let mut raw = vec![];
            let source = if self.spice_size >= FILE_LIMIT {
                Err("Package exceeds 8 MiB of SPICE sources".into())
            } else {
                let read = reader.take((spice::LIMIT + 1) as u64).read_to_end(&mut raw);
                self.spice_size += raw.len() as u64;
                if read.is_err() {
                    Err("Cannot read model file".into())
                } else if raw.len() > spice::LIMIT {
                    Err("Model exceeds 256 KiB".into())
                } else {
                    spice::Preview::decode(name, &raw)
                        .and_then(|preview| {
                            self.spice_size += (preview.contents.len() - raw.len()) as u64;
                            ensure!(
                                self.spice_size <= FILE_LIMIT,
                                "Package exceeds 8 MiB of SPICE sources"
                            );
                            Ok(preview)
                        })
                        .map_err(|e| format!("{e:#}"))
                }
            };
            self.spice_files
                .entry(name.into())
                .and_modify(|entry| *entry = Err("Duplicate SPICE member".into()))
                .or_insert(source);
            return Ok(());
        }
        if ![".kicad_sym", ".kicad_mod", ".step", ".stp", ".wrl"]
            .iter()
            .any(|e| name.to_ascii_lowercase().ends_with(e))
        {
            return Ok(());
        }
        let mut bytes = vec![];
        let limit = if models::supported(name) {
            crate::mechanical::STEP_BYTES as u64
        } else {
            FILE_LIMIT
        };
        let n = reader.take(limit + 1).read_to_end(&mut bytes)? as u64;
        let text = if models::supported(name) {
            crate::mechanical::step_text(bytes)?
        } else {
            String::from_utf8(bytes)?
        };
        self.size += n;
        ensure!(
            n <= limit && self.size <= 32 * 1024 * 1024,
            "package exceeds size limit"
        );
        ensure!(
            self.files.insert(name.into(), text).is_none(),
            "duplicate package entry {name}"
        );
        Ok(())
    }
    fn lineage(&self, key: &str) -> Result<Vec<(&str, &Node)>> {
        let mut chain = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut name = key;
        loop {
            let (name_key, (path, node)) = self
                .symbols
                .get_key_value(name)
                .context("missing inherited symbol")?;
            ensure!(seen.insert(name_key), "cyclic symbol inheritance");
            chain.push((path.as_str(), node));
            let Some(parent) = node.children("extends").next() else {
                return Ok(chain);
            };
            ensure!(
                node.children("symbol").next().is_none(),
                "inherited symbol overrides geometry"
            );
            name = parent.atom(1)?;
        }
    }
}
fn model_transform(model: &Node, bottom: bool) -> Result<String> {
    let mut placement = String::new();
    ensure!(
        model.children("at").next().is_none() || model.children("offset").next().is_none(),
        "Ambiguous STEP offset"
    );
    for tag in ["at", "offset", "scale", "rotate"] {
        if model.children(tag).next().is_some() {
            let n = model.one(tag)?;
            let xyz = n.one("xyz")?;
            ensure!(
                n.items().len() == 2 && xyz.items().len() == 4,
                "Invalid STEP {tag}"
            );
            let coordinate = |index| -> Result<f64> {
                let value = xyz
                    .atom(index)?
                    .parse::<f64>()
                    .with_context(|| format!("Invalid STEP {tag} coordinate"))?;
                ensure!(value.is_finite(), "Nonfinite STEP {tag} coordinate");
                Ok(value)
            };
            placement.push_str(&format!(
                "({tag} (xyz {} {} {}))",
                coordinate(1)?,
                coordinate(2)?,
                coordinate(3)?
            ));
        }
    }
    let mut transform = crate::mechanical::Placement::parse(&placement)?;
    if bottom {
        // KiCad mounts the model by flipping local Y. Native bottom
        // footprints flip local X. A half-turn after the model's local
        // transform reconciles these frames before the board rotation.
        transform.offset[0] *= -1.;
        transform.offset[1] *= -1.;
        transform.rotation[2] = transform.rotation[2].rem_euclid(360.) - 180.;
        return Ok(serde_json::to_string(&transform)?);
    }
    Ok(placement)
}

impl Package {
    fn candidates(
        &self,
        key: &str,
        notices: &mut Vec<String>,
        review: &mut spice::SourceReview,
    ) -> Result<Vec<spice::SpiceAsset>> {
        let selected = serde_json::from_str::<[String; 2]>(key).ok();
        let key = selected.as_ref().map_or(key, |pair| &pair[0]);
        let chain = self.lineage(key)?;
        // Aliases describe one field. Resolve them together on each symbol
        // so an inherited setting cannot mask a child override.
        let attr = |aliases: &[&str]| -> Result<Option<&str>> {
            for (_, node) in &chain {
                let mut value = None;
                for property in node.children("property") {
                    if property.atom(1).is_ok_and(|name| aliases.contains(&name)) {
                        let next = property.atom(2)?;
                        ensure!(
                            value.is_none_or(|v| v == next),
                            "Conflicting {} properties on {}",
                            aliases.join(" / "),
                            node.atom(1)?
                        );
                        value = Some(next);
                    }
                }
                if value.is_some() {
                    return Ok(value.filter(|s| !s.is_empty()));
                }
            }
            Ok(None)
        };
        let explicit = attr(&["Sim.Library", "Spice_Lib_File"])?.map(|s| s.replace('\\', "/"));
        let definition = attr(&["Sim.Name", "Spice_Model"])?;
        let mapping = attr(&["Sim.Pins"])?;
        let mp = if explicit.is_none() {
            attr(&["MP"])?.unwrap_or(key)
        } else {
            key
        };
        let matches: Vec<_> = self
            .spice_files
            .iter()
            .filter(|(path, _)| {
                let stem = Path::new(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                match explicit.as_deref() {
                    Some(file) if self.spice_files.contains_key(file) => path.as_str() == file,
                    Some(file) => !file.contains('/') && path.rsplit('/').next() == Some(file),
                    None => stem.eq_ignore_ascii_case(mp) || stem.eq_ignore_ascii_case(key),
                }
            })
            .collect();
        if let Some(file) = explicit {
            ensure!(
                !file.contains(':')
                    && !file.starts_with('/')
                    && !file.split('/').any(|s| s == ".."),
                "Outside model path {file}"
            );
            ensure!(matches.len() == 1, "Missing or ambiguous model file {file}");
        } else if matches.is_empty() && (definition.is_some() || mapping.is_some()) {
            bail!("Missing model file for {key}");
        }
        let mut result = vec![];
        for (path, contents) in matches {
            let mut acquire = || -> Result<_> {
                let text = contents.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
                associated_models(review.collect(text.clone())?, definition, mapping)
            };
            match acquire() {
                Ok(models) => result.extend(models),
                Err(e) => notices.push(format!("Simulation model skipped · {path} · {e:#}")),
            }
            ensure!(
                result.len() <= 64
                    && result.iter().map(|m| m.contents.len()).sum::<usize>() <= 2 * 1024 * 1024,
                "Model candidates exceed 64 definitions or 2 MiB"
            );
        }
        Ok(result)
    }
}

pub(crate) fn associated_models(
    mut models: Vec<spice::SpiceAsset>,
    definition: Option<&str>,
    mapping: Option<&str>,
) -> Result<Vec<spice::SpiceAsset>> {
    if let Some(name) = definition {
        models.retain(|m| m.definition.eq_ignore_ascii_case(name));
        ensure!(!models.is_empty(), "No definition {name}");
    }
    if let Some(mapping) = mapping {
        for model in &mut models {
            let def = spice::definition(model)?;
            for pair in mapping.split_whitespace() {
                let (pin, terminal) = pair
                    .split_once('=')
                    .context("Invalid Sim.Pins assignment")?;
                let name = def
                    .terminals
                    .iter()
                    .find(|s| s.eq_ignore_ascii_case(terminal))
                    .or_else(|| {
                        def.terminals
                            .get(terminal.parse::<usize>().ok()?.checked_sub(1)?)
                    })
                    .with_context(|| {
                        format!(
                            "Unknown Sim.Pins terminal {terminal} for {}",
                            model.definition
                        )
                    })?;
                ensure!(
                    !pin.is_empty()
                        && !model.pin_hints.values().any(|v| v == pin)
                        && model.pin_hints.insert(name.clone(), pin.into()).is_none(),
                    "Ambiguous Sim.Pins assignment {pair}"
                );
            }
        }
    }
    Ok(models)
}
impl LibrarySource for Package {
    fn simulation_models(&self, key: &str) -> Result<Vec<spice::SpiceAsset>> {
        let mut notices = vec![];
        let models = self.candidates(key, &mut notices, &mut Default::default())?;
        if models.is_empty() && !notices.is_empty() {
            bail!("{}", notices.join("\n"));
        }
        Ok(models)
    }

    fn search(&self, query: &str) -> Result<Vec<LibraryEntry>> {
        let mut entries = vec![];
        for key in self.symbols.keys() {
            let chain = self.lineage(key)?;
            let attr = |name: &str| chain.iter().find_map(|(_, node)| property(node, name));
            if attr("Footprint").unwrap_or("").is_empty() && !self.footprints.is_empty() {
                for fp in self.footprints.keys() {
                    let name = format!("{key} · {fp}");
                    if name.to_lowercase().contains(&query.to_lowercase()) {
                        entries.push(LibraryEntry {
                            key: serde_json::to_string(&[key, fp])?,
                            name,
                        });
                    }
                }
                continue;
            }
            let name = format!(
                "{} · {} · {}",
                attr("MP").unwrap_or(key),
                attr("MF").unwrap_or(""),
                attr("Footprint").unwrap_or("missing footprint")
            );
            if name.to_lowercase().contains(&query.to_lowercase())
                || key.to_lowercase().contains(&query.to_lowercase())
            {
                entries.push(LibraryEntry {
                    key: key.clone(),
                    name,
                });
            }
        }
        Ok(entries)
    }
    fn resolve(&self, key: &str) -> Result<LibraryPart> {
        self.resolve_with_review(key, &mut Default::default())
    }
    fn resolve_with_review(
        &self,
        key: &str,
        review: &mut spice::SourceReview,
    ) -> Result<LibraryPart> {
        let choice = (!self.symbols.contains_key(key))
            .then(|| serde_json::from_str::<[String; 2]>(key).ok())
            .flatten();
        let (key, chosen) = choice
            .as_ref()
            .map_or((key, None), |[name, fp]| (name.as_str(), Some(fp.as_str())));
        let chain = self.lineage(key)?;
        let attr = |name: &str| chain.iter().find_map(|(_, node)| property(node, name));
        let source_fp = attr("Footprint").unwrap_or("");
        let reference = if source_fp.is_empty() {
            chosen.context("select a footprint from the package search results")?
        } else {
            source_fp
        };
        let fp_name = reference.rsplit(':').next().unwrap_or(reference);
        let Some(candidates) = self.footprints.get(fp_name) else {
            bail!("missing footprint {reference}")
        };
        let [(fp_path, fp)] = candidates.as_slice() else {
            bail!("ambiguous footprint {reference}")
        };
        let mp = attr("MP").unwrap_or(key);
        let owner = self
            .external_owner
            .clone()
            .unwrap_or_else(|| format!("{}\0{key}", attr("MF").unwrap_or("")));
        let (_, body) = chain.last().context("missing geometry")?;
        let (mut symbols, mut notices) = embedded_symbols(body, mp, &owner, true)?;
        fields::derived(&mut symbols, &chain)?;
        let family = id(&owner, "symbol", "");
        let mounting_hole = symbols.first().is_some_and(|s| s.pins.is_empty());
        let mut footprint =
            footprint::footprint(fp, &owner, &mut notices, mounting_hole, self.placement)?;
        if let Some(maker) = attr("MF").or_else(|| attr("MANUFACTURER")) {
            notices.push(format!("Manufacturer: {maker}"));
        }
        let pin_numbers: std::collections::HashSet<_> = symbols
            .iter()
            .flat_map(|s| &s.pins)
            .map(|p| p.number.as_str())
            .collect();
        for pad in &mut footprint.pads {
            if !pin_numbers.contains(pad.number.as_str()) {
                pad.footprint_only = true;
                notices.push(format!("Footprint pad {} has no source symbol pin. ECO retains the pad without a schematic net unless internally connected.", pad.number));
            }
        }
        // The project resolver requires independent package evidence before
        // returning any such part. Standalone library imports stay strict.
        if self.placement.is_some() {
            footprint.details.unplaced_terminals = pin_numbers
                .iter()
                .filter(|n| !footprint.pads.iter().any(|pad| pad.number == **n))
                .map(|n| n.to_string())
                .collect();
            footprint.details.unplaced_terminals.sort();
        }
        let step_model = self.model(fp, mp, &mut notices)?;
        let spice_models = match self.candidates(key, &mut notices, review) {
            Ok(v) => v,
            Err(e) => {
                notices.push(format!("Simulation model skipped · {e:#}"));
                vec![]
            }
        };
        let mut digest = Sha256::new();
        let mut source_files = std::collections::HashSet::new();
        for bytes in chain
            .iter()
            .filter(|(path, _)| source_files.insert(*path))
            .map(|(path, _)| &self.files[*path])
            .chain(std::iter::once(&self.files[fp_path]))
            .chain(step_model.iter().flat_map(|m| {
                std::iter::once(&m.contents)
                    .chain(m.assets.iter().filter_map(|a| a.contents.as_ref()))
            }))
        {
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        }
        for m in &spice_models {
            notices.push(format!(
                "SPICE · {} · {} · review terminal mapping before simulation",
                m.definition, m.source
            ));
            digest.update(serde_json::to_vec(m)?);
        }
        let origin = ImportOrigin {
            parameters: Default::default(),
            references: Default::default(),
            datasheet_pdf: vec![],
            bodies: vec![],
            spice_models,
            source_notice: None,
            step_model,
            alternate_footprint_ids: vec![],
            provider: "kicad".into(),
            device_key: key.into(),
            revision: format!("{:x}", digest.finalize()),
            prefix: attr("Reference")
                .context("missing Reference property")?
                .into(),
            footprint_id: footprint.id,
        };
        for symbol in &mut symbols {
            symbol.display.placement_value = attr("Value")
                .filter(|v| *v != symbol.name)
                .map(str::to_owned);
            let mut source = origin.clone();
            if symbol.id != family {
                source.step_model = None;
                source.spice_models.clear();
            }
            symbol.import = Some(source);
        }
        let mut iter = symbols.into_iter();
        let part = LibraryPart {
            symbol: iter.next().context("symbol has no units")?,
            other_units: iter.collect(),
            footprint,
            alternates: vec![],
            notices,
        };
        part.validate()?;
        Ok(part)
    }
}

pub(crate) fn embedded_symbols(
    body: &Node,
    mp: &str,
    owner: &str,
    allow_artwork: bool,
) -> Result<(Vec<Symbol>, Vec<String>)> {
    let mut numbers = std::collections::BTreeSet::new();
    let mut modes = std::collections::BTreeSet::new();
    for block in body.children("symbol") {
        let (n, style) = geometry::unit_style(block)?;
        if n > 0 {
            numbers.insert(n);
        }
        if style > 0 {
            modes.insert(style);
        }
    }
    if numbers.is_empty() {
        numbers.insert(1);
    }
    modes.insert(1);
    let mut names = BTreeMap::new();
    if body.children("body_styles").next().is_some() {
        let styles = body.one("body_styles")?;
        if styles.items().len() == 2 && styles.atom(1)? == "demorgan" {
            names.insert(2, "De Morgan".to_owned());
        } else {
            for i in 1..styles.items().len() {
                let name = styles.atom(i)?.trim();
                ensure!(!name.is_empty(), "Empty body style name on {mp}");
                names.insert(u16::try_from(i)?, name.to_owned());
            }
        }
        modes.extend(names.keys().copied());
    }
    let family = id(owner, "symbol", "");
    let multi = numbers.len() > 1 || modes.len() > 1;
    let mut symbols: Vec<Symbol> = Vec::new();
    let mut notices = vec!["Symbol lettering uses Ubuntu Light in place of source fonts. Check spacing, emphasis and unresolved substitutions.".into()];
    ensure!(
        numbers.len() * modes.len() <= 65536,
        "Too many unit and style combinations for {mp}"
    );
    for n in numbers {
        let start = symbols.len();
        for &style in &modes {
            let part_owner = if multi {
                format!("{owner}/unit/{n}/{style}")
            } else {
                owner.to_owned()
            };
            let geometry::SymbolDrawing {
                pins,
                artwork,
                annotations,
                mut display,
                ..
            } = geometry::symbol(body, &part_owner, n, style).map_err(|e| {
                anyhow::anyhow!(
                    "{mp} · unit {n} / body style {style} · {e:#}. Correct the symbol and rescan."
                )
            })?;
            if pins.is_empty() && !multi && allow_artwork {
                display.hardware = Some(hardware_defaults(body, mp)?);
            }
            display.name = names.get(&style).cloned();
            display.placement_value = property(body, "Value")
                .filter(|v| *v != mp)
                .map(str::to_owned);
            for fragment in &display.private_source {
                notices.push(format!("{mp} · unit {n} / body style {style}: private {} retained as source only, unavailable for preview.",fragment.chars().take(64).collect::<String>()));
            }
            if pins.is_empty()
                && artwork.is_empty()
                && annotations.is_empty()
                && multi
                && display.private_artwork.is_empty()
                && display.private_text.is_empty()
                && display.private_source.is_empty()
            {
                notices.push(format!(
                    "{mp} · unit {n} / body style {style} has no primitives. Choose another mode."
                ));
                continue;
            }
            if let Some(normal) = symbols.get(start) {
                for p in &normal.pins {
                    let difference = match pins.iter().find(|q| q.number == p.number) {
                        None => Some("missing".to_owned()),
                        Some(q)
                            if q.name != p.name
                                || q.electrical_type != p.electrical_type
                                || q.hidden != p.hidden
                                || q.hidden_net != p.hidden_net
                                || q.shared != p.shared =>
                        {
                            Some(format!(
                                "{} {:?} differs from {} {:?}",
                                q.name, q.electrical_type, p.name, p.electrical_type
                            ))
                        }
                        _ => None,
                    };
                    if let Some(problem) = difference {
                        notices.push(format!("{mp} · unit {n} / body style {style}, pin {} {problem}. Review before switching.",p.number));
                    }
                }
                for p in pins
                    .iter()
                    .filter(|p| !normal.pins.iter().any(|q| q.number == p.number))
                {
                    notices.push(format!("{mp} · unit {n} / body style {style} adds pin {}. Review before switching.",p.number));
                }
            }
            ensure!(
                !pins.is_empty()
                    || (allow_artwork
                        && !multi
                        && n == 1
                        && modes.len() == 1
                        && !artwork.is_empty()
                        && body.children("pin").next().is_none()
                        && body
                            .children("symbol")
                            .all(|s| s.children("pin").next().is_none())),
                "{mp} · unit {n} / body style {style} has no pins or supported single-unit artwork. Correct and rescan."
            );
            symbols.push(Symbol {
                display,
                view: None,
                unit: multi.then_some(eda_model::schematic::SymbolUnit {
                    family,
                    locked_by_default: body
                        .children("units_locked")
                        .next()
                        .is_some_and(|v| v.atom(1).ok() != Some("no")),
                    number: n,
                    style,
                }),
                id: if symbols.is_empty() {
                    family
                } else {
                    id(&part_owner, "symbol", "")
                },
                name: mp.into(),
                pins,
                artwork,
                annotations,
                pin_name_offset: None,
                import: None,
            });
        }
    }
    let pin_name_offset = body
        .children("pin_names")
        .next()
        .filter(|n| {
            !n.items()
                .iter()
                .any(|v| matches!(v, Node::Atom(a) if a == "hide"))
                && !n.children("hide").any(|h| h.atom(1).ok() != Some("no"))
        })
        .and_then(|n| n.children("offset").next())
        .map(|n| super::librepcb::mm(n.atom(1)?))
        .transpose()?;
    let spec = connections(body, "pin")?;
    if !spec.absent() {
        notices.push(format!(
            "{mp} · Pin Connections {spec:?}. Preserved as internal package connections."
        ));
        notices.extend(
            spec.resolve(
                symbols
                    .iter()
                    .flat_map(|s| s.pins.iter().map(|p| (p.number.as_str(), p.id))),
            )
            .1,
        );
    }
    for symbol in &mut symbols {
        symbol.display.pin_connections = spec.clone();
        symbol.pin_name_offset = pin_name_offset;
    }
    ensure!(!symbols.is_empty(), "symbol has no units");
    Ok((symbols, notices))
}

// A back-side placement stores mirrored local X and swapped layer names.
// Undo both here. The placement mirror then applies exactly once in the PCB.
fn unflip(node: &mut Node) -> Result<()> {
    let Node::List(fields) = node else {
        return Ok(());
    };
    let Some(Node::Atom(tag)) = fields.first() else {
        return Ok(());
    };
    match tag.as_str() {
        "at" | "start" | "end" | "mid" | "center" | "xy" | "offset" => {
            if let Some(Node::Atom(x)) = fields.get_mut(1) {
                *x = (-x.parse::<f64>()?).to_string();
            }
        }
        "layer" | "layers" => {
            for f in fields.iter_mut().skip(1) {
                if let Node::Atom(s) = f {
                    if let Some(rest) = s.strip_prefix("B.") {
                        *s = format!("F.{rest}");
                    } else if let Some(rest) = s.strip_prefix("F.") {
                        *s = format!("B.{rest}");
                    }
                }
            }
        }
        "justify" => fields.retain(|n| !matches!(n,Node::Atom(a) if a=="mirror")),
        "model" => return Ok(()),
        _ => (),
    }
    for f in fields.iter_mut().skip(1) {
        unflip(f)?;
    }
    Ok(())
}
// Placed KiCad rule areas use board coordinates, unlike local pad positions.
// Subtract in source units before rounding to the native grid. Otherwise two
// translated copies can differ by one native unit. unflip handles the side.
fn localize_zone(zone: &mut Node, at: &Node) -> Result<()> {
    let angle =
        eda_model::Angle::import(at.atom(3).unwrap_or("0").parse()?).map_err(anyhow::Error::msg)?;
    let number = |node: &Node, index| -> Result<f64> {
        let raw = node.atom(index)?;
        geometry::mm(raw)?; // Check the same range and syntax as other coordinates.
        Ok(raw.parse()?)
    };
    let (ox, oy) = (number(at, 1)?, number(at, 2)?);
    let mut pts = zone;
    for tag in ["polygon", "pts"] {
        let Node::List(items) = pts else {
            bail!("invalid footprint zone")
        };
        pts = items
            .iter_mut()
            .find(|n| n.atom(0).ok() == Some(tag))
            .with_context(|| format!("missing footprint zone {tag}"))?;
    }
    let Node::List(points) = pts else {
        bail!("invalid keepout polygon")
    };
    for point in points.iter_mut().skip(1) {
        ensure!(point.atom(0)? == "xy", "unsupported curved keepout edge");
        let mut x = number(point, 1)? - ox;
        let mut y = number(point, 2)? - oy;
        // KiCad's positive Y points down. Preserve its nanometre precision.
        if !angle.cardinal() {
            let (s, c) = angle.degrees().to_radians().sin_cos();
            (x, y) = (c * x - s * y, s * x + c * y);
        } else {
            for _ in 0..angle.micro() / 90_000_000 {
                (x, y) = (-y, x);
            }
        }
        let Node::List(pair) = point else {
            unreachable!()
        };
        pair[1] = Node::Atom(format!("{x:.6}"));
        pair[2] = Node::Atom(format!("{y:.6}"));
    }
    Ok(())
}

/// Reduce a placed footprint to local library coordinates. Board net
/// and reference assignments belong to the placement, never to a reusable part.
fn localized_footprint(
    placed: &Node,
    key: &str,
    model: (Option<StepModel>, Vec<String>),
) -> Result<(Package, Node)> {
    let fp_name = placed
        .atom(1)?
        .rsplit(':')
        .next()
        .context("empty footprint name")?;
    ensure!(
        matches!(placed.value("layer")?, "F.Cu" | "B.Cu"),
        "unsupported footprint layer"
    );
    let angle = eda_model::Angle::import(placed.one("at")?.atom(3).unwrap_or("0").parse()?)
        .map_err(anyhow::Error::msg)?;
    let mut items = vec![Node::Atom("footprint".into()), Node::Atom(fp_name.into())];
    for field in placed.items().iter().skip(2) {
        let tag = field.atom(0)?;
        if matches!(
            tag,
            "at" | "path" | "sheetname" | "sheetfile" | "embedded_files"
        ) {
            continue;
        }
        // Placed dimensions have board coordinates. Layout imports each
        // instance independently. Never add them to the reusable part.
        if tag == "dimension" {
            continue;
        }
        // Fixed overlay strings need the absolute angle and original mirror flag
        // to apply keep-upright before reducing to local coordinates.
        if (tag.starts_with("fp_") || tag == "property")
            && field.value("layer").is_ok_and(crate::drawings::supported)
        {
            let mut field = field.clone();
            if placed.value("layer")? == "B.Cu" {
                unflip(&mut field)?;
            }
            if let Node::List(fields) = &mut field {
                for child in fields {
                    if child.atom(0).ok() == Some("at") {
                        let absolute =
                            eda_model::Angle::import(child.atom(3).unwrap_or("0").parse()?)
                                .map_err(anyhow::Error::msg)?;
                        let local = if placed.value("layer")? == "B.Cu" {
                            angle - absolute
                        } else {
                            absolute - angle
                        };
                        if let Node::List(at) = child {
                            at.truncate(3);
                            at.push(Node::Atom(local.to_string()));
                        }
                    }
                }
            }
            items.push(field);
            continue;
        }
        if matches!(tag, "fp_text" | "property")
            && matches!(field.value("layer"), Ok("F.SilkS" | "B.SilkS"))
        {
            items.push(field.clone());
            continue;
        }
        if tag == "pad" {
            protection::pad(field).with_context(|| {
                format!(
                    "Check pad {}.{} fabrication settings",
                    key,
                    field.atom(1).unwrap_or("?")
                )
            })?;
        }
        let mut field = field.clone();
        let bottom = placed.value("layer")? == "B.Cu";
        if tag == "zone" {
            localize_zone(&mut field, placed.one("at")?)?;
        }
        if bottom {
            unflip(&mut field)?;
        }
        if tag == "fp_text"
            && field.atom(1)? == "reference"
            && matches!(field.value("layer")?, "F.Fab" | "B.Fab")
        {
            field.atom(2)?;
            if let Node::List(fields) = &mut field {
                fields[2] = Node::Atom("${REFERENCE}".into());
            }
        }
        if tag == "pad" || tag == "fp_text" {
            let Node::List(children) = &mut field else {
                unreachable!()
            };
            if tag == "pad" {
                let nonplated =
                    matches!(children.get(2), Some(Node::Atom(kind)) if kind == "np_thru_hole");
                if nonplated {
                    ensure!(
                        !children.iter().any(|n| n.atom(0).ok() == Some("net")),
                        "nonplated hole has a net"
                    );
                }
                // Placed tenting belongs to the PCB occurrence. The original pad is
                // validated and read in its physical frame during conversion.
                children.retain(|f| {
                    !matches!(f.atom(0), Ok("net" | "pintype" | "pinfunction"))
                        && (nonplated || !matches!(f.atom(0), Ok("tenting" | "padstack")))
                });
            }
            for child in children {
                if child.atom(0).ok() != Some("at") {
                    continue;
                }
                let absolute = if tag == "pad" {
                    footprint::pad_angle(child)?
                } else {
                    ensure!(child.items().len() >= 3, "invalid footprint text placement");
                    child.atom(3).unwrap_or("0")
                }
                .parse::<f64>()?;
                // Unflipping reflects primitive coordinates. Conjugate the
                // local rotation too, or asymmetric custom pads turn backwards.
                let absolute = eda_model::Angle::import(absolute).map_err(anyhow::Error::msg)?;
                let local = if bottom {
                    angle - absolute
                } else {
                    absolute - angle
                };
                let rotation = Node::Atom(local.to_string());
                let Node::List(at) = child else {
                    unreachable!()
                };
                if at.len() == 3 {
                    at.push(rotation);
                } else {
                    at[3] = rotation;
                }
            }
        }
        items.push(field);
    }
    let footprint = Node::List(items);
    let pkg = Package {
        local_models: Some(model),
        placement: Some((angle.degrees(), placed.scalar("layer")? == "B.Cu")),
        external_owner: Some(format!("placed-kicad/{key}")),
        ..Default::default()
    };

    Ok((pkg, footprint))
}

pub(crate) fn board_footprint(
    placed: &Node,
    key: &str,
    model: (Option<StepModel>, Vec<String>),
    notices: &mut Vec<String>,
) -> Result<eda_model::Footprint> {
    let (pkg, fp) = localized_footprint(placed, key, model)?;
    let hole = placed.children("pad").next().is_some()
        && placed
            .children("pad")
            .all(|p| p.atom(2).ok() == Some("np_thru_hole"));
    let mut result = footprint::footprint(
        &fp,
        pkg.external_owner
            .as_deref()
            .context("Missing footprint owner")?,
        notices,
        hole,
        pkg.placement,
    )?;
    result.details.kicad_id = Some(placed.atom(1)?.into());
    result.details.step = pkg.model(&fp, fp.atom(1)?, notices)?;
    Ok(result)
}

pub(crate) fn placed_part(
    symbol: &Node,
    placed: &Node,
    key: &str,
    model: (Option<StepModel>, Vec<String>),
) -> Result<LibraryPart> {
    let name = symbol.atom(1)?;
    let (mut pkg, footprint) = localized_footprint(placed, key, model)?;
    let fp_name = footprint.atom(1)?.to_owned();
    let mut definition = symbol.clone();
    let Node::List(fields) = &mut definition else {
        unreachable!()
    };
    let prop = fields
        .iter_mut()
        .find(|p| p.atom(0).ok() == Some("property") && p.atom(1).ok() == Some("Footprint"))
        .context("Missing symbol footprint property")?;
    prop.atom(2)
        .context("Missing or invalid symbol Footprint value")?;
    let Node::List(values) = prop else {
        unreachable!()
    };
    values[2] = Node::Atom(fp_name.clone());
    // Use separate identities for board-local modifications to nominally identical packages.
    let sym_file = "embedded.kicad_sym".to_owned();
    let fp_file = "placed.kicad_mod".to_owned();
    pkg.files
        .insert(sym_file.clone(), serde_json::to_string(&definition)?);
    pkg.files
        .insert(fp_file.clone(), serde_json::to_string(&footprint)?);
    pkg.symbols.insert(name.into(), (sym_file, definition));
    pkg.footprints.insert(fp_name, vec![(fp_file, footprint)]);
    let mut part = pkg.resolve(name)?;
    part.footprint.details.kicad_id = Some(placed.atom(1)?.into());
    for unit in std::iter::once(&mut part.symbol).chain(&mut part.other_units) {
        unit.display.fields = fields::read(symbol, &[], None)?;
        unit.import
            .as_mut()
            .context("missing imported symbol origin")?
            .device_key = key.into();
    }
    Ok(part)
}

/// A mechanical BOM item has artwork but no library footprint or terminals.
pub(crate) fn mechanical_symbol(def: &Node) -> Result<Symbol> {
    ensure!(
        def.children("pin").next().is_none()
            && def
                .children("symbol")
                .all(|s| s.children("pin").next().is_none()
                    && geometry::unit_style(s).is_ok_and(|(n, m)| n <= 1 && m <= 1)),
        "Expected pinless single-unit hardware"
    );
    let id = Id::new_v4();
    let drawing = geometry::symbol(def, &id.to_string(), 1, 1)?;
    ensure!(!drawing.artwork.is_empty(), "Missing mechanical artwork");
    Ok(Symbol {
        display: drawing.display,
        view: None,
        id,
        unit: None,
        name: def.atom(1)?.into(),
        pins: drawing.pins,
        artwork: drawing.artwork,
        annotations: drawing.annotations,
        pin_name_offset: None,
        import: None,
    })
}

pub(crate) fn connections(node: &Node, kind: &str) -> Result<eda_model::connections::Connections> {
    let dup = format!("duplicate_{kind}_numbers_are_jumpers");
    let groups = format!("jumper_{kind}_groups");
    let duplicates = if node.children(&dup).next().is_some() {
        Some(match node.scalar(&dup)? {
            "yes" => true,
            "no" => false,
            _ => bail!("Invalid {dup}. Choose yes or no."),
        })
    } else {
        None
    };
    let groups = if node.children(&groups).next().is_some() {
        Some(
            node.one(&groups)?
                .items()
                .iter()
                .skip(1)
                .map(|g| {
                    ensure!(
                        matches!(g, Node::List(_)),
                        "Expected grouped {kind} numbers"
                    );
                    (0..g.items().len())
                        .map(|i| Ok(g.atom(i)?.to_owned()))
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()?,
        )
    } else {
        None
    };
    let mut spec = eda_model::connections::Connections { duplicates, groups };
    spec.normalize();
    Ok(spec)
}

/// Normalize KiCad's legacy virtual attribute before either library or PCB use.
pub(crate) fn footprint_attrs(fp: &Node) -> Result<std::collections::BTreeSet<&str>> {
    let mut flags = std::collections::BTreeSet::new();
    if fp.children("attr").next().is_some() {
        let attr = fp.one("attr")?;
        for i in 1..attr.items().len() {
            let flag = attr.atom(i)?;
            ensure!(
                matches!(
                    flag,
                    "virtual"
                        | "through_hole"
                        | "smd"
                        | "board_only"
                        | "exclude_from_bom"
                        | "exclude_from_pos_files"
                        | "allow_missing_courtyard"
                        | "dnp"
                        | "allow_soldermask_bridges"
                ),
                "Unknown footprint attribute {flag} on {}",
                fp.atom(1)?
            );
            ensure!(flags.insert(flag), "Duplicate footprint attr {flag}");
        }
        if flags.contains("virtual") {
            flags.extend(["exclude_from_bom", "exclude_from_pos_files"]);
        }
    }
    Ok(flags)
}

fn hardware_defaults(body: &Node, mp: &str) -> Result<eda_model::schematic::HardwareDefaults> {
    let flag = |key: &str| -> Result<Option<bool>> {
        if body.children(key).next().is_none() {
            return Ok(None);
        }
        match body.scalar(key)? {
            "yes" => Ok(Some(true)),
            "no" => Ok(Some(false)),
            _ => bail!("Invalid {key} on {mp}. Expected yes or no."),
        }
    };
    Ok(eda_model::schematic::HardwareDefaults {
        in_bom: flag("in_bom")?,
        in_pos_files: flag("in_pos_files")?,
        dnp: flag("dnp")?,
        on_board: flag("on_board")?,
        exclude_from_sim: flag("exclude_from_sim")?,
    })
}

pub(crate) fn local_package(doc: &Node) -> Result<eda_model::Footprint> {
    footprint::footprint(doc, "corroboration", &mut vec![], false, None)
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::mechanical::Placement;

    #[test]
    fn placed_back_model_uses_kicad_y_flip_before_board_rotation() {
        let model =
            Node::parse("(model audit.step (offset (xyz 3 -3 1)) (rotate (xyz 0 0 90)))").unwrap();
        let mut c = eda_model::BoardComponent {
            placement: None,
            standalone: None,
            hardware: None,
            kicad_id: None,
            fab_references: None,
            connections: Default::default(),
            condensed: false,
            position: Default::default(),
            rotation: 0.into(),
            bottom: true,
            designator: "D1".into(),
            id: Id::new_v4(),
            source_component_id: Id::new_v4(),
            footprint_id: Id::new_v4(),
            swap_enabled: None,
            pending_gate_swap: None,
            legend: None,
        };
        let placement = Placement::parse(&model_transform(&model, true).unwrap()).unwrap();
        for (angle, expected) in [(0, [5., 4., -5.6]), (90, [-4., 5., -5.6])] {
            c.rotation = angle.into();
            let point = placement.mounted(&c, 1.6, [1., 2., 3.]);
            for (actual, want) in point.into_iter().zip(expected) {
                assert!((actual - want).abs() < 1e-9);
            }
        }
    }
}

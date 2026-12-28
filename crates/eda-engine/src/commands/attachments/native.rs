//! Construct a complete candidate before any publication. Document identity,
//! source ownership and panel ordering are independent of compiler order.
use super::*;
use DocumentKind::*;
use eda_format::{cfb, model_codec as codec};

pub use eda_format::project_io::kind;
pub(super) fn identity(k: DocumentKind, path: &Path) -> Result<Id> {
    Ok(match k {
        ActiveBom => project_io::parse_bom(&fs::read(path)?)?.id,
        Drawing => serde_json::from_slice::<eda_model::project::DrawingFile>(&fs::read(path)?)?.id,
        OutputJob => manifest::parse_output_job(&fs::read_to_string(path)?)?.id,
        _ => cfb::read(path)?.id,
    })
}
fn adopt_sheet(
    s: &mut ProjectState,
    path: &Path,
    library_base: u64,
    owner: Option<&ProjectState>,
    notes: &mut Vec<String>,
) -> Result<()> {
    let doc = cfb::read(path)?;
    let mut sch = codec::decode_schematic(&doc)?;
    ensure!(
        sch.sheets.len() == 1 && sch.sheets[0].file.is_none() && sch.sheets[0].symbols.is_empty(),
        "Choose an independent sheet without parent or child links"
    );
    ensure!(
        sch.document(doc.id).as_ref() == Some(&sch),
        "Foreign sheet references"
    );
    let mut isolated = crate::fixture::project_only("");
    isolated.schematic = sch.clone();
    let (_, mut defs) = crate::free_symbols::decode(&isolated, &doc)?;
    if let Some(owner) = owner {
        let name = owner
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == SymbolLibrary)
            .and_then(|d| Path::new(&d.path).file_name())
            .context("Missing symbol library")?
            .to_string_lossy();
        for c in &sch.components {
            let sym = owner
                .symbols
                .symbols
                .iter()
                .find(|x| x.id == c.symbol_id)
                .context("Missing source definition")?;
            if let Some(fp) = c.footprint_id {
                let source = owner
                    .footprints
                    .footprints
                    .iter()
                    .find(|x| x.id == fp)
                    .context("Missing source footprint")?;
                ensure!(
                    s.footprints.footprints.contains(source),
                    "{} requires the matching local footprint {}",
                    c.designator,
                    source.name
                );
            }
            // A prior independent acquisition remains attributed to its
            // original library when this sheet moves to a third project.
            let def = if let Some(raw) = owner
                .manifest
                .extensions
                .get("extension.free_source")
                .and_then(|m| m.get(&sym.id.to_string()))
            {
                let source = serde_json::from_str::<String>(raw)?;
                let (id, basename) = source
                    .split_once(" · ")
                    .context("Invalid symbol attribution")?;
                crate::free_symbols::Definition::new(id.parse()?, basename, sym)
            } else {
                crate::free_symbols::Definition::new(owner.symbols.id, &name, sym)
            };
            def.validate()?;
            ensure!(
                defs.get(&sym.id).is_none_or(|x| x.symbol == def.symbol),
                "Stale embedded symbol {}",
                sym.name
            );
            defs.entry(sym.id).or_insert(def);
        }
    }
    let mut defs: Vec<_> = defs.into_values().collect();
    defs.sort_by_key(|d| d.symbol.id);
    for def in defs {
        let id = def.symbol.id;
        let name = &def.symbol.name;
        let source = serde_json::to_string(&format!("{} · {}", def.library, def.basename))?;

        if let Some(peer) = s.symbols.symbols.iter().find(|x| x.id == id) {
            ensure!(
                crate::free_symbols::Definition::new(def.library, &def.basename, peer) == def,
                "Divergent definition for {name} · {id}"
            );
            notes.push(format!("Reuse {name} · {id}"));
        } else {
            notes.push(format!(
                "New project symbol · {name} · {id} · {} · unbound",
                def.basename
            ));
            s.manifest
                .extensions
                .entry("extension.local_symbols".into())
                .or_default()
                .insert(
                    id.to_string(),
                    serde_json::to_string(&serde_json::to_string(&(
                        library_base,
                        s.symbols.symbols.len(),
                        &def.symbol,
                    ))?)?,
                );
            s.symbols.symbols.push(def.symbol);
        }
        s.manifest
            .extensions
            .entry("extension.free_source".into())
            .or_default()
            .entry(id.to_string())
            .or_insert(source);
    }
    // The ordinary loader also accepts pending ECO and explicit swaps.
    // During transfer, prove each incoming terminal against the proposed
    // libraries before trusting its IDs. Reject unresolved remaps intact.
    let mut bindings = std::collections::HashMap::new();
    for b in &sch.bindings {
        bindings
            .entry((b.component_id, b.symbol_pin_id))
            .or_insert_with(Vec::new)
            .push(b.footprint_pad_id);
    }
    for c in &sch.components {
        let symbol = s
            .symbols
            .symbols
            .iter()
            .find(|sym| sym.id == c.symbol_id)
            .with_context(|| {
                format!(
                    "Missing symbol for {} · select its library pair",
                    c.designator
                )
            })?;
        if let Some(id) = c.footprint_id {
            let fp = s
                .footprints
                .footprints
                .iter()
                .find(|f| f.id == id)
                .with_context(|| {
                    format!(
                        "Missing footprint for {} · select its library pair",
                        c.designator
                    )
                })?;
            let mut used = HashSet::new();
            for pin in &symbol.pins {
                let mut expected = Vec::new();
                for number in pin.pad_numbers() {
                    let count = expected.len();
                    expected.extend(
                        fp.pads
                            .iter()
                            .filter(|p| !p.footprint_only && p.number == *number)
                            .map(|p| p.id),
                    );
                    ensure!(
                        expected.len() > count && !number.trim().is_empty() && used.insert(number),
                        "{} pin {} · no unique electrical terminal in {}",
                        c.designator,
                        number,
                        fp.name
                    );
                }
                if let Some(actual) = bindings.get_mut(&(c.id, pin.id)) {
                    actual.sort_unstable();
                    expected.sort_unstable();
                    ensure!(
                        *actual == expected,
                        "{} pin {} · incompatible or swapped binding in {}. Resolve the mapping before transfer",
                        c.designator,
                        pin.number,
                        fp.name
                    );
                }
            }
        }
        ensure!(
            !s.schematic
                .components
                .iter()
                .any(|p| p.physical_id() == c.physical_id()),
            "Package already belongs to another sheet · {}",
            c.designator
        );
    }
    if s.schematic.id.is_nil() {
        s.schematic = sch;
    } else {
        anyhow::ensure!(
            s.manifest.automatic_root().is_some()
                || s.schematic.sheets.iter().all(|p| p.symbols.is_empty()),
            "Cannot convert an existing explicit hierarchy to Automatic scope"
        );
        s.manifest.set_automatic(Some(s.schematic.id));
        sch.sheets[0].file = Some((doc.id, doc.revision));
        s.schematic.replace_document(doc.id, Some(sch));
    }
    Ok(())
}
// When a pair leaves the project, keep its manifest-only records dormant.
// Both IDs and the bytes of both library generations must match on return.
fn detached(symbols: Id, footprints: Id) -> String {
    format!("extension.detached_pair.{symbols}.{footprints}")
}
const SUPPLEMENTS: [&str; 2] = ["extension.local_symbols", "extension.free_source"];

pub(super) fn add(
    s: &mut ProjectState,
    root: &Path,
    mut files: Vec<(DocumentKind, PathBuf, String)>,
    sources: &std::collections::HashMap<PathBuf, ProjectState>,
    notes: &mut Vec<String>,
    generated: &mut Vec<(String, Vec<u8>)>,
) -> Result<()> {
    let m = &mut s.manifest;
    ensure!(
        m.has(SymbolLibrary) == m.has(FootprintLibrary),
        "Select the schematic and PCB libraries together"
    );
    let create = (m.has(Schematic) || m.has(Pcb)) && !m.has(SymbolLibrary);
    if create {
        let mut seed = crate::fixture::empty_project(&m.name);
        seed.manifest
            .documents
            .retain(|d| matches!(d.kind, SymbolLibrary | FootprintLibrary));
        seed.manifest.update_membership();
        m.documents.extend(seed.manifest.documents);
        m.sync_display_order();
        s.symbols = seed.symbols;
        s.footprints = seed.footprints;
    }
    // Undo can advance the session revision while restoring clean library
    // contents. Bind the supplement to the actual file generation.
    let mut library_base = if !create
        && !files.iter().any(|(k, _, _)| *k == SymbolLibrary)
        && files.iter().any(|(k, _, _)| *k == Schematic)
    {
        let d = m
            .documents
            .iter()
            .find(|d| d.kind == SymbolLibrary)
            .context("Missing symbol library")?;
        cfb::read(&root.join(&d.path))?.revision
    } else {
        s.symbols.revision
    };
    if files.iter().any(|(k, _, _)| *k == SymbolLibrary) {
        let id = |k| m.documents.iter().find(|d| d.kind == k).unwrap().id;
        let prefix = detached(id(SymbolLibrary), id(FootprintLibrary));
        if let Some(stamps) = m.extensions.remove(&prefix) {
            for (k, path, _) in &files {
                if matches!(k, SymbolLibrary | FootprintLibrary) {
                    ensure!(
                        stamps.get(&format!("{k:?}"))
                            == Some(&format!("\"{}\"", digest(&fs::read(path)?))),
                        "{} · restore the matching library pair before reattaching project symbols",
                        path.display()
                    );
                }
            }
            for key in SUPPLEMENTS {
                if let Some(values) = m.extensions.remove(&format!("{prefix}.{key}")) {
                    m.extensions.insert(key.into(), values);
                }
            }
            notes
                .push("Restore project-local symbols and attribution for this library pair".into());
        }
    }
    files.sort_by_key(|(k, _, _)| *k == Schematic);
    for (k, path, name) in files {
        ensure!(
            matches!(k, Schematic | Drawing | OutputJob)
                || s.manifest.documents.iter().filter(|d| d.kind == k).count() == 1,
            "Only one {k:?} is supported · {name}"
        );
        let mut install = || -> Result<()> {
            match k {
                Schematic => adopt_sheet(s, &path, library_base, sources.get(&path), notes)?,
                SymbolLibrary => {
                    s.symbols = codec::decode_symbols(&cfb::read(&path)?)?;
                    library_base = s.symbols.revision;
                    project_io::apply_symbol_supplement(&s.manifest, &mut s.symbols)?;
                }
                FootprintLibrary => s.footprints = codec::decode_footprints(&cfb::read(&path)?)?,
                Pcb => s.pcb = codec::decode_pcb(&cfb::read(&path)?)?,
                ActiveBom => s.active_bom = Some(project_io::parse_bom(&fs::read(&path)?)?),
                OutputJob => {
                    let job = manifest::parse_output_job(&fs::read_to_string(&path)?)?;
                    notes.push(format!(
                        "{name} · {} · revision {} · review project data sources",
                        job.id, job.revision
                    ));
                    s.install_job(job);
                }
                Drawing => {
                    let file: eda_model::project::DrawingFile =
                        serde_json::from_slice(&fs::read(&path)?)?;
                    s.drawings.insert(file.id, file);
                }
            }
            Ok(())
        };
        install().with_context(|| name.clone())?;
    }
    if create {
        let mut seed = s.clone();
        seed.manifest
            .documents
            .retain(|d| matches!(d.kind, SymbolLibrary | FootprintLibrary));
        seed.manifest.sync_display_order();
        seed.manifest.update_membership();
        let tmp = tempfile::tempdir()?;
        for (p, b) in project_io::render_starter(&tmp.path().join("seed.cfproj"), &seed)? {
            if kind(&p).is_some() {
                let name = p.file_name().unwrap().to_str().unwrap().to_string();
                notes.push(format!("Create local library · {name}"));
                generated.push((name, b));
            }
        }
        s.manifest.extensions.remove("extension.local_symbols");
    }
    Ok(())
}
pub(super) fn remove(
    s: &mut ProjectState,
    old: &Manifest,
    root: &Path,
    notes: &mut Vec<String>,
) -> Result<()> {
    let m = &mut s.manifest;
    let keep = |id| m.documents.iter().any(|d| d.id == id);
    s.drawings.retain(|id, _| keep(*id));
    if !m.has(Pcb) {
        s.pcb = Default::default();
    }
    if !m.has(ActiveBom) {
        s.active_bom = None;
    }
    ensure!(
        !m.has(OutputJob) || old.primary_job().is_some_and(keep),
        "Keep the primary Output Job until all other jobs are removed"
    );
    s.other_jobs.retain(|id, _| keep(*id));
    s.unavailable_jobs.retain(|id, _| keep(*id));
    if !m.has(OutputJob) {
        s.output_job = Default::default();
    }
    ensure!(
        m.has(SymbolLibrary) == m.has(FootprintLibrary),
        "Remove the library pair together"
    );
    if !m.has(SymbolLibrary) {
        ensure!(
            !m.has(Schematic) && !m.has(Pcb),
            "Library pair required by schematic or PCB"
        );
        if SUPPLEMENTS
            .iter()
            .any(|key| m.extensions.contains_key(*key))
        {
            let prefix = detached(s.symbols.id, s.footprints.id);
            let mut stamps = std::collections::BTreeMap::new();
            for d in &old.documents {
                if matches!(d.kind, SymbolLibrary | FootprintLibrary) {
                    stamps.insert(
                        format!("{:?}", d.kind),
                        format!("\"{}\"", digest(&fs::read(root.join(&d.path))?)),
                    );
                }
            }
            m.extensions.insert(prefix.clone(), stamps);
            for key in SUPPLEMENTS {
                if let Some(values) = m.extensions.remove(key) {
                    m.extensions.insert(format!("{prefix}.{key}"), values);
                }
            }
            notes.push("Project-local symbols and attribution stay in the project. Re-add these exact library files to restore them.".into());
        }
        s.symbols = Default::default();
        s.footprints = Default::default();
    } else if !m.has(Schematic) && !m.has(Pcb) {
        notes.push(
            "Keep the project library pair. Use Libraries → Remove All to detach it separately."
                .into(),
        );
    }
    let sch = &mut s.schematic;
    let removed: HashSet<_> = sch
        .sheets
        .iter()
        .map(|p| sch.file_id(p))
        .filter(|&id| !keep(id))
        .collect();
    if !removed.is_empty() {
        ensure!(
            sch.sheets.iter().all(|p| p.symbols.is_empty()),
            "Resolve parent and child sheet dependencies first"
        );
        for id in removed {
            sch.replace_document(id, None);
        }
        if !m.has(Schematic) {
            *sch = Default::default();
            m.set_automatic(None);
        } else if !keep(sch.id) {
            let page = sch.sheets.first_mut().context("Missing primary sheet")?;
            (sch.id, sch.revision) = page.file.take().context("Invalid independent sheet")?;
            m.set_automatic(Some(sch.id));
        }
        if sch.sheets.len() == 1 && sch.sheets[0].ports.is_empty() {
            m.set_automatic(None);
        }
    }
    Ok(())
}
pub(super) fn dependencies(
    old: &ProjectState,
    s: &ProjectState,
    notes: &mut Vec<String>,
) -> Result<()> {
    let m = &s.manifest;
    if m.has(SymbolLibrary) {
        let names = m
            .documents
            .iter()
            .filter(|d| matches!(d.kind, SymbolLibrary | FootprintLibrary))
            .map(|d| d.path.as_str())
            .collect::<Vec<_>>();
        notes.push(format!("Local library pair · {}", names.join(" + ")));
    }
    ensure!(
        s.drawings.is_empty() || m.has(Pcb),
        "Drawings require a PCB"
    );
    ensure!(
        s.active_bom.is_none() || m.has(Schematic),
        "ActiveBOM requires a schematic"
    );
    if old.schematic != s.schematic {
        let mut names = std::collections::HashMap::new();
        for c in &s.schematic.components {
            ensure!(
                names
                    .insert(c.designator.to_lowercase(), c.physical_id())
                    .is_none_or(|p| p == c.physical_id()),
                "Conflicting package designator {} · annotate the source before adding",
                c.designator
            );
        }
    }
    for c in &s.pcb.components {
        ensure!(
            s.schematic
                .components
                .iter()
                .any(|d| (d.physical_id() == c.source_component_id
                    || d.id == c.source_component_id)
                    && (old.pcb.id == s.pcb.id
                        || (d.footprint_id == Some(c.footprint_id)
                            && d.designator == c.designator))),
            "PCB requires schematic component {}",
            c.source_component_id
        );
    }
    if old.pcb.id != s.pcb.id {
        let lands: std::collections::HashMap<_, _> = s
            .footprints
            .footprints
            .iter()
            .flat_map(|fp| fp.pads.iter().map(|pad| (pad.id, &pad.number)))
            .collect();
        for pad in &s.pcb.pads {
            ensure!(
                lands.get(&pad.footprint_pad_id) == Some(&&pad.number),
                "PCB pad {} · number differs from its footprint definition",
                pad.number
            );
        }
    }
    for v in m.variants.values() {
        ensure!(
            v.parts.keys().all(|id| s
                .schematic
                .components
                .iter()
                .any(|c| c.physical_id() == *id || c.id == *id)),
            "Variant {} needs missing components",
            v.name
        );
    }
    for r in &s.pcb.applied_constraints {
        ensure!(
            r.scope_kind != "project" || r.scope_id == m.id,
            "PCB rule {} requires its original project",
            r.rule_id
        );
    }
    if m.has(OutputJob) {
        s.output_job.check_layout().map_err(anyhow::Error::msg)?;
        for (p, job) in crate::release::profiles(s) {
            let name = &job.name;
            if old.job(job.id) != s.job(job.id) {
                crate::outputs::validate_inputs(s, &p, job)?;
            }
            crate::release::check_copies(&p.copies)?;
            for n in &p.copies {
                ensure!(
                    m.attachments.values().any(|v| v == n) || old.job(job.id).is_some(),
                    "Add Copy Files input {n} with job {name}"
                );
            }
            for id in p.publication.variants.values().flatten() {
                ensure!(m.variants.contains_key(id), "Missing variant in {name}");
            }
        }
        ensure!(
            s.output_job
                .variant_id
                .is_none_or(|id| m.variants.contains_key(&id)),
            "Missing job variant"
        );
    }
    if old.drawings.len() > s.drawings.len() {
        crate::publishing::check_drawing_removal(s, |id| {
            old.drawings.contains_key(id) && !s.drawings.contains_key(id)
        })?;
    }
    let book = crate::publishing::Book::read(s)?;
    if old.drawings.len() > s.drawings.len() {
        book.check()?;
    }
    for d in &book.documents {
        ensure!(
            old.drawings.contains_key(&d.id) || !d.stale(s),
            "Drawing {} needs its matching source board and schematic",
            d.title
        );
    }
    project_io::validate_project(s)?;
    if s.schematic != old.schematic || s.pcb != old.pcb {
        crate::requirements::validate_source(s).map_err(anyhow::Error::msg)?;
        if m.has(Pcb) {
            crate::requirements::board(s).map_err(anyhow::Error::msg)?;
        }
    }
    if old.schematic != s.schematic {
        for (label, state) in [("Before", old), ("After", s)] {
            let scope = if state.manifest.automatic_root().is_none() {
                "Original"
            } else if crate::connectivity::automatic_hierarchy(state) {
                "Automatic · Hierarchical"
            } else if state.schematic.sheets.iter().any(|p| !p.ports.is_empty()) {
                "Automatic · Flat"
            } else {
                "Automatic · Global"
            };
            let nets = crate::connectivity::compile(state);
            notes.push(format!("{label} · {scope} · {} nets", nets.len()));
            for n in nets {
                if !n.names.is_empty() {
                    notes.push(format!(
                        "{} · {}",
                        n.names.join("/"),
                        n.pins
                            .iter()
                            .map(|p| format!(
                                "{}.{}",
                                state
                                    .schematic
                                    .components
                                    .iter()
                                    .find(|c| c.id == p.component_id)
                                    .map_or("?", |c| &c.designator),
                                p.number
                            ))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
        }
    }
    Ok(())
}

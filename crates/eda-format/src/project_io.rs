mod session;
use crate::FormatError;
use crate::cfb;
use crate::history;
use crate::manifest::{parse_output_job, parse_project, write_output_job, write_project};
use crate::model_codec::{
    decode_footprints, decode_pcb, decode_schematic, decode_symbols, encode_footprints, encode_pcb,
    encode_schematic, encode_symbols, preserve_unknown,
};
use eda_model::Id;
use eda_model::{DocumentKind, DocumentRef, ProjectState};
use serde::{Deserialize, Serialize};
pub use session::SessionSaves;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub fn kind(path: &Path) -> Option<DocumentKind> {
    use crate::native::*;
    use DocumentKind::*;
    Some(match suffix(path)? {
        SHEET => Schematic,
        BOARD => Pcb,
        SYMBOLS => SymbolLibrary,
        FOOTPRINTS => FootprintLibrary,
        BOM => ActiveBom,
        DRAWING => Drawing,
        JOB => OutputJob,
        _ => return None,
    })
}

fn document_path(root: &Path, doc: &DocumentRef, must_exist: bool) -> Result<PathBuf, FormatError> {
    let path = root.join(&doc.path);
    if must_exist || path.exists() || path.is_symlink() {
        let actual = path.canonicalize().map_err(|error| {
            std::io::Error::new(
                error.kind(),
                format!("Cannot access {}: {error}", path.display()),
            )
        })?;
        let root = root.canonicalize()?;
        if !actual.starts_with(root) {
            return Err(FormatError::Invalid(
                "document symlink escapes project".into(),
            ));
        }
    } else {
        let root = root.canonicalize()?;
        let mut ancestor = path
            .parent()
            .ok_or_else(|| FormatError::Invalid("document parent".into()))?;
        while !ancestor.exists() {
            ancestor = ancestor
                .parent()
                .ok_or_else(|| FormatError::Invalid("document parent".into()))?;
        }
        if !ancestor.canonicalize()?.starts_with(root) {
            return Err(FormatError::Invalid(
                "document parent symlink escapes project".into(),
            ));
        }
    }
    Ok(path)
}

pub fn parse_bom(bytes: &[u8]) -> Result<eda_model::bom::Document, FormatError> {
    let d: eda_model::bom::Document = serde_json::from_slice(bytes)
        .map_err(|e| FormatError::Invalid(format!("Invalid ActiveBOM: {e}")))?;
    validate_bom(&d)?;
    Ok(d)
}
fn validate_bom(d: &eda_model::bom::Document) -> Result<(), FormatError> {
    if d.format_version != 1 || d.id.is_nil() || d.revision == u64::MAX {
        return Err(FormatError::Invalid(
            "Invalid ActiveBOM identity, revision or format".into(),
        ));
    }
    d.settings.validate().map_err(FormatError::Invalid)
}
fn read_drawing(path: &Path) -> Result<eda_model::project::DrawingFile, FormatError> {
    parse_drawing(&fs::read(path)?)
}

fn parse_drawing(bytes: &[u8]) -> Result<eda_model::project::DrawingFile, FormatError> {
    serde_json::from_slice(bytes).map_err(|e| FormatError::Invalid(e.to_string()))
}
pub fn load_project(manifest_path: &Path) -> Result<ProjectState, FormatError> {
    preview_member(manifest_path, None)
}
/// Validate a historical member in the complete current project before publication.
pub fn preview_member(
    manifest_path: &Path,
    replacement: Option<(Id, &[u8])>,
) -> Result<ProjectState, FormatError> {
    ensure_recovery_clear(manifest_path)?;
    let manifest = parse_project(&fs::read_to_string(manifest_path)?)?;
    let root = manifest_path
        .parent()
        .ok_or_else(|| FormatError::Invalid("project folder".into()))?;
    decode_snapshot(manifest, Some(root), false, |d| {
        Ok(replacement.filter(|(id, _)| *id == d.id).map(|(_, b)| b))
    })
}
/// Decode a complete in-memory set without consulting a damaged working tree.
pub fn recovery_snapshot(
    manifest: eda_model::Manifest,
    files: &std::collections::BTreeMap<String, Vec<u8>>,
) -> Result<ProjectState, FormatError> {
    decode_snapshot(manifest, None, false, |d| {
        files
            .get(&d.path)
            .map(|b| Some(b.as_slice()))
            .ok_or_else(|| FormatError::Invalid(format!("Missing {}", d.path)))
    })
}
/// Only for the desktop repair owner. Retain the complete manifest and decode
/// present payloads, but defer cross-document checks until every role is back.
pub fn inspection_snapshot(path: &Path) -> Result<ProjectState, FormatError> {
    ensure_recovery_clear(path)?;
    let manifest = parse_project(&fs::read_to_string(path)?)?;
    decode_snapshot(manifest, Some(path.parent().unwrap()), true, |_| Ok(None))
}
fn decode_snapshot<'a>(
    manifest: eda_model::Manifest,
    root: Option<&Path>,
    inspection: bool,
    replacement: impl Fn(&DocumentRef) -> Result<Option<&'a [u8]>, FormatError>,
) -> Result<ProjectState, FormatError> {
    let mut schematic = None;
    let mut children = Vec::new();
    let mut pcb = None;
    let mut symbols = None;
    let mut footprints = None;
    let mut drawings = std::collections::BTreeMap::new();
    let mut active_bom = None;
    let mut output_job = None;
    let mut other_jobs = std::collections::BTreeMap::new();
    let mut unavailable_jobs = std::collections::BTreeMap::new();
    let primary = manifest.primary_job();
    let mut replacing_job = false;
    let mut resolved_paths = HashSet::new();
    for reference in &manifest.documents {
        let path = if let Some(root) = root {
            if reference.kind == DocumentKind::OutputJob
                && !root.join(&reference.path).try_exists()?
            {
                crate::recovery::safe(&root.join(&reference.path))
                    .map_err(|e| FormatError::Invalid(e.to_string()))?;
                unavailable_jobs.insert(reference.id, "Missing".to_string());
                continue;
            }
            if inspection {
                let file = root.join(&reference.path);
                crate::recovery::safe(&file).map_err(|e| FormatError::Invalid(e.to_string()))?;
                if !file.try_exists()? {
                    continue;
                }
            }
            let path = document_path(root, reference, true)?;
            if !resolved_paths.insert(path.canonicalize()?) {
                return Err(FormatError::Invalid(
                    "two documents resolve to the same file".into(),
                ));
            }
            path
        } else {
            PathBuf::from(&reference.path)
        };
        let alternate = replacement(reference)?;
        let native = || match alternate {
            Some(bytes) => cfb::read_bytes(bytes),
            None => cfb::read(&path),
        };
        match reference.kind {
            DocumentKind::Schematic => {
                let doc = native()?;
                if doc.id != reference.id {
                    return Err(FormatError::Invalid("schematic ID mismatch".into()));
                }
                let mut model = decode_schematic(&doc)?;
                if manifest.automatic_root().is_some_and(|id| id != doc.id) {
                    if model.sheets.len() != 1 || model.sheets[0].file.is_some() {
                        return Err(FormatError::Invalid(
                            "Expected an independent schematic".into(),
                        ));
                    }
                    model.sheets[0].file = Some((doc.id, doc.revision));
                }
                if model.sheets.iter().any(|s| s.file.is_some()) {
                    if model.sheets.len() != 1
                        || model.sheets[0].file != Some((doc.id, doc.revision))
                    {
                        return Err(FormatError::Invalid("child document ownership".into()));
                    }
                    children.push(model);
                } else if schematic.replace(model).is_some() {
                    return Err(FormatError::Invalid("multiple root schematics".into()));
                }
            }
            DocumentKind::Pcb => {
                let doc = native()?;
                if doc.id != reference.id {
                    return Err(FormatError::Invalid("PCB ID mismatch".into()));
                }
                if pcb.replace(decode_pcb(&doc)?).is_some() {
                    return Err(FormatError::Invalid("multiple PCBs".into()));
                }
            }
            DocumentKind::SymbolLibrary => {
                let doc = native()?;
                if doc.id != reference.id {
                    return Err(FormatError::Invalid("symbol library ID mismatch".into()));
                }
                if symbols.replace(decode_symbols(&doc)?).is_some() {
                    return Err(FormatError::Invalid(
                        "multiple symbol libraries not yet supported".into(),
                    ));
                }
            }
            DocumentKind::FootprintLibrary => {
                let doc = native()?;
                if doc.id != reference.id {
                    return Err(FormatError::Invalid("footprint library ID mismatch".into()));
                }
                if footprints.replace(decode_footprints(&doc)?).is_some() {
                    return Err(FormatError::Invalid(
                        "multiple footprint libraries not yet supported".into(),
                    ));
                }
            }
            DocumentKind::ActiveBom => {
                active_bom = Some(match alternate {
                    Some(bytes) => parse_bom(bytes)?,
                    None => parse_bom(&fs::read(path)?)?,
                });
            }
            DocumentKind::Drawing => {
                let doc = match alternate {
                    Some(bytes) => serde_json::from_slice(bytes)
                        .map_err(|e| FormatError::Invalid(e.to_string()))?,
                    None => read_drawing(&path)?,
                };
                if doc.id != reference.id || drawings.insert(reference.id, doc).is_some() {
                    return Err(FormatError::Invalid("drawing ID mismatch".into()));
                }
            }
            DocumentKind::OutputJob => {
                replacing_job |= alternate.is_some();
                let read = || -> Result<_, FormatError> {
                    let job = match alternate {
                        Some(bytes) => parse_output_job(
                            std::str::from_utf8(bytes)
                                .map_err(|e| FormatError::Invalid(e.to_string()))?,
                        )?,
                        None => parse_output_job(&fs::read_to_string(&path)?)?,
                    };
                    if alternate.is_none()
                        && job.revision < manifest.job_revision_floor(reference.id)
                    {
                        return Err(FormatError::Invalid("Stale output job revision".into()));
                    }
                    if job.id != reference.id || job.revision == u64::MAX {
                        return Err(FormatError::Invalid(
                            "Output job identity or revision mismatch".into(),
                        ));
                    }
                    Ok(job)
                };
                match read() {
                    Ok(j) if primary == Some(j.id) => output_job = Some(j),
                    Ok(j) => {
                        other_jobs.insert(j.id, j);
                    }
                    Err(e) if alternate.is_none() => {
                        unavailable_jobs.insert(reference.id, format!("Incompatible · {e}"));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
    // Neither registration order nor the default file proves profile ownership.
    // Only a legacy implicit profile derives its ID from its document. Reviewed
    // substitutions must pass full validation instead of silently losing files.
    if root.is_some() && !inspection && !replacing_job {
        let mut owners = std::collections::HashMap::new();
        for j in output_job.iter().chain(other_jobs.values()) {
            let active = j.layout.as_ref().map_or(j.id, |l| l.active.id);
            for profile in std::iter::once(active).chain(
                j.layout
                    .iter()
                    .flat_map(|l| l.inactive.iter().map(|(p, _)| p.id)),
            ) {
                let owner = (j.id, j.layout.is_none());
                if let Some(other) = owners.insert(profile, owner) {
                    for (id, implicit) in [other, owner] {
                        if !implicit {
                            unavailable_jobs
                                .insert(id, "Incompatible · Duplicate output profile ID".into());
                        }
                    }
                }
            }
        }
        output_job = output_job.filter(|j| !unavailable_jobs.contains_key(&j.id));
        other_jobs.retain(|id, _| !unavailable_jobs.contains_key(id));
    }
    if !manifest.valid_membership()
        || (!inspection && manifest.has(DocumentKind::Schematic) && schematic.is_none())
    {
        return Err(FormatError::Invalid(
            "Missing root or inconsistent project membership".into(),
        ));
    }
    let mut schematic = schematic.unwrap_or_default();
    if !inspection
        && !children.is_empty()
        && schematic.document(schematic.id).as_ref() != Some(&schematic)
    {
        return Err(FormatError::Invalid(
            "objects outside root schematic document".into(),
        ));
    }
    for doc in children {
        // Each file must own the objects it contributes; a foreign sheet reference
        // cannot become valid merely because the project also contains that page.
        let projected = doc.document(doc.id);
        if projected.as_ref() != Some(&doc) {
            return Err(FormatError::Invalid(
                "objects outside schematic document".into(),
            ));
        }
        schematic.replace_document(doc.id, Some(doc));
    }
    let mut symbols = symbols.unwrap_or_default();
    apply_symbol_supplement(&manifest, &mut symbols)?;
    let mut state = ProjectState {
        manifest,
        schematic,
        pcb: pcb.unwrap_or_default(),
        symbols,
        footprints: footprints.unwrap_or_default(),
        drawings,
        active_bom,
        other_jobs,
        unavailable_jobs,
        output_job: output_job.unwrap_or_default(),
    };
    bind_legacy_variations(&mut state.manifest, &state.schematic)?;
    if !inspection {
        validate_project(&state)?;
    }
    Ok(state)
}

/// Legacy overrides address the original package by ID. Capture its original
/// sheet-symbol chain while the snapshot still describes the saved hierarchy.
/// Never bind a projected option or refresh an existing (possibly stale) path.
fn bind_legacy_variations(
    manifest: &mut eda_model::Manifest,
    sch: &eda_model::Schematic,
) -> Result<(), FormatError> {
    if manifest.variants.is_empty() || sch.sheets.len() < 2 {
        return Ok(());
    }
    manifest
        .project_options(true)
        .map_err(FormatError::Invalid)?;
    let mut components = std::collections::HashMap::new();
    for c in &sch.components {
        let canonical = components.entry(c.physical_id()).or_insert(c);
        if c.id < canonical.id {
            *canonical = c;
        }
    }
    for variant in manifest.variants.values_mut() {
        for (id, variation) in &mut variant.parts {
            if variation.binding.is_some() {
                continue;
            }
            let Some(c) = components.get(id) else {
                continue;
            };
            let mut sheet = c.sheet_id;
            let mut path = vec![];
            let mut names = vec![];
            while let Some((parent, symbol)) = sch.sheets.iter().find_map(|p| {
                p.symbols
                    .iter()
                    .find(|sym| sym.child == sheet && sym.channel.is_none())
                    .map(|sym| (p, sym))
            }) {
                if path.len() >= sch.sheets.len() {
                    return Err(FormatError::Invalid("Cyclic variant path".into()));
                }
                path.push(symbol.id);
                if let Some(child) = sch.sheets.iter().find(|p| p.id == sheet) {
                    names.push(child.name.as_str());
                }
                sheet = parent.id;
            }
            if !path.is_empty() {
                path.reverse();
                names.reverse();
                variation.binding = Some(eda_model::project::OccurrenceBinding {
                    path,
                    label: format!("/{} / {}", names.join("/"), c.designator),
                });
            }
        }
    }
    manifest
        .project_options(false)
        .map_err(FormatError::Invalid)
}

/// Apply only definitions associated with this library generation.
pub fn apply_symbol_supplement(
    manifest: &eda_model::Manifest,
    symbols: &mut eda_model::SymbolLibrary,
) -> Result<(), FormatError> {
    if let Some(cache) = manifest.extensions.get("extension.local_symbols") {
        let mut additions = Vec::new();
        for (key, value) in cache {
            let (base, index, symbol): (u64, usize, eda_model::Symbol) =
                serde_json::from_str::<String>(value)
                    .and_then(|v| serde_json::from_str(&v))
                    .map_err(|e| FormatError::Invalid(e.to_string()))?;
            if symbol.id.to_string() != *key {
                return Err(FormatError::Invalid("Project symbol identity".into()));
            }
            if base == symbols.revision && !symbols.symbols.iter().any(|s| s.id == symbol.id) {
                additions.push((index, symbol));
            }
        }
        additions.sort_by_key(|(index, _)| *index);
        symbols
            .symbols
            .extend(additions.into_iter().map(|(_, s)| s));
    }
    Ok(())
}

fn valid_probe_constraint(c: &eda_model::Constraint) -> bool {
    match c.rule_id.as_str() {
        "TESTPOINT_FAB_STYLE" | "TESTPOINT_ASSY_STYLE" => {
            c.scope_kind == "project"
                && c.unit == "native"
                && serde_json::from_str::<eda_model::rules::ProbeStyle>(&c.value)
                    .is_ok_and(eda_model::rules::ProbeStyle::valid)
        }
        "TESTPOINT_FAB_USAGE" | "TESTPOINT_ASSY_USAGE" => {
            matches!(c.scope_kind.as_str(), "project" | "net")
                && c.unit == "sites"
                && c.value.parse::<u16>().is_ok()
        }
        _ => true,
    }
}

pub fn validate_interface_names(
    sheet: &eda_model::schematic::Sheet,
    manifest: &eda_model::Manifest,
) -> Result<(), FormatError> {
    for group in std::iter::once(&sheet.ports).chain(sheet.symbols.iter().map(|s| &s.entries)) {
        let mut names = HashSet::new();
        if group.iter().any(|t| {
            !eda_model::schematic::valid_signal(&t.name, manifest.exact_names())
                || (!names.insert(manifest.signal_key(&t.name))
                    && !(manifest.exact_names() && sheet.repeated_bus_port(t)))
        }) {
            return Err(FormatError::Invalid(
                "empty or duplicate interface terminal name".into(),
            ));
        }
    }
    Ok(())
}

pub fn validate_automatic(state: &ProjectState) -> Result<(), FormatError> {
    let sheets = &state.schematic.sheets;
    if sheets.iter().any(|p| p.ports.iter().any(|t| t.off_sheet))
        && (state.manifest.automatic_root().is_none()
            || sheets.iter().any(|p| !p.symbols.is_empty()))
        || sheets
            .iter()
            .flat_map(|p| &p.symbols)
            .flat_map(|s| &s.entries)
            .any(|t| t.off_sheet)
    {
        return Err(FormatError::Invalid(
            "Off Sheet Connectors require a flat Automatic project without sheet symbols".into(),
        ));
    }
    if !state
        .manifest
        .extensions
        .contains_key("extension.automatic")
    {
        return Ok(());
    }
    let sch = &state.schematic;
    if state.manifest.automatic_root() != Some(sch.id)
        || sch.sheets.iter().filter(|p| p.file.is_none()).count() != 1
        || sch.sheets.iter().any(|p| {
            p.auto_net_names
                || p.port_label_links
                || !p.buses.is_empty()
                || p.ports.iter().any(|t| t.name.contains(['[', ']']))
        })
        || sch.labels.iter().any(|l| {
            (l.power.is_some() && !l.global && !l.is_power_flag()) || l.name.contains(['[', ']'])
        })
    {
        return Err(FormatError::Invalid(
            "Automatic sheets cannot mix imports, buses or local power".into(),
        ));
    }
    Ok(())
}

pub fn validate_pin_functions(state: &ProjectState) -> Result<(), FormatError> {
    if state
        .symbols
        .symbols
        .iter()
        .all(|s| s.display.pin_functions.is_empty())
        && state
            .schematic
            .components
            .iter()
            .all(|c| c.part_options.pin_assignments.is_empty())
    {
        return Ok(());
    }
    let mut symbols = HashMap::new();
    for s in &state.symbols.symbols {
        s.validate_functions().map_err(FormatError::Invalid)?;
        symbols.insert(s.id, s);
    }
    let mut common = HashMap::new();
    for c in &state.schematic.components {
        let Some(s) = symbols.get(&c.symbol_id) else {
            continue;
        };
        for (number, a) in &c.part_options.pin_assignments {
            s.validate_assignment(number, a)
                .map_err(|e| FormatError::Invalid(format!("{} {e}", c.designator)))?;
        }
        if let Some(id) = c.package_id {
            for p in s.pins.iter().filter(|p| p.shared) {
                let active = s.active_function(p, &c.part_options);
                if common
                    .insert((id, &p.number), active)
                    .is_some_and(|old| old != active)
                {
                    return Err(FormatError::Invalid(format!(
                        "{} shared pin {} has conflicting assignments. Match all units and retry.",
                        c.designator, p.number
                    )));
                }
            }
        }
    }
    Ok(())
}

pub fn validate_project(state: &ProjectState) -> Result<(), FormatError> {
    validate_pin_functions(state)?;
    if !state.pcb.board.valid_profiles() {
        return Err(FormatError::Invalid(
            "Invalid or intersecting board profiles".into(),
        ));
    }
    if !eda_model::dimensions::valid(state) {
        return Err(FormatError::Invalid(
            "Unresolved PCB dimension reference".into(),
        ));
    }
    if !state.valid_drop_hosts() {
        return Err(FormatError::Invalid(
            "Invalid teardrop host geometry".into(),
        ));
    }
    eda_model::requirements::native(state).map_err(FormatError::Invalid)?;
    if !state.manifest.valid_workflow() {
        return Err(FormatError::Invalid("Unknown constraint workflow".into()));
    }
    if !state.manifest.valid_membership() {
        return Err(FormatError::Invalid(
            "Inconsistent document membership".into(),
        ));
    }
    for (kind, id) in [
        (DocumentKind::Pcb, state.pcb.id),
        (DocumentKind::SymbolLibrary, state.symbols.id),
        (DocumentKind::FootprintLibrary, state.footprints.id),
    ] {
        if state
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == kind)
            .map(|d| d.id)
            != (!id.is_nil()).then_some(id)
        {
            return Err(FormatError::Invalid(format!(
                "Missing or inconsistent {kind:?}"
            )));
        }
    }
    validate_automatic(state)?;
    let sheet_ids: HashSet<_> = state.schematic.sheets.iter().map(|item| item.id).collect();
    let symbols: HashMap<_, _> = state
        .symbols
        .symbols
        .iter()
        .map(|item| (item.id, item))
        .collect();
    let footprints: HashMap<_, _> = state
        .footprints
        .footprints
        .iter()
        .map(|item| (item.id, item))
        .collect();
    let schematic_components: HashMap<_, _> = state
        .schematic
        .components
        .iter()
        .map(|item| (item.id, item))
        .collect();
    let pcb_components: HashMap<_, _> = state
        .pcb
        .components
        .iter()
        .map(|item| (item.id, item))
        .collect();
    let pcb_pad_ids: HashSet<_> = state.pcb.pads.iter().map(|item| item.id).collect();
    let pcb_net_ids: HashSet<_> = state.pcb.nets.iter().map(|item| item.id).collect();
    let mut ids = HashSet::new();
    let mut unique = |id: Id| {
        if !ids.insert(id) {
            Err(FormatError::Invalid(format!(
                "duplicate persistent ID {id}"
            )))
        } else {
            Ok(())
        }
    };
    let mut profiles = HashSet::new();
    let primary = state.manifest.primary_job();
    if (state.manifest.has(DocumentKind::OutputJob) && primary.is_none())
        || state.manifest.job_ids().count() != state.jobs().count() + state.unavailable_jobs.len()
        || primary
            .filter(|id| !state.unavailable_jobs.contains_key(id))
            .unwrap_or_default()
            != state.output_job.id
    {
        return Err(FormatError::Invalid(
            "Invalid primary output job or registration".into(),
        ));
    }
    for id in state.manifest.job_ids() {
        unique(id)?;
        if state.unavailable_jobs.contains_key(&id) {
            continue;
        }
        let job = state
            .job(id)
            .filter(|j| j.id == id)
            .ok_or_else(|| FormatError::Invalid("Missing output job".into()))?;
        let first = job.layout.as_ref().map_or(id, |l| l.active.id);
        if !profiles.insert(first)
            || job
                .layout
                .as_ref()
                .is_some_and(|l| l.inactive.iter().any(|(p, _)| !profiles.insert(p.id)))
        {
            return Err(FormatError::Invalid(
                "Duplicate output profile ID across job files".into(),
            ));
        }
    }
    for &id in state.manifest.attachments.keys() {
        unique(id)?;
    }
    let mut refs = state
        .manifest
        .documents
        .iter()
        .filter(|d| d.kind == DocumentKind::ActiveBom);
    match (refs.next(), &state.active_bom) {
        (Some(r), Some(d))
            if refs.next().is_none() && r.id == d.id && crate::native::BOM.accepts(&r.path) =>
        {
            validate_bom(d)?;
            unique(d.id)?;
        }
        (None, None) => (),
        _ => {
            return Err(FormatError::Invalid(
                "Expected at most one matching .cfbom".into(),
            ));
        }
    }
    let mut count = 0;
    for r in state
        .manifest
        .documents
        .iter()
        .filter(|r| r.kind == DocumentKind::Drawing)
    {
        unique(r.id)?;
        count += 1;
        if state
            .drawings
            .get(&r.id)
            .is_none_or(|d| d.id != r.id || d.content["id"] != r.id.to_string())
        {
            return Err(FormatError::Invalid("drawing document identity".into()));
        }
    }
    if count != state.drawings.len() {
        return Err(FormatError::Invalid("drawing manifest mismatch".into()));
    }
    for id in [
        state.manifest.id,
        state.schematic.id,
        state.pcb.id,
        state.symbols.id,
        state.footprints.id,
        state.pcb.board.id,
    ] {
        if !id.is_nil() {
            unique(id)?;
        }
    }
    if state
        .manifest
        .constraints
        .iter()
        .chain(&state.pcb.applied_constraints)
        .any(|c| !valid_probe_constraint(c))
    {
        return Err(FormatError::Invalid("Invalid testpoint constraint".into()));
    }
    for class in state
        .manifest
        .constraints
        .iter()
        .chain(&state.pcb.applied_constraints)
        .filter(|c| matches!(c.scope_kind.as_str(), "class" | "width_set"))
        .map(|c| c.scope_id)
        .collect::<HashSet<_>>()
    {
        unique(class)?;
    }
    for item in &state.manifest.constraints {
        unique(item.id)?;
    }
    if !state.schematic.channel_budget_ok() {
        return Err(FormatError::Invalid("Too many repeated sheets".into()));
    }
    if state.schematic.package_crosses_channel() {
        return Err(FormatError::Invalid(
            "package spans repeated channels".into(),
        ));
    }
    let mut parents = HashMap::new();
    let mut channels: HashSet<_> = state
        .schematic
        .sheets
        .iter()
        .map(|s| s.name.to_lowercase())
        .collect();
    let mut images = eda_model::schematic::ImageBudget::default();
    for item in &state.schematic.sheets {
        unique(item.id)?;
        for g in &item.graphics {
            images
                .include(g)
                .map_err(|e| FormatError::Invalid(e.to_string()))?;
            if let Some(i) = &g.image {
                unique(i.id)?;
            }
        }
        if let Some((id, _)) = item.file {
            unique(id)?;
        }
        for symbol in &item.symbols {
            unique(symbol.id)?;
            if let Some(name) = &symbol.channel {
                if name.trim().is_empty()
                    || !channels.insert(name.to_lowercase())
                    || !state
                        .schematic
                        .instances(symbol.child)
                        .any(|s| s.channel.is_none())
                    || !state.schematic.sheets.iter().any(|s| s.id == symbol.child)
                {
                    return Err(FormatError::Invalid("invalid repeated channel".into()));
                }
            } else if !sheet_ids.contains(&symbol.child)
                || parents.insert(symbol.child, item.id).is_some()
            {
                return Err(FormatError::Invalid("sheet symbol target".into()));
            }
            let size = symbol.dimensions();
            let a = symbol.position;
            let Some((x, y)) = a.x.checked_add(size.x).zip(a.y.checked_add(size.y)) else {
                return Err(FormatError::Invalid("sheet symbol extent".into()));
            };
            if size.x <= 0 || size.y <= 0 {
                return Err(FormatError::Invalid("sheet symbol size".into()));
            }
            let mut occupied = HashSet::new();
            for entry in &symbol.entries {
                let p = entry.position;
                if !occupied.insert(p)
                    || !((p.x == a.x || p.x == x) && (a.y..=y).contains(&p.y)
                        || (p.y == a.y || p.y == y) && (a.x..=x).contains(&p.x))
                {
                    return Err(FormatError::Invalid("sheet entry edge position".into()));
                }
                unique(entry.id)?;
            }
        }
        if item.graphics.iter().any(|g| !g.valid()) || item.notes.iter().any(|n| !n.valid()) {
            return Err(FormatError::Invalid("Invalid sheet drawing".into()));
        }
        for d in &item.directives {
            unique(d.id)?;
            if !d.valid() || d.sheet_id != item.id {
                return Err(FormatError::Invalid("Directive geometry or owner".into()));
            }
        }
        for mask in &item.masks {
            unique(mask.id)?;
            if !mask.valid() || mask.sheet_id != item.id {
                return Err(FormatError::Invalid(
                    "compile mask geometry or owner".into(),
                ));
            }
        }
        for bus in &item.buses {
            unique(bus.id)?;
            if !bus.valid() || bus.sheet_id != item.id {
                return Err(FormatError::Invalid("bus geometry or owner".into()));
            }
        }
        for port in &item.ports {
            unique(port.id)?;
        }
    }
    for sheet in &state.schematic.sheets {
        if state.manifest.automatic_root().is_none()
            && sheet.file.is_some() != parents.contains_key(&sheet.id)
        {
            return Err(FormatError::Invalid(
                "sheet requires exactly one parent or root ownership".into(),
            ));
        }
        let mut seen = HashSet::new();
        let mut id = sheet.id;
        while let Some(parent) = parents.get(&id) {
            if !seen.insert(id) {
                return Err(FormatError::Invalid("cyclic sheet references".into()));
            }
            id = *parent;
        }
        validate_interface_names(sheet, &state.manifest)?;
    }
    let listed: HashSet<_> = state
        .manifest
        .documents
        .iter()
        .filter(|d| d.kind == DocumentKind::Schematic)
        .map(|d| d.id)
        .collect();
    let mut owned: HashSet<_> = state
        .schematic
        .sheets
        .iter()
        .filter_map(|s| s.file.map(|f| f.0))
        .collect();
    if !state.schematic.id.is_nil() {
        owned.insert(state.schematic.id);
    }
    if owned != listed {
        return Err(FormatError::Invalid(
            "schematic documents disagree with manifest".into(),
        ));
    }
    let mut catalog = HashMap::new();
    for p in &state.symbols.catalog_parts {
        unique(p.id)?;
        if !symbols.contains_key(&p.symbol_id) || !footprints.contains_key(&p.footprint_id) {
            return Err(FormatError::Invalid(
                "catalog part references missing CAD".into(),
            ));
        }
        catalog.insert(p.id, p);
    }
    let mut package_members = HashMap::new();
    let mut slots: HashMap<Id, Vec<&eda_model::Symbol>> = HashMap::new();
    for item in &state.schematic.components {
        unique(item.id)?;
        if item.part_options.fields.iter().any(|f| !f.valid()) {
            return Err(FormatError::Invalid("invalid component field".into()));
        }
        if let Some(id) = item.part_options.catalog_part
            && !catalog.get(&id).is_some_and(|p| {
                p.symbol_id == item.symbol_id
                    && Some(p.footprint_id) == item.footprint_id
                    && p.resistor.value_label() == item.value
            })
        {
            return Err(FormatError::Invalid(
                "placed component differs from catalog selection".into(),
            ));
        }
        if item.part_options.linked_hardware
            && (item.part_options.jumper
                || item.part_options.mechanical.is_some()
                || !symbols.get(&item.symbol_id).is_some_and(|s| {
                    s.unit.is_none()
                        && s.pins.is_empty()
                        && !s.artwork.is_empty()
                        && item.footprint_id.is_none_or(|id| {
                            footprints
                                .get(&id)
                                .is_some_and(|f| f.valid_mounting_hole(s))
                        })
                }))
        {
            return Err(FormatError::Invalid("incompatible linked hardware".into()));
        }
        if item.part_options.mechanical.is_some()
            && (item.part_options.schematic_only
                || item.footprint_id.is_some()
                || !symbols.get(&item.symbol_id).is_some_and(|s| {
                    s.import
                        .as_ref()
                        .is_none_or(|o| o.provider == "kicad-symbol" && o.footprint_id.is_nil())
                        && s.unit.is_none()
                        && s.pins.is_empty()
                        && !s.artwork.is_empty()
                }))
        {
            return Err(FormatError::Invalid("invalid mechanical component".into()));
        }
        let unit = symbols.get(&item.symbol_id).and_then(|s| s.unit);
        match (item.package_id, unit) {
            (Some(id), Some(unit)) => {
                let properties = (
                    unit.family,
                    &item.designator,
                    &item.value,
                    item.part_options.schematic_only,
                    item.part_options.dnp,
                    item.part_options.exclude_from_bom,
                    item.part_options.exclude_from_pos_files,
                    item.part_options.reconcile_assembly,
                    item.footprint_id,
                );
                if let Some(previous) = package_members.insert(id, properties) {
                    if previous != properties {
                        return Err(FormatError::Invalid(
                            "inconsistent physical package properties".into(),
                        ));
                    }
                } else {
                    unique(id)?;
                }
                let siblings = slots.entry(id).or_default();
                let symbol = symbols[&item.symbol_id];
                if siblings.iter().any(|other| other.overlaps_unit(symbol)) {
                    return Err(FormatError::Invalid("duplicate package unit".into()));
                }
                siblings.push(symbol);
            }
            (None, None) => (),
            _ => {
                return Err(FormatError::Invalid(
                    "component package identity disagrees with symbol".into(),
                ));
            }
        }
        if !sheet_ids.contains(&item.sheet_id)
            || !symbols.contains_key(&item.symbol_id)
            || symbols[&item.symbol_id].simulation_only() && item.footprint_id.is_some()
            || item
                .footprint_id
                .is_some_and(|id| !footprints.contains_key(&id))
        {
            return Err(FormatError::Invalid(format!(
                "invalid schematic component reference {}",
                item.id
            )));
        }
    }
    for item in &state.schematic.wires {
        unique(item.id)?;
        if !sheet_ids.contains(&item.sheet_id) {
            return Err(FormatError::Invalid("wire sheet reference".into()));
        }
    }
    for item in &state.schematic.junctions {
        unique(item.id)?;
        if !sheet_ids.contains(&item.sheet_id) {
            return Err(FormatError::Invalid("junction sheet reference".into()));
        }
    }
    for item in &state.schematic.labels {
        if !item.valid_power(state.manifest.exact_names()) {
            return Err(FormatError::Invalid("invalid power port".into()));
        }
        unique(item.id)?;
        if !sheet_ids.contains(&item.sheet_id) {
            return Err(FormatError::Invalid("label sheet reference".into()));
        }
    }
    // A multi-land terminal is electrical data. Losing one binding would let an
    // ECO silently detach a physical pad while the sheet still looks connected.
    let mut grouped = HashMap::new();
    let lands_by_number: HashMap<_, _> = footprints
        .values()
        .map(|fp| {
            let mut by_number = HashMap::<_, Vec<Id>>::new();
            for pad in &fp.pads {
                by_number.entry(&pad.number).or_default().push(pad.id);
            }
            (fp.id, by_number)
        })
        .collect();
    for c in state
        .schematic
        .components
        .iter()
        .filter(|c| c.footprint_id.is_some())
    {
        for pin in &symbols[&c.symbol_id].pins {
            let by_number = lands_by_number
                .get(&c.footprint_id.unwrap())
                .ok_or_else(|| FormatError::Invalid("missing component footprint".into()))?;
            if !pin.additional_pad_numbers.is_empty()
                || by_number.get(&pin.number).is_some_and(|v| v.len() > 1)
            {
                let mut ids = HashSet::new();
                for number in pin.pad_numbers() {
                    ids.extend(
                        by_number
                            .get(number)
                            .ok_or_else(|| {
                                FormatError::Invalid("missing shared-signal pad".into())
                            })?
                            .iter()
                            .copied(),
                    );
                }
                grouped.insert((c.id, pin.id), ids);
            }
        }
    }
    for item in &state.schematic.bindings {
        unique(item.id)?;
        let component = schematic_components
            .get(&item.component_id)
            .ok_or_else(|| FormatError::Invalid("pin binding component reference".into()))?;
        let symbol = symbols
            .get(&component.symbol_id)
            .ok_or_else(|| FormatError::Invalid("pin binding symbol reference".into()))?;
        let footprint = component
            .footprint_id
            .and_then(|id| footprints.get(&id))
            .ok_or_else(|| FormatError::Invalid("pin binding footprint reference".into()))?;
        let pad = footprint
            .pads
            .iter()
            .find(|pad| pad.id == item.footprint_pad_id)
            .ok_or_else(|| FormatError::Invalid("pin binding pin or pad reference".into()))?;
        if !symbol.pins.iter().any(|pin| pin.id == item.symbol_pin_id) {
            return Err(FormatError::Invalid(
                "pin binding pin or pad reference".into(),
            ));
        }
        if let Some(numbers) = grouped.get_mut(&(component.id, item.symbol_pin_id))
            && !numbers.remove(&pad.id)
        {
            return Err(FormatError::Invalid(
                "unexpected or duplicate shared-signal pad".into(),
            ));
        }
    }
    if grouped.values().any(|numbers| !numbers.is_empty()) {
        return Err(FormatError::Invalid(
            "incomplete shared-signal pad mapping".into(),
        ));
    }
    let mut inventories: HashMap<Id, HashSet<&String>> = HashMap::new();
    let mut definitions = HashSet::new();
    let mut physical_pins = HashMap::new();
    for s in &state.symbols.symbols {
        if let Some(u) = s.unit {
            if u.style == 0
                || !definitions.insert((u.family, u.number, u.style))
                || !state
                    .manifest
                    .extensions
                    .get("extension.free_source")
                    .is_some_and(|t| t.contains_key(&s.id.to_string()))
                    && !symbols
                        .get(&u.family)
                        .is_some_and(|r| r.unit.is_some_and(|v| v.family == u.family))
            {
                return Err(FormatError::Invalid(
                    "duplicate or orphan library part".into(),
                ));
            }
            if u.number == 0 || u.family.is_nil() {
                return Err(FormatError::Invalid("invalid library unit".into()));
            }
            for pin in &s.pins {
                for number in pin.pad_numbers() {
                    if let Some(prior_shared) =
                        physical_pins.insert((u.family, u.style, number), pin.shared)
                        && !(prior_shared && pin.shared)
                        && s.display.pin_connections.duplicates.is_none()
                    {
                        return Err(FormatError::Invalid(format!(
                            "pad {} belongs to two parts in one display mode",
                            number
                        )));
                    }
                }
            }
            if u.style != 1 {
                continue;
            }
            inventories
                .entry(u.family)
                .or_default()
                .extend(s.pins.iter().flat_map(|p| p.pad_numbers()));
        }
    }
    for symbol in &state.symbols.symbols {
        unique(symbol.id)?;
        if symbol.simulation_only()
            && symbol.import.as_ref().is_some_and(|o| {
                !o.footprint_id.is_nil()
                    || !o.alternate_footprint_ids.is_empty()
                    || o.step_model.is_some()
                    || !o.bodies.is_empty()
            })
        {
            return Err(FormatError::Invalid(
                "Virtual symbol has physical binding".into(),
            ));
        }
        if let Some(origin) = &symbol.import
            && !symbol.simulation_only()
            && !(origin.provider == "kicad-symbol"
                && origin.footprint_id.is_nil()
                && origin.bodies.is_empty()
                && origin.step_model.is_none()
                && origin.alternate_footprint_ids.is_empty())
            && !(origin.footprint_id.is_nil()
                && state
                    .manifest
                    .extensions
                    .get("extension.free_source")
                    .is_some_and(|t| t.contains_key(&symbol.id.to_string())))
        {
            if origin.bodies.len() > 256 || !origin.bodies.iter().all(|b| b.valid()) {
                return Err(FormatError::Invalid("Invalid 3D body geometry".into()));
            }
            let mut seen = HashSet::new();
            for id in std::iter::once(&origin.footprint_id).chain(&origin.alternate_footprint_ids) {
                if !seen.insert(id) {
                    return Err(FormatError::Invalid("duplicate footprint variant".into()));
                }
                let footprint = footprints.get(id).ok_or_else(|| {
                    FormatError::Invalid("missing imported default footprint".into())
                })?;
                let pin_numbers: HashSet<_> =
                    symbol.pins.iter().flat_map(|p| p.pad_numbers()).collect();
                let mut electrical: HashSet<_> = footprint
                    .pads
                    .iter()
                    .filter(|p| !p.footprint_only)
                    .map(|p| &p.number)
                    .collect();
                let missing = &footprint.details.unplaced_terminals;
                if !missing.is_empty()
                    && (origin.provider != "kicad"
                        || electrical.is_empty()
                        || footprint.details.kicad_id.is_none()
                        || !missing.iter().all(|n| electrical.insert(n)))
                {
                    return Err(FormatError::Invalid(
                        "invalid pending KiCad terminal inventory".into(),
                    ));
                }
                if !pin_numbers.is_subset(&electrical)
                    || symbol
                        .unit
                        .and_then(|u| inventories.get(&u.family))
                        .unwrap_or(&pin_numbers)
                        != &electrical
                    || symbol.display.pin_connections.duplicates.is_none()
                        && pin_numbers.len()
                            != symbol
                                .pins
                                .iter()
                                .map(|p| 1 + p.additional_pad_numbers.len())
                                .sum::<usize>()
                    || (pin_numbers.is_empty() || footprint.details.mounting_hole)
                        && !(footprint.valid_mounting_hole(symbol)
                            && origin.alternate_footprint_ids.is_empty())
                {
                    return Err(FormatError::Invalid(
                        "invalid imported pin-to-pad mapping".into(),
                    ));
                }
            }
        }
        if symbol.display.fields.iter().any(|f| !f.valid())
            || symbol.display.pin_text.values().any(|p| !p.valid())
        {
            return Err(FormatError::Invalid("invalid symbol lettering".into()));
        }
        if symbol
            .annotations
            .iter()
            .chain(&symbol.display.private_text)
            .any(|text| !text.valid())
        {
            return Err(FormatError::Invalid("invalid symbol annotation".into()));
        }
        for graphic in symbol.artwork.iter().chain(&symbol.display.private_artwork) {
            unique(graphic.id)?;
            if graphic.width < 0 || graphic.vertices.len() < if graphic.filled { 3 } else { 2 } {
                return Err(FormatError::Invalid("invalid symbol outline".into()));
            }
        }
        for pin in &symbol.pins {
            unique(pin.id)?;
        }
    }
    for footprint in &state.footprints.footprints {
        unique(footprint.id)?;
        if !footprint.valid_process_geometry() {
            return Err(FormatError::Invalid(
                "invalid footprint process geometry".into(),
            ));
        }
        for l in &footprint.legend {
            unique(l.id)?;
            if l.width <= 0 || l.vertices.len() < 2 {
                return Err(FormatError::Invalid("invalid footprint legend".into()));
            }
        }
        for pad in &footprint.pads {
            unique(pad.id)?;
            if !pad.valid_apertures() {
                return Err(FormatError::Invalid(
                    "invalid footprint pad aperture".into(),
                ));
            }
        }
    }
    for body in &state.pcb.board.assembly.bodies {
        unique(body.id)?;
    }
    // A just-deleted source can legitimately remain on the board until ECO.
    for component in &state.pcb.components {
        unique(component.id)?;
        if component.connections.jumpers.iter().any(|(id, n)| {
            *n > 1000
                || !footprints
                    .get(&component.footprint_id)
                    .is_some_and(|f| f.pads.iter().any(|p| p.id == *id))
        }) || component
            .connections
            .hidden
            .iter()
            .any(|n| !(1..=1000).contains(n))
        {
            return Err(FormatError::Invalid(
                "Invalid PCB jumper ID or land reference".into(),
            ));
        }
        if component.source_component_id.is_nil()
            || !footprints.contains_key(&component.footprint_id)
        {
            return Err(FormatError::Invalid("PCB component reference".into()));
        }
    }
    for pad in &state.pcb.pads {
        unique(pad.id)?;
        let component = pcb_components
            .get(&pad.component_id)
            .ok_or_else(|| FormatError::Invalid("PCB pad component reference".into()))?;
        let footprint = footprints
            .get(&component.footprint_id)
            .ok_or_else(|| FormatError::Invalid("PCB pad footprint reference".into()))?;
        if !footprint
            .pads
            .iter()
            .any(|source| source.id == pad.footprint_pad_id)
        {
            return Err(FormatError::Invalid("PCB pad source reference".into()));
        }
    }
    for net in &state.pcb.nets {
        unique(net.id)?;
        if net
            .member_pad_ids
            .iter()
            .any(|id| !pcb_pad_ids.contains(id))
        {
            return Err(FormatError::Invalid("net member pad reference".into()));
        }
    }
    for pad in &state.pcb.pads {
        if pad.net_id.is_some_and(|id| !pcb_net_ids.contains(&id)) {
            return Err(FormatError::Invalid("pad net reference".into()));
        }
    }
    if !state.pcb.id.is_nil() && !state.pcb.valid_fixed_copper() {
        return Err(FormatError::Invalid("invalid fixed copper".into()));
    }
    for item in &state.pcb.board.fixed_copper {
        unique(item.id)?;
    }
    for track in &state.pcb.tracks {
        unique(track.id)?;
        if !pcb_net_ids.contains(&track.net_id) {
            return Err(FormatError::Invalid("track net reference".into()));
        }
    }
    for via in &state.pcb.vias {
        unique(via.id)?;
        if !pcb_net_ids.contains(&via.net_id) {
            return Err(FormatError::Invalid("via net reference".into()));
        }
    }
    for rule in &state.pcb.applied_constraints {
        unique(rule.id)?;
        let scope_valid = (rule.rule_id == "SOURCE_WIDTHS"
            && matches!(
                rule.scope_kind.as_str(),
                "class" | "source_net" | "width_set"
            )
            && state.manifest.managed().is_some())
            || (rule.scope_kind == "project" && rule.scope_id == state.manifest.id)
            || (rule.scope_kind == "net" && pcb_net_ids.contains(&rule.scope_id));
        if !scope_valid {
            return Err(FormatError::Invalid(
                "PCB constraint scope reference".into(),
            ));
        }
    }
    Ok(())
}

pub fn cfb_bytes(doc: &cfb::NativeDocument, root: &Path) -> Result<Vec<u8>, FormatError> {
    let scratch_dir = root.join(".eda").join("tmp");
    fs::create_dir_all(&scratch_dir)?;
    let scratch = scratch_dir.join(format!("{}.cfb", eda_model::Id::new_v4()));
    let result = (|| {
        cfb::write(&scratch, doc)?;
        // CFB storage timestamps would change the target hash on an exact retry.
        // Filesystem mtime and native revision continue to track actual writes.
        let mut compound = ::cfb::open_rw(&scratch)?;
        for entry in compound.walk().collect::<Vec<_>>() {
            compound.set_modified_time(entry.path(), std::time::UNIX_EPOCH)?;
            compound.set_created_time(entry.path(), std::time::UNIX_EPOCH)?;
        }
        compound.flush()?;
        drop(compound);
        Ok(fs::read(&scratch)?)
    })();
    let _ = fs::remove_file(&scratch);
    result
}

// A free-sheet cache is versioned data, not an opaque optional stream.
// Keep it for wholly unbound sheets and refresh only the referenced models.
// A bound page must resolve the actual package from its project libraries.
fn refresh_free_symbols(
    doc: &mut cfb::NativeDocument,
    state: &ProjectState,
) -> Result<(), FormatError> {
    const STREAM: &str = "Copperfold/FreeSymbols";
    let Some(bytes) = doc.extra_streams.get(STREAM) else {
        return Ok(());
    };
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Cached {
        library: Id,
        basename: String,
        symbol: eda_model::Symbol,
    }
    let invalid = || FormatError::Invalid("Unsupported or damaged free symbol cache".into());
    if !bytes.starts_with(b"CFSY\x01")
        || bytes.len() < 37
        || Sha256::digest(&bytes[37..])[..] != bytes[5..37]
    {
        return Err(invalid());
    }
    let (id, mut definitions): (Id, Vec<Cached>) =
        serde_json::from_slice(&bytes[37..]).map_err(|_| invalid())?;
    if id != doc.id
        || serde_json::to_vec(&(id, &definitions)).map_err(|_| invalid())? != bytes[37..]
    {
        return Err(invalid());
    }
    let sch = decode_schematic(doc)?;
    let mut needed: HashSet<_> = sch.components.iter().map(|c| c.symbol_id).collect();
    let mut bound = sch.components.iter().any(|c| c.footprint_id.is_some());
    definitions.retain_mut(|d| {
        if !needed.remove(&d.symbol.id) {
            return false;
        }
        if let Some(symbol) = state.symbols.symbols.iter().find(|x| x.id == d.symbol.id) {
            d.symbol = symbol.clone();
            if let Some(o) = &mut d.symbol.import {
                o.bodies.clear();
                o.step_model = None;
                if o.references.links.is_empty() {
                    o.spice_models.clear();
                    o.datasheet_pdf.clear();
                }
                o.alternate_footprint_ids.clear();
                o.footprint_id = Id::nil();
            }
        } else {
            bound = true;
        }
        true
    });
    if bound || !needed.is_empty() || definitions.is_empty() {
        if !sch
            .components
            .iter()
            .all(|c| state.symbols.symbols.iter().any(|s| s.id == c.symbol_id))
        {
            return Err(invalid());
        }
        doc.extra_streams.remove(STREAM);
    } else {
        let data = serde_json::to_vec(&(id, &definitions)).map_err(|_| invalid())?;
        if data.len() > 16 * 1024 * 1024 {
            return Err(FormatError::TooLarge);
        }
        let mut out = b"CFSY\x01".to_vec();
        out.extend(Sha256::digest(&data));
        out.extend(data);
        doc.extra_streams.insert(STREAM.into(), out);
    }
    Ok(())
}

fn native_bytes(
    path: &Path,
    mut doc: cfb::NativeDocument,
    root: &Path,
    state: &ProjectState,
    session: Option<&mut SessionSaves>,
) -> Result<(u64, Vec<u8>), FormatError> {
    if path.exists() {
        let bytes = fs::read(path)?;
        session::check(session.as_deref(), path, &bytes)?;
        let old = cfb::read_bytes(&bytes)?;
        preserve_unknown(&old, &mut doc)?;
        if doc.kind == 1 {
            refresh_free_symbols(&mut doc, state)?;
        }
        if old == doc {
            return Ok((doc.revision, bytes));
        }
        if matches!(doc.kind, 1 | 2)
            && let Some(session) = session
        {
            return session.render(state.manifest.id, path, root, old, bytes, doc);
        }
    }
    Ok((doc.revision, cfb_bytes(&doc, root)?))
}

/// When cloning, project-scoped PCB rules need the new project ID.
/// Preserve native extensions just as a normal in-place save would.
pub fn render_rebound_board(
    original: &Path,
    scratch_root: &Path,
    state: &ProjectState,
) -> Result<Vec<u8>, FormatError> {
    Ok(native_bytes(original, encode_pcb(&state.pcb)?, scratch_root, state, None)?.1)
}

fn save_bytes(
    tickets: &mut Vec<crate::recovery::Ticket>,
    owner: (&Path, Id),
    path: &Path,
    archive: &Path,
    previous: history::Previous<'_>,
    bytes: &[u8],
    binary: bool,
) -> Result<(), FormatError> {
    #[cfg(test)]
    crate::save_crash_tests::intervene("before_archive", path);
    if let Some(ticket) = history::save_member_checked(
        owner,
        path,
        archive,
        previous,
        bytes,
        |temp| {
            if binary {
                cfb::read(temp).map(|_| ())
            } else {
                std::str::from_utf8(&fs::read(temp)?)
                    .map(|_| ())
                    .map_err(|_| FormatError::Invalid("UTF-8".into()))
            }
        },
        || Ok(()),
    )? {
        tickets.push(ticket);
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveIntent {
    pub operation: Id,
    pub entries: Vec<SaveEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveEntry {
    pub document_id: Id,
    pub path: String,
    pub prior_revision: Option<u64>,
    pub target_revision: u64,
    pub prior_hash: Option<String>,
    pub target_hash: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct RecoveryItem {
    pub document_id: Id,
    pub path: String,
    pub state: &'static str,
    pub prior_revision: Option<u64>,
    pub target_revision: u64,
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Render against the source, preserving native extensions. A draft has
/// no disk source, even when another file occupies its provisional name.
pub fn snapshot_bytes(
    manifest: &Path,
    state: &ProjectState,
    reference: &DocumentRef,
    saved: &eda_model::Manifest,
) -> Result<Vec<u8>, FormatError> {
    let root = manifest
        .parent()
        .ok_or_else(|| FormatError::Invalid("project folder".into()))?;
    let mut doc = reference.clone();
    let draft = !saved.documents.iter().any(|d| d.id == doc.id);
    if draft {
        doc.path = format!("{}.snapshot", Id::new_v4());
    }
    let (_, _, bytes, _) = render_member(root, &doc, state, saved, None)?;
    Ok(bytes)
}

fn render_reference(
    root: &Path,
    reference: &DocumentRef,
    state: &ProjectState,
) -> Result<(PathBuf, u64, Vec<u8>, bool), FormatError> {
    render_member(root, reference, state, &state.manifest, None)
}
fn render_member(
    root: &Path,
    reference: &DocumentRef,
    state: &ProjectState,
    saved: &eda_model::Manifest,
    session: Option<&mut SessionSaves>,
) -> Result<(PathBuf, u64, Vec<u8>, bool), FormatError> {
    let path = document_path(root, reference, false)?;
    let mut doc = match reference.kind {
        DocumentKind::Schematic => {
            let mut sch = state
                .schematic
                .document(reference.id)
                .ok_or_else(|| FormatError::Invalid("missing schematic document".into()))?;
            if state.manifest.automatic_root().is_some() {
                for p in &mut sch.sheets {
                    p.file = None;
                }
            }
            encode_schematic(&sch)?
        }
        DocumentKind::Pcb => encode_pcb(&state.pcb)?,
        DocumentKind::SymbolLibrary => encode_symbols(&state.symbols)?,
        DocumentKind::FootprintLibrary => encode_footprints(&state.footprints)?,
        DocumentKind::ActiveBom => {
            let d = state
                .active_bom
                .as_ref()
                .filter(|d| d.id == reference.id)
                .ok_or_else(|| FormatError::Invalid("Missing ActiveBOM".into()))?;
            validate_bom(d)?;
            if path.try_exists()? && parse_bom(&fs::read(&path)?)?.id != d.id {
                return Err(FormatError::Invalid("ActiveBOM file changed".into()));
            }
            return Ok((
                path,
                d.revision,
                serde_json::to_vec_pretty(d).map_err(|e| FormatError::Invalid(e.to_string()))?,
                false,
            ));
        }
        DocumentKind::Drawing => {
            let d = state
                .drawings
                .get(&reference.id)
                .ok_or_else(|| FormatError::Invalid("missing drawing".into()))?;
            if path.try_exists()? && read_drawing(&path)?.id != d.id {
                return Err(FormatError::Invalid(
                    "another drawing uses this name".into(),
                ));
            }
            return Ok((
                path,
                d.revision,
                serde_json::to_vec_pretty(d).map_err(|e| FormatError::Invalid(e.to_string()))?,
                false,
            ));
        }
        DocumentKind::OutputJob => {
            let Some(job) = state.job(reference.id) else {
                return Err(FormatError::Invalid("output job reference ID".into()));
            };
            return Ok((
                path,
                job.revision,
                write_output_job(job)?.into_bytes(),
                false,
            ));
        }
    };
    if reference.kind == DocumentKind::Schematic {
        // A component moved between documents keeps extensions attached to its
        // identity. Read peer files before publishing any part of the save group.
        for peer in saved
            .documents
            .iter()
            .filter(|d| d.kind == DocumentKind::Schematic && d.id != reference.id)
        {
            let source = document_path(root, peer, false)?;
            if source.exists() {
                let bytes = fs::read(&source)?;
                session::check(session.as_deref(), &source, &bytes)?;
                let native = cfb::read_bytes(&bytes)?;
                if native.id != peer.id {
                    return Err(FormatError::Invalid("peer schematic ID mismatch".into()));
                }
                crate::model_codec::preserve_transferred_fields(&native, &mut doc)?;
            }
        }
    }
    if doc.id != reference.id {
        return Err(FormatError::Invalid("document reference ID".into()));
    }
    let (revision, bytes) = native_bytes(&path, doc, root, state, session)?;
    Ok((path, revision, bytes, true))
}

/// Render a flat starter in a private, empty directory. The caller owns
/// exclusive creation and publication of the directory as a single unit.
pub fn render_starter(
    manifest: &Path,
    state: &ProjectState,
) -> Result<Vec<(PathBuf, Vec<u8>)>, FormatError> {
    let root = manifest
        .parent()
        .ok_or_else(|| FormatError::Invalid("project folder".into()))?;
    if fs::read_dir(root)?.next().is_some() {
        return Err(FormatError::Invalid("starter folder must be empty".into()));
    }
    let mut files = Vec::new();
    for reference in &state.manifest.documents {
        if Path::new(&reference.path).file_name() != Some(reference.path.as_ref()) {
            return Err(FormatError::Invalid("starter document filename".into()));
        }
        let (path, _, bytes, _) = render_reference(root, reference, state)?;
        files.push((path, bytes));
    }
    files.push((
        manifest.to_owned(),
        write_project(&state.manifest)?.into_bytes(),
    ));
    Ok(files)
}

pub fn prior_revision(path: &Path, kind: Option<DocumentKind>) -> Result<Option<u64>, FormatError> {
    if !path.exists() {
        return Ok(None);
    }
    revision_from_bytes(&fs::read(path)?, kind).map(Some)
}

fn revision_from_bytes(bytes: &[u8], kind: Option<DocumentKind>) -> Result<u64, FormatError> {
    let text = || std::str::from_utf8(bytes).map_err(|_| FormatError::Invalid("UTF-8".into()));
    Ok(match kind {
        Some(DocumentKind::ActiveBom) => parse_bom(bytes)?.revision,
        Some(DocumentKind::Drawing) => parse_drawing(bytes)?.revision,
        Some(DocumentKind::OutputJob) => parse_output_job(text()?)?.revision,
        None => parse_project(text()?)?.revision,
        _ => cfb::read_bytes(bytes)?.revision,
    })
}

impl SaveEntry {
    fn previous(&self) -> history::Previous<'_> {
        history::Previous::Selected {
            revision: self.prior_revision.unwrap_or_default(),
            hash: self.prior_hash.as_deref(),
        }
    }
}

mod intent;
pub use intent::{Prior, inspect_save_intent, prior_files};

fn ensure_recovery_clear(manifest_path: &Path) -> Result<bool, FormatError> {
    if let Some(items) = intent::writable_intent(manifest_path)? {
        let incomplete: Vec<_> = items
            .iter()
            .map(|item| format!("{}={}", item.path, item.state))
            .collect();
        if items.iter().any(|i| i.state != "target") {
            return Err(FormatError::InterruptedSave(format!(
                "{}. Preserve these files and use copperfold recover prior-copy before retrying.",
                incomplete.join(", ")
            )));
        }
        return Ok(true);
    }
    Ok(false)
}

fn prepare_save(path: &Path) -> Result<(), FormatError> {
    let intent = path.with_file_name(".eda").join("save-all.intent");
    let snapshot = if intent.try_exists()? {
        Some(
            crate::recovery::timeline::Artifact::read(&std::path::absolute(&intent)?)
                .map_err(intent::interrupted)?
                .0,
        )
    } else {
        None
    };
    if ensure_recovery_clear(path)? {
        snapshot
            .ok_or_else(|| FormatError::InterruptedSave("Intent changed during retirement".into()))?
            .check()
            .map_err(intent::interrupted)?;
        fs::remove_file(&intent)?;
        history::sync_parent(&intent)?;
    }
    Ok(())
}

fn retry_documents<'a>(
    tickets: &mut Vec<crate::recovery::Ticket>,
    manifest_path: &Path,
    root: &Path,
    project: &eda_model::Manifest,
    journal: &Path,
    pending: &'a [Pending],
    required: &[Id],
) -> Result<Vec<&'a Pending>, FormatError> {
    let snapshot = crate::recovery::timeline::Artifact::read(&std::path::absolute(journal)?)
        .map_err(intent::interrupted)?
        .0;
    intent::writable_intent(manifest_path)?;
    let bytes = snapshot.check().map_err(intent::interrupted)?;
    let intent: SaveIntent =
        serde_json::from_slice(&bytes).map_err(|e| FormatError::InterruptedSave(e.to_string()))?;
    if !required
        .iter()
        .all(|id| intent.entries.iter().any(|e| e.document_id == *id))
    {
        return Ok(Vec::new());
    }
    let mut remaining = Vec::new();
    for entry in &intent.entries {
        let Some(item) = pending
            .iter()
            .find(|p| p.id == entry.document_id && p.path == root.join(&entry.path))
        else {
            return Ok(Vec::new());
        };
        if item.path.is_symlink()
            || entry.target_hash != digest(&item.bytes)
            || entry.target_revision != item.revision
        {
            return Ok(Vec::new());
        }
        let current = digest(&fs::read(&item.path)?);
        if current == entry.target_hash {
            continue;
        }
        if entry.prior_hash.as_ref() != Some(&current) {
            return Ok(Vec::new());
        }
        remaining.push((item, entry));
    }
    for &(item, entry) in &remaining {
        if fs::read(journal)? != bytes || Some(digest(&fs::read(&item.path)?)) != entry.prior_hash {
            return Err(FormatError::InterruptedSave(
                "Save changed during retry".into(),
            ));
        }
        save_bytes(
            tickets,
            (manifest_path, item.id),
            &item.path,
            &history::member_dir(root, project, item.id)?,
            entry.previous(),
            &item.bytes,
            item.binary,
        )?;
    }
    Ok(remaining.into_iter().map(|(item, _)| item).collect())
}

// A changed member is selected against one snapshot. Never reopen the
// destination to infer a different predecessor for the journal or archive.
struct Selection {
    revision: Option<u64>,
    hash: Option<String>,
}

fn select_change(
    path: &Path,
    target: &[u8],
    kind: Option<DocumentKind>,
    new: bool,
    session: Option<&SessionSaves>,
) -> Result<Option<Selection>, FormatError> {
    let exists = path.try_exists()?;
    if path.is_symlink() || (new && exists) {
        return Err(FormatError::Invalid(format!(
            "Destination occupied: {}",
            path.display()
        )));
    }
    if !new && !exists && session.is_some_and(|s| s.reviewed.is_some()) {
        return Err(session::conflict(path));
    }
    let selected = if exists {
        let bytes = fs::read(path)?;
        session::check(session, path, &bytes)?;
        if bytes == target {
            return Ok(None);
        }
        Selection {
            revision: Some(revision_from_bytes(&bytes, kind)?),
            hash: Some(digest(&bytes)),
        }
    } else {
        Selection {
            revision: None,
            hash: None,
        }
    };
    #[cfg(test)]
    crate::save_crash_tests::intervene("selected", path);
    Ok(Some(selected))
}

struct Pending {
    id: Id,
    path: PathBuf,
    revision: u64,
    bytes: Vec<u8>,
    binary: bool,
    kind: Option<DocumentKind>,
}

// Resolve before creating even a temporary file or a history ticket. Keep
// lexical paths so a link or parent component cannot silently retarget a save.
fn publication_path(manifest: &Path, state: &ProjectState) -> Result<PathBuf, FormatError> {
    let path = history::publication_path(manifest)?;
    let safe = |p: &Path| crate::recovery::safe(p).map_err(|e| FormatError::Invalid(e.to_string()));
    safe(&path)?;
    safe(&path.with_file_name(".eda"))?;
    for d in &state.manifest.documents {
        if Path::new(&d.path).is_absolute() {
            return Err(FormatError::Invalid("Absolute document path".into()));
        }
        safe(&path.with_file_name(&d.path))?;
    }
    Ok(path)
}

pub fn save_all(manifest_path: &Path, state: &ProjectState) -> Result<(), FormatError> {
    save_documents(manifest_path, state, None)
}

/// Use the existing journal for a chosen group of dirty documents.
pub fn save_documents(
    manifest_path: &Path,
    state: &ProjectState,
    ids: Option<&[Id]>,
) -> Result<(), FormatError> {
    save_group(manifest_path, state, ids, &[], false, None)
}
/// Resolve a first-save path. Every parent must already be a real directory.
pub fn new_path(root: &Path, relative: &str) -> Result<PathBuf, FormatError> {
    let mut path = root.to_owned();
    let bad = || {
        FormatError::Invalid(format!(
            "Choose a new relative filename in an existing project folder: {relative}"
        ))
    };
    let mut parts = relative.split('/').peekable();
    while let Some(part) = parts.next() {
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_uppercase();
        if part.trim() != part
            || part.ends_with('.')
            || stem.is_empty()
            || part
                .chars()
                .any(|c| c.is_control() || r#"\:*?"<>|"#.contains(c))
            || matches!(
                stem.as_str(),
                "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$"
            )
            || (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem[3..].chars().count() == 1
                && stem[3..].chars().all(char::is_numeric)
        {
            return Err(bad());
        }
        if parts.peek().is_none()
            && fs::read_dir(&path)?.any(|e| {
                e.is_ok_and(|e| {
                    e.file_name().to_string_lossy().to_lowercase() == part.to_lowercase()
                })
            })
        {
            return Err(FormatError::Invalid(format!("Already exists: {relative}")));
        }
        path.push(part);
        if parts.peek().is_some()
            && !fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir())
        {
            return Err(bad());
        }
    }
    Ok(path)
}

pub fn save_additions(
    manifest: &Path,
    state: &ProjectState,
    ids: &[Id],
    new: &[Id],
) -> Result<(), FormatError> {
    replace_additions(manifest, state, ids, new, None)
}

fn replace_additions(
    manifest: &Path,
    state: &ProjectState,
    ids: &[Id],
    new: &[Id],
    session: Option<&mut SessionSaves>,
) -> Result<(), FormatError> {
    validate_project(state)?;
    let root = manifest
        .parent()
        .ok_or_else(|| FormatError::Invalid("Project directory".into()))?;
    let mut paths = HashSet::new();
    for doc in &state.manifest.documents {
        if !paths.insert(doc.path.to_lowercase()) {
            return Err(FormatError::Invalid(format!(
                "Duplicate filename: {}",
                doc.path
            )));
        }
        if new.contains(&doc.id) {
            new_path(root, &doc.path)?;
        }
    }
    save_group(manifest, state, Some(ids), new, false, session)
}

/// Resume only when the live owner has checked the prior fingerprint and
/// every intended document is still part of the reviewed selection.
pub fn resume_documents(
    manifest: &Path,
    state: &ProjectState,
    ids: &[Id],
) -> Result<(), FormatError> {
    save_group(manifest, state, Some(ids), &[], true, None)
}

fn save_group(
    manifest_path: &Path,
    state: &ProjectState,
    ids: Option<&[Id]>,
    new: &[Id],
    resume: bool,
    session: Option<&mut SessionSaves>,
) -> Result<(), FormatError> {
    let mut tickets = vec![];
    let path = publication_path(manifest_path, state)?;
    let result = replace_group(&mut tickets, &path, state, ids, new, resume, session);
    // Each successful replacement has a durable private predecessor. Finish
    // the optional work even after a partial group, outside its write loop.
    for ticket in tickets {
        ticket.finish();
    }
    result
}

// A schematic-only save must not change the meaning of an unbound
// legacy choice on disk, even after an unsaved Reset to Base. Compare
// just the saved hierarchy and the selected schematic replacements.
fn check_legacy_paths(
    path: &Path,
    state: &ProjectState,
    includes: impl Fn(Id) -> bool,
) -> Result<(), FormatError> {
    if !path.try_exists()? {
        return Ok(());
    }
    let mut before = parse_project(&fs::read_to_string(path)?)?;
    before.project_options(true).map_err(FormatError::Invalid)?;
    if !before
        .variants
        .values()
        .any(|v| v.parts.values().any(|p| p.binding.is_none()))
    {
        return Ok(());
    }
    // Projected fields are already removed. Only direct legacy choices
    // need the old hierarchy, never grouped or already bound choices.
    before.variant_groups.clear();
    let mut after = before.clone();
    let mut old = eda_model::Schematic::default();
    let mut new = eda_model::Schematic::default();
    let root = path
        .parent()
        .ok_or_else(|| FormatError::Invalid("project folder".into()))?;
    for doc in before
        .documents
        .iter()
        .filter(|d| d.kind == DocumentKind::Schematic)
    {
        let original = decode_schematic(&cfb::read(&document_path(root, doc, true)?)?)?;
        if includes(doc.id) {
            let next = state
                .schematic
                .document(doc.id)
                .ok_or_else(|| FormatError::Invalid("missing schematic document".into()))?;
            new.sheets.extend(next.sheets);
            new.components.extend(next.components);
        } else {
            new.sheets.extend_from_slice(&original.sheets);
            new.components.extend_from_slice(&original.components);
        }
        old.sheets.extend(original.sheets);
        old.components.extend(original.components);
    }
    bind_legacy_variations(&mut before, &old)?;
    bind_legacy_variations(&mut after, &new)?;
    for (variant, v) in &before.variants {
        for (id, p) in &v.parts {
            if let Some(binding) = &p.binding
                && after.variants[variant].parts[id]
                    .binding
                    .as_ref()
                    .is_none_or(|b| b.path != binding.path)
            {
                return Err(FormatError::Invalid(format!(
                    "{} · Save the project manifest together with the schematic to retain the original variant path.",
                    binding.label
                )));
            }
        }
    }
    Ok(())
}

fn replace_group(
    tickets: &mut Vec<crate::recovery::Ticket>,
    manifest_path: &Path,
    state: &ProjectState,
    ids: Option<&[Id]>,
    new: &[Id],
    resume: bool,
    mut session: Option<&mut SessionSaves>,
) -> Result<(), FormatError> {
    let includes = |id| ids.is_none_or(|ids| ids.contains(&id));
    if !includes(state.manifest.id)
        && state
            .manifest
            .documents
            .iter()
            .any(|d| d.kind == DocumentKind::Schematic && includes(d.id))
    {
        check_legacy_paths(manifest_path, state, includes)?;
    }
    let root = manifest_path
        .parent()
        .ok_or_else(|| FormatError::Invalid("project folder".into()))?;
    fs::create_dir_all(root)?;
    if !state.valid_drop_hosts() {
        return Err(FormatError::Invalid(
            "Invalid teardrop host geometry".into(),
        ));
    }
    eda_model::requirements::native(state).map_err(FormatError::Invalid)?;
    let mut pending = Vec::new();
    for reference in &state.manifest.documents {
        if !includes(reference.id)
            || (ids.is_none() && state.unavailable_jobs.contains_key(&reference.id))
        {
            continue;
        }
        let (path, revision, bytes, binary) = render_member(
            root,
            reference,
            state,
            &state.manifest,
            session.as_deref_mut(),
        )?;
        pending.push(Pending {
            id: reference.id,
            path,
            revision,
            bytes,
            binary,
            kind: Some(reference.kind),
        });
    }
    if includes(state.manifest.id) {
        pending.push(Pending {
            id: state.manifest.id,
            path: manifest_path.to_path_buf(),
            revision: state.manifest.revision,
            bytes: write_project(&state.manifest)?.into_bytes(),
            binary: false,
            kind: None,
        });
    }
    session::verify(session.as_deref(), "rendered")?;
    // A live session can retry the exact interrupted library save. Re-render
    // every intended document and check the whole group before writing any
    // remaining member. Unknown bytes still require normal crash recovery.
    let pair = [state.symbols.id, state.footprints.id];
    let paired = new.is_empty() && pair.iter().all(|id| !id.is_nil() && includes(*id));
    if paired || resume {
        let journal = root.join(".eda/save-all.intent");
        if journal.try_exists()? {
            let retried = retry_documents(
                tickets,
                manifest_path,
                root,
                &state.manifest,
                &journal,
                &pending,
                if resume { &[] } else { &pair },
            )?;
            // Advance only the hashes actually replaced by the matched retry.
            for item in retried {
                session::target(session.as_deref_mut(), &item.path, &item.bytes);
            }
            session::verify(session.as_deref(), "retried")?;
        }
    }
    if paired {
        // Catch a read-only model directory before the symbol file changes.
        for item in pending.iter().filter(|p| pair.contains(&p.id)) {
            let probe = item
                .path
                .with_file_name(format!(".{}.pending", Id::new_v4()));
            drop(fs::File::create_new(&probe)?);
            fs::remove_file(probe)?;
        }
    }
    prepare_save(manifest_path)?;
    let mut changed = Vec::new();
    let mut entries = Vec::new();
    for item in pending {
        let Some(Selection {
            revision: prior_revision,
            hash: prior_hash,
        }) = select_change(
            &item.path,
            &item.bytes,
            item.kind,
            new.contains(&item.id),
            session.as_deref(),
        )?
        else {
            continue;
        };
        let path = item
            .path
            .strip_prefix(root)
            .map_err(|_| FormatError::Invalid("intent path".into()))?
            .to_string_lossy()
            .replace('\\', "/");
        entries.push(SaveEntry {
            document_id: item.id,
            path,
            prior_revision,
            target_revision: item.revision,
            prior_hash,
            target_hash: digest(&item.bytes),
        });
        changed.push(item);
    }
    session::verify(session.as_deref(), "selected_group")?;
    for item in &changed {
        session::target(session.as_deref_mut(), &item.path, &item.bytes);
    }
    let pending = changed;
    if pending.is_empty() {
        return Ok(());
    }
    let intent = SaveIntent {
        operation: Id::new_v4(),
        entries,
    };
    let local_dir = root.join(".eda");
    fs::create_dir_all(&local_dir)?;
    let intent_path = local_dir.join("save-all.intent");
    history::sync_parent(&local_dir)?;
    let journal_bytes =
        intent::encode(manifest_path, &intent, &pending).map_err(intent::interrupted)?;
    history::publish_bytes(&intent_path, &journal_bytes)?;
    let journal_handle = same_file::Handle::from_path(&intent_path)?;
    let retire = || -> Result<(), FormatError> {
        if intent_path.is_symlink()
            || same_file::Handle::from_path(&intent_path)? != journal_handle
            || fs::read(&intent_path)? != journal_bytes
        {
            return Err(FormatError::InterruptedSave(
                "Save intent changed during write".into(),
            ));
        }
        fs::remove_file(&intent_path)?;
        history::sync_parent(&intent_path)
    };
    // Install a completed and synced temporary file exclusively. Keep track
    // only of destinations actually created by this invocation.
    let mut published = Vec::new();
    let result = (|| -> Result<(), FormatError> {
        for (item, entry) in pending.iter().zip(&intent.entries) {
            if new.contains(&item.id) {
                use std::io::Write;
                let path = new_path(root, &entry.path)?;
                let tmp = path.with_file_name(format!(".{}.pending", Id::new_v4()));
                let mut f = fs::File::create_new(&tmp)?;
                let created = (|| -> Result<(), FormatError> {
                    f.write_all(&item.bytes)?;
                    f.sync_all()?;
                    let handle = same_file::Handle::from_file(f)?;
                    fs::hard_link(&tmp, &path)?;
                    published.push((item, entry, handle));
                    Ok(())
                })();
                let _ = fs::remove_file(&tmp);
                created?;
                history::sync_parent(&path)?;
                #[cfg(test)]
                if published.len() == 1 {
                    crate::save_crash_tests::after_addition(&path, &pending[1].path)?;
                }
            } else {
                if !new.is_empty() && item.path == manifest_path {
                    #[cfg(test)]
                    crate::save_crash_tests::before_membership()?;
                    for (doc, record, handle) in &published {
                        if same_file::Handle::from_path(&doc.path)? != *handle
                            || doc.path.is_symlink()
                            || fs::read(&doc.path)? != doc.bytes
                        {
                            return Err(FormatError::Invalid(format!(
                                "Changed during save: {}",
                                record.path
                            )));
                        }
                    }
                    if Some(digest(&fs::read(manifest_path)?)) != entry.prior_hash {
                        return Err(FormatError::Invalid("Project changed during save".into()));
                    }
                }
                save_bytes(
                    tickets,
                    (manifest_path, item.id),
                    &item.path,
                    &history::member_dir(root, &state.manifest, item.id)?,
                    entry.previous(),
                    &item.bytes,
                    item.binary,
                )?;
            }
        }
        Ok(())
    })();
    if let Err(err) = result {
        if new.is_empty() {
            return Err(err);
        }
        let unchanged = |entry: &SaveEntry| {
            fs::read(root.join(&entry.path)).is_ok_and(|b| Some(digest(&b)) == entry.prior_hash)
        };
        if intent.entries.last().is_some_and(unchanged) {
            let mut clear = true;
            for (item, entry, handle) in published {
                if same_file::Handle::from_path(&item.path).as_ref().ok() != Some(&handle)
                    || item.path.is_symlink()
                    || !item.path.canonicalize().is_ok_and(|p| {
                        p == root.canonicalize().unwrap_or_default().join(&entry.path)
                    })
                    || !fs::read(&item.path).is_ok_and(|b| b == item.bytes)
                    || fs::remove_file(&item.path).is_err()
                    || history::sync_parent(&item.path).is_err()
                {
                    clear = false;
                }
            }
            if clear
                && intent
                    .entries
                    .iter()
                    .filter(|e| !new.contains(&e.document_id))
                    .all(unchanged)
            {
                retire()?;
                return Err(err);
            }
        }
        return Err(FormatError::InterruptedSave(format!(
            "{err}. Partial save: {}. Preserve these files and use copperfold recover prior-copy before retrying.",
            intent
                .entries
                .iter()
                .map(|e| e.path.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    #[cfg(test)]
    crate::save_crash_tests::boundary("before_intent_removal");
    for entry in &intent.entries {
        let path = root.join(&entry.path);
        if path.is_symlink() || digest(&fs::read(&path)?) != entry.target_hash {
            return Err(FormatError::InterruptedSave(format!(
                "Changed before completion · {}",
                entry.path
            )));
        }
    }
    retire()
}

pub fn save_one(
    manifest_path: &Path,
    state: &ProjectState,
    document_id: Id,
) -> Result<(), FormatError> {
    replace_one(manifest_path, state, document_id, None)
}

fn replace_one(
    manifest_path: &Path,
    state: &ProjectState,
    document_id: Id,
    mut session: Option<&mut SessionSaves>,
) -> Result<(), FormatError> {
    let absolute = publication_path(manifest_path, state)?;
    let manifest_path = absolute.as_path();
    if !state.valid_drop_hosts() {
        return Err(FormatError::Invalid(
            "Invalid teardrop host geometry".into(),
        ));
    }
    eda_model::requirements::native(state).map_err(FormatError::Invalid)?;
    prepare_save(manifest_path)?;
    let root = manifest_path
        .parent()
        .ok_or_else(|| FormatError::Invalid("project folder".into()))?;
    let (path, bytes, kind) = if document_id == state.manifest.id {
        (
            manifest_path.to_path_buf(),
            write_project(&state.manifest)?.into_bytes(),
            None,
        )
    } else {
        let reference = state
            .manifest
            .documents
            .iter()
            .find(|reference| reference.id == document_id)
            .ok_or_else(|| FormatError::Invalid("unknown document ID".into()))?;
        if reference.kind == DocumentKind::Schematic {
            check_legacy_paths(manifest_path, state, |id| id == document_id)?;
        }
        let (path, _, bytes, _) = render_member(
            root,
            reference,
            state,
            &state.manifest,
            session.as_deref_mut(),
        )?;
        (path, bytes, Some(reference.kind))
    };
    session::verify(session.as_deref(), "rendered")?;
    let Some(selected) = select_change(&path, &bytes, kind, false, session.as_deref())? else {
        return Ok(());
    };
    let previous = history::Previous::Selected {
        revision: selected.revision.unwrap_or_default(),
        hash: selected.hash.as_deref(),
    };
    let binary = kind.is_some_and(|k| {
        !matches!(
            k,
            DocumentKind::ActiveBom | DocumentKind::OutputJob | DocumentKind::Drawing
        )
    });
    let dir = history::member_dir(root, &state.manifest, document_id)?;
    session::target(session, &path, &bytes);
    let mut tickets = vec![];
    save_bytes(
        &mut tickets,
        (manifest_path, document_id),
        &path,
        &dir,
        previous,
        &bytes,
        binary,
    )?;
    for ticket in tickets {
        ticket.finish();
    }
    Ok(())
}

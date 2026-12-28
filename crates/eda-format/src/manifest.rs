use crate::FormatError;
use eda_model::{Constraint, DocumentKind, DocumentRef, Id, Manifest, OutputJob};
use std::collections::{BTreeMap, HashSet};

type Sections = BTreeMap<String, BTreeMap<String, String>>;

fn parse_sections(source: &str) -> Result<Sections, FormatError> {
    if source.starts_with('\u{feff}') {
        return Err(FormatError::Invalid("UTF-8 BOM".into()));
    }
    let mut result = Sections::new();
    let mut active = String::new();
    for (index, raw) in source.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if name.is_empty() || result.contains_key(name) {
                return Err(FormatError::Invalid(format!(
                    "duplicate or empty section at line {}",
                    index + 1
                )));
            }
            active = name.to_owned();
            result.insert(active.clone(), BTreeMap::new());
            continue;
        }
        if active.is_empty() {
            return Err(FormatError::Invalid(format!(
                "assignment outside section at line {}",
                index + 1
            )));
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| FormatError::Invalid(format!("assignment at line {}", index + 1)))?;
        let key = key.trim();
        let value = value.trim();
        if key.is_empty()
            || !(value.starts_with('"') && serde_json::from_str::<String>(value).is_ok()
                || value.parse::<u64>().is_ok())
        {
            return Err(FormatError::Invalid(format!(
                "key or value at line {}",
                index + 1
            )));
        }
        if result
            .get_mut(&active)
            .expect("active section")
            .insert(key.to_owned(), value.to_owned())
            .is_some()
        {
            return Err(FormatError::Invalid(format!(
                "duplicate key at line {}",
                index + 1
            )));
        }
    }
    Ok(result)
}

fn get_string(section: &BTreeMap<String, String>, key: &str) -> Result<String, FormatError> {
    serde_json::from_str(
        section
            .get(key)
            .ok_or_else(|| FormatError::Invalid(format!("missing {key}")))?,
    )
    .map_err(|_| FormatError::Invalid(format!("invalid {key}")))
}

fn get_u64(section: &BTreeMap<String, String>, key: &str) -> Result<u64, FormatError> {
    section
        .get(key)
        .ok_or_else(|| FormatError::Invalid(format!("missing {key}")))?
        .parse()
        .map_err(|_| FormatError::Invalid(format!("invalid {key}")))
}

fn get_id(section: &BTreeMap<String, String>, key: &str) -> Result<Id, FormatError> {
    get_string(section, key)?
        .parse()
        .map_err(|_| FormatError::Invalid(format!("invalid {key}")))
}

fn only_keys(section: &BTreeMap<String, String>, allowed: &[&str]) -> Result<(), FormatError> {
    for key in section.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(FormatError::Invalid(format!("unknown key {key}")));
        }
    }
    Ok(())
}

fn valid_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
        && !path.contains(':')
}

fn q(value: &str) -> String {
    serde_json::to_string(value).expect("string serialization")
}

pub fn parse_project(source: &str) -> Result<Manifest, FormatError> {
    let mut sections = parse_sections(source)?;
    let project = sections
        .remove("project")
        .ok_or_else(|| FormatError::Invalid("missing project section".into()))?;
    only_keys(
        &project,
        &["format_version", "id", "name", "document_revision"],
    )?;
    let version = get_u64(&project, "format_version")?;
    if version != 1 {
        return Err(FormatError::UnsupportedVersion);
    }
    let id = get_id(&project, "id")?;
    let name = get_string(&project, "name")?;
    let revision = get_u64(&project, "document_revision")?;
    let mut documents = Vec::new();
    let mut attachments = BTreeMap::new();
    let mut addition_order = Vec::new();
    let mut display_order = vec![];
    let mut order = BTreeMap::new();
    let mut constraints = Vec::new();
    let mut extensions = BTreeMap::new();
    let mut variants = BTreeMap::new();
    let mut variant_groups = BTreeMap::new();
    let mut variant_names = HashSet::new();
    let mut paths = HashSet::new();
    for (section_name, section) in sections {
        if let Some(suffix) = section_name.strip_prefix("document.") {
            let document_id: Id = suffix
                .parse()
                .map_err(|_| FormatError::Invalid("document ID".into()))?;
            let kind = match get_string(&section, "kind")?.as_str() {
                "schematic" => DocumentKind::Schematic,
                "pcb" => DocumentKind::Pcb,
                "symbol_library" => DocumentKind::SymbolLibrary,
                "footprint_library" => DocumentKind::FootprintLibrary,
                "output_job" => DocumentKind::OutputJob,
                "active_bom" => DocumentKind::ActiveBom,
                "drawing" => DocumentKind::Drawing,
                _ => return Err(FormatError::Invalid("document kind".into())),
            };
            if kind == DocumentKind::Drawing {
                only_keys(
                    &section,
                    &["kind", "path", "format_version", "drawing_order"],
                )?;
                order.insert(document_id, get_u64(&section, "drawing_order")?);
            } else {
                only_keys(&section, &["kind", "path", "format_version"])?;
            }
            let path = get_string(&section, "path")?;
            if !valid_relative_path(&path) || !paths.insert(path.clone()) {
                return Err(FormatError::Invalid("document path".into()));
            }
            let format_version = get_u64(&section, "format_version")?
                .try_into()
                .map_err(|_| FormatError::UnsupportedVersion)?;
            if format_version != 1 {
                return Err(FormatError::UnsupportedVersion);
            }
            documents.push(DocumentRef {
                id: document_id,
                kind,
                path,
                format_version,
            });
        } else if let Some(suffix) = section_name.strip_prefix("constraint.") {
            only_keys(
                &section,
                &["rule_id", "scope_kind", "scope_id", "value", "unit"],
            )?;
            let constraint_id = suffix
                .parse()
                .map_err(|_| FormatError::Invalid("constraint ID".into()))?;
            constraints.push(Constraint {
                id: constraint_id,
                rule_id: get_string(&section, "rule_id")?,
                scope_kind: get_string(&section, "scope_kind")?,
                scope_id: get_id(&section, "scope_id")?,
                value: get_string(&section, "value")?,
                unit: get_string(&section, "unit")?,
            });
        } else if section_name == "extension.schematic_connectivity"
            && !matches!(
                section.get("mode").map(String::as_str),
                Some("1" | "2" | "3")
            )
        {
            return Err(FormatError::Invalid(
                "Unknown schematic connectivity mode".into(),
            ));
        } else if section_name == "extension.buses" {
            serde_json::from_str::<eda_model::project::BusOptions>(&get_string(
                &section, "settings",
            )?)
            .map_err(|e| FormatError::Invalid(format!("Invalid bus options · {e}")))?;
            extensions.insert(section_name, section);
        } else if let Some(suffix) = section_name.strip_prefix("extension.variant.") {
            let variant_id: Id = suffix
                .parse()
                .map_err(|_| FormatError::Invalid("variant ID".into()))?;
            let name = get_string(&section, "name")?;
            if !eda_model::project::AssemblyVariant::valid_name(&name)
                || !variant_names.insert(name.to_lowercase())
            {
                return Err(FormatError::Invalid(
                    "empty or duplicate variant name".into(),
                ));
            }
            let description = get_string(&section, "description")?;
            let vary_paste = match section.get("vary_paste").map(String::as_str) {
                None | Some("0") => false,
                Some("1") => true,
                _ => return Err(FormatError::Invalid("variant paste setting".into())),
            };
            let mut parts = BTreeMap::<Id, eda_model::project::PartVariation>::new();
            for key in section
                .keys()
                .filter(|k| !matches!(k.as_str(), "name" | "description" | "vary_paste"))
            {
                let (field, suffix) = key
                    .split_once('.')
                    .ok_or_else(|| FormatError::Invalid("variant field".into()))?;
                let id: Id = suffix
                    .parse()
                    .map_err(|_| FormatError::Invalid("variant component ID".into()))?;
                if id.to_string() != suffix {
                    return Err(FormatError::Invalid(
                        "noncanonical variant component ID".into(),
                    ));
                }
                let variation = parts.entry(id).or_default();
                match field {
                    "refit" if !variation.not_fitted && get_u64(&section, key)? == 1 => {
                        variation.refit = true
                    }
                    "not_fitted" if !variation.refit && get_u64(&section, key)? == 1 => {
                        variation.not_fitted = true
                    }
                    "alternate" => {
                        variation.alternate = Some(
                            serde_json::from_str(&get_string(&section, key)?)
                                .map_err(|_| FormatError::Invalid("variant alternate".into()))?,
                        )
                    }
                    "binding" => {
                        variation.binding = Some(
                            serde_json::from_str(&get_string(&section, key)?)
                                .map_err(|_| FormatError::Invalid("variant binding".into()))?,
                        )
                    }
                    "parameters" => {
                        let entries: Vec<(String, String)> =
                            serde_json::from_str(&get_string(&section, key)?)
                                .map_err(|_| FormatError::Invalid("variant parameters".into()))?;
                        for (name, value) in entries {
                            if variation.parameters.insert(name, value).is_some() {
                                return Err(FormatError::Invalid("duplicate parameter".into()));
                            }
                        }
                        variation.validate().map_err(FormatError::Invalid)?;
                    }
                    "comment" => variation.comment = Some(get_string(&section, key)?),
                    _ => return Err(FormatError::Invalid("invalid component variation".into())),
                }
            }
            if variants
                .insert(
                    variant_id,
                    eda_model::project::AssemblyVariant {
                        name,
                        description,
                        vary_paste,
                        parts,
                    },
                )
                .is_some()
            {
                return Err(FormatError::Invalid("duplicate variant ID".into()));
            }
        } else if let Some(key) = section_name.strip_prefix("attachment.") {
            only_keys(&section, &["path"])?;
            let id = key
                .parse()
                .map_err(|_| FormatError::Invalid("attachment ID".into()))?;
            if attachments
                .insert(id, get_string(&section, "path")?)
                .is_some()
            {
                return Err(FormatError::Invalid("duplicate attachment".into()));
            }
        } else if let Some(key) = section_name.strip_prefix("option_group.") {
            only_keys(&section, &["definition"])?;
            let id = key
                .parse()
                .map_err(|_| FormatError::Invalid("group ID".into()))?;
            let group = serde_json::from_str(&get_string(&section, "definition")?)
                .map_err(|_| FormatError::Invalid("group definition".into()))?;
            if variant_groups.insert(id, group).is_some() {
                return Err(FormatError::Invalid("duplicate group ID".into()));
            }
        } else if section_name == "panel" {
            only_keys(&section, &["order", "added"])?;
            if section.contains_key("added") {
                addition_order = serde_json::from_str(&get_string(&section, "added")?)
                    .map_err(|_| FormatError::Invalid("addition order".into()))?;
            }
            display_order = serde_json::from_str(&get_string(&section, "order")?)
                .map_err(|_| FormatError::Invalid("panel order".into()))?;
        } else if section_name.starts_with("extension.") {
            extensions.insert(section_name, section);
        } else {
            return Err(FormatError::Invalid(format!(
                "unknown section {section_name}"
            )));
        }
    }
    documents.sort_by_key(|d| order.get(&d.id).copied());
    if documents
        .iter()
        .filter(|doc| doc.kind == DocumentKind::Pcb)
        .count()
        > 1
    {
        return Err(FormatError::Invalid("multiple PCB documents".into()));
    }
    let mut manifest = Manifest {
        id,
        name,
        format_version: 1,
        revision,
        documents,
        attachments,
        display_order,
        addition_order,
        constraints,
        variants,
        variant_groups,
        extensions,
    };
    manifest
        .project_options(false)
        .map_err(FormatError::Invalid)?;
    validate_panel(&manifest)?;
    if !manifest.valid_workflow() {
        return Err(FormatError::Invalid("Unknown constraint workflow".into()));
    }
    manifest.parameters().map_err(FormatError::Invalid)?;
    eda_model::numbering::Numbering::read(&manifest).map_err(FormatError::Invalid)?;
    Ok(manifest)
}

fn validate_panel(m: &Manifest) -> Result<(), FormatError> {
    let mut ids: HashSet<_> = m.documents.iter().map(|d| d.id).collect();
    let mut paths: HashSet<_> = m.documents.iter().map(|d| d.path.to_lowercase()).collect();
    for (&id, path) in &m.attachments {
        if id.is_nil()
            || id == m.id
            || !ids.insert(id)
            || !valid_relative_path(path)
            || !paths.insert(path.to_lowercase())
            || path.split('/').any(|s| {
                s.starts_with('.')
                    || s.ends_with('.')
                    || s.trim() != s
                    || s.chars().any(char::is_control)
            })
            || crate::native::PROJECT.accepts(path)
        {
            return Err(FormatError::Invalid(format!("Invalid attachment {path}")));
        }
    }
    let mut added = ids.clone();
    if !m.addition_order.iter().all(|id| added.remove(id)) {
        return Err(FormatError::Invalid("Invalid addition order".into()));
    }
    if !m.display_order.iter().all(|id| ids.remove(id)) {
        return Err(FormatError::Invalid("Invalid panel order".into()));
    }
    Ok(())
}
pub fn write_project(manifest: &Manifest) -> Result<String, FormatError> {
    validate_panel(manifest)?;
    manifest.parameters().map_err(FormatError::Invalid)?;
    eda_model::numbering::Numbering::read(manifest).map_err(FormatError::Invalid)?;
    let mut sections = manifest.extensions.clone();
    if !manifest.display_order.is_empty() || !manifest.addition_order.is_empty() {
        sections.insert(
            "panel".into(),
            BTreeMap::from([(
                "order".into(),
                q(&serde_json::to_string(&manifest.display_order).unwrap()),
            )]),
        );
    }
    if !manifest.addition_order.is_empty() {
        sections.get_mut("panel").unwrap().insert(
            "added".into(),
            q(&serde_json::to_string(&manifest.addition_order).unwrap()),
        );
    }
    for (id, path) in &manifest.attachments {
        sections.insert(
            format!("attachment.{id}"),
            BTreeMap::from([("path".into(), q(path))]),
        );
    }
    let mut project = BTreeMap::new();
    project.insert("format_version".into(), "1".into());
    project.insert("id".into(), q(&manifest.id.to_string()));
    project.insert("name".into(), q(&manifest.name));
    project.insert("document_revision".into(), manifest.revision.to_string());
    sections.insert("project".into(), project);
    let mut names = HashSet::new();
    let mut direct = manifest.clone();
    direct.project_options(true).map_err(FormatError::Invalid)?;
    for (id, group) in &manifest.variant_groups {
        sections.insert(
            format!("option_group.{id}"),
            BTreeMap::from([(
                "definition".into(),
                q(&serde_json::to_string(group).unwrap()),
            )]),
        );
    }
    for (id, variant) in &direct.variants {
        if !eda_model::project::AssemblyVariant::valid_name(&variant.name)
            || !names.insert(variant.name.to_lowercase())
        {
            return Err(FormatError::Invalid(
                "invalid or duplicate variant name".into(),
            ));
        }
        let mut fields = BTreeMap::from([
            ("name".into(), q(&variant.name)),
            ("description".into(), q(&variant.description)),
        ]);
        if variant.vary_paste {
            fields.insert("vary_paste".into(), "1".into());
        }
        for (part, variation) in &variant.parts {
            variation.validate().map_err(FormatError::Invalid)?;
            if let Some(binding) = &variation.binding {
                fields.insert(
                    format!("binding.{part}"),
                    q(&serde_json::to_string(binding).unwrap()),
                );
            }
            if !variation.parameters.is_empty() {
                fields.insert(
                    format!("parameters.{part}"),
                    q(
                        &serde_json::to_string(&variation.parameters.iter().collect::<Vec<_>>())
                            .unwrap(),
                    ),
                );
            }
            if let Some(a) = &variation.alternate {
                fields.insert(
                    format!("alternate.{part}"),
                    q(&serde_json::to_string(a).unwrap()),
                );
            }
            if variation.refit {
                if variation.not_fitted {
                    return Err(FormatError::Invalid("contradictory population".into()));
                }
                fields.insert(format!("refit.{part}"), "1".into());
            }
            if variation.not_fitted {
                fields.insert(format!("not_fitted.{part}"), "1".into());
            }
            if let Some(value) = &variation.comment {
                fields.insert(format!("comment.{part}"), q(value));
            }
        }
        sections.insert(format!("extension.variant.{id}"), fields);
    }
    let mut rank = 0;
    for doc in &manifest.documents {
        if !valid_relative_path(&doc.path) || doc.format_version != 1 {
            return Err(FormatError::Invalid("document reference".into()));
        }
        let kind = match doc.kind {
            DocumentKind::Schematic => "schematic",
            DocumentKind::Pcb => "pcb",
            DocumentKind::SymbolLibrary => "symbol_library",
            DocumentKind::FootprintLibrary => "footprint_library",
            DocumentKind::OutputJob => "output_job",
            DocumentKind::ActiveBom => "active_bom",
            DocumentKind::Drawing => "drawing",
        };
        let mut fields = BTreeMap::from([
            ("kind".into(), q(kind)),
            ("path".into(), q(&doc.path)),
            ("format_version".into(), "1".into()),
        ]);
        if doc.kind == DocumentKind::Drawing {
            fields.insert("drawing_order".into(), rank.to_string());
            rank += 1;
        }
        sections.insert(format!("document.{}", doc.id), fields);
    }
    for constraint in &manifest.constraints {
        sections.insert(
            format!("constraint.{}", constraint.id),
            BTreeMap::from([
                ("rule_id".into(), q(&constraint.rule_id)),
                ("scope_kind".into(), q(&constraint.scope_kind)),
                ("scope_id".into(), q(&constraint.scope_id.to_string())),
                ("value".into(), q(&constraint.value)),
                ("unit".into(), q(&constraint.unit)),
            ]),
        );
    }
    let mut out = String::new();
    for (name, section) in sections {
        out.push_str(&format!("[{name}]\n"));
        for (key, value) in section {
            out.push_str(&format!("{key} = {value}\n"));
        }
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    Ok(out)
}

pub fn parse_output_template(source: &str) -> Result<OutputJob, FormatError> {
    // BTreeMap and Value otherwise keep the last occurrence. A shadowed
    // attachment, filter or print setting would disappear before review.
    if let Some(layout) = parse_sections(source)?.get("layout") {
        serde_json::from_str::<UniqueKeys>(&get_string(layout, "jobs")?)
            .map_err(|e| FormatError::Invalid(format!("Output layout: {e}")))?;
    }
    parse_output_job(source)
}

struct UniqueKeys;
impl<'de> serde::Deserialize<'de> for UniqueKeys {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(Self)
    }
}
impl<'de> serde::de::Visitor<'de> for UniqueKeys {
    type Value = Self;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON with distinct keys")
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self, A::Error> {
        let mut keys = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key) {
                return Err(serde::de::Error::custom("duplicate setting"));
            }
            map.next_value::<Self>()?;
        }
        Ok(self)
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self, A::Error> {
        while seq.next_element::<Self>()?.is_some() {}
        Ok(self)
    }
    fn visit_unit<E>(self) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_bool<E>(self, _: bool) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_i64<E>(self, _: i64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_u64<E>(self, _: u64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_f64<E>(self, _: f64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_str<E>(self, _: &str) -> Result<Self, E> {
        Ok(self)
    }
}

pub fn parse_output_job(source: &str) -> Result<OutputJob, FormatError> {
    let mut sections = parse_sections(source)?;
    let job = sections
        .remove("job")
        .ok_or_else(|| FormatError::Invalid("missing job".into()))?;
    let gerber = sections
        .remove("gerber")
        .ok_or_else(|| FormatError::Invalid("missing gerber".into()))?;
    let drill = sections
        .remove("drill")
        .ok_or_else(|| FormatError::Invalid("missing drill".into()))?;
    let drc = sections
        .remove("drc")
        .ok_or_else(|| FormatError::Invalid("missing drc".into()))?;
    only_keys(&job, &["format_version", "id", "document_revision", "name"])?;
    only_keys(
        &gerber,
        &["enabled", "units", "precision", "layers", "mask_polarity"],
    )?;
    only_keys(
        &drill,
        &[
            "enabled",
            "units",
            "precision",
            "origin",
            "separate_plating",
        ],
    )?;
    only_keys(&drc, &["enabled", "report_format"])?;
    let layout = match get_u64(&job, "format_version")? {
        1 => None,
        2 => {
            let section = sections
                .remove("layout")
                .ok_or_else(|| FormatError::Invalid("Missing output layout".into()))?;
            only_keys(&section, &["jobs"])?;
            Some(
                serde_json::from_str(&get_string(&section, "jobs")?)
                    .map_err(|e| FormatError::Invalid(format!("Invalid output layout: {e}")))?,
            )
        }
        _ => return Err(FormatError::UnsupportedVersion),
    };
    let registration: Option<eda_model::outputs::Registration> = sections
        .remove("registration")
        .map(|s| {
            only_keys(&s, &["settings"])?;
            serde_json::from_str(&get_string(&s, "settings")?)
                .map_err(|e| FormatError::Invalid(format!("Plot settings: {e}")))
        })
        .transpose()?;
    let r = registration.unwrap_or_default();
    let valid_profile = r.valid()
        && get_u64(&gerber, "enabled")? == 1
        && get_string(&gerber, "units")? == r.format.units()
        && get_string(&gerber, "precision")? == r.format.precision()
        && get_string(&gerber, "mask_polarity")? == "openings"
        && get_string(&drill, "units")? == r.format.units()
        && get_string(&drill, "precision")? == r.format.precision()
        && get_string(&drill, "origin")? == r.reference()
        && get_u64(&drill, "separate_plating")? == 1
        && get_string(&drc, "report_format")? == "json";
    if !valid_profile {
        return Err(FormatError::Invalid("output profile".into()));
    }
    if get_u64(&drill, "enabled")? > 1 || get_u64(&drc, "enabled")? > 1 {
        return Err(FormatError::Invalid("Expected enabled = 0 or 1".into()));
    }
    let drill_enabled = get_u64(&drill, "enabled")? == 1;
    let drc_enabled = get_u64(&drc, "enabled")? == 1;
    let names = get_string(&gerber, "layers")?;
    let gerber_layers = if names.is_empty() {
        Vec::new()
    } else {
        names.split(',').map(str::to_owned).collect()
    };
    if !OutputJob::valid_layers(&gerber_layers) {
        return Err(FormatError::Invalid("Gerber layer list".into()));
    }
    if sections.keys().any(|name| !name.starts_with("extension.")) {
        return Err(FormatError::Invalid("unknown output section".into()));
    }
    let variant_id = sections
        .get_mut("extension.assembly")
        .and_then(|section| section.remove("variant_id"))
        .map(|v| {
            serde_json::from_str::<Id>(&v)
                .map_err(|_| FormatError::Invalid("output variant ID".into()))
        })
        .transpose()?;
    if sections
        .get("extension.assembly")
        .is_some_and(BTreeMap::is_empty)
    {
        sections.remove("extension.assembly");
    }
    let job = OutputJob {
        registration,
        layout,
        variant_id,
        id: get_id(&job, "id")?,
        revision: get_u64(&job, "document_revision")?,
        name: get_string(&job, "name")?,
        gerber_layers,
        drill_enabled,
        drc_enabled,
        extensions: sections,
    };
    job.check_layout()
        .map_err(|s| FormatError::Invalid(s.into()))?;
    Ok(job)
}

pub fn write_output_job(job: &OutputJob) -> Result<String, FormatError> {
    if !OutputJob::valid_layers(&job.gerber_layers) {
        return Err(FormatError::Invalid("Gerber layer list".into()));
    }
    let mut sections = job.extensions.clone();
    let r = job.registration.unwrap_or_default();
    if job.registration.is_some() {
        sections.insert(
            "registration".into(),
            BTreeMap::from([("settings".into(), q(&serde_json::to_string(&r).unwrap()))]),
        );
    }
    job.check_layout()
        .map_err(|s| FormatError::Invalid(s.into()))?;
    if let Some(layout) = &job.layout {
        sections.insert(
            "layout".into(),
            BTreeMap::from([("jobs".into(), q(&serde_json::to_string(layout).unwrap()))]),
        );
    }
    if let Some(id) = job.variant_id {
        sections
            .entry("extension.assembly".into())
            .or_default()
            .insert("variant_id".into(), q(&id.to_string()));
    }
    sections.insert(
        "job".into(),
        BTreeMap::from([
            (
                "format_version".into(),
                if job.layout.is_some() { "2" } else { "1" }.into(),
            ),
            ("id".into(), q(&job.id.to_string())),
            ("document_revision".into(), job.revision.to_string()),
            ("name".into(), q(&job.name)),
        ]),
    );
    sections.insert(
        "gerber".into(),
        BTreeMap::from([
            ("enabled".into(), "1".into()),
            ("units".into(), q(r.format.units())),
            ("precision".into(), q(&r.format.precision())),
            ("layers".into(), q(&job.gerber_layers.join(","))),
            ("mask_polarity".into(), q("openings")),
        ]),
    );
    sections.insert(
        "drill".into(),
        BTreeMap::from([
            ("enabled".into(), u8::from(job.drill_enabled).to_string()),
            ("units".into(), q(r.format.units())),
            ("precision".into(), q(&r.format.precision())),
            ("origin".into(), q(r.reference())),
            ("separate_plating".into(), "1".into()),
        ]),
    );
    sections.insert(
        "drc".into(),
        BTreeMap::from([
            ("enabled".into(), u8::from(job.drc_enabled).to_string()),
            ("report_format".into(), q("json")),
        ]),
    );
    let mut out = String::new();
    for (name, section) in sections {
        out.push_str(&format!("[{name}]\n"));
        for (key, value) in section {
            out.push_str(&format!("{key} = {value}\n"));
        }
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    Ok(out)
}

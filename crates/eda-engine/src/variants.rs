mod groups;
use crate::EngineError;
use eda_model::{
    Id, ProjectState,
    project::{AssemblyVariant, PartVariation},
};
pub use groups::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariationEdit {
    NotFitted(bool),
    Toggle,
    InheritFit,
    Parameter { name: String, value: Option<String> },
    Comment(Option<String>),
    Alternate(Option<eda_model::project::Alternate>),
    Reset,
}
pub(crate) fn name(
    s: &ProjectState,
    name: &str,
    except: Option<Id>,
) -> Result<String, EngineError> {
    let name = name.trim();
    if !AssemblyVariant::valid_name(name)
        || s.manifest
            .variants
            .iter()
            .any(|(id, v)| Some(*id) != except && v.name.to_lowercase() == name.to_lowercase())
    {
        return Err(EngineError::InvalidVariant(
            "Enter a unique variant name distinct from the base design".into(),
        ));
    }
    Ok(name.into())
}
pub(crate) fn edit_parts(
    s: &mut ProjectState,
    id: Id,
    parts: &[Id],
    edit: VariationEdit,
) -> Result<(), EngineError> {
    let variant = s.manifest.variants.get(&id).ok_or(EngineError::UnknownId)?;
    let targets = rows(s);
    if edit != VariationEdit::Reset && !matches!(edit, VariationEdit::Alternate(None)) {
        for g in s
            .manifest
            .variant_groups
            .values()
            .filter(|g| g.subscribers.contains_key(&id))
        {
            if let Some(issue) = drift(s, g) {
                return Err(EngineError::InvalidVariant(issue));
            }
        }
    }
    let mut resolved = vec![];
    let mut seen = HashSet::new();
    if parts.is_empty() {
        return Err(EngineError::InvalidVariant("Select a component".into()));
    }
    for requested in parts {
        let source = s
            .schematic
            .components
            .iter()
            .find(|c| c.id == *requested)
            .map_or(*requested, |c| c.physical_id());
        let row = targets.iter().find(|r| r.id == source);
        if !seen.insert(source) {
            return Err(EngineError::InvalidVariant(
                "Duplicate physical target".into(),
            ));
        }
        let mut change = edit.clone();
        if let Some(r) = row {
            let c = &r.component;
            if edit == VariationEdit::Toggle {
                change = VariationEdit::NotFitted(
                    population(Some(variant), r.id, &c.value, c.part_options.dnp).0,
                )
            }
            if let VariationEdit::Alternate(Some(a)) = &change
                && !alternatives(s, Some(variant), c).contains(a)
            {
                return Err(EngineError::InvalidVariant(format!(
                    "{}: choose an approved part for a unique, fitted occurrence",
                    r.designator
                )));
            }
            if edit != VariationEdit::Reset
                && variant
                    .parts
                    .get(&source)
                    .and_then(|p| p.binding.as_ref())
                    .is_some_and(|b| b.path != r.binding.path)
            {
                return Err(EngineError::InvalidVariant(format!(
                    "{}: changed source path. Reset to Base first",
                    r.designator
                )));
            }
            if matches!(change, VariationEdit::NotFitted(_))
                && s.manifest.variant_groups.values().any(|g| {
                    g.subscribers
                        .get(&id)
                        .and_then(|opt| g.options.get(opt))
                        .and_then(|o| o.parts.get(&source))
                        .is_some_and(|p| p.refit || p.not_fitted)
                })
            {
                return Err(EngineError::InvalidVariant(format!(
                    "{} · Fitted conflicts with a shared option. Detach it first.",
                    r.designator
                )));
            }
        } else if parts.len() != 1
            || !variant.parts.contains_key(&source)
            || !matches!(edit, VariationEdit::Reset | VariationEdit::Alternate(None))
        {
            return Err(EngineError::InvalidVariant(
                "Select existing physical components for the variation".into(),
            ));
        }
        resolved.push((source, row, change));
    }
    s.manifest
        .project_options(true)
        .map_err(EngineError::InvalidVariant)?;
    let v = s.manifest.variants.get_mut(&id).unwrap();
    // A direct reset must not report success for a shared field. Allow
    // heterogeneous selections to reset their direct edits together.
    let resets = |p: &PartVariation| match &edit {
        VariationEdit::Parameter { name, value: None } => {
            Some((name.as_str(), p.parameters.contains_key(name)))
        }
        VariationEdit::Comment(None) => Some(("Comment", p.comment.is_some())),
        VariationEdit::Alternate(None) => Some(("Alternate Part", p.alternate.is_some())),
        VariationEdit::InheritFit => Some(("Fitted", p.refit || p.not_fitted)),
        VariationEdit::Reset => Some(("Variation", !p.empty())),
        _ => None,
    };
    if !resolved.iter().any(|(source, ..)| {
        v.parts
            .get(source)
            .and_then(resets)
            .is_some_and(|(_, present)| present)
    }) {
        for group in s.manifest.variant_groups.values() {
            let Some(option) = group
                .subscribers
                .get(&id)
                .and_then(|key| group.options.get(key))
            else {
                continue;
            };
            for (source, ..) in &resolved {
                if let Some((field, true)) = option.parts.get(source).and_then(resets) {
                    return Err(EngineError::InvalidVariant(format!(
                        "{} · {field} inherited from {} / {}. Edit the option or detach it first.",
                        group.members[source].label, group.name, option.name
                    )));
                }
            }
        }
    }
    for (source, row, change) in resolved {
        let p = v.parts.entry(source).or_default();
        if let Some(r) = row {
            set_field(p, &change, r, false)?;
            if !r.binding.path.is_empty() {
                p.binding = Some(r.binding.clone());
            }
        } else if edit == VariationEdit::Reset {
            *p = PartVariation::default()
        } else {
            p.alternate = None
        }
        if p.empty() {
            v.parts.remove(&source);
        }
    }
    s.manifest
        .project_options(false)
        .map_err(EngineError::InvalidVariant)
}
pub fn sorted(s: &ProjectState) -> Vec<(Id, &AssemblyVariant)> {
    let mut rows: Vec<_> = s.manifest.variants.iter().map(|(id, v)| (*id, v)).collect();
    rows.sort_unstable_by(|a, b| a.1.name.cmp(&b.1.name));
    rows
}
/// For assembly only. Base DNP does not suppress electrical simulation.
pub fn population<'a>(
    variant: Option<&'a AssemblyVariant>,
    id: Id,
    base: &'a str,
    dnp: bool,
) -> (bool, &'a str) {
    let (enabled, value) = effective(variant, id, base);
    let refit = variant
        .and_then(|v| v.parts.get(&id))
        .is_some_and(|p| p.refit);
    (enabled && (!dnp || refit), value)
}

pub fn absent(s: &ProjectState, variant: Option<&AssemblyVariant>) -> HashSet<Id> {
    let expanded = crate::channels::expanded(s);
    let mut ids: HashSet<_> = expanded
        .schematic
        .components
        .iter()
        .filter(|c| !population(variant, c.physical_id(), &c.value, c.part_options.dnp).0)
        .map(|c| c.physical_id())
        .collect();
    // Imported PCB flags are independent until an explicit assembly ECO.
    // Shared and direct fit edits override either inherited source.
    for c in &s.pcb.components {
        if let Some(h) = c.assembly_flags() {
            if population(variant, c.source_component_id, "", h.dnp).0 {
                ids.remove(&c.source_component_id);
            } else {
                ids.insert(c.source_component_id);
            }
        }
    }
    if let Some(v) = variant {
        ids.extend(
            v.parts
                .iter()
                .filter(|(_, p)| p.not_fitted)
                .map(|(&id, _)| id),
        );
    }
    ids
}

/// Explicit variant exclusions and comment overrides.
pub fn effective<'a>(
    variant: Option<&'a AssemblyVariant>,
    id: Id,
    base: &'a str,
) -> (bool, &'a str) {
    let part = variant.and_then(|v| v.parts.get(&id));
    (
        !part.is_some_and(|p| p.not_fitted),
        part.and_then(|p| p.comment.as_deref()).unwrap_or(base),
    )
}

pub fn consolidated_bom(s: &ProjectState) -> String {
    use std::collections::BTreeMap;
    let variants = sorted(s);
    let mut header = vec![
        "Library Reference",
        "Comment",
        "Footprint",
        "Designators",
        "Base design",
    ];
    let first_quantity = header.len();
    let mut out = String::new();
    let imported = crate::assembly::bom_for(s, None, true)
        .iter()
        .any(|l| crate::assembly::imported_ratings(s, l).is_some());
    let sourced = imported
        || !s.symbols.solutions.is_empty()
        || s.schematic.components.iter().any(|c| {
            c.part_options.catalog_part.is_some()
                || c.part_options
                    .generic
                    .as_ref()
                    .is_some_and(|r| !r.mpn.is_empty() || !r.order_code.is_empty())
        });
    let generic = imported
        || s.schematic
            .components
            .iter()
            .any(|c| c.part_options.generic.is_some() || c.part_options.catalog_part.is_some());
    if generic {
        header.extend(crate::assembly::GENERIC_COLUMNS);
    }
    if sourced {
        header.extend(crate::assembly::SOURCING_COLUMNS);
    }
    let ids = crate::assembly::duplicate_footprints(s);
    if ids {
        header.extend(["Symbol ID", "Footprint ID"]);
    }
    // Reserve metadata and every original name first, so a generated label
    // never takes another population's name. Give formula-like names a safe
    // prefix before CSV escaping can conflate e.g. =123 with '=123.
    let metadata: HashSet<_> = header.iter().map(|s| s.to_lowercase()).collect();
    let mut reserved = metadata.clone();
    reserved.extend(variants.iter().map(|(_, v)| v.name.to_lowercase()));
    let labels: Vec<_> = variants
        .iter()
        .map(|(_, v)| {
            let mut label = v.name.clone();
            if crate::assembly::formula(&label) || metadata.contains(&label.to_lowercase()) {
                loop {
                    label.insert_str(0, "Variant · ");
                    if reserved.insert(label.to_lowercase()) {
                        break;
                    }
                }
            }
            label
        })
        .collect();
    header.splice(
        first_quantity..first_quantity,
        labels.iter().map(String::as_str),
    );
    crate::assembly::csv_row(&mut out, &header);
    let mut groups = BTreeMap::new();
    for (col, variant) in std::iter::once(None)
        .chain(variants.iter().map(|(_, v)| Some(*v)))
        .enumerate()
    {
        for line in crate::assembly::bom_for(s, variant, false) {
            let key = (
                line.library_reference,
                line.value,
                line.footprint,
                line.symbol_id,
                line.footprint_id,
                crate::assembly::rating_cells(s, &line),
                crate::active_bom::cells(s, &line),
            );
            let (counts, designators) = groups.entry(key).or_insert_with(|| {
                (
                    vec![0; variants.len() + 1],
                    std::collections::BTreeSet::new(),
                )
            });
            counts[col] += line.designators.len();
            designators.extend(line.designators);
        }
    }
    for ((symbol, value, fp, symbol_id, fp_id, fields, sourcing), (counts, designators)) in groups {
        let counts: Vec<_> = counts.iter().map(usize::to_string).collect();
        let designators = designators.into_iter().collect::<Vec<_>>().join(", ");
        let mut cells = vec![symbol, value, fp, &designators];
        cells.extend(counts.iter().map(String::as_str));
        if generic {
            cells.extend(fields.iter().map(String::as_str));
        }
        if sourced {
            cells.extend(sourcing);
        }
        let symbol_id = symbol_id.to_string();
        let fp_id = fp_id.map(|id| id.to_string()).unwrap_or_default();
        if ids {
            cells.extend([symbol_id.as_str(), fp_id.as_str()])
        }
        crate::assembly::csv_row(&mut out, &cells);
    }
    out
}

pub(crate) fn escape_markup(text: &str) -> String {
    text.replace(
        |c: char| {
            (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{fffe}' | '\u{ffff}')
        },
        "�",
    )
    .replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace('>', "&gt;")
    .replace('"', "&quot;")
}

pub fn detail_report(s: &ProjectState, v: Option<&AssemblyVariant>) -> String {
    use std::fmt::Write;
    let title = v.map_or("Base design", |v| &v.name);
    let mut out = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>{}</title><h1>{}</h1><p>{}</p><table><thead><tr><th>Designator</th><th>Base comment</th><th>Variant comment</th><th>Assembly</th><th>Source path</th><th>Parameters</th></tr></thead><tbody>",
        escape_markup(title),
        escape_markup(title),
        escape_markup(v.map_or("", |v| &v.description))
    );
    let lines = crate::assembly::bom_for(s, v, true);
    let imported = crate::assembly::bom_for(s, None, true)
        .iter()
        .any(|l| crate::assembly::imported_ratings(s, l).is_some());
    let sourced = imported
        || !s.symbols.solutions.is_empty()
        || lines
            .iter()
            .any(|l| !crate::active_bom::cells(s, l)[1].is_empty());
    if sourced {
        out = out.replace(
            "</tr></thead>",
            "<th>Manufacturer</th><th>MPN</th><th>Source</th></tr></thead>",
        )
    }
    let excluded = crate::assembly::assembly_exclusions(s);
    for row in rows(s) {
        let p = &row.component;
        if !p.part_options.linked_hardware
            && p.footprint_id.is_some_and(|id| excluded.contains(&id))
        {
            continue;
        }
        let (fitted, comment) = population(v, row.id, &p.value, p.part_options.dnp);
        let mut metadata = String::new();
        let overrides = v.and_then(|v| v.parts.get(&row.id)).map(|p| &p.parameters);
        let mut parameters = row.parameters;
        if let Some(fields) = overrides {
            parameters.extend(fields.clone())
        }
        for (key, value) in parameters {
            let origin = if overrides.is_some_and(|m| m.contains_key(&key)) {
                "varied"
            } else {
                "inherited"
            };
            write!(
                metadata,
                "<div>{} = {} ({origin})</div>",
                escape_markup(&key),
                escape_markup(&value)
            )
            .unwrap();
        }
        let mut extra = String::new();
        if sourced {
            let fields = lines
                .iter()
                .find(|l| l.occurrences.contains(&row.id))
                .map_or([""; 4], |l| crate::active_bom::cells(s, l));
            let source = match v
                .and_then(|v| v.parts.get(&p.physical_id()))
                .and_then(|p| p.alternate.as_ref())
            {
                None => "Base".into(),
                Some(a) if !fitted => {
                    format!("{} {}", alternate_status(s, v, p, a), a.mpn)
                }
                Some(_) if fields[2].is_empty() => "Alternate · supplier offer unavailable".into(),
                Some(_) => "Alternate".into(),
            };
            extra = format!(
                "<td>{}</td><td>{}</td><td>{}</td>",
                escape_markup(fields[0]),
                escape_markup(fields[1]),
                escape_markup(&source)
            );
        }
        writeln!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{metadata}</td>{extra}</tr>",
            escape_markup(&p.designator),
            escape_markup(&p.value),
            escape_markup(comment),
            if fitted { "Fitted" } else { "Not Fitted" }, escape_markup(&row.path)
        )
        .unwrap();
    }
    out.push_str("</tbody></table></html>\n");
    out
}

fn variant_stencil(s: &ProjectState, v: &AssemblyVariant) -> bool {
    v.vary_paste
        && s.output_job.layout.as_ref().is_none_or(|l| {
            l.active
                .folder()
                .is_some_and(|f| f.links.contains(&eda_model::outputs::Generator::Gerber))
        })
        && s.output_job
            .gerber_layers
            .iter()
            .any(|l| l.ends_with("_paste"))
}
pub fn physical_output_requested(s: &ProjectState, v: &AssemblyVariant) -> bool {
    use eda_model::project::AssemblyOutput;
    s.output_job.assembly_enabled(AssemblyOutput::PickPlace)
        || s.output_job
            .assembly_enabled(AssemblyOutput::AssemblyDrawings)
        || variant_stencil(s, v)
}

/// Placement files depend on the applied ECO. A variant cannot assign a physical
/// placement to a missing, stale or ambiguous source footprint.
pub fn placement_problems(s: &ProjectState, v: &AssemblyVariant) -> Vec<String> {
    physical_problems(
        s,
        Some(v),
        s.output_job
            .assembly_enabled(eda_model::project::AssemblyOutput::AssemblyDrawings)
            || variant_stencil(s, v),
    )
}
pub(crate) fn physical_problems(
    s: &ProjectState,
    v: Option<&AssemblyVariant>,
    include_absent: bool,
) -> Vec<String> {
    let expanded = crate::channels::expanded(s);
    let s = expanded.as_ref();
    use std::collections::HashMap;
    let mut physical = HashMap::new();
    let mut errors = Vec::new();
    for p in &s.pcb.components {
        if physical.insert(p.source_component_id, p).is_some() {
            errors.push(format!("{} has duplicate PCB placements", p.designator));
        }
    }
    let mut seen = HashSet::new();
    for p in s
        .schematic
        .components
        .iter()
        .filter(|c| c.part_options.on_board() && seen.insert(c.physical_id()))
    {
        let pcb = physical.remove(&p.physical_id());
        let base = pcb
            .and_then(|c| c.assembly_flags())
            .map_or(p.part_options.dnp, |h| h.dnp);
        if !population(v, p.physical_id(), &p.value, base).0 && !include_absent {
            continue;
        }
        match pcb {
            None => errors.push(format!("{} has no PCB placement", p.designator)),
            Some(c) if c.designator != p.designator || Some(c.footprint_id) != p.footprint_id => {
                errors.push(format!("{} has a stale PCB placement", p.designator))
            }
            Some(c)
                if !s
                    .footprints
                    .footprints
                    .iter()
                    .any(|f| f.id == c.footprint_id) =>
            {
                errors.push(format!("{} has a missing footprint", p.designator))
            }
            _ => {}
        }
    }
    errors.extend(
        physical
            .values()
            // A self-linked pinless placement or a loose board has its own
            // assembly flags. Stale schematic links still require review.
            .filter(|p| {
                let standalone = !include_absent
                    && v.is_none()
                    && !s.manifest.has(eda_model::DocumentKind::Schematic)
                    && s.schematic.sheets.is_empty()
                    && p.standalone.is_some();
                !standalone
                    && !(p.hardware.is_some()
                        && (p.source_component_id == p.id || s.schematic.sheets.is_empty()))
            })
            .map(|p| format!("{} has no schematic source", p.designator)),
    );
    errors.sort();
    errors
}

pub fn alternatives(
    s: &ProjectState,
    v: Option<&AssemblyVariant>,
    c: &eda_model::Component,
) -> Vec<eda_model::project::Alternate> {
    if !population(v, c.physical_id(), &c.value, c.part_options.dnp).0 {
        return vec![];
    }
    reviewed_choices(s, v, c)
}
fn reviewed_choices(
    s: &ProjectState,
    v: Option<&AssemblyVariant>,
    c: &eda_model::Component,
) -> Vec<eda_model::project::Alternate> {
    use crate::active_bom::*;
    if !crate::channels::occurrences(&s.schematic)
        .any(|(_, id, name)| id == c.physical_id() && name == c.designator)
        || !valid_mapping(s, c)
        || crate::channels::occurrences(&s.schematic)
            .any(|(_, id, name)| name.eq_ignore_ascii_case(&c.designator) && id != c.physical_id())
    {
        return vec![];
    }
    let Some(line) = crate::assembly::bom_for(s, v, true)
        .into_iter()
        .find(|l| l.occurrences.contains(&c.physical_id()))
    else {
        return vec![];
    };
    let design = design_id(&line);
    group(s, design)
        .into_iter()
        .flat_map(|g| &g.choices)
        .filter(|choice| approved(s, &line, choice))
        .map(|choice| eda_model::project::Alternate {
            design,
            manufacturer: choice.part.manufacturer.clone(),
            mpn: choice.part.mpn.clone(),
            source: c.designator.clone(),
        })
        .collect()
}
pub fn alternate_status(
    s: &ProjectState,
    v: Option<&AssemblyVariant>,
    c: &eda_model::Component,
    a: &eda_model::project::Alternate,
) -> &'static str {
    let suspended = !population(v, c.physical_id(), &c.value, c.part_options.dnp).0;
    let approved = reviewed_choices(s, v, c).iter().any(|other| {
        other.design == a.design && other.manufacturer == a.manufacturer && other.mpn == a.mpn
    });
    match (suspended, approved) {
        (true, false) => "Suspended · stale",
        (true, true) => "Suspended · approved",
        (false, true) => "Approved",
        (false, false) => "Stale",
    }
}
pub fn check_alternates(s: &ProjectState, v: &AssemblyVariant) -> Result<(), String> {
    if let Some((&variant, _)) = s
        .manifest
        .variants
        .iter()
        .find(|(_, other)| other.name == v.name)
    {
        for g in s
            .manifest
            .variant_groups
            .values()
            .filter(|g| g.subscribers.contains_key(&variant))
        {
            if let Some(msg) = drift(s, g) {
                return Err(msg);
            }
        }
    }
    if v.parts.is_empty() {
        return Ok(());
    }
    let targets = rows(s);
    for (&id, part) in &v.parts {
        let Some(row) = targets.iter().find(|r| {
            r.id == id
                && part
                    .binding
                    .as_ref()
                    .is_none_or(|b| b.path == r.binding.path)
        }) else {
            let label = part.binding.as_ref().map_or(v.name.as_str(), |b| &b.label);
            return Err(format!(
                "{label}: missing source {id}. Reset to Base in Variant Management"
            ));
        };
        if let Some(name) = part.parameters.keys().find(|name| {
            row.parameters
                .keys()
                .any(|key| key != *name && key.to_lowercase() == name.to_lowercase())
        }) {
            return Err(format!(
                "{} · duplicate parameter {name}. Reset it in Variant Management.",
                row.designator
            ));
        }
        let c = &row.component;
        let Some(a) = &part.alternate else { continue };
        if population(Some(v), id, &c.value, c.part_options.dnp).0
            && !alternatives(s, Some(v), c).iter().any(|other| {
                other.design == a.design
                    && other.manufacturer == a.manufacturer
                    && other.mpn == a.mpn
            })
        {
            return Err(format!(
                "{}: stale alternate {} {}. Clear or review in Variant Management",
                c.designator, a.manufacturer, a.mpn
            ));
        }
    }
    Ok(())
}

fn valid_mapping(s: &ProjectState, c: &eda_model::Component) -> bool {
    let expanded = crate::channels::expanded(s);
    let mut found = false;
    for unit in expanded
        .schematic
        .components
        .iter()
        .filter(|p| p.physical_id() == c.physical_id())
    {
        let Some(sym) = s.symbols.symbols.iter().find(|x| x.id == unit.symbol_id) else {
            return false;
        };
        let Some(fp) = s
            .footprints
            .footprints
            .iter()
            .find(|x| Some(x.id) == unit.footprint_id)
        else {
            return false;
        };
        if unit.footprint_id != c.footprint_id || sym.pins.is_empty() {
            return false;
        }
        let mut expected = vec![];
        if crate::commands::bind_library_pins(sym, fp, unit.id, &mut expected, &mut vec![]).is_err()
            || expected.is_empty()
        {
            return false;
        }
        let mut wanted = expected
            .iter()
            .map(|b| (b.symbol_pin_id, b.footprint_pad_id))
            .collect::<Vec<_>>();
        let mut actual = expanded
            .schematic
            .bindings
            .iter()
            .filter(|b| b.component_id == unit.id)
            .map(|b| (b.symbol_pin_id, b.footprint_pad_id))
            .collect::<Vec<_>>();
        wanted.sort();
        actual.sort();
        if actual != wanted {
            return false;
        }
        found = true;
    }
    found
}

pub fn occurrence_report(s: &ProjectState, v: Option<&AssemblyVariant>) -> String {
    let lines = crate::assembly::bom_for(s, v, true);
    let records=rows(s).into_iter().map(|row|{
        let c=&row.component;
        let (fitted,comment)=population(v,row.id,&c.value,c.part_options.dnp);
        let variation=v.and_then(|v|v.parts.get(&row.id));
        let mut parameters=row.parameters;
        if let Some(p)=variation{parameters.extend(p.parameters.clone())}
        let cells=lines.iter().find(|l|l.occurrences.contains(&row.id)&&fitted).map_or(["";4],|l|crate::active_bom::cells(s,l));
        serde_json::json!({"id":row.id,"designator":row.designator,"path":row.path,"fitted":fitted,"comment":comment,"parameters":parameters,"override":variation,"manufacturer":cells[0],"mpn":cells[1],"supplier":cells[2],"order_code":cells[3]})
    }).collect::<Vec<_>>();
    serde_json::to_string_pretty(&records).unwrap()
}

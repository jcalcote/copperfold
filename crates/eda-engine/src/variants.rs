use crate::EngineError;
use eda_model::{
    Id, ProjectState,
    project::{AssemblyVariant, PartVariation},
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VariationEdit {
    NotFitted(bool),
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
    if let VariationEdit::Alternate(Some(a)) = &edit {
        for source in parts {
            let c = s
                .schematic
                .components
                .iter()
                .find(|c| c.id == *source)
                .ok_or(EngineError::UnknownId)?;
            if !alternatives(s, Some(variant), c).contains(a) {
                return Err(EngineError::InvalidVariant(format!(
                    "{}: choose an approved part for a unique, fitted occurrence",
                    c.designator
                )));
            }
        }
    }
    let v = s.manifest.variants.get_mut(&id).unwrap();
    if matches!(edit, VariationEdit::Reset | VariationEdit::Alternate(None))
        && parts.len() == 1
        && v.parts.contains_key(&parts[0])
        && !s
            .schematic
            .components
            .iter()
            .any(|p| p.physical_id() == parts[0] || p.id == parts[0])
    {
        let part = v.parts.get_mut(&parts[0]).unwrap();
        part.alternate = None;
        if edit == VariationEdit::Reset || *part == PartVariation::default() {
            v.parts.remove(&parts[0]);
        }
        return Ok(());
    }
    let ids: HashSet<_> = parts.iter().copied().collect();
    let current = s
        .schematic
        .components
        .iter()
        .filter(|p| ids.contains(&p.id))
        .count();
    if ids.is_empty() || ids.len() != parts.len() || current != ids.len() {
        return Err(EngineError::InvalidVariant(
            "Select existing schematic components for the variation".into(),
        ));
    }
    let physical: HashSet<_> = s
        .schematic
        .components
        .iter()
        .filter(|c| ids.contains(&c.id))
        .map(|c| c.physical_id())
        .collect();
    for id in &physical {
        let part = v.parts.entry(*id).or_default();
        match &edit {
            VariationEdit::NotFitted(value) => {
                part.not_fitted = *value;
                // A fitted selection also overrides an independent PCB DNP,
                // even if the linked schematic hardware was already fitted.
                part.refit = !value
                    && s.schematic.components.iter().any(|c| {
                        c.physical_id() == *id
                            && (c.part_options.dnp
                                || c.part_options.linked_hardware
                                || s.pcb.components.iter().any(|p| {
                                    p.source_component_id == *id
                                        && p.assembly_flags().is_some_and(|h| h.dnp)
                                }))
                    });
            }
            VariationEdit::Comment(value) => part.comment = value.clone(),
            VariationEdit::Alternate(a) => part.alternate = a.clone(),
            VariationEdit::Reset => *part = PartVariation::default(),
        }
        if *part == PartVariation::default() {
            v.parts.remove(id);
        }
    }
    Ok(())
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
    let mut ids: HashSet<_> = crate::channels::occurrences(&s.schematic)
        .filter(|(c, id, _)| !population(variant, *id, &c.value, c.part_options.dnp).0)
        .map(|(_, id, _)| id)
        .collect();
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
    let expanded = crate::channels::expanded(s);
    let s = expanded.as_ref();
    use std::fmt::Write;
    let title = v.map_or("Base design", |v| &v.name);
    let mut out = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>{}</title><h1>{}</h1><p>{}</p><table><thead><tr><th>Designator</th><th>Base comment</th><th>Variant comment</th><th>Assembly</th></tr></thead><tbody>",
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
    let mut parts: Vec<_> = s
        .schematic
        .components
        .iter()
        .filter(|c| {
            c.part_options.linked_hardware
                || !c.footprint_id.is_some_and(|id| excluded.contains(&id))
        })
        .collect();
    parts.sort_by_key(|p| (&p.designator, p.id));
    let mut seen = HashSet::new();
    for p in parts.into_iter().filter(|c| seen.insert(c.physical_id())) {
        let (fitted, comment) = population(v, p.physical_id(), &p.value, p.part_options.dnp);
        let mut extra = String::new();
        if sourced {
            let fields = lines
                .iter()
                .find(|l| l.designators.contains(&p.designator))
                .map_or([""; 4], |l| crate::active_bom::cells(s, l));
            let source = match v
                .and_then(|v| v.parts.get(&p.physical_id()))
                .and_then(|p| p.alternate.as_ref())
            {
                None => "Base".into(),
                Some(a) if !fitted => {
                    format!("{} {}", alternate_status(s, v, p, a), a.mpn)
                }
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
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td>{extra}</tr>",
            escape_markup(&p.designator),
            escape_markup(&p.value),
            escape_markup(comment),
            if fitted { "Fitted" } else { "Not Fitted" }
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
    if crate::channels::occurrences(&s.schematic)
        .filter(|(p, _, name)| {
            p.id == c.id || (name == &c.designator && p.physical_id() != c.physical_id())
        })
        .count()
        != 1
    {
        return vec![];
    }
    let Some(line) = crate::assembly::bom_for(s, v, true)
        .into_iter()
        .find(|l| l.designators.contains(&c.designator))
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
    for (&id, part) in &v.parts {
        let Some(c) = s
            .schematic
            .components
            .iter()
            .find(|c| c.physical_id() == id)
        else {
            return Err(match &part.alternate {
                Some(a) => format!("{}: missing source for {}", a.source, a.mpn),
                None => format!(
                    "{}: missing source {id}. Reset to Base in Variant Management",
                    v.name
                ),
            });
        };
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

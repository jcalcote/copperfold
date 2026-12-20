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
    let v = s
        .manifest
        .variants
        .get_mut(&id)
        .ok_or(EngineError::UnknownId)?;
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
            VariationEdit::NotFitted(value) => part.not_fitted = *value,
            VariationEdit::Comment(value) => part.comment = value.clone(),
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
/// Effective assembly state. New components inherit the base design automatically.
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
    header.extend(variants.iter().map(|(_, v)| v.name.as_str()));
    let mut out = String::new();
    let sourced = !s.symbols.solutions.is_empty()
        || s.schematic.components.iter().any(|c| {
            c.part_options.catalog_part.is_some()
                || c.part_options
                    .generic
                    .as_ref()
                    .is_some_and(|r| !r.mpn.is_empty() || !r.order_code.is_empty())
        });
    let generic = s
        .schematic
        .components
        .iter()
        .any(|c| c.part_options.generic.is_some());
    if generic {
        header.extend(crate::assembly::GENERIC_COLUMNS);
    }
    if sourced {
        header.extend(crate::assembly::SOURCING_COLUMNS);
    }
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
                line.generic,
                crate::active_bom::cells(s, &line),
            );
            let (counts, designators) = groups.entry(key).or_insert_with(|| {
                (
                    vec![0; variants.len() + 1],
                    std::collections::BTreeSet::new(),
                )
            });
            counts[col] = line.designators.len();
            designators.extend(line.designators);
        }
    }
    for ((symbol, value, fp, _, _, rating, sourcing), (counts, designators)) in groups {
        let counts: Vec<_> = counts.iter().map(usize::to_string).collect();
        let designators = designators.into_iter().collect::<Vec<_>>().join(", ");
        let mut cells = vec![symbol, value, fp, &designators];
        cells.extend(counts.iter().map(String::as_str));
        let fields = crate::assembly::generic_cells(rating);
        if generic {
            cells.extend(fields.iter().map(String::as_str));
        }
        if sourced {
            cells.extend(sourcing);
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
    let excluded = crate::assembly::assembly_exclusions(s);
    let mut parts: Vec<_> = s
        .schematic
        .components
        .iter()
        .filter(|c| !c.footprint_id.is_some_and(|id| excluded.contains(&id)))
        .collect();
    parts.sort_by_key(|p| (&p.designator, p.id));
    let mut seen = HashSet::new();
    for p in parts.into_iter().filter(|c| seen.insert(c.physical_id())) {
        let (fitted, comment) = effective(v, p.physical_id(), &p.value);
        writeln!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape_markup(&p.designator),
            escape_markup(&p.value),
            escape_markup(comment),
            if fitted && !p.part_options.dnp {
                "Fitted"
            } else {
                "Not Fitted"
            }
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
        .filter(|c| c.part_options.mechanical.is_none() && seen.insert(c.physical_id()))
    {
        let pcb = physical.remove(&p.physical_id());
        if !effective(Some(v), p.physical_id(), &p.value).0
            && !s
                .output_job
                .assembly_enabled(eda_model::project::AssemblyOutput::AssemblyDrawings)
            && !variant_stencil(s, v)
        {
            continue;
        }
        match pcb {
            None => errors.push(format!("{} has no PCB placement", p.designator)),
            Some(c) if c.designator != p.designator || Some(c.footprint_id) != p.footprint_id => {
                errors.push(format!("{} has a stale PCB placement", p.designator))
            }
            _ => {}
        }
    }
    errors.extend(
        physical
            .values()
            .map(|p| format!("{} has no schematic source", p.designator)),
    );
    errors.sort();
    errors
}

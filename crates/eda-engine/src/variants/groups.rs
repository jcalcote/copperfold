use super::*;
use crate::channels;
use eda_model::project::{GroupOption, GroupSource, OccurrenceBinding, VariantGroup};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub id: Id,
    pub source_id: Id,
    pub package_id: Id,
    pub tab: Option<Id>,
    pub path: String,
    pub designator: String,
    pub document: Id,
    pub board_dnp: Option<bool>,
    pub binding: OccurrenceBinding,
    pub parameters: BTreeMap<String, String>,
    #[serde(skip)]
    pub component: eda_model::Component,
}

pub fn rows(s: &ProjectState) -> Vec<Row> {
    matching_rows(s, |_, _, _| true)
}

fn matching_rows(s: &ProjectState, include: impl Fn(Id, Id, &[Id]) -> bool) -> Vec<Row> {
    let sch = &s.schematic;
    let paths = channels::lineages(sch);
    let expanded = channels::expanded(s);
    let physical: HashMap<_, _> = expanded
        .schematic
        .components
        .iter()
        .map(|c| (c.id, c))
        .collect();
    let dnp: HashMap<_, _> = s
        .pcb
        .components
        .iter()
        .filter_map(|p| Some((p.source_component_id, p.assembly_flags()?.dnp)))
        .collect();
    let symbols: HashMap<_, _> = s.symbols.symbols.iter().map(|sym| (sym.id, sym)).collect();
    let mut seen = HashSet::new();
    let mut rows = vec![];
    // A split package belongs to every source containing a gate. Pick a
    // stable representative only after filtering, regardless of file order.
    let mut occurrences: Vec<_> = channels::physical_occurrences(sch).collect();
    occurrences.sort_unstable_by_key(|(c, ..)| c.id);
    for (source, id, tab, designator) in occurrences {
        let page = sch.sheets.iter().find(|p| p.id == source.sheet_id);
        let symbol = tab.or_else(|| {
            sch.instances(source.sheet_id)
                .find(|sym| sym.channel.is_none())
                .map(|sym| sym.id)
        });
        let (chain, path) = symbol
            .and_then(|id| paths.get(&id))
            .cloned()
            .unwrap_or_else(|| (vec![], page.map_or_else(String::new, |p| p.name.clone())));
        let document = page.map_or(source.sheet_id, |p| sch.file_id(p));
        if !include(id, document, &chain) || !seen.insert(id) {
            continue;
        }
        let component = physical
            .get(
                &channels::drawing_scope(sch, tab)
                    .map_or(source.id, |scope| channels::scoped(scope, source.id)),
            )
            .copied()
            .unwrap_or(source)
            .clone();
        let o = &component.part_options;
        let mut parameters = o.source_parameters.clone();
        if let Some(sym) = symbols.get(&component.symbol_id) {
            if let Some(origin) = &sym.import {
                for (k, v) in &origin.parameters {
                    parameters.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            for f in
                crate::parameters::fields(sym, o).filter(|f| PartVariation::valid_parameter(&f.key))
            {
                parameters.insert(
                    f.name.clone(),
                    crate::parameters::raw(f, o, &designator, &component.value).to_owned(),
                );
            }
        }
        parameters.retain(|k, _| PartVariation::valid_parameter(k));
        rows.push(Row {
            id,
            source_id: source.id,
            board_dnp: dnp.get(&id).copied(),
            package_id: source.physical_id(),
            tab,
            document,
            binding: OccurrenceBinding {
                path: chain,
                label: format!("{path} / {designator}"),
            },
            path,
            designator,
            parameters,
            component,
        });
    }
    rows.sort_by(|a, b| a.designator.cmp(&b.designator).then(a.id.cmp(&b.id)));
    rows
}

pub fn sources(s: &ProjectState) -> Vec<(GroupSource, String)> {
    let sch = &s.schematic;
    let mut sources = sch
        .sheets
        .iter()
        .map(|p| {
            let id = sch.file_id(p);
            let label = s
                .manifest
                .documents
                .iter()
                .find(|d| d.id == id)
                .map_or(&p.name, |d| &d.path);
            (GroupSource::Document(id), label.clone())
        })
        .collect::<Vec<_>>();
    sources.extend(
        channels::lineages(sch)
            .into_iter()
            .map(|(id, (_, path))| (GroupSource::SheetSymbol(id), path)),
    );
    sources.extend(
        crate::directives::analyze(s)
            .components
            .into_keys()
            .map(|k| (GroupSource::Class(k.clone()), k)),
    );
    sources.sort_by(|a, b| a.1.cmp(&b.1));
    sources.dedup();
    sources
}
pub fn members(s: &ProjectState, source: &GroupSource) -> BTreeMap<Id, OccurrenceBinding> {
    let class = if let GroupSource::Class(name) = source {
        crate::directives::analyze(s).components.remove(name)
    } else {
        None
    };
    matching_rows(s, |physical, document, path| match source {
        GroupSource::Document(id) => document == *id,
        GroupSource::SheetSymbol(id) => path.contains(id),
        GroupSource::Class(_) => class.as_ref().is_some_and(|ids| ids.contains(&physical)),
    })
    .into_iter()
    .map(|r| (r.id, r.binding))
    .collect()
}
pub fn drift(s: &ProjectState, g: &VariantGroup) -> Option<String> {
    let live = members(s, &g.source);
    let diff = |a: &BTreeMap<Id, OccurrenceBinding>, b: &BTreeMap<Id, OccurrenceBinding>| {
        a.iter()
            .filter(|(id, row)| b.get(id).is_none_or(|r| r.path != row.path))
            .map(|(id, row)| format!("{} ({id})", row.label))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let old = diff(&g.members, &live);
    let new = diff(&live, &g.members);
    (!old.is_empty()||!new.is_empty()).then(||format!("{} membership changed. Removed [{old}] · Added [{new}]. Detach subscribers and recreate in Variant Management.",g.name))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroupEdit {
    Add {
        source: GroupSource,
        name: String,
    },
    Rename {
        group: Id,
        option: Option<Id>,
        name: String,
    },
    Remove {
        group: Id,
        option: Option<Id>,
    },
    AddOption {
        group: Id,
        name: String,
        copy_from: Option<Id>,
    },
    Subscribe {
        group: Id,
        variant: Id,
        option: Option<Id>,
    },
    Vary {
        group: Id,
        option: Id,
        parts: Vec<Id>,
        change: VariationEdit,
    },
}

fn invalid(msg: impl Into<String>) -> EngineError {
    EngineError::InvalidVariant(msg.into())
}
pub(crate) fn edit_group(s: &mut ProjectState, edit: GroupEdit) -> Result<Id, EngineError> {
    let mut affected = vec![];
    s.manifest.project_options(true).map_err(invalid)?;
    let id = apply_group(s, edit, &mut affected)?;
    s.manifest.project_options(false).map_err(invalid)?;
    for subscriber in affected {
        check_alternates(s, &s.manifest.variants[&subscriber]).map_err(invalid)?
    }
    Ok(id)
}
fn apply_group(
    s: &mut ProjectState,
    edit: GroupEdit,
    affected: &mut Vec<Id>,
) -> Result<Id, EngineError> {
    use GroupEdit::*;
    let group = match &edit {
        Add { source, name } => {
            let members = members(s, source);
            let id = Id::new_v4();
            s.manifest.variant_groups.insert(
                id,
                VariantGroup {
                    name: name.trim().into(),
                    source: source.clone(),
                    members,
                    options: BTreeMap::new(),
                    subscribers: BTreeMap::new(),
                },
            );
            return Ok(id);
        }
        Rename { group, .. }
        | Remove { group, .. }
        | AddOption { group, .. }
        | Subscribe { group, .. }
        | Vary { group, .. } => *group,
    };
    let old = s
        .manifest
        .variant_groups
        .get(&group)
        .ok_or(EngineError::UnknownId)?;
    if !matches!(edit, Subscribe { option: None, .. } | Remove { .. })
        && let Some(msg) = drift(s, old)
    {
        return Err(invalid(msg));
    }
    let targets = rows(s);
    if let Vary {
        option,
        parts,
        change: VariationEdit::Alternate(Some(a)),
        ..
    } = &edit
    {
        let preview = AssemblyVariant {
            name: String::new(),
            description: String::new(),
            vary_paste: false,
            parts: old
                .options
                .get(option)
                .ok_or(EngineError::UnknownId)?
                .parts
                .clone(),
        };
        for id in parts {
            let row = targets
                .iter()
                .find(|r| r.id == *id)
                .ok_or(EngineError::UnknownId)?;
            if !alternatives(s, Some(&preview), &row.component).contains(a) {
                return Err(invalid(format!(
                    "{}: choose an approved, compatible alternate",
                    row.designator
                )));
            }
        }
    }
    let mut result = group;
    let g = s.manifest.variant_groups.get_mut(&group).unwrap();
    match edit {
        Add { .. } => unreachable!(),
        Rename { option, name, .. } => {
            if let Some(id) = option {
                g.options.get_mut(&id).ok_or(EngineError::UnknownId)?.name = name.trim().into()
            } else {
                g.name = name.trim().into()
            }
        }
        Remove { option, .. } => {
            if g.subscribers
                .values()
                .any(|id| option.is_none_or(|o| o == *id))
            {
                return Err(invalid("Detach subscribers in Variants before deleting"));
            }
            if let Some(id) = option {
                g.options.remove(&id).ok_or(EngineError::UnknownId)?;
            } else {
                s.manifest.variant_groups.remove(&group);
            }
        }
        AddOption {
            name, copy_from, ..
        } => {
            let parts = match copy_from {
                Some(id) => g
                    .options
                    .get(&id)
                    .ok_or(EngineError::UnknownId)?
                    .parts
                    .clone(),
                None => BTreeMap::new(),
            };
            result = Id::new_v4();
            g.options.insert(
                result,
                GroupOption {
                    name: name.trim().into(),
                    parts,
                },
            );
        }
        Subscribe {
            option, variant, ..
        } => {
            if !s.manifest.variants.contains_key(&variant) {
                return Err(EngineError::UnknownId);
            }
            if let Some(id) = option {
                g.subscribers.insert(variant, id);
                affected.push(variant);
            } else {
                g.subscribers.remove(&variant);
            }
        }
        Vary {
            option,
            parts,
            change,
            ..
        } => {
            let o = g.options.get_mut(&option).ok_or(EngineError::UnknownId)?;
            if parts.is_empty() || parts.iter().collect::<HashSet<_>>().len() != parts.len() {
                return Err(invalid("Select distinct members"));
            }
            for id in parts {
                if !g.members.contains_key(&id) {
                    return Err(invalid("Select members of this group"));
                }
                let row = targets
                    .iter()
                    .find(|r| r.id == id)
                    .ok_or(EngineError::UnknownId)?;
                let part = o.parts.entry(id).or_default();
                set_field(part, &change, row, true)?;
                if part.empty() {
                    o.parts.remove(&id);
                }
            }
            affected.extend(
                g.subscribers
                    .iter()
                    .filter_map(|(id, opt)| (*opt == option).then_some(*id)),
            );
        }
    }
    Ok(result)
}

pub(crate) fn set_field(
    p: &mut PartVariation,
    edit: &VariationEdit,
    row: &Row,
    shared: bool,
) -> Result<(), EngineError> {
    match edit {
        VariationEdit::NotFitted(value) => {
            p.not_fitted = *value;
            p.refit = !*value
                && (shared
                    || row.component.part_options.dnp
                    || row.board_dnp == Some(true)
                    || row.component.part_options.linked_hardware);
        }
        VariationEdit::InheritFit => {
            p.not_fitted = false;
            p.refit = false;
        }
        VariationEdit::Comment(value) => p.comment = value.clone(),
        VariationEdit::Alternate(a) => p.alternate = a.clone(),
        VariationEdit::Parameter { name, value } => {
            if !PartVariation::valid_parameter(name)
                || value.is_some()
                    && row
                        .parameters
                        .keys()
                        .chain(p.parameters.keys())
                        .any(|key| key != name && key.to_lowercase() == name.to_lowercase())
            {
                return Err(invalid(format!(
                    "{} · invalid, reserved or duplicate parameter “{name}”",
                    row.designator
                )));
            }
            if let Some(value) = value {
                p.parameters.insert(name.clone(), value.clone());
            } else {
                p.parameters.remove(name);
            }
        }
        VariationEdit::Reset => *p = PartVariation::default(),
        VariationEdit::Toggle => return Err(invalid("Toggle requires a variant population")),
    }
    Ok(())
}

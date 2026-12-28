//! Project-wide review. All edits target logical instances and run on one engine trial.
pub(crate) mod connections;
use super::*;
use crate::{commands, eco, schematic_selection};
pub use connections::terminal_nets;
use eda_model::{Component, Footprint, ProjectRevision, Symbol};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub component_id: Id,
    pub sheet_id: Id,
    pub sheet: String,
    pub paths: Vec<String>,
    pub restore: Option<usize>,
    pub references: Vec<String>,
    pub revision: Option<u32>,
    pub status: String,
    pub successor: Option<usize>,
    pub modified: bool,
    pub selectable: bool,
}
fn symbol(s: &ProjectState, id: Id) -> Result<&Symbol> {
    s.symbols
        .symbols
        .iter()
        .find(|v| v.id == id)
        .context("Symbol missing")
}
fn footprint(s: &ProjectState, id: Id) -> Result<&Footprint> {
    s.footprints
        .footprints
        .iter()
        .find(|v| v.id == id)
        .context("Footprint missing")
}
pub(super) fn same_symbol(old: &Symbol, new: &Symbol) -> bool {
    old.id == new.id
        && old.pins == new.pins
        && old.display.pin_functions == new.display.pin_functions
        && old.artwork == new.artwork
        && old.annotations == new.annotations
        && old
            .import
            .as_ref()
            .map(|i| (&i.spice_models, &i.bodies, &i.step_model))
            == new
                .import
                .as_ref()
                .map(|i| (&i.spice_models, &i.bodies, &i.step_model))
}
fn differs(s: &ProjectState, c: &Component, e: &Entry) -> Result<bool> {
    let Some(mut current) = Spec::from_component(s, c) else {
        return Ok(true);
    };
    current.ratings.invalidate();
    let expected = e.spec.part()?;
    Ok(current.value != e.spec.value
        || current.mode != e.spec.mode
        || current.ratings != e.spec.ratings
        || !same_symbol(symbol(s, c.symbol_id)?, &expected.symbol)
        || c.footprint_id.and_then(|id| footprint(s, id).ok()) != Some(&e.spec.footprint()?))
}

pub fn scan(s: &ProjectState, entries: &[Entry]) -> Result<Vec<Row>> {
    let mut families = HashMap::<Id, Vec<(usize, &Entry)>>::new();
    let mut seen = HashSet::new();
    for (i, e) in entries.iter().enumerate() {
        e.validate()
            .with_context(|| format!("Library entry {}", i + 1))?;
        if seen.insert(&e.identity.digest) {
            families
                .entry(e.identity.family_id)
                .or_default()
                .push((i, e));
        }
    }
    let mut refs = HashMap::<Id, Vec<String>>::new();
    let mut paths = HashMap::<Id, Vec<String>>::new();
    let views: HashMap<_, _> = s
        .schematic
        .sheets
        .iter()
        .flat_map(|sheet| crate::channels::views(&s.schematic, sheet.id))
        .collect();
    for (c, _, tab, name) in crate::channels::physical_occurrences(&s.schematic) {
        if let Some(path) = tab.and_then(|id| views.get(&id)) {
            paths
                .entry(c.id)
                .or_default()
                .push(format!("{path} / {name}"));
        }
        refs.entry(c.id).or_default().push(name);
    }
    let mut rows = vec![];
    for c in &s.schematic.components {
        let old = c.part_options.library_revision.as_deref();
        let mut successor = None;
        let mut restore = None;
        let mut modified = false;
        let status = if let Some(r) = old {
            let all = families.get(&r.family_id).map_or(&[][..], Vec::as_slice);
            let base = all.iter().find(|(_, e)| e.identity == *r);
            if let Some((index, e)) = base {
                modified = differs(s, c, e)?;
                if modified {
                    restore = Some(*index);
                }
            }
            let mut next = all.iter().filter(|(_, e)| {
                e.parent.as_ref() == Some(&r.digest)
                    && r.number.checked_add(1) == Some(e.identity.number)
            });
            if let Some((i, _)) = next.next() {
                if next.next().is_some() {
                    "Conflicting successors"
                } else {
                    successor = Some(*i);
                    if base.is_none() {
                        "Update · original missing"
                    } else {
                        "Update available"
                    }
                }
            } else if all.iter().any(|(_, e)| e.identity.number > r.number) {
                "Missing step or other branch"
            } else if base.is_none() {
                "Missing revision"
            } else if modified {
                "Local edits"
            } else {
                "Current"
            }
        } else if c.package_id.is_some() {
            "Multi-part"
        } else if c.part_options.generic.is_some() {
            "Unlinked generic"
        } else {
            "Project library"
        };
        let selectable =
            c.package_id.is_none() && !c.part_options.lock_part && !c.part_options.locked;
        if !selectable {
            successor = None;
        }
        rows.push(Row {
            selectable,
            sheet_id: c.sheet_id,
            restore: restore.filter(|_| selectable),
            component_id: c.id,
            sheet: s
                .schematic
                .sheets
                .iter()
                .find(|v| v.id == c.sheet_id)
                .context("Missing sheet")?
                .name
                .clone(),
            references: refs.remove(&c.id).unwrap_or_default(),
            paths: paths.remove(&c.id).unwrap_or_default(),
            revision: old.map(|r| r.number),
            status: if c.part_options.lock_part {
                "Locked · Part".into()
            } else if c.part_options.locked {
                "Locked · Component".into()
            } else {
                status.into()
            },
            successor,
            modified,
        });
    }
    rows.sort_by_key(|r| (r.successor.is_none(), r.sheet.clone(), r.references.clone()));
    Ok(rows)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    #[serde(default)]
    pub entries: Vec<Entry>,
    pub edits: Vec<Edit>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub component_id: Id,
    pub action: Action,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Update {
        entry: usize,
        #[serde(default)]
        keep_value: bool,
        #[serde(default)]
        keep_ratings: bool,
        #[serde(default)]
        keep_mode: bool,
    },
    Restore {
        entry: usize,
        #[serde(default)]
        keep_value: bool,
        #[serde(default)]
        keep_ratings: bool,
        #[serde(default)]
        keep_mode: bool,
    },
    Replace {
        symbol_id: Id,
        footprint_id: Id,
        value: String,
        pin_map: BTreeMap<String, String>,
    },
}
fn update(
    s: &mut ProjectState,
    c: &Component,
    entry: &Entry,
    action: &Action,
    notes: &mut Vec<String>,
) -> Result<ApplyEffects> {
    let (Action::Update {
        keep_value,
        keep_ratings,
        keep_mode,
        ..
    }
    | Action::Restore {
        keep_value,
        keep_ratings,
        keep_mode,
        ..
    }) = *action
    else {
        unreachable!()
    };
    let restore = matches!(action, Action::Restore { .. });
    let comparison = entry.compare_source(s, Some(c.id), restore)?;
    let mut local_spec = current(s, c.id, &entry.spec)?;
    let mut spec = entry.spec.clone();
    let generated = spec.part()?;
    ensure!(
        same_symbol(symbol(s, c.symbol_id)?, &generated.symbol),
        "Project symbol or simulation data differs. Use Replace Component"
    );
    let fp = spec.footprint()?;
    if let Ok(saved) = footprint(s, fp.id) {
        ensure!(
            saved == &fp,
            "Local footprint differs from the proposed model"
        );
    }
    if keep_value {
        spec.value.clone_from(&c.value);
    }
    if keep_ratings {
        spec.ratings = c
            .part_options
            .generic
            .clone()
            .context("Missing requirements")?;
        spec.ratings.invalidate();
    }
    if keep_mode {
        spec.mode = c.part_options.symbol_mode;
    }
    let import_choices = design(&spec)? == design(&entry.spec)?;
    let same_design = design(&spec)? == design(&local_spec)?;
    if same_design {
        spec.ratings.clone_from(&local_spec.ratings);
    }
    local_spec.ratings.invalidate();
    let mut effective = spec.clone();
    effective.ratings.invalidate();
    ensure!(
        !restore || effective != local_spec,
        "No local differences to restore. Clear retention options or exclude this instance."
    );
    let action = if restore {
        "Restore"
    } else if c.part_options.library_revision.is_none() {
        "Adopt"
    } else {
        "Update"
    };
    notes.push(format!(
        "{action} · source r{} · {} · {:?} · {}",
        entry.identity.number, entry.spec.value, entry.spec.mode, entry.identity.digest
    ));
    for (keep, label) in [
        (keep_value, "Value"),
        (keep_ratings, "Ratings"),
        (keep_mode, "Symbol mode"),
    ] {
        if keep {
            notes.push(format!("{label} · keep local"));
        }
    }
    differences(
        notes,
        "Source -> effective",
        &serde_json::to_value(&entry.spec)?,
        &serde_json::to_value(&effective)?,
    );
    if import_choices {
        notes.extend(comparison);
    } else {
        notes.push("Effective design differs from source. Skip incoming Part Choices.".into());
        for part in &entry.candidates {
            notes.push(format!("Excluded · {} {}", part.manufacturer, part.mpn));
        }
        notes.push(
            if same_design {
                "Identical requirements · retain local review and ordering"
            } else {
                "Requirements changed · review and ordering do not transfer"
            }
            .into(),
        );
    }
    let mut effects = generic::put(
        s,
        spec,
        Target::Edit {
            component_id: c.id,
            reselected_order: false,
        },
    )?;
    let edited = s
        .schematic
        .components
        .iter_mut()
        .find(|v| v.id == c.id)
        .context("Missing instance")?;
    edited.part_options.library_revision = Some(Box::new(entry.identity.clone()));
    if import_choices {
        merge_candidates(
            s,
            design(&entry.spec)?,
            entry.candidates.clone(),
            &mut effects,
        )?;
    }
    Ok(effects)
}

fn replace(
    s: &mut ProjectState,
    c: &Component,
    symbol_id: Id,
    footprint_id: Id,
    value: &str,
    map: &BTreeMap<String, String>,
) -> Result<ApplyEffects> {
    ensure!(
        !value.trim().is_empty() && !value.contains(char::is_control),
        "Enter a replacement value"
    );
    ensure!(
        !c.part_options.locked,
        "Unlock this component before replacement"
    );
    let old = symbol(s, c.symbol_id)?;
    let new = symbol(s, symbol_id)?;
    let fp = footprint(s, footprint_id)?;
    ensure!(
        old.unit.is_none() && new.unit.is_none(),
        "Replace a complete multi-part package separately"
    );
    ensure!(
        new.import
            .as_ref()
            .is_some_and(|origin| origin.footprint_id == fp.id
                || origin.alternate_footprint_ids.contains(&fp.id)),
        "Select a footprint linked to the replacement symbol"
    );
    ensure!(
        !old.pins.is_empty()
            && old.pins.len() == new.pins.len()
            && old.pins.len() == map.len()
            && map.values().collect::<HashSet<_>>().len() == map.len(),
        "Map every pin exactly once"
    );
    ensure!(
        old.pins
            .iter()
            .chain(&new.pins)
            .all(|p| !p.hidden && !p.shared && p.hidden_net.is_none()),
        "Hidden or shared pins require package review"
    );
    let mut ids = HashMap::new();
    let mut sites = vec![];
    for p in &old.pins {
        let number = map.get(&p.number).context("Missing pin assignment")?;
        let dest = new
            .pins
            .iter()
            .find(|v| v.number == *number)
            .context("Unknown replacement pin")?;
        ids.insert(p.id, dest.id);
        sites.push((
            crate::connectivity::pin_position(c, p.position),
            dest.position,
        ));
    }
    ensure!(
        ids.values().collect::<HashSet<_>>().len() == map.len(),
        "Ambiguous terminal numbers"
    );
    let mut changed = vec![c.id];
    let mut bindings = vec![];
    commands::bind_library_pins(new, fp, c.id, &mut bindings, &mut changed)?;
    ensure!(
        bindings
            .iter()
            .map(|b| b.footprint_pad_id)
            .collect::<HashSet<_>>()
            .len()
            == bindings.len(),
        "Multiple replacement terminals claim the same pad"
    );
    let mut next = c.clone();
    next.symbol_id = symbol_id;
    generic::validate_value(new, value.trim())?;
    next.value = value.trim().into();
    next.footprint_id = Some(fp.id);
    let options = &mut next.part_options;
    // Reference fields and link payloads must change together. Old instance
    // text must not label a replacement's unrelated PDF or simulation file.
    if old.id != new.id
        && [old, new]
            .iter()
            .any(|s| s.import.as_ref().is_some_and(|o| !o.references.is_empty()))
    {
        use crate::kicad_project::references::relevant;
        for field in options
            .fields
            .iter()
            .chain(&old.display.fields)
            .filter(|f| relevant(&f.key))
        {
            options.field_values.remove(&field.id);
        }
        options.fields.retain(|f| !relevant(&f.key));
        options.source_parameters.retain(|k, _| !relevant(k));
        if let Some(origin) = &new.import {
            if !options.source_parameters.is_empty() {
                options.source_parameters.extend(
                    origin
                        .parameters
                        .iter()
                        .filter(|(k, _)| relevant(k))
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
            }
            // Keep an explicit exclusion on the existing placement and
            // always honor a source exclusion on the new definition.
            options.exclude_from_sim |= origin.references.exclude_from_sim;
        }
    }
    for (number, a) in std::mem::take(&mut options.pin_assignments) {
        let target = map.get(&number).context("Unmapped pin function")?;
        new.validate_assignment(target, &a)
            .map_err(anyhow::Error::msg)?;
        options.pin_assignments.insert(target.clone(), a);
    }
    options.library_revision = None;
    options.swap_groups = None;
    options.catalog_part = None;
    options.generic = generic::family_of(new).map(|_| Default::default());
    options.symbol_mode = Default::default();
    for pin in &mut options.no_connect {
        *pin = map.get(pin).context("Unmapped intentional open")?.clone();
    }
    // Minimize displacement of the mapped hot spots. Ties preserve the current orientation.
    let mut best = (u128::MAX, c.rotation);
    for turn in [0, 90, 180, 270] {
        next.rotation = (c.rotation + turn) % 360;
        let mut cost = 0u128;
        for (from, local) in &sites {
            let to = commands::translated_pin(next.position, *local, next.rotation, next.mirrored)?;
            cost += u128::from(from.x.abs_diff(to.x)) + u128::from(from.y.abs_diff(to.y));
        }
        if cost < best.0 {
            best = (cost, next.rotation);
        }
    }
    next.rotation = best.1;
    let mut moved = HashMap::new();
    for (from, local) in sites {
        let to = commands::translated_pin(next.position, local, next.rotation, next.mirrored)?;
        ensure!(
            moved.insert(from, to).is_none_or(|v| v == to),
            "Coincident pins cannot move independently"
        );
    }
    moved.retain(|a, b| a != b);
    let connections = connections::capture(s, c, &ids);
    let mut before = schematic_selection::islands(s, &Default::default());
    for (_, pins) in &mut before.nets {
        for (owner, pin) in pins.iter_mut() {
            if *owner == c.id {
                *pin = *ids.get(pin).context("Unmapped connected terminal")?;
            }
        }
        pins.sort();
    }
    before.nets.sort();
    s.schematic.bindings.retain(|b| {
        if b.component_id == c.id {
            changed.push(b.id);
            false
        } else {
            true
        }
    });
    s.schematic.bindings.extend(bindings);
    *s.schematic
        .components
        .iter_mut()
        .find(|v| v.id == c.id)
        .context("Missing component")? = next;
    if let Some(spec) = Spec::from_component(s, local(s, c.id)?) {
        spec.validate()?;
    }
    if !moved.is_empty() {
        changed.extend(commands::refit_replacement(s, c.id, c.sheet_id, &moved));
    }
    ensure!(
        before == schematic_selection::islands(s, &Default::default())
            && connections == connections::capture(s, c, &HashMap::new()),
        "Mapping would change connectivity. Check pin order or move the surrounding wiring first"
    );
    Ok((changed, vec![s.schematic.id], vec![]))
}

pub(crate) fn apply(
    s: &mut ProjectState,
    revision: ProjectRevision,
    plan: &Plan,
    approvals: &BTreeMap<Id, String>,
) -> Result<ApplyEffects> {
    let (report, mut trial, effects) = review(s, revision, plan)?;
    let required: BTreeMap<_, _> = report
        .changes
        .into_iter()
        .filter_map(|c| Some((c.component_id, c.function_approval?)))
        .collect();
    ensure!(
        &required == approvals,
        "Review and explicitly approve each changed terminal function or polarity for this exact plan"
    );
    std::mem::swap(s, &mut trial);
    Ok(effects)
}

fn function(sym: &Symbol, c: &Component, p: &eda_model::Pin) -> String {
    let active = sym.active_function(p, &c.part_options);
    let graphic = active.map_or_else(
        || {
            sym.display
                .pin_functions
                .get(&p.id)
                .map_or(Default::default(), |v| v.graphic)
        },
        |f| f.graphic,
    );
    format!(
        "{} {:?} · active {} {:?} {graphic:?}{}",
        p.name,
        p.electrical_type,
        active.map_or(&p.name, |f| &f.name),
        sym.effective_type(p, &c.part_options),
        if p.inversion.is_some() {
            " inverted"
        } else {
            ""
        }
    )
}

fn check_mapping(s: &ProjectState, c: &Component) -> Result<()> {
    let sym = symbol(s, c.symbol_id)?;
    let fp = footprint(s, c.footprint_id.context("Missing footprint mapping")?)?;
    let mut used = HashSet::new();
    for pin in &sym.pins {
        ensure!(
            !pin.hidden && !pin.shared && pin.hidden_net.is_none() && sym.unit.is_none(),
            "Hidden, shared and multi-part pins require package review"
        );
        if let Some(a) = c.part_options.pin_assignments.get(&pin.number) {
            ensure!(
                a.unresolved.is_none(),
                "Unresolved pin function {}",
                pin.number
            );
            sym.validate_assignment(&pin.number, a)
                .map_err(anyhow::Error::msg)?;
        }
        let pads = eco::mapped_footprint_pads(s, c.id, pin.id, &pin.number);
        ensure!(
            !pads.is_empty()
                && pads.iter().all(|id| used.insert(*id))
                && pin.pad_numbers().all(|n| fp
                    .pads
                    .iter()
                    .any(|p| p.number == *n && pads.contains(&p.id))),
            "Missing or conflicting pad mapping for terminal {}",
            pin.number
        );
    }
    Ok(())
}
fn execute(
    s: &mut ProjectState,
    plan: &Plan,
    notes: &mut HashMap<Id, Vec<String>>,
) -> Result<ApplyEffects> {
    ensure!(!plan.edits.is_empty(), "Select components first");
    // Validate the complete snapshot, including competing and unused entries.
    let rows: HashMap<_, _> = scan(s, &plan.entries)?
        .into_iter()
        .map(|r| (r.component_id, r))
        .collect();
    let mut done = HashSet::new();
    let mut effects = ApplyEffects::default();
    for edit in &plan.edits {
        let c = local(s, edit.component_id)?.clone();
        ensure!(done.insert(c.id), "Duplicate edit for {}", c.designator);
        ensure!(
            c.package_id.is_none() && !c.part_options.lock_part && !c.part_options.locked,
            "{} is locked or part of a multi-part package",
            c.designator
        );
        let result = match &edit.action {
            Action::Update { entry, .. } | Action::Restore { entry, .. } => {
                let candidate = plan
                    .entries
                    .get(*entry)
                    .with_context(|| format!("{} · Missing library entry", c.designator))?;
                let row = &rows[&c.id];
                if matches!(edit.action, Action::Restore { .. }) {
                    ensure!(
                        row.restore
                            .is_some_and(|i| plan.entries[i].identity == candidate.identity),
                        "{} · Restore requires local edits and the exact linked revision",
                        c.designator
                    );
                } else if c.part_options.library_revision.is_some() {
                    ensure!(
                        row.successor
                            .is_some_and(|i| plan.entries[i].identity == candidate.identity),
                        "{} · {}. Supply one direct successor of the linked revision",
                        c.designator,
                        row.status
                    );
                }
                let detail = notes.entry(c.id).or_default();
                detail.push(format!(
                    "{} · {}{}",
                    row.references.join(", "),
                    row.status,
                    if row.modified {
                        " · locally modified"
                    } else {
                        ""
                    }
                ));
                update(s, &c, candidate, &edit.action, detail)
            }
            Action::Replace {
                symbol_id,
                footprint_id,
                value,
                pin_map,
            } => replace(s, &c, *symbol_id, *footprint_id, value, pin_map),
        }
        .with_context(|| c.designator.clone())?;
        if rows[&c.id].paths.len() > 1 {
            notes.entry(c.id).or_default().push(format!(
                "Shared definition · {}",
                rows[&c.id].paths.join(", ")
            ));
        }
        effects.0.extend(result.0);
        effects.1.extend(result.1);
    }
    effects.0.sort();
    effects.0.dedup();
    effects.1.sort();
    effects.1.dedup();
    eda_format::project_io::validate_project(s)?;
    Ok(effects)
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub symbol: String,
    pub footprint: String,
    pub value: String,
    pub orientation: String,
    pub mode: String,
    pub ratings: Option<eda_model::schematic::GenericRatings>,
    pub parameters: BTreeMap<String, String>,
    pub terminals: Vec<String>,
    pub lands: Vec<String>,
    pub models: String,
    pub sourcing: Vec<String>,
}
#[derive(Debug, Serialize)]
pub struct Change {
    /// Return under function_approvals[component_id] only after explicit review.
    pub function_approval: Option<String>,
    pub component_id: Id,
    pub notes: Vec<String>,
    pub references: Vec<String>,
    pub before: Summary,
    pub after: Summary,
}
#[derive(Debug, Serialize)]
pub struct Review {
    pub project_revision: ProjectRevision,
    pub changes: Vec<Change>,
    pub eco_before: usize,
    pub eco_after: usize,
    pub routes_at_risk: Vec<Id>,
    pub erc_before: usize,
    pub erc_after: usize,
    pub changed_wires: usize,
}
fn describe(
    s: &ProjectState,
    id: Id,
    lines: &[bom::Line<'_>],
    nets: &HashMap<(Id, Id), String>,
    references: &HashSet<String>,
) -> Result<Summary> {
    let c = local(s, id)?;
    let sym = symbol(s, c.symbol_id)?;
    let fp = c.footprint_id.and_then(|i| footprint(s, i).ok());
    let origin = sym.import.as_ref();

    let mut terminals = vec![];
    for p in &sym.pins {
        let pads = eco::mapped_footprint_pads(s, id, p.id, &p.number);
        let numbers = fp
            .into_iter()
            .flat_map(|f| &f.pads)
            .filter(|pad| pads.contains(&pad.id))
            .map(|pad| pad.number.as_str())
            .collect::<Vec<_>>()
            .join(",");
        terminals.push(format!(
            "{} {} -> pad {} · {}{}",
            p.number,
            function(sym, c, p),
            numbers,
            nets.get(&(id, p.id)).map_or("—", String::as_str),
            if c.part_options.no_connect.contains(&p.number) {
                " · intentional open"
            } else {
                ""
            }
        ));
    }
    let sourcing = lines
        .iter()
        .filter(|l| l.designators.iter().any(|d| references.contains(d)))
        .map(|l| {
            format!(
                "{} · {} {} {} {} · order {} · {} · design {} · {} approved",
                l.designators
                    .iter()
                    .filter(|d| references.contains(*d))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
                l.manufacturer,
                l.mpn,
                l.supplier,
                l.order_code,
                l.order.map_or("—".into(), |n| n.to_string()),
                l.warnings.join(", "),
                l.design_id,
                l.reviews.iter().filter(|issues| issues.is_empty()).count()
            )
        })
        .collect();
    Ok(Summary {
        symbol: sym.name.clone(),
        footprint: fp.map_or_else(|| "Unassigned".into(), |f| f.name.clone()),
        value: c.value.clone(),
        orientation: format!(
            "{}°{}",
            c.rotation,
            if c.mirrored { " mirrored" } else { "" }
        ),
        mode: format!("{:?}", c.part_options.symbol_mode),
        ratings: c.part_options.generic.clone(),
        parameters: origin.map(|i| i.parameters.clone()).unwrap_or_default(),
        terminals,
        lands: fp
            .into_iter()
            .flat_map(|f| &f.pads)
            .map(|pad| {
                let mm = crate::library::authoring::length;
                format!(
                    "{} · ({:.3}, {:.3}) · {:.3} × {:.3} · {}",
                    pad.number,
                    mm(pad.position.x),
                    mm(pad.position.y),
                    mm(pad.width),
                    mm(pad.height),
                    if pad.drill > 0 {
                        format!("drill {:.3}", mm(pad.drill))
                    } else {
                        "SMD".into()
                    }
                )
            })
            .collect(),
        models: format!(
            "{} pads · {} bodies · {} SPICE · STEP {}",
            fp.map_or(0, |f| f.pads.len()),
            origin.map_or(0, |o| o.bodies.len()),
            origin.map_or(0, |o| o.spice_models.len()),
            if fp.is_some_and(|f| f.details.step.is_some())
                || origin.is_some_and(|o| o.step_model.is_some())
            {
                "linked"
            } else if fp
                .and_then(|f| f.details.physical.as_ref())
                .is_some_and(|p| p.recipe.body.is_some())
            {
                "generated"
            } else {
                "none"
            }
        ),
        sourcing,
    })
}
/// Return the trial project for the desktop's existing symbol and land pattern renderers.
pub fn preview(
    s: &ProjectState,
    revision: ProjectRevision,
    plan: &Plan,
) -> Result<(Review, ProjectState)> {
    let (report, trial, _) = review(s, revision, plan)?;
    Ok((report, trial))
}
fn review(
    s: &ProjectState,
    revision: ProjectRevision,
    plan: &Plan,
) -> Result<(Review, ProjectState, ApplyEffects)> {
    let mut trial = s.clone();
    let mut details = HashMap::new();
    let effects = execute(&mut trial, plan, &mut details)?;
    let mut refs = HashMap::<Id, HashSet<String>>::new();
    for (c, _, name) in crate::channels::occurrences(&s.schematic) {
        refs.entry(c.id).or_default().insert(name);
    }
    let quantity = s.active_bom.as_ref().map_or(1, |b| b.settings.quantity);
    let original_nets = terminal_nets(s);
    let resulting_nets = terminal_nets(&trial);
    let before = bom::report(s, quantity);
    let after = bom::report(&trial, quantity);
    let findings = crate::checks::erc(&trial);
    let mut changes = vec![];
    for edit in &plan.edits {
        let id = edit.component_id;
        let references = refs
            .get(&id)
            .context("No physical instance for this sheet")?;
        let mut notes = details.remove(&id).unwrap_or_default();
        let c = local(&trial, id)?;
        let old = local(s, id)?;
        check_mapping(s, old).with_context(|| old.designator.clone())?;
        check_mapping(&trial, c).with_context(|| c.designator.clone())?;
        let mut changed_function = false;
        if let Action::Replace { pin_map, .. } = &edit.action {
            notes.push(format!(
                "Replacement · symbol {} -> {} · footprint {} -> {}",
                old.symbol_id,
                c.symbol_id,
                old.footprint_id.map_or("none".into(), |i| i.to_string()),
                c.footprint_id.unwrap()
            ));
            notes.push(format!("Clears instance requirements, catalog part ({}), revision ({}) and local swaps ({}). Existing approvals remain with their design keys. Verify polarity, ratings and separate simulation setups.",old.part_options.catalog_part.map_or("none".into(),|i|i.to_string()),old.part_options.library_revision.as_ref().map_or("none".into(),|r|format!("r{}",r.number)),if old.part_options.swap_groups.is_some(){"set"}else{"none"}));
            let mut affected = references.iter().cloned().collect::<Vec<_>>();
            affected.sort();
            notes.push(format!("{} · Simulation assignments remain in separate setups. Recheck active and saved models and pin assignments before use. Conflicting standard R, L or C models on known passive families block simulation.",affected.join(", ")));
            let dest = symbol(&trial, c.symbol_id)?;
            for p in &symbol(s, old.symbol_id)?.pins {
                let q = dest
                    .pins
                    .iter()
                    .find(|q| q.number == pin_map[&p.number])
                    .context("Missing mapped pin")?;
                let a = function(symbol(s, old.symbol_id)?, old, p);
                let b = function(dest, c, q);
                if a != b {
                    changed_function = true;
                    notes.push(format!(
                        "Verify function · {} {a} -> {} {b}",
                        p.number, q.number
                    ));
                }
            }
        }
        if let Some(spec) = Spec::from_component(&trial, c)
            && spec.physical.is_some()
        {
            let comparable =
                Spec::from_component(s, local(s, id)?).is_some_and(|old| old.family == spec.family);
            if !comparable {
                notes.push(
                    "Different source family. Verify ratings, polarity and board fit manually."
                        .into(),
                );
            }
            let comparison = generic::physical::review(s, comparable.then_some(id), &spec)?;
            notes.extend(comparison.changes);
            notes.extend(comparison.electrical);
            notes.extend(comparison.mechanical);
            notes.extend(comparison.unknown);
        }
        notes.extend(
            findings
                .iter()
                .filter(|f| f.object_ids.contains(&id))
                .map(|f| format!("{} · {}", f.rule_id, f.explanation)),
        );
        let before_summary = describe(s, id, &before, &original_nets, references)?;
        let after_summary = describe(&trial, id, &after, &resulting_nets, references)?;
        let function_approval = if changed_function {
            Some(hash((
                "terminal review/v1",
                revision,
                plan,
                id,
                old,
                c,
                symbol(s, old.symbol_id)?,
                symbol(&trial, c.symbol_id)?,
                footprint(s, old.footprint_id.unwrap())?,
                footprint(&trial, c.footprint_id.unwrap())?,
                &before_summary.terminals,
                &after_summary.terminals,
            ))?)
        } else {
            None
        };
        changes.push(Change {
            function_approval,
            notes,
            references: {
                let mut names = references.iter().cloned().collect::<Vec<_>>();
                names.sort();
                names
            },
            component_id: id,
            before: before_summary,
            after: after_summary,
        });
    }
    let eco = eco::propose(&trial, revision);
    let (eco_before, eco_after) = if s.pcb.id.is_nil() {
        (0, 0)
    } else {
        (
            eco::propose(s, revision).pending_count()?,
            eco.pending_count()?,
        )
    };
    let mut routes = vec![];
    for row in &eco.rows {
        if let eco::EcoOperation::UpdateFootprint {
            affected_route_ids, ..
        } = &row.operation
        {
            routes.extend(affected_route_ids);
        } else if let eco::EcoOperation::ReviewNets { change } = &row.operation {
            for island in &change.islands {
                routes.extend(&island.tracks);
                routes.extend(&island.vias);
                routes.extend(&island.arcs);
            }
        }
    }
    routes.sort();
    routes.dedup();
    let report = Review {
        project_revision: revision,
        changes,
        eco_before,
        eco_after,
        routes_at_risk: routes,
        erc_before: crate::checks::erc(s).len(),
        erc_after: findings.len(),
        changed_wires: s
            .schematic
            .wires
            .iter()
            .zip(&trial.schematic.wires)
            .filter(|(a, b)| a != b)
            .count(),
    };
    Ok((report, trial, effects))
}

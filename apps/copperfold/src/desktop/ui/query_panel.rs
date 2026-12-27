use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

use eda_engine::filter::{self, Query};
mod manager;
mod matrix;
mod tools;
use manager::{Expressions, Manager};
use tools::{Builder, Helper};

#[derive(Default)]
pub(super) struct Editor {
    text: String,
    saved: Expressions,
    loaded: bool,
    pub(super) result: String,
    error: String,
    pub(super) options: Option<Options>,
    scope: usize,
    subset: usize,
    hide_scope: bool,
    hide_options: bool,
    manager: Option<Manager>,
    helper: Option<Helper>,
    builder: Option<Builder>,
    matrix: matrix::Matrix,
    pub levels: Levels,
}
pub(super) struct Levels {
    pub mask: u8,
    pub dim: u8,
}
impl Default for Levels {
    fn default() -> Self {
        Self { mask: 139, dim: 72 }
    }
}
impl Levels {
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, pcb: bool) {
        if pcb {
            ui.strong("Mask and Dim Settings");
        }
        ui.add(
            egui::Slider::new(&mut self.mask, 12..=242)
                .text("Mask")
                .show_value(false),
        );
        if pcb {
            ui.add(
                egui::Slider::new(&mut self.dim, 12..=242)
                    .text("Dim")
                    .show_value(false),
            );
        }
    }
}

impl Editor {
    pub(super) fn transfer(&mut self, expression: String, opts: Options, scope: usize) {
        self.load(expression);
        self.options = Some(opts);
        self.scope = scope;
        self.subset = 0;
        self.hide_scope = false;
        if scope == 2 {
            self.result = "Project scope here covers open documents only".into()
        }
    }
    fn load(&mut self, expression: String) {
        self.text = expression;
        self.matrix = Default::default();
        self.result.clear();
    }
}
#[derive(Default, Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub(super) enum Display {
    #[default]
    Normal,
    Mask,
    Dim,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub(super) struct Options {
    pub zoom: bool,
    pub select: bool,
    pub clear: bool,
    pub display: Display,
    #[serde(skip)]
    pub selected: bool,
}
impl Options {
    fn new(pcb: bool) -> Self {
        Self {
            zoom: !pcb,
            select: true,
            clear: true,
            display: if pcb { Display::Normal } else { Display::Mask },
            selected: false,
        }
    }
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, pcb: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.select, "Select Matches");
            ui.checkbox(&mut self.clear, "Deselect nonmatches");
            ui.checkbox(&mut self.zoom, "Zoom to matches");
            if !pcb {
                self.display.controls(ui, false)
            }
        });
        if pcb {
            ui.horizontal_wrapped(|ui| self.display.controls(ui, true));
        }
    }
}
impl Display {
    pub(super) fn controls(&mut self, ui: &mut egui::Ui, pcb: bool) {
        if pcb {
            for mode in [Self::Normal, Self::Mask, Self::Dim] {
                ui.selectable_value(self, mode, format!("{mode:?}"));
            }
        } else {
            let mut mask = *self == Self::Mask;
            if ui.checkbox(&mut mask, "Mask out").changed() {
                *self = if mask { Self::Mask } else { Self::Normal };
            }
        }
    }
}
pub(super) fn match_count(count: usize) -> String {
    format!(
        "{count} matching object{}",
        if count == 1 { "" } else { "s" }
    )
}

pub(super) struct Applied {
    pub generation: Id,
    pub memory: bool,
    pub retained: Vec<Id>,
    pub latest: Vec<Id>,
    snapshot: HashSet<Id>,
    subset: usize,
    group: Option<Id>,
    visibility: Option<selection::Visibility>,
    pub search: Option<Vec<similar::Search>>,
    pub ids: Vec<Id>,
    pub display: Display,
    raw: Vec<Id>,
    expr: Option<String>,
    scope: Option<Vec<Id>>,
    revision: ProjectRevision,
}
impl Applied {
    fn expression(&self) -> Option<&str> {
        self.expr
            .as_deref()
            .or_else(|| self.search.as_ref()?.last().map(|s| s.expression.as_str()))
    }

    pub(super) fn similar(
        raw: Vec<Id>,
        revision: ProjectRevision,
        display: Display,
        search: Vec<similar::Search>,
        retained: Vec<Id>,
    ) -> Self {
        Self {
            generation: Id::new_v4(),
            latest: vec![],
            retained,
            snapshot: HashSet::new(),
            subset: 0,
            group: None,
            memory: false,
            visibility: None,
            search: Some(search),
            ids: vec![],
            raw,
            display,
            expr: None,
            scope: None,
            revision,
        }
    }
    pub(super) fn memory(ids: Vec<Id>, revision: ProjectRevision, mask: bool) -> Self {
        Self {
            generation: Id::new_v4(),
            latest: vec![],
            retained: vec![],
            snapshot: HashSet::new(),
            subset: 0,
            group: None,
            memory: true,
            visibility: None,
            search: None,
            raw: ids.clone(),
            ids,
            display: if mask { Display::Mask } else { Display::Normal },
            expr: None,
            scope: None,
            revision,
        }
    }
    pub(super) fn summary(&self, selected: usize) -> String {
        if self.search.is_some() {
            let matching = self
                .latest
                .iter()
                .filter(|id| self.ids.binary_search(id).is_ok())
                .count();
            if matching != self.ids.len() {
                return format!(
                    "{matching} matching · {} accumulated · {selected} selected",
                    self.ids.len()
                );
            }
        }
        format!("{} passing · {selected} selected", self.ids.len())
    }
    pub(super) fn revision_current(&self, rev: ProjectRevision) -> bool {
        self.revision == rev
    }
    pub(super) fn allows(&self, id: Id) -> bool {
        self.display != Display::Mask || self.ids.binary_search(&id).is_ok()
    }
}
impl DesktopApp {
    pub(super) fn allows(&self, id: Id) -> bool {
        self.documents.cross.allows(self.tab, id)
            && self
                .documents
                .filters
                .get(&self.tab)
                .is_none_or(|f| f.allows(id))
    }
    pub(super) fn clear_filter(&mut self) {
        self.panes.probe = None;
        self.focused = None;
        self.jump_marker = None;
        self.documents.cross.clear();
        self.object_list.clear_limits();
        self.clear_navigation();
        if self.tab == Tab::Pcb {
            self.measurement.clear_marks();
            self.highlight_net = None;
            self.board_net_search.clear();
            self.pcb_ui.net_class.clear();
            self.pcb_ui.terminal.clear();
        }
        let slot = &mut self.documents.similar[usize::from(self.tab == Tab::Pcb)];
        if let Some(results) = slot
            && results.tabs.contains(&self.tab)
        {
            self.documents
                .filters
                .retain(|tab, f| !results.tabs.contains(tab) || f.search.is_none());
            *slot = None;
        }
        if self
            .documents
            .filters
            .get(&self.tab)
            .is_some_and(|f| f.memory)
        {
            self.documents
                .filters
                .retain(|tab, f| !f.memory || tab.is_schematic() != self.tab.is_schematic());
        }
        if let Some(group) = self
            .documents
            .filters
            .remove(&self.tab)
            .and_then(|f| f.group)
        {
            self.documents.filters.retain(|_, f| f.group != Some(group));
        }
        self.queries[usize::from(self.tab == Tab::Pcb)]
            .result
            .clear();
        self.status = "Filter cleared".into();
    }
    pub(super) fn apply_results(
        &mut self,
        raw: Vec<Id>,
        options: Options,
        expr: Option<String>,
        scope: Option<Vec<Id>>,
    ) {
        let Some(revision) = self.revision else {
            return;
        };

        self.documents.filters.insert(
            self.tab,
            Applied {
                generation: Id::new_v4(),
                latest: vec![],
                retained: vec![],
                snapshot: HashSet::new(),
                subset: 0,
                group: None,
                memory: false,
                search: None,
                visibility: None,
                ids: vec![],
                raw,
                display: options.display,
                expr,
                scope,
                revision,
            },
        );
        self.refresh_selection();
        let ids = &self.documents.filters[&self.tab].ids;
        if options.clear {
            self.selection
                .ids
                .retain(|id| ids.binary_search(id).is_ok());
        }
        if options.select && !(self.tab.is_schematic() && self.sch_filter.text.active()) {
            let mut next = if options.clear {
                Vec::new()
            } else {
                self.selection.in_pick_order()
            };
            // Simultaneous Filter matches follow the displayed object order.
            next.extend(
                self.object_list
                    .rows
                    .iter()
                    .filter(|r| ids.binary_search(&r.id).is_ok())
                    .map(|r| r.id),
            );
            self.documents.cross.requested = true;
            self.documents.cross.deliberate = self
                .object_list
                .rows
                .iter()
                .any(|r| r.kind == "Component" && ids.binary_search(&r.id).is_ok());
            self.selection.regroup(next);
        }
        if options.zoom && !ids.is_empty() {
            self.fit_view = Some(FitTarget::Filtered);
        }
        self.status = match_count(ids.len());
    }
    pub(super) fn prepare_eligibility(&mut self) {
        let (Some(state), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        let visible = if self.tab == Tab::Pcb {
            self.pick_mask()
        } else {
            0
        };
        let key = Some(self.visibility_key());
        self.object_list.update(state, rev, self.tab);
        let hidden = (self.object_list.visibility != key).then(|| self.hidden_primitives(state));
        let list = &mut self.object_list;
        if list.visibility != key {
            list.visibility = key;
            list.excluded = hidden.unwrap_or_default();
            list.excluded.extend(
                list.rows
                    .iter()
                    .filter(|r| !r.pickable(self.tab, self.pcb_ui.filter, self.sch_filter, visible))
                    .map(|r| r.id),
            );
        }
        if let Some(f) = self.documents.filters.get_mut(&self.tab)
            && (rev != f.revision || f.visibility != key)
        {
            f.visibility = key;
            if rev != f.revision {
                f.revision = rev;
                if f.memory {
                    selection::retain_present(&mut f.raw, state, self.tab);
                }
                if f.expr.is_some() || f.search.is_some() {
                    let mut raw = vec![];
                    let doc = if self.tab == Tab::Pcb {
                        state.pcb.id
                    } else {
                        state.schematic.id
                    };
                    let sch = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .unwrap_or(&state.schematic);
                    let mut last_start = 0;
                    let mut run = |expr: &str, snapshot: &HashSet<Id>| -> Result<(), String> {
                        last_start = raw.len();
                        let q = Query::parse(expr, true)?;
                        filter::visit(state, sch, doc, Some(snapshot), |id, r| {
                            if q.matches(&r, state.manifest.exact_names())
                                && in_scope(f.subset, snapshot, id)
                            {
                                raw.push(id)
                            }
                        })
                    };
                    let result = if let Some(expr) = &f.expr {
                        run(expr, &f.snapshot)
                    } else {
                        f.search
                            .iter()
                            .flatten()
                            .try_for_each(|s| run(&s.expression, &s.selected))
                    };
                    if let Err(e) = result {
                        self.status = format!("Filter refresh failed · {e}");
                        raw.clear()
                    }
                    if f.search.is_some() {
                        f.latest = raw.get(last_start..).unwrap_or_default().to_vec()
                    }
                    selection::retain_present(&mut f.retained, state, self.tab);
                    raw.extend(&f.retained);
                    raw.sort_unstable();
                    raw.dedup();
                    f.raw = raw;
                }
            }
            f.ids = f
                .raw
                .iter()
                .copied()
                .filter(|id| {
                    !list.excluded.contains(id)
                        && self.documents.cross.allows(self.tab, *id)
                        && f.scope.as_ref().is_none_or(|s| s.binary_search(id).is_ok())
                })
                .collect();
            f.ids.sort_unstable();
        }
    }
    pub(super) fn refresh_selection(&mut self) {
        if self.tab.is_schematic() && self.sch_filter.text.active() {
            self.selection.clear_objects();
        }
        if let Some(held) = self.documents.cross.retained.get_mut(&self.tab) {
            held.retain(|id| {
                self.selection.contains(*id) || self.selection.pins.iter().any(|p| p.0 == *id)
            });
        }
        if !self.tab.is_design()
            || (!self.documents.filters.contains_key(&self.tab)
                && self.selection.ids.is_empty()
                && self.selection.pins.is_empty())
        {
            return;
        }
        self.prepare_eligibility();
        let list = &self.object_list;
        let active = self.documents.filters.get(&self.tab);
        let eligible = |id: &Id| {
            !list.excluded.contains(id)
                && active.is_none_or(|f| f.allows(*id))
                && (self.documents.cross.allows(self.tab, *id)
                    || self
                        .documents
                        .cross
                        .retained
                        .get(&self.tab)
                        .is_some_and(|held| held.contains(id)))
        };
        self.selection.ids.retain(eligible);
        self.selection.pins.retain(|(id, _)| eligible(id));
        self.selection
            .segments
            .retain(|s| self.selection.ids.contains(&s.wire));
    }
}

impl DesktopApp {
    pub(super) fn wire_allowed(&self, id: Id) -> bool {
        self.tab.is_schematic()
            && if self
                .state
                .as_ref()
                .is_some_and(|s| buses::lines(s).any(|b| b.id == id))
            {
                self.sch_filter.buses
            } else {
                self.sch_filter.wires
            }
            && !self.sch_filter.text.active()
            && self.allows(id)
    }

    // Tool-local targets, context menus and deferred drags need not be the
    // current selection. Check their actual IDs before committing any edit.
    pub(super) fn edit_targets_allowed(&mut self, command: &Command) -> bool {
        if !self.tab.is_design() {
            return true;
        }
        use Command::*;
        if self.tab.is_schematic() && self.sch_filter.text.active() {
            // Only the selected field may bypass its owner's type toggle.
            use captions::CaptionField::*;
            let field = match command {
                EditParameter {
                    component_id,
                    field,
                    ..
                } => Some((*component_id, eda_engine::parameters::role(field))),
                SetComponent {
                    component_id,
                    designator: Some(_),
                    value: None,
                    footprint_id: None,
                } => Some((*component_id, Designator)),
                SetComponent {
                    component_id,
                    designator: None,
                    value: Some(_),
                    footprint_id: None,
                } => Some((*component_id, Value)),
                SetNetLabel {
                    label_id,
                    name: Some(_),
                    position: None,
                } => Some((*label_id, Power)),
                _ => None,
            };
            if let Some((id, field)) = field {
                return self.selection.single_caption() == Some((id, field))
                    && self.sch_filter.admits(field)
                    && self.allows(id);
            }
        }
        match command {
            EditCells { edits, document_id } => {
                if self.document_id(self.tab) == Some(*document_id) {
                    return self.targets_allowed(edits.iter().map(|e| e.id));
                }
                // The List can edit another open source sheet. Eligibility and
                // masking must come from that sheet, never the active canvas.
                let Some(&tab) = self
                    .documents
                    .tabs
                    .iter()
                    .find(|&&t| t.is_schematic() && self.document_id(t) == Some(*document_id))
                else {
                    return false;
                };
                let Some(ids) = self.documents.selections.get(&tab) else {
                    return false;
                };
                let Some(rev) = self.revision else {
                    return false;
                };
                let selection: HashSet<_> = ids.iter().copied().collect();
                self.tab.is_schematic()
                    && !self.sch_filter.text.active()
                    && edits.iter().all(|edit| {
                        selection.contains(&edit.id)
                            && self.documents.cross.allows(tab, edit.id)
                            && self
                                .documents
                                .filters
                                .get(&tab)
                                .is_none_or(|f| f.revision_current(rev) && f.allows(edit.id))
                            && match edit.field {
                                eda_engine::commands::cells::Field::Name => self.sch_filter.labels,
                                eda_engine::commands::cells::Field::Value
                                | eda_engine::commands::cells::Field::Designator => {
                                    self.sch_filter.components
                                }
                                eda_engine::commands::cells::Field::Width => false,
                            }
                    })
            }
            DeleteSchematicSelection { object_ids }
                if self
                    .selection
                    .segments
                    .iter()
                    .any(|span| object_ids.contains(&span.wire)) =>
            {
                false
            }
            DeleteSchematicWire { wire_id }
                if self
                    .selection
                    .segments
                    .iter()
                    .any(|span| *wire_id == span.wire) =>
            {
                false
            }
            InteractiveDrag { edit, .. } => self.edit_targets_allowed(edit),
            ReviseRouting { ids, .. } => self.targets_allowed(ids.iter().copied()),
            SetWireVertices { wire_id, .. }
            | MoveSchematicWireSegment { wire_id, .. }
            | SetWireWidth { wire_id, .. }
            | CutWire {
                span: eda_engine::wire_edit::Span { wire: wire_id, .. },
                ..
            }
            | BreakWire { wire_id, .. }
            | DeleteSchematicWire { wire_id } => self.wire_allowed(*wire_id),
            DeleteWireSegments { segments } => segments.iter().all(|s| self.wire_allowed(s.wire)),
            SetDirective { directive } => directive.id.is_nil() || self.allows(directive.id),
            SetCompileMasks { masks } => {
                self.targets_allowed(masks.iter().map(|m| m.id).filter(|id| !id.is_nil()))
            }
            SetSchematicBus {
                bus_id: Some(id), ..
            } => self.wire_allowed(*id),
            DeleteSchematicSelection { object_ids: ids }
            | OrientSchematicSelection {
                object_ids: ids, ..
            }
            | RepositionSchematicSelection {
                object_ids: ids, ..
            }
            | DeleteRoutedCopper { object_ids: ids }
            | SetCopperLocked {
                object_ids: ids, ..
            }
            | SetTrackWidths { track_ids: ids, .. }
            | EditRoutes { track_ids: ids, .. }
            | SetComponentValues {
                component_ids: ids, ..
            }
            | SetDesignatorStroke {
                component_ids: ids, ..
            }
            | ResetViaTenting { via_ids: ids, .. }
            | SetViaTenting { via_ids: ids, .. } => self.targets_allowed(ids.iter().copied()),
            EditParameter {
                component_id: id, ..
            }
            | SetComponent {
                component_id: id, ..
            }
            | TransformSchematicComponent {
                component_id: id, ..
            }
            | MoveSchematicComponent {
                component_id: id, ..
            }
            | DeleteSchematicComponent { component_id: id }
            | MoveJunction {
                junction_id: id, ..
            }
            | DeleteJunction { junction_id: id }
            | SetPowerPort { label_id: id, .. }
            | MoveStyledLabel { label_id: id, .. }
            | SetLabelStyle { label_id: id, .. }
            | SetNetLabel { label_id: id, .. }
            | DeleteNetLabel { label_id: id }
            | DeformRouteCorner { track_id: id, .. }
            | SlideTrackSegment { track_id: id, .. }
            | DragRouteJunction { track_id: id, .. }
            | DragVia { via_id: id, .. }
            | SetViaDimensions { via_id: id, .. }
            | SetPadFaces { pad_id: id, .. }
            | SetPadExpansions { pad_id: id, .. }
            | MovePcbComponent {
                component_id: id, ..
            }
            | DragPcbComponent {
                component_id: id, ..
            }
            | SetDesignatorStyle {
                component_id: id, ..
            } => self.targets_allowed(std::iter::once(*id)),
            UnwindRoutes { picks, .. } => self.targets_allowed(picks.iter().map(|p| p.object_id)),
            SetFixedCopper {
                object_id: Some(id),
                ..
            }
            | RemoveFixedCopper { object_id: id } => self.pcb_ui.filter.fixed && self.allows(*id),
            SetBoardGraphic {
                previous: Some(g), ..
            } => self.allows(g.id),
            MoveCopperText { ids, .. } => {
                self.pcb_ui.filter.string && ids.iter().all(|id| self.allows(*id))
            }
            DragFreePad { id, .. }
            | EditPrimitive {
                object_id: Some(id),
                ..
            } => {
                self.allows(*id)
                    && self
                        .state
                        .as_ref()
                        .and_then(|s| s.pcb.board.primitives.iter().find(|o| o.id == *id))
                        .is_none_or(|o| self.pcb_ui.filter.primitive(o.kind))
            }
            _ => true,
        }
    }
    pub(super) fn targets_allowed(&mut self, mut ids: impl Iterator<Item = Id>) -> bool {
        if self.tab.is_schematic() && self.sch_filter.text.active() {
            return false;
        }
        self.prepare_eligibility();
        ids.all(|id| self.allows(id) && !self.object_list.excluded.contains(&id))
    }
}

fn in_scope(subset: usize, snapshot: &HashSet<Id>, id: Id) -> bool {
    subset == 0 || (subset == 1) == snapshot.contains(&id)
}
impl DesktopApp {
    fn query_index(&self) -> usize {
        self.tab
            .library()
            .map_or_else(|| usize::from(self.tab == Tab::Pcb), |i| 2 + i)
    }
    // Inspecting an unchanged expression must not resample Selected, which
    // Apply itself may just have changed, or discard accumulated search hits.
    pub(super) fn inspect_query(&mut self, list: bool) -> bool {
        let Some(active) = self.documents.filters.get(&self.tab) else {
            return false;
        };
        if active.expression() != Some(self.queries[self.query_index()].text.trim()) {
            return false;
        }
        if list {
            self.object_list.show_matches();
            self.reveal(if self.tab == Tab::Pcb {
                PanelTab::PcbList
            } else {
                PanelTab::SchList
            });
        } else {
            self.documents.cross.requested = true;
            self.documents.cross.deliberate = self
                .object_list
                .rows
                .iter()
                .any(|r| r.kind == "Component" && active.ids.binary_search(&r.id).is_ok());
            self.selection.regroup(active.ids.clone());
            self.reveal(PanelTab::Properties)
        }
        true
    }
    fn apply_query(&mut self, index: usize) -> Result<(), String> {
        self.evaluate_query(index)?;
        let expr = self.queries[index].text.trim().to_owned();
        if !expr.is_empty() {
            self.queries[index].remember(index % 2 == 1, expr)
        }
        Ok(())
    }
    fn evaluate_query(&mut self, index: usize) -> Result<(), String> {
        let pcb = index % 2 == 1;
        let editor = &self.queries[index];
        let expr = editor.text.trim().to_owned();
        if expr.is_empty() {
            self.clear_query(index);
            return Ok(());
        }
        let q = Query::parse(&expr, true)?;
        let options = editor.options.unwrap_or_else(|| Options::new(pcb));
        let subset = editor.subset;
        let scope = editor.scope;
        let state = self.state.as_ref().ok_or("No project")?;
        if index >= 2 {
            self.libraries[index - 2].apply_query(state, pcb, &q, options, scope != 0, subset)?;
        } else {
            let revision = self.revision.ok_or("No active revision")?;
            let sch = self
                .documents
                .full_schematic
                .as_ref()
                .unwrap_or(&state.schematic);
            let mut targets = vec![self.tab];
            if !pcb && scope != 0 {
                targets.extend(self.documents.tabs.iter().copied().filter(|&t| {
                    t.is_schematic()
                        && t != self.tab
                        && !self
                            .free
                            .windows
                            .hidden_by_fullscreen(EditorView::Document(t).owned(self.session()))
                }))
            }
            let excluded = if targets.len() > 1 {
                object_list::sheet_objects(state, sch)
                    .iter()
                    .filter(|r| !r.pickable(self.tab, self.pcb_ui.filter, self.sch_filter, 0))
                    .map(|r| r.id)
                    .collect::<HashSet<_>>()
            } else {
                HashSet::new()
            };
            let mut pending = vec![];
            for tab in targets {
                let doc = self.document_id(tab).ok_or("Document was removed")?;
                let selected = if tab == self.tab {
                    self.selection.ids.as_slice()
                } else {
                    self.documents
                        .selections
                        .get(&tab)
                        .map_or(&[][..], Vec::as_slice)
                };
                let snapshot = selected.iter().copied().collect();
                let mut ids = vec![];
                filter::visit(state, sch, doc, Some(&snapshot), |id, r| {
                    if in_scope(subset, &snapshot, id)
                        && q.matches(&r, state.manifest.exact_names())
                    {
                        ids.push(id)
                    }
                })?;
                ids.sort_unstable();
                pending.push((tab, ids, snapshot))
            }
            let group = Id::new_v4();
            if let Some(previous) = self.documents.similar[index].take() {
                self.documents
                    .filters
                    .retain(|t, f| !previous.tabs.contains(t) || f.search.is_none());
            }
            for (tab, ids, snapshot) in pending {
                if tab == self.tab {
                    self.apply_results(ids, options, Some(expr.clone()), None);
                } else {
                    let mut f = Applied::memory(ids, revision, false);
                    f.memory = false;
                    f.display = options.display;
                    f.expr = Some(expr.clone());
                    f.ids.retain(|id| {
                        !excluded.contains(id) && self.documents.cross.allows(tab, *id)
                    });
                    let selection = self.documents.selections.entry(tab).or_default();
                    if options.clear || options.display == Display::Mask {
                        selection.retain(|id| f.ids.binary_search(id).is_ok())
                    }
                    if options.select && !self.sch_filter.text.active() {
                        self.documents.cross.deliberate |=
                            self.documents.full_schematic.as_ref().is_some_and(|full| {
                                full.components
                                    .iter()
                                    .any(|c| f.ids.binary_search(&c.id).is_ok())
                            });
                        selection.extend(&f.ids);
                        selection.sort_unstable();
                        selection.dedup()
                    }
                    self.documents.filters.insert(tab, f);
                }
                if let Some(f) = self.documents.filters.get_mut(&tab) {
                    f.snapshot = snapshot;
                    f.subset = subset;
                    f.group = Some(group);
                }
            }
        }

        Ok(())
    }
    fn clear_query(&mut self, i: usize) {
        if i >= 2 {
            self.libraries[i - 2].clear_query()
        } else {
            self.clear_filter()
        }
        self.queries[i].result.clear();
    }
    pub(super) fn filter_panel(&mut self, ui: &mut egui::Ui) {
        let i = self.query_index();
        let pcb = i % 2 == 1;
        let library = i >= 2;
        if !library {
            self.refresh_selection()
        }
        let Some(s) = &self.state else { return };
        let selected = if library {
            self.libraries[i - 2].has_selection()
        } else {
            !self.selection.ids.is_empty()
        };
        let mut apply = false;
        let mut clear = false;
        let mut list = false;
        let mut properties = false;
        let e = &mut self.queries[i];
        e.ensure(pcb);
        egui::ScrollArea::vertical()
            .id_salt("query")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                ui.set_width((ui.available_width() - 6.).max(100.));
                let heading = ui.strong(if library {
                    if pcb {
                        "PCBLIB Filter"
                    } else {
                        "SCHLIB Filter"
                    }
                } else if pcb {
                    "PCB Filter"
                } else {
                    "SCH Filter"
                });
                heading.context_menu(|ui| e.context(ui, pcb, s));
                if !e.hide_scope {
                    if library {
                        let mut whole = e.scope != 0;
                        ui.checkbox(&mut whole, "Whole Library");
                        e.scope = usize::from(whole);
                        ui.weak(if whole {
                            "Other definitions · review only"
                        } else {
                            "Current Component"
                        });
                    } else if !pcb {
                        let choices = ["Current Document", "Open Documents", "Project Documents"];
                        egui::ComboBox::from_id_salt("scope")
                            .selected_text(choices[e.scope])
                            .show_ui(ui, |ui| {
                                for (n, name) in choices.iter().enumerate() {
                                    ui.selectable_value(&mut e.scope, n, *name);
                                }
                            });
                        if e.scope != 0 {
                            ui.weak("Open sheets in this project only");
                        }
                    }
                    if !pcb {
                        ui.horizontal_wrapped(|ui| {
                            for (n, name) in ["All", "Selected", "Non-selected"].iter().enumerate()
                            {
                                ui.selectable_value(&mut e.subset, n, *name);
                            }
                        });
                    }
                }
                if pcb {
                    let layers = if library {
                        self.libraries[i - 2].query_layers(s, e.scope != 0)
                    } else {
                        matrix::layers(s, self.layer)
                    };
                    if let Some(expr) = e.matrix.controls(ui, library, layers) {
                        e.text = expr;
                    }
                }
                ui.strong("Filter");
                let (r, enter) = tools::input(ui, &mut e.text, 3);
                if r.changed() {
                    e.matrix = Default::default();
                    e.result.clear()
                }
                r.context_menu(|ui| e.context(ui, pcb, s));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Helper").clicked() {
                        e.helper = Some(Helper::new(&e.text))
                    }
                    if pcb && ui.button("Builder").clicked() {
                        e.builder = Some(Builder::default())
                    }
                    if ui.button("History").clicked() {
                        e.manage(pcb, true)
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Favorites").clicked() {
                        e.manage(pcb, false)
                    }
                    if ui.button("Add To Favorites").clicked() {
                        e.add(pcb)
                    }
                });
                if !e.hide_options {
                    let options = e.options.get_or_insert_with(|| Options::new(pcb));
                    options.controls(ui, pcb);
                    if !pcb || library {
                        e.levels.controls(ui, pcb)
                    }
                }
                ui.separator();
                if library {
                    self.libraries[i - 2].query_summary(ui, s, pcb);
                } else if let Some(f) = self.documents.filters.get(&self.tab) {
                    ui.strong(f.summary(self.selection.ids.len()));
                    if f.raw.len() != f.ids.len() {
                        ui.weak(format!(
                            "{} before visibility and selection filters",
                            f.raw.len()
                        ));
                    }
                    if f.subset != 0 {
                        ui.weak(if f.subset == 1 {
                            "Applied to selected objects"
                        } else {
                            "Applied to non-selected objects"
                        });
                    }
                    if let Some(group) = f.group {
                        let sheets = self
                            .documents
                            .filters
                            .iter()
                            .filter(|(_, other)| other.group == Some(group))
                            .collect::<Vec<_>>();
                        if sheets.len() > 1 {
                            let total: usize = sheets
                                .iter()
                                .filter(|(_, other)| self.revision == Some(other.revision))
                                .map(|(_, other)| other.ids.len())
                                .sum();
                            ui.weak(format!("{total} verified across {} sheets", sheets.len()));
                        }
                    }
                    if let Some(expr) = f.expression()
                        && e.text.trim() != expr
                    {
                        ui.weak("Draft changed · previous result active")
                            .on_hover_text(expr);
                    }
                } else {
                    ui.weak("Not filtered");
                }
                ui.horizontal_wrapped(|ui| {
                    clear = ui.button("Clear").clicked();
                    if pcb
                        && ui
                            .add_enabled(selected, egui::Button::new("Apply to Selected"))
                            .clicked()
                    {
                        e.subset = 1;
                        apply = true
                    }
                    if ui
                        .button(if pcb { "Apply to All" } else { "Apply" })
                        .clicked()
                        || enter
                    {
                        if pcb {
                            e.subset = 0
                        }
                        apply = true
                    }
                    if !library {
                        list = ui.button("List Matches").clicked();
                        properties = ui.button("Properties").clicked();
                    }
                });
                if !e.result.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &e.result);
                }
                if !e.error.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, &e.error);
                }
            });
        if clear {
            self.clear_query(i)
        }
        if (list || properties) && self.inspect_query(list) {
            return;
        }
        if apply || list || properties {
            let empty = self.queries[i].text.trim().is_empty();
            let previous = self.queries[i].options;
            if properties {
                let options = self.queries[i]
                    .options
                    .get_or_insert_with(|| Options::new(pcb));
                options.select = true;
                options.clear = true;
            }
            let applied = self.apply_query(i);
            self.queries[i].options = previous;
            if let Err(error) = applied {
                self.queries[i].result = error;
                return;
            }
            if list && !empty {
                self.object_list.show_matches();
                self.reveal(if pcb {
                    PanelTab::PcbList
                } else {
                    PanelTab::SchList
                })
            } else if properties && !empty {
                self.reveal(PanelTab::Properties)
            }
        }
    }
}
impl DesktopApp {
    pub(super) fn query_keys(&mut self, ui: &mut egui::Ui) {
        if !self.tab.is_design() && self.tab.library().is_none() {
            return;
        }
        let i = self.query_index();
        let pcb = i % 2 == 1;
        let Some(state) = &self.state else { return };
        let key = ui.make_persistent_id(("filter favorites", self.tab));
        let e = &mut self.queries[i];
        if egui::Popup::is_id_open(ui.ctx(), key) {
            let at = ui
                .ctx()
                .data(|d| d.get_temp::<Pos2>(key))
                .unwrap_or_default();
            let mut action = (false, false);
            egui::Popup::new(key, ui.ctx().clone(), at, ui.layer_id())
                .kind(egui::PopupKind::Menu)
                .layout(egui::Layout::top_down_justified(egui::Align::Min))
                .open_memory(None)
                .show(|ui| action = e.popup(ui, pcb, state));
            if action.0 {
                self.reveal(if pcb {
                    PanelTab::PcbFilter
                } else {
                    PanelTab::SchFilter
                });
                egui::Popup::close_id(ui.ctx(), key)
            }
            if action.1
                && let Err(err) = self.apply_query(i)
            {
                self.queries[i].result = err
            }
            return;
        }
        if !ui.is_enabled()
            || ui.ctx().text_edit_focused()
            || egui::Popup::is_any_open(ui.ctx())
            || ui.memory(|m| m.top_modal_layer().is_some())
            || self.pcb_ui.picker.is_some()
            || !(if i >= 2 {
                self.libraries[i - 2].query_idle()
            } else {
                self.shortcut_idle()
            })
        {
            return;
        }
        if pcb {
            let e = &mut self.queries[i];
            if free::exact_key(ui, egui::Key::OpenBracket, |m| m.is_none()) {
                e.levels.dim = e.levels.dim.saturating_add(15).min(242)
            }
            if free::exact_key(ui, egui::Key::CloseBracket, |m| m.is_none()) {
                e.levels.dim = e.levels.dim.saturating_sub(15).max(12)
            }
        }
        if free::exact_key(ui, egui::Key::Y, |m| m.is_none()) {
            self.queries[i].loaded = false;
            self.queries[i].ensure(pcb);
            let at = ui
                .input(|i| i.pointer.hover_pos())
                .unwrap_or(ui.ctx().content_rect().center());
            ui.ctx().data_mut(|d| d.insert_temp(key, at));
            egui::Popup::open_id(ui.ctx(), key);
        }
    }
    pub(super) fn query_dialogs(&mut self, ctx: &egui::Context) {
        if !self.tab.is_design() && self.tab.library().is_none() {
            return;
        }
        let i = self.query_index();
        let pcb = i % 2 == 1;
        if i >= 2
            && let Some((expr, options, scope)) = self.libraries[i - 2].take_expression()
        {
            self.queries[i].transfer(expr, options, scope);
            self.reveal(if pcb {
                PanelTab::PcbFilter
            } else {
                PanelTab::SchFilter
            })
        }
        if i >= 2 {
            self.libraries[i - 2]
                .set_levels(self.queries[i].levels.mask, self.queries[i].levels.dim);
        }
        if let Some(state) = &self.state {
            self.queries[i].dialogs(ctx, pcb, i >= 2, state)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspect_similar_preserves_selected_snapshot_until_apply() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let state = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let expr = "IsPart And Selected = false";
        let tab = Tab::Schematic;
        let mut ids = filter::matching(&state, state.schematic.id, "IsPart").unwrap();
        ids.sort_unstable();
        let opts = Options::new(false);
        app.queries[0].transfer(expr.into(), opts, 0);
        app.apply_results(ids.clone(), opts, None, None);
        app.documents.filters.get_mut(&tab).unwrap().search = Some(vec![similar::Search {
            expression: expr.into(),
            selected: Default::default(),
        }]);
        assert!(!ids.is_empty());
        assert_eq!(app.selection.ids, ids);
        assert!(app.inspect_query(true));
        assert_eq!(app.documents.filters[&tab].ids, ids);
        assert_eq!(app.selection.ids, ids);
        app.selection.replace(None);
        assert!(app.inspect_query(false));
        assert_eq!(app.selection.ids, ids);
        app.evaluate_query(0).unwrap();
        assert!(app.documents.filters[&tab].ids.is_empty());
    }
    #[test]
    fn selected_snapshot_refresh_and_invalid_after_zero_are_non_destructive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let state = eda_engine::fixture::power_io();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let selected = state.schematic.components[0].id;
        let other = state.schematic.components[1].id;
        app.selection.replace(Some(selected));
        app.queries[0].text = "IsPart And Not Selected".into();
        app.queries[0].subset = 2;
        app.evaluate_query(0).unwrap();
        assert!(!app.allows(selected) && app.allows(other));
        let initial = app.selection.ids.clone();
        assert_eq!(initial.len(), state.schematic.components.len() - 1);
        app.revision = app.revision.map(ProjectRevision::next);
        app.refresh_selection();
        assert_eq!(app.selection.ids, initial);
        app.evaluate_query(0).unwrap();
        assert_eq!(app.selection.ids, [selected]);
        app.queries[0].text = "False".into();
        app.evaluate_query(0).unwrap();
        assert!(app.selection.ids.is_empty());
        app.queries[0].text = "Name <>".into();
        assert!(app.evaluate_query(0).is_err());
        assert!(!app.allows(selected) && !app.allows(other));
        app.clear_filter();
        assert!(app.allows(other));
        assert_eq!(app.queries[0].text, "Name <>");
    }
    #[test]
    fn track_filter_follows_saved_predicate_after_undo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        let state = eda_format::project_io::load_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )
        .unwrap();
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.select_tab(Tab::Pcb);
        let track = &state.pcb.tracks[0];
        app.selection.replace(Some(track.id));
        app.queries[1].subset = 1;
        app.queries[1].text = format!(
            "IsTrack And AsMM(Width) = {}",
            filter::Value::Length(track.width).edit_text()
        );
        app.evaluate_query(1).unwrap();
        assert_eq!(app.selection.ids, [track.id]);
        app.queries[1].text = "IsVia".into();
        app.execute(Command::SetTrackWidths {
            track_ids: vec![track.id],
            width: filter::Value::Length(track.width + 1000).edit_text(),
            unit: eda_model::Unit::Millimeter,
        });
        app.refresh_selection();
        assert!(app.documents.filters[&Tab::Pcb].ids.is_empty());
        app.change_history(false);
        app.refresh_selection();
        assert_eq!(app.documents.filters[&Tab::Pcb].ids, [track.id]);
        assert_eq!(app.queries[1].text, "IsVia");
    }
}

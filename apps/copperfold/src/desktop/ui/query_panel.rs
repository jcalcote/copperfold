use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

#[derive(Default, Serialize, Deserialize, Clone)]
struct Expressions {
    history: Vec<String>,
    favorites: Vec<String>,
}
#[derive(Default)]
pub(super) struct Editor {
    text: String,
    saved: Expressions,
    loaded: bool,
    pub(super) result: String,
    options: Option<Options>,
}
impl Expressions {
    fn read(path: &Path) -> anyhow::Result<[Self; 2]> {
        match fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(e.into()),
        }
    }
    fn store(domain: usize, change: impl FnOnce(&mut Self)) -> anyhow::Result<Self> {
        let path = preferences::Preferences::path()?.with_file_name("filter-expressions.json");
        let dir = path.parent().expect("configuration directory");
        fs::create_dir_all(dir)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut all = Self::read(&path)?;
        change(&mut all[domain]);
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec_pretty(&all)?)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(all[domain].clone())
    }
}
impl DesktopApp {
    pub(super) fn filter_panel(&mut self, ui: &mut egui::Ui) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let clear_tip = self.command_tip(EditorAction::ClearFilter);
        let pcb = self.tab == Tab::Pcb;
        let domain = usize::from(pcb);
        let editor = &mut self.queries[domain];
        if !editor.loaded {
            match preferences::Preferences::path()
                .and_then(|p| Expressions::read(&p.with_file_name("filter-expressions.json")))
            {
                Ok(all) => editor.saved = all[domain].clone(),
                Err(e) => editor.result = e.to_string(),
            }
            editor.loaded = true;
        }
        let options = editor.options.get_or_insert_with(|| Options::new(pcb));
        ui.label("Query expression");
        let response =
            ui.add(egui::TextEdit::singleline(&mut editor.text).desired_width(f32::INFINITY));
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.menu_button("Query Helper", |ui| {
            let samples: &[(&str, &str)] = if pcb {
                &[
                    ("Ground routing", "IsTrack And InNet('GND')"),
                    ("Top tracks", "IsTrack And OnLayer('Top Layer')"),
                    ("Through-hole pads", "IsThruPin"),
                    ("Custom pads", "IsCustomShapePad"),
                    ("Top custom pads", "IsCustomPadShapeOnLayer('Top Layer')"),
                    (
                        "Small drills",
                        "AsMM(HoleDiameter) > 0 And AsMM(HoleDiameter) < 0.5",
                    ),
                    ("Fabrication points", "IsFabTestpoint"),
                    ("Assembly points", "IsAssyTestpoint"),
                ]
            } else {
                &[
                    ("Parts", "ObjectKind = 'Part'"),
                    ("Connectors", "IsPart And Designator Like 'J*'"),
                    ("Wiring", "IsWire Or IsJunction"),
                    ("Parameter Sets", "IsParameterSet"),
                    ("Blankets", "IsBlanket"),
                    ("Compile Masks", "IsCompileMask"),
                    ("Named nets", "ObjectKind = 'Net Label'"),
                ]
            };
            for &(label, expr) in samples {
                if ui.button(label).on_hover_text(expr).clicked() {
                    editor.text = expr.into();
                    ui.close();
                }
            }
            if pcb {
                ui.menu_button("On net", |ui| {
                    for n in &state.pcb.nets {
                        if ui.button(&n.name).clicked() {
                            editor.text = format!("InNet('{}')", n.name.replace('\'', "''"));
                            ui.close();
                        }
                    }
                });
                ui.menu_button("Component pads", |ui| {
                    for c in &state.pcb.components {
                        if ui.button(&c.designator).clicked() {
                            editor.text = format!(
                                "IsPad And InComponent('{}')",
                                c.designator.replace('\'', "''")
                            );
                            ui.close();
                        }
                    }
                });
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (label, list) in [
                ("History", &editor.saved.history),
                ("Favorites", &editor.saved.favorites),
            ] {
                ui.menu_button(label, |ui| {
                    if list.is_empty() {
                        ui.label("No expressions");
                    }
                    for expr in list {
                        if ui.button(expr).clicked() {
                            editor.text = expr.clone();
                            ui.close();
                        }
                    }
                });
            }
        });
        if pcb {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut options.selected, false, "All objects");
                ui.selectable_value(&mut options.selected, true, "Selected");
            });
        }
        options.controls(ui, pcb);
        let mut show_list = false;
        let mut apply = false;
        let mut clear = false;
        ui.horizontal_wrapped(|ui| {
            apply = enter || ui.button("Apply").clicked();
            show_list = ui.button("List Matches").clicked();
            if ui.button("Clear").on_hover_text(clear_tip).clicked() {
                clear = true;
            }
        });
        let expr = editor.text.trim().to_owned();
        let favorite = editor.saved.favorites.contains(&expr);
        let save = ui
            .add_enabled(
                !expr.is_empty(),
                egui::Button::new(if favorite {
                    "Remove Favorite"
                } else {
                    "Add Favorite"
                }),
            )
            .clicked();
        if clear {
            self.command_click(ui, EditorAction::ClearFilter);
            return;
        }
        if (apply || show_list) && expr.is_empty() {
            self.clear_filter();
            return;
        }
        let document = if pcb {
            state.pcb.id
        } else {
            state.schematic.id
        };
        if apply || show_list || save {
            match eda_engine::filter::matching(state, document, &expr) {
                Err(error) => editor.result = error,
                Ok(ids) => {
                    match Expressions::store(domain, |saved| {
                        if save {
                            saved.favorites.retain(|s| s != &expr);
                            if !favorite {
                                saved.favorites.push(expr.clone());
                            }
                        } else {
                            saved.history.retain(|s| s != &expr);
                            saved.history.insert(0, expr.clone());
                            saved.history.truncate(32);
                        }
                    }) {
                        Ok(saved) => {
                            editor.saved = saved;
                            editor.result.clear();
                        }
                        Err(e) => editor.result = format!("Could not store expression: {e}"),
                    }
                    if apply || show_list {
                        let opts = *options;
                        let scope = opts.selected.then(|| self.selection.ids.clone());
                        self.apply_results(ids, opts, Some(expr), scope);
                    }
                    if show_list {
                        self.object_list.show_matches();
                        self.reveal(if pcb {
                            PanelTab::PcbList
                        } else {
                            PanelTab::SchList
                        });
                        return;
                    }
                }
            }
        }
        ui.label(&self.queries[domain].result);
        if let Some(f) = self.documents.filters.get(&self.tab) {
            ui.label(format!(
                "{} selectable / {} match{}",
                f.ids.len(),
                f.raw.len(),
                if f.raw.len() == 1 { "" } else { "es" }
            ));
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(super) enum Display {
    #[default]
    Normal,
    Mask,
    Dim,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Options {
    pub zoom: bool,
    pub select: bool,
    pub clear: bool,
    pub display: Display,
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
            self.display.controls(ui, pcb);
        });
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
    pub memory: bool,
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
    pub(super) fn similar(
        raw: Vec<Id>,
        revision: ProjectRevision,
        display: Display,
        search: Vec<similar::Search>,
    ) -> Self {
        Self {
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
    pub(super) fn allows(&self, id: Id) -> bool {
        self.display != Display::Mask || self.ids.binary_search(&id).is_ok()
    }
}
impl DesktopApp {
    pub(super) fn allows(&self, id: Id) -> bool {
        self.documents
            .filters
            .get(&self.tab)
            .is_none_or(|f| f.allows(id))
    }
    pub(super) fn clear_filter(&mut self) {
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
        self.documents.filters.remove(&self.tab);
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
            next.extend(ids);
            self.selection.regroup(next);
        }
        if options.zoom && !ids.is_empty() {
            self.fit_view = Some(FitTarget::Filtered);
        }
        self.status = match_count(ids.len());
    }
    fn prepare_eligibility(&mut self) {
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
                if let Some(expr) = &f.expr {
                    let document = if self.tab == Tab::Pcb {
                        state.pcb.id
                    } else {
                        state.schematic.id
                    };
                    f.raw = eda_engine::filter::matching(state, document, expr).unwrap_or_default();
                } else if let Some(search) = &f.search {
                    f.raw = list
                        .rows
                        .iter()
                        .filter(|r| search.iter().any(|s| s.matches(r)))
                        .map(|r| r.id)
                        .collect();
                }
            }
            f.ids = f
                .raw
                .iter()
                .copied()
                .filter(|id| {
                    !list.excluded.contains(id)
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
        if !self.tab.is_design()
            || (!self.documents.filters.contains_key(&self.tab) && self.selection.ids.is_empty())
        {
            return;
        }
        self.prepare_eligibility();
        let list = &self.object_list;
        let active = self.documents.filters.get(&self.tab);
        self.selection
            .ids
            .retain(|id| !list.excluded.contains(id) && active.is_none_or(|f| f.allows(*id)));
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

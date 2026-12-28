//! The editor underneath a constraint draft stays mounted. Navigation addresses
//! both kinds of view without routing a draft command to its underlying tab.
use super::*;
use crate::desktop::surface;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ProjectView {
    Tab(Tab),
    Constraint(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum EditorView {
    Other(Id, ProjectView),
    Document(Tab),
    Free(Id),
    Constraint(usize),
}
use self::EditorView::*;

#[derive(Default)]
pub(super) struct Navigation {
    pub panel: membership::Panel,
    pub opened: HashSet<Id>,
    pub insight: insight::Index,
    pub generated: Vec<std::path::PathBuf>,
    pub validated: validated::Index,
    pub order: Vec<EditorView>,
    recent: Vec<EditorView>,
    pub history: Vec<EditorView>,
    pub cursor: usize,
    pub search: String,
    pub constraint_focus: bool,
    chooser: Option<Chooser>,
    progress: Option<Progress>,
    pub cameras: HashMap<Tab, (Option<Camera>, zoom::ZoomHistory)>,
    pub drawing_views: HashMap<Id, (Id, f32, Option<Id>)>,
}
/// Global tab order and activation history in the originating owner's frame.
/// A membership preview can temporarily switch owners, even to an empty one.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Travel {
    order: Vec<EditorView>,
    recent: Vec<EditorView>,
    history: Vec<EditorView>,
    cursor: usize,
}
impl Navigation {
    pub(super) fn travel(&self) -> Travel {
        Travel {
            order: self.order.clone(),
            recent: self.recent.clone(),
            history: self.history.clone(),
            cursor: self.cursor,
        }
    }
    pub(super) fn restore_travel(&mut self, t: Travel) {
        self.order = t.order;
        self.recent = t.recent;
        self.history = t.history;
        self.cursor = t.cursor;
    }

    pub(super) fn has_progress(&self) -> bool {
        self.progress.is_some()
    }
    pub(super) fn take_progress(&mut self, other: &mut Self, id: Id) {
        self.progress = other.progress.take();
        if let Some(p) = &mut self.progress {
            for m in &mut p.items {
                m.view = m.view.owned(id)
            }
        }
    }
    pub(super) fn transfer(&mut self, to: &mut Self, map: impl Fn(EditorView) -> EditorView) {
        for list in [&mut self.order, &mut self.history, &mut self.recent] {
            for v in list {
                *v = map(*v)
            }
        }
        if let Some(p) = &mut self.progress {
            for item in &mut p.items {
                item.view = map(item.view);
            }
            p.original = p.original.map(map);
        }
        macro_rules! move_fields {
            ($($name:ident),*)=>{$(std::mem::swap(&mut self.$name,&mut to.$name);)*}
        }
        move_fields!(order, history, recent, cursor, search, progress);
        self.order.clear();
        self.history.clear();
        self.recent.clear();
        self.cursor = 0;
    }

    pub(super) fn replace(&mut self, from: EditorView, to: EditorView) {
        for v in self
            .order
            .iter_mut()
            .chain(&mut self.recent)
            .chain(&mut self.history)
        {
            if *v == from {
                *v = to;
            }
        }
    }
    pub(super) fn sync(&mut self, views: Vec<EditorView>, active: Option<EditorView>) {
        self.order.retain(|v| views.contains(v));
        for v in views {
            if !self.order.contains(&v) {
                self.order.push(v)
            }
        }
        self.recent.retain(|v| self.order.contains(v));
        if self.history.iter().any(|v| !self.order.contains(v)) {
            let mut cursor = 0;
            let mut history = Vec::new();
            for (index, &v) in self.history.iter().enumerate() {
                if self.order.contains(&v) {
                    if history.last() != Some(&v) {
                        history.push(v)
                    }
                    if index <= self.cursor {
                        cursor = history.len() - 1
                    }
                }
            }
            self.cursor = cursor;
            self.history = history;
        }
        if let Some(v) = active.filter(|v| self.order.contains(v)) {
            self.recent.retain(|t| *t != v);
            self.recent.push(v);
            if self.history.get(self.cursor) != Some(&v) {
                self.history.truncate(self.cursor + 1);
                self.history.push(v);
                self.cursor = self.history.len() - 1;
            }
        }
    }
    pub(super) fn placement_sheet(&self, free: impl Fn(Id) -> bool) -> Option<EditorView> {
        self.recent.iter().rev().copied().find(|v| match *v {
            Document(t) | Other(_, ProjectView::Tab(t)) => t.is_schematic(),
            Free(id) => free(id),
            _ => false,
        })
    }
    pub(super) fn into_standalone(self, files: &mut free::Files) -> Self {
        // Preserve free tab order, activation and travel. No pending project dialog,
        // camera or placement target survives closing its owner.
        let mut nav = Self {
            order: self.order,
            recent: self.recent,
            history: self.history,
            cursor: self.cursor,
            search: self.search,
            ..Self::default()
        };
        nav.sync(files.views().collect(), None);
        if files.active.is_none()
            && let Some(Free(id)) = nav.recent.last().or_else(|| nav.order.first())
        {
            files.active = Some(*id);
        }
        files.focus = files.active;
        nav.sync(files.views().collect(), files.active.map(Free));
        nav
    }
    pub(super) fn cycle(&self, v: EditorView, reverse: bool, last: bool) -> Option<EditorView> {
        if !reverse
            && last
            && let Some(previous) = self.previous(v)
        {
            return Some(previous);
        }
        self.neighbor(v, reverse)
    }
    fn neighbor(&self, v: EditorView, reverse: bool) -> Option<EditorView> {
        let i = self.order.iter().position(|t| *t == v)?;
        let n = self.order.len();
        Some(
            self.order[if reverse {
                (i + n - 1) % n
            } else {
                (i + 1) % n
            }],
        )
    }
    pub(super) fn previous(&self, v: EditorView) -> Option<EditorView> {
        self.recent.iter().rev().copied().find(|t| *t != v)
    }
}
pub(super) fn drawings(s: &ProjectState) -> Vec<Id> {
    if s.drawings.is_empty() {
        return eda_engine::publishing::Book::read(s)
            .map(|b| b.documents.into_iter().map(|d| d.id).collect())
            .unwrap_or_default();
    }
    s.manifest
        .documents
        .iter()
        .filter(|d| d.kind == DocumentKind::Drawing)
        .map(|d| d.id)
        .collect()
}
impl EditorView {
    pub(super) fn kind(self) -> &'static str {
        match self {
            Other(..) => self.local().kind(),
            Document(Tab::Child(_) | Tab::Schematic) => "Schematic",
            Document(Tab::Symbols) => "Schematic Library",
            Document(Tab::Footprints) => "PCB Library",
            Document(Tab::Pcb) => "PCB",
            Document(Tab::Stackup) => "Stackup",
            Document(Tab::Bom) => "ActiveBOM",
            Document(Tab::OutputJob(_)) => "Output Job",
            Document(Tab::Drawing(_)) => "Draftsman Drawing",
            Free(_) => "Free Document",
            Constraint(_) => "Constraints",
        }
    }
    fn badge(self) -> &'static str {
        match self {
            Other(..) => self.local().badge(),
            Document(Tab::Child(_) | Tab::Schematic) => "SCH",
            Document(Tab::Symbols) => "SCHLIB",
            Document(Tab::Footprints) => "PCBLIB",
            Document(Tab::Pcb) => "PCB",
            Document(Tab::Stackup) => "STACK",
            Document(Tab::Bom) => "BOM",
            Document(Tab::OutputJob(_)) => "JOB",
            Document(Tab::Drawing(_)) => "DWF",
            Free(_) => "FREE",
            Constraint(_) => "CST",
        }
    }
}
impl DesktopApp {
    pub(super) fn active_view(&self) -> Option<EditorView> {
        if let Some(id) = self.free.active {
            return Some(Free(id));
        }
        if let Some(i) = self.flow.active {
            return Some(Constraint(i));
        }
        self.documents
            .tabs
            .contains(&self.tab)
            .then_some(Document(self.tab))
    }
    pub(super) fn sync_navigation(&mut self) {
        if let Some(s) = &self.state {
            let ids = self
                .documents
                .tabs
                .iter()
                .filter_map(|t| self.document_id(*t))
                .collect::<Vec<_>>();
            self.documents
                .nav
                .opened
                .retain(|id| s.manifest.documents.iter().any(|d| d.id == *id));
            self.documents.nav.opened.extend(ids);
        }
        let mut views: Vec<_> = self.documents.tabs.iter().copied().map(Document).collect();
        for i in 0..2 {
            if self.flow.open[i] && (i == 0 || !self.flow.dialog) {
                views.push(Constraint(i));
            }
        }
        views.extend(self.free.views());
        for app in self.group.parked.values() {
            views.extend(
                app.documents
                    .nav
                    .order
                    .iter()
                    .copied()
                    .map(|v| v.owned(app.session())),
            );
        }
        let active = if self.group.raise.is_some() {
            None
        } else {
            self.active_view()
        };
        self.documents.nav.sync(views, active);
    }
    pub(super) fn closed_view(&mut self, v: EditorView) {
        let nav = &self.documents.nav;
        let next = self
            .preferences
            .previous_close
            .then(|| nav.previous(v))
            .flatten()
            .or_else(|| {
                let index = nav.order.iter().position(|t| *t == v)?;
                nav.order
                    .get(index + 1)
                    .or_else(|| index.checked_sub(1).and_then(|i| nav.order.get(i)))
                    .copied()
            });
        let active = self.free.active.map(Free).unwrap_or_else(|| {
            self.flow
                .active
                .map(Constraint)
                .unwrap_or(Document(self.tab))
        }) == v;
        self.reconcile_sheet_pane();
        if let Document(tab) = v
            && tab == self.tab
        {
            self.reset_editor_interaction();
            if let Some(fallback) = match next {
                Some(Document(t)) if active => Some(t),
                _ => self.documents.tabs.first().copied(),
            } {
                // Restore the mounted document even when another draft stays above it.
                let draft = self.flow.active;
                let focus = self.documents.focus;
                if self.free.active.is_some()
                    || draft.is_some()
                    || matches!(next, Some(Constraint(_)))
                {
                    self.tab = fallback;
                    self.restore_sheet_camera(fallback);
                    self.project_active_sheet();
                    self.selection.ids = self
                        .documents
                        .selections
                        .remove(&fallback)
                        .unwrap_or_default();
                    self.documents.focus = focus.filter(|t| *t != tab);
                } else {
                    self.select_tab(fallback);
                }
            }
        }
        if let Constraint(i) = v
            && self.flow.active == Some(i)
        {
            self.flow.active = None;
        }
        if active && let Some(target) = next.or_else(|| self.active_view()) {
            self.activate(target);
        }
        self.sync_navigation();
    }
    pub(super) fn can_activate(&mut self) -> bool {
        !self.finish_directive_first()
            && !self.stack_ui.deciding()
            && self.finish_label_name()
            && self.flush_drawing()
    }
    pub(super) fn activate(&mut self, v: EditorView) -> bool {
        self.free.workspace.focused = false;
        self.group.focus = None;
        match v {
            Other(id, _) => return self.foreign_activate(id, v.local()),
            Free(id) => self.activate_free(id),
            Document(t) => self.select_tab(t),
            Constraint(i) => self.open_requirement(i),
        }
        self.active_view() == Some(v)
    }
    pub(super) fn view_label(&self, v: EditorView) -> String {
        match v {
            Other(..) => self.group_label(v),
            Free(id) => self.free.label(id),
            Document(t) => self.document_label(t),
            Constraint(i) => {
                let name = if i == 0 {
                    "Project [Constraints]"
                } else {
                    "PCB [Constraints]"
                };
                format!("{name}{}", if self.flow.dirty(i) { " *" } else { "" })
            }
        }
    }
    pub(super) fn remove_free(&mut self, id: Id) {
        self.closed_view(Free(id));
        self.free.remove(id);
        self.sync_navigation();
    }
    pub(super) fn close_view(&mut self, ctx: &egui::Context, v: EditorView) {
        match v {
            Other(id, _) => {
                if let Some(a) = self.group.parked.get_mut(&id) {
                    a.close_view(ctx, v.local());
                }
            }
            Free(id) => {
                if self.free.dirty_files().iter().any(|(k, _)| *k == id) {
                    self.group.review = Some(group::Review::loose(
                        &self.free,
                        vec![id],
                        false,
                        group::Scope::Documents(None),
                    ));
                } else {
                    self.remove_free(id);
                }
            }
            Document(t) => self.start_close(ctx, t),
            Constraint(i) => self.review_requirement(i, true),
        }
    }
    fn travel(&mut self, forward: bool) {
        let nav = &mut self.documents.nav;
        let old = nav.cursor;
        let index = if forward {
            old + 1
        } else {
            old.saturating_sub(1)
        };
        if let Some(&v) = nav.history.get(index) {
            nav.cursor = index;
            if !self.activate(v) {
                self.documents.nav.cursor = old;
            }
        }
    }
    pub(super) fn navigation_keys(&mut self, ui: &mut egui::Ui) -> bool {
        // A key and its modifier release may arrive within one frame.
        let Some(mods) = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key: Key::Tab | Key::O | Key::F4 | Key::ArrowLeft | Key::ArrowRight,
                    pressed: true,
                    modifiers,
                    ..
                } => Some(*modifiers),
                _ => None,
            })
        }) else {
            return false;
        };
        let key = |k| free::exact_key(ui, k, |m| m == mods);
        use egui::Key;
        if mods.ctrl && mods.alt && !mods.shift && key(Key::O) {
            self.launch_chooser();
            return true;
        }
        let active = self.active_view();
        if mods.ctrl && !mods.alt && !mods.shift && key(Key::F4) {
            if !ui.ctx().text_edit_focused()
                && (ui.ctx().viewport_id() != egui::ViewportId::ROOT
                    || self.free.windows.main_editor_input(ui))
                && let Some(v) = active
            {
                self.close_view(ui.ctx(), v)
            }
            return true;
        }
        if self.flow.active == Some(1) && self.flow.dialog {
            return false;
        }
        let editing = ui.ctx().text_edit_focused()
            || ui.input(|i| i.pointer.any_down())
            || self.dragging
            || (self.tool != Tool::Select && !self.flow.editing());
        if mods.ctrl && !mods.alt && key(Key::Tab) {
            if !editing && let Some(v) = active {
                let nav = &self.documents.nav;
                if let Some(next) = nav.cycle(v, mods.shift, self.preferences.last_tab) {
                    self.activate(next);
                }
            }
            return true;
        }
        if !editing
            && self.unit_editor.is_none()
            && self.symbol_library.is_none()
            && !self.free_symbols()
            && (self.free.active.is_some() || self.tab != Tab::Symbols)
            && (!self.free_footprint()
                && (self.free.active.is_some()
                    || self.tab != Tab::Footprints
                    || self.flow.editing()))
            && mods.alt
            && !mods.ctrl
            && !mods.shift
        {
            for (k, f) in [(Key::ArrowLeft, false), (Key::ArrowRight, true)] {
                if key(k) {
                    self.travel(f);
                    return true;
                }
            }
        }
        false
    }
    pub(super) fn window_documents(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Window", |ui| self.window_contents(ui));
    }
    pub(super) fn window_contents(&mut self, ui: &mut egui::Ui) {
        self.window_arrangement(ui);
        if ui.button("Close Documents").clicked() {
            self.group.close = Some(group::Scope::Documents(None));
            ui.close();
        }
        if ui.button("Close All").clicked() {
            self.group.close = Some(group::Scope::All);
            ui.close();
        }
        ui.separator();
        let views = self.documents.nav.order.clone();
        let mut list = |ui: &mut egui::Ui, start: usize, end: usize| {
            for (i, &v) in views.iter().enumerate().take(end).skip(start) {
                if ui
                    .selectable_label(
                        self.active_view() == Some(v),
                        format!("{}  {}", i + 1, self.short_group_label(v)),
                    )
                    .clicked()
                {
                    self.activate(v);
                    ui.close();
                }
            }
        };
        list(ui, 0, 9);
        if views.len() > 9 {
            ui.menu_button("More Windows…", |ui| {
                egui::ScrollArea::vertical()
                    .max_height(350.)
                    .show(ui, |ui| list(ui, 9, views.len()))
            });
        }
    }
    pub(super) fn activate_row(&mut self, v: EditorView) {
        if self.activate(v) {
            if matches!(v, Document(t) if t.is_design()) {
                self.documents.nav.panel.activated_design = true;
            }
            self.show_owner();
        }
    }
    pub(super) fn job_problem(&self, id: Id) -> Option<&str> {
        let state = self.state.as_ref()?;
        if let Some(error) = state.unavailable_jobs.get(&id) {
            return Some(error);
        }
        let path = &state.manifest.documents.iter().find(|d| d.id == id)?.path;
        self.documents
            .nav
            .insight
            .missing
            .contains(path)
            .then_some("Missing")
    }
    pub(super) fn member_row(
        &mut self,
        ui: &mut egui::Ui,
        v: EditorView,
        name: String,
    ) -> egui::Response {
        if let Document(Tab::OutputJob(id)) = v
            && let Some(error) = self.job_problem(id)
        {
            let name = self
                .state
                .as_ref()
                .and_then(|s| s.manifest.documents.iter().find(|d| d.id == id))
                .map_or(name, |d| d.path.clone());
            let row = ui.selectable_label(
                false,
                egui::RichText::new(format!("! {name} · {error}"))
                    .color(ui.visuals().error_fg_color),
            );
            if row.double_clicked() {
                self.missing.open = true;
            }
            row.context_menu(|ui| {
                if ui.button("Update File Path…").clicked() {
                    if let Some(p) = crate::desktop::file_dialog()
                        .set_directory(self.client.record.manifest_path.parent().unwrap())
                        .pick_file()
                    {
                        self.missing
                            .offer(eda_session::host::missing::Choice::update(
                                &self.client.record.manifest_path,
                                &name,
                                &p,
                            ));
                    }
                    ui.close();
                }
            });
            return row;
        }
        let open = self.documents.nav.order.contains(&v);
        let active = !self.group.inactive && self.active_view() == Some(v);
        // Activation changes the number of controls above this row. Its
        // popup must survive the move, including a switch from a free tab.
        let row_id = egui::Id::unique(("project member", self.session(), v));
        let path = match v {
            Document(t) => self.document_name(t),
            _ => self
                .client
                .record
                .manifest_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        };
        let row = project_row::Row {
            kind: v.kind(),
            name: name.strip_suffix(" *").unwrap_or(&name),
            selected: active,
            focused: self.group.selected
                && self.free.focus.is_none()
                && matches!(v, Document(t) if self.documents.focus == Some(t)),
            open,
            dirty: name.ends_with(" *"),
            vcs: self.preferences.files.vcs.then(|| self.git.badge(&path)),
            ..Default::default()
        }
        .show(ui, row_id);
        let rect = insight::icon(&row);
        if self.preferences.previews[1]
            && let Some(to) = self.insight(&row, rect, Some(v))
        {
            self.activate_row(to);
        }
        if self.preferences.files.paths
            && row.hovered()
            && !ui.input(|i| i.pointer.hover_pos().is_some_and(|pt| rect.contains(pt)))
        {
            let mut path = self.client.record.manifest_path.clone();
            if let Document(t) = v {
                path.set_file_name(self.document_name(t));
            }
            row.clone().on_hover_text(path.display().to_string());
        }
        if row.clicked() || row.secondary_clicked() || row.double_clicked() {
            self.group.selected = true;
            self.free.focus = None;
            self.documents.focus = if let Document(t) = v { Some(t) } else { None };
            self.documents.nav.constraint_focus = v == Constraint(0);
            if !ui.input(|i| i.modifiers.ctrl || i.modifiers.shift)
                && (row.secondary_clicked() && open
                    || row.double_clicked()
                    || row.clicked()
                        && (self.preferences.click_mode == 2
                            || self.preferences.click_mode == 1 && open))
            {
                self.activate_row(v);
            }
        }
        let id = match v {
            Document(t) => self
                .state
                .as_ref()
                .and_then(|s| self.documents.nav.insight.member(s, v))
                .map(|d| d.id)
                .or_else(|| self.document_id(t)),
            Constraint(_) => self.state.as_ref().map(|s| s.manifest.id),
            _ => None,
        };
        if let Some(id) = id {
            self.panel_row(ui, &row, id, Some(v));
        }
        let focused = match v {
            Other(..) | Free(_) => false,
            Document(t) => self.documents.focus == Some(t),
            Constraint(_) => self.documents.nav.constraint_focus && self.documents.focus.is_none(),
        };
        if focused && self.group.selected {
            ui.painter().rect_stroke(
                row.rect,
                2.,
                (1., ui.visuals().strong_text_color()),
                egui::StrokeKind::Inside,
            );
        }
        row
    }
    pub(super) fn member_actions(&mut self, ui: &mut egui::Ui, v: EditorView) -> bool {
        let open = self.documents.nav.order.contains(&v);
        let selection = &self.documents.nav.panel.selected;
        if selection.len() > 1 {
            let selected = self
                .members()
                .into_iter()
                .filter(|m| selection.contains(&m.id))
                .collect::<Vec<_>>();
            if ui.button("Open Selected").clicked() {
                let mut all = selected.clone();
                if let Some(s) = &self.state {
                    all.extend(
                        s.manifest
                            .attachments
                            .iter()
                            .filter(|(id, _)| selection.contains(*id))
                            .map(|(&id, name)| Member {
                                id,
                                name: name.clone(),
                                view: Free(id),
                            }),
                    );
                }
                self.batch(all);
                ui.close();
            }
            let targets = selected
                .iter()
                .map(|m| m.view)
                .filter(|v| self.documents.nav.order.contains(v))
                .collect::<Vec<_>>();
            for (label, save) in [("Save Selected", true), ("Close Selected", false)] {
                if ui
                    .add_enabled(!targets.is_empty(), egui::Button::new(label))
                    .clicked()
                {
                    self.review_selection(targets.clone(), save);
                    ui.close();
                }
            }
            ui.separator();
        }
        if ui.button("Open").clicked() {
            self.activate_row(v);
            ui.close();
        }
        if let Document(tab) = v
            && (tab.is_schematic() || matches!(tab, Tab::Pcb | Tab::Drawing(_)))
        {
            for label in ["Print…", "Print Preview"] {
                if ui.button(label).clicked() {
                    self.print_document(tab);
                    self.show_owner();
                    ui.close();
                }
            }
        }
        if open {
            if ui.button("Close").clicked() {
                self.close_view(ui.ctx(), v);
                ui.close();
            }
            if ui.button("Save").clicked() {
                match v {
                    Other(..) | Free(_) => {}
                    Document(t) => self.save_tab(t),
                    Constraint(i) => {
                        self.save_requirement(i);
                    }
                }
                ui.close();
            }
        }
        true
    }
    pub(super) fn members(&self) -> Vec<Member> {
        let Some(s) = &self.state else { return vec![] };
        let mut members = Vec::new();
        for d in &s.manifest.documents {
            let t = match d.kind {
                DocumentKind::Schematic if self.document_id(Tab::Schematic) == Some(d.id) => {
                    Tab::Schematic
                }
                DocumentKind::Schematic => Tab::Child(d.id),
                DocumentKind::Pcb => Tab::Pcb,
                DocumentKind::SymbolLibrary => Tab::Symbols,
                DocumentKind::FootprintLibrary => Tab::Footprints,
                DocumentKind::ActiveBom => Tab::Bom,
                _ => continue,
            };
            members.push(Member {
                view: Document(t),
                id: d.id,
                name: d.path.clone(),
            });
        }
        for id in drawings(s) {
            members.push(Member {
                view: Document(Tab::Drawing(id)),
                id,
                name: self.document_name(Tab::Drawing(id)),
            });
        }
        if s.manifest.managed().is_some() && s.manifest.constraints_saved() {
            members.push(Member {
                view: Constraint(0),
                id: s.manifest.id,
                name: "Constraints".into(),
            });
        }
        for d in &s.manifest.documents {
            if d.kind == DocumentKind::OutputJob {
                members.push(Member {
                    view: Document(Tab::OutputJob(d.id)),
                    id: d.id,
                    name: d.path.clone(),
                })
            }
        }
        if !s.manifest.display_order.is_empty() {
            members.sort_by_key(|m| {
                self.documents
                    .nav
                    .insight
                    .display
                    .get(&m.id)
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }
        members
    }
    pub(super) fn folder_menu(&mut self, row: &egui::Response, items: &[Member]) {
        membership::context(row, |ui| {
            if ui.button("Remove All…").clicked() {
                self.review_remove(
                    items
                        .iter()
                        .filter_map(|m| (!matches!(m.view, Constraint(_))).then_some(m.id))
                        .collect(),
                );
                ui.close();
            }
            for (text, save) in [("Save All", true), ("Close All", false)] {
                let targets: Vec<_> = items
                    .iter()
                    .map(|m| m.view)
                    .filter(|v| self.documents.nav.order.contains(v))
                    .collect();
                if ui
                    .add_enabled(!targets.is_empty(), egui::Button::new(text))
                    .clicked()
                {
                    self.review_selection(targets, save);
                    ui.close();
                }
            }
            if ui.button("Open All").clicked() {
                self.batch(items.to_vec());
                ui.close();
            }
            let sheets: Vec<_> = items
                .iter()
                .filter(|m| matches!(m.view,Document(t) if t.is_schematic()))
                .cloned()
                .collect();
            if !sheets.is_empty() && ui.button("Open All Schematic Documents").clicked() {
                self.batch(sheets);
                ui.close();
            }
        });
    }
    fn batch(&mut self, items: Vec<Member>) {
        if let Some(file) = items.iter().find(|m| matches!(m.view, Free(_))) {
            self.status = format!(
                "Nothing opened. Open attachments individually, including {}.",
                file.name
            );
            self.open_notice = Some(self.status.clone());
            return;
        }
        if items.is_empty() {
            return;
        }
        self.documents.nav.progress = Some(Progress {
            items,
            done: 0,
            chooser: false,
            original: self.active_view(),
            result: None,
        });
    }
    fn all_members(&self) -> Vec<Member> {
        let mut editors = self.editors().collect::<Vec<_>>();
        editors.sort_by_key(|a| self.group.order.iter().position(|id| *id == a.session()));
        editors
            .into_iter()
            .flat_map(|a| {
                a.members().into_iter().map(move |mut m| {
                    if self.session() != a.session() {
                        m.view = m.view.owned(a.session());
                    }
                    m
                })
            })
            .collect()
    }
    fn launch_chooser(&mut self) {
        let members = self.all_members();
        if !members.is_empty() {
            self.documents.nav.chooser = Some(Chooser {
                current: Some(self.group.focus.filter(|id| *id != self.session())),
                owners: self
                    .editors()
                    .map(|a| {
                        (
                            (a.session() != self.session()).then(|| a.session()),
                            self.owner_suffix(a),
                        )
                    })
                    .collect(),
                members,
                ..Default::default()
            });
        }
    }
    pub(super) fn project_documents_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .add_enabled(
                !self.all_members().is_empty(),
                egui::Button::new("Project Documents…").shortcut_text("Alt+Ctrl+O"),
            )
            .clicked()
        {
            self.launch_chooser();
            ui.close();
        }
    }
    pub(super) fn navigation_dialog(&mut self, ctx: &egui::Context) -> bool {
        if let Some(mut chooser) = self.documents.nav.chooser.take() {
            let mut cancel = ctx.input(|i| i.viewport().close_requested());
            if cancel {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            let mut chosen = vec![];
            let response = surface::dialog(ctx, "project documents").show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 60.).clamp(270., 660.));
                ui.horizontal(|ui| {
                    ui.heading("Open Project Documents");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        cancel |= ui.button("×").clicked()
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Look in");
                    let current = chooser.current;
                    if ui
                        .selectable_label(!chooser.all, "Current Project")
                        .clicked()
                    {
                        chooser.all = false;
                    }
                    if ui.selectable_label(chooser.all, "All Projects").clicked() {
                        chooser.all = true;
                    }
                    if !chooser.all
                        && let Some(path) = chooser.owners.get(&current.flatten())
                    {
                        ui.label(path);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("File name mask");
                    ui.text_edit_singleline(&mut chooser.mask);
                });
                ui.horizontal(|ui| {
                    ui.label("Files of kind");
                    egui::ComboBox::from_id_salt("document kind")
                        .selected_text(chooser.kind.unwrap_or("All Kinds"))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut chooser.kind, None, "All Kinds");
                            let mut seen = HashSet::new();
                            for m in &chooser.members {
                                let k = m.view.kind();
                                if seen.insert(k) {
                                    ui.selectable_value(&mut chooser.kind, Some(k), k);
                                }
                            }
                        });
                });
                let visible = chooser.filtered();
                let height = (ctx.content_rect().height() - 265.).clamp(75., 280.);
                let rows = (height / 25.).floor() as usize;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::both()
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                for column in visible.chunks(rows) {
                                    ui.vertical(|ui| {
                                        for &i in column {
                                            let m = &chooser.members[i];
                                            let r = ui
                                                .add(
                                                    egui::Button::selectable(
                                                        chooser.selected.contains(&i),
                                                        format!(
                                                            "             {}   {}",
                                                            m.name,
                                                            if chooser.all {
                                                                chooser.owner_name(m.view)
                                                            } else {
                                                                ""
                                                            }
                                                        ),
                                                    )
                                                    .wrap_mode(egui::TextWrapMode::Extend),
                                                )
                                                .on_hover_text(m.view.kind());
                                            let badge = egui::Rect::from_center_size(
                                                r.rect.left_center() + egui::vec2(19., 0.),
                                                egui::vec2(31., 15.),
                                            );
                                            let tint = if chooser.selected.contains(&i) {
                                                ui.visuals().strong_text_color()
                                            } else {
                                                ui.visuals().hyperlink_color
                                            };
                                            ui.painter().rect_stroke(
                                                badge,
                                                2.,
                                                (1., tint),
                                                egui::StrokeKind::Inside,
                                            );
                                            ui.painter().text(
                                                badge.center(),
                                                egui::Align2::CENTER_CENTER,
                                                m.view.badge(),
                                                egui::FontId::monospace(11.),
                                                tint,
                                            );
                                            if r.double_clicked() {
                                                chosen = vec![m.clone()];
                                            } else if r.clicked() {
                                                let mods = ui.input(|i| i.modifiers);
                                                chooser.click(
                                                    &visible,
                                                    i,
                                                    mods.command || mods.ctrl,
                                                    mods.shift,
                                                );
                                            }
                                        }
                                    });
                                }
                            });
                        });
                });
                ui.horizontal(|ui| {
                    if (ui
                        .add_enabled(!chooser.selected.is_empty(), egui::Button::new("OK"))
                        .clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        && chosen.is_empty()
                    {
                        chosen = chooser
                            .selected
                            .iter()
                            .map(|&i| chooser.members[i].clone())
                            .collect();
                    }
                    cancel |= ui.button("Cancel").clicked();
                    ui.label(format!("{} selected", chooser.selected.len()));
                });
            });
            if !cancel && !response.should_close() {
                if chosen.is_empty() {
                    self.documents.nav.chooser = Some(chooser);
                } else {
                    self.batch(chosen);
                    if let Some(p) = self.documents.nav.progress.as_mut() {
                        p.chooser = true;
                    }
                    ctx.request_repaint();
                }
            }
            return true;
        }
        if let Some(mut progress) = self.documents.nav.progress.take() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && progress.result.is_none() {
                if let Some(v) = progress.original
                    && self.documents.nav.order.contains(&v)
                {
                    self.activate(v);
                }
                self.status = format!("Opening canceled after {} documents", progress.done);
                return true;
            }
            let total = progress.items.len();
            if progress.result.is_none() {
                let members = self.all_members();
                let missing = progress
                    .items
                    .iter()
                    .position(|m| !members.iter().any(|n| n.id == m.id && n.view == m.view));
                let mut i = progress.done;
                let error = if let Some(index) = missing {
                    i = index;
                    Some("Document removed".to_string())
                } else if self.document_status() != self.revision
                    || self
                        .group
                        .parked
                        .values_mut()
                        .any(|a| a.document_status() != a.revision)
                {
                    Some("Project changed. Retry opening.".into())
                } else if !self.can_activate() || !self.activate(progress.items[i].view) {
                    Some(self.status.clone())
                } else {
                    None
                };
                if let Some(error) = error {
                    let names = |range: std::ops::Range<usize>| {
                        progress.items[range]
                            .iter()
                            .map(|m| m.name.clone())
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    self.status = format!(
                        "Failed to open {}. {error} Completed [{}]. Skipped [{}].",
                        progress.items[i].name,
                        names(0..progress.done),
                        progress
                            .items
                            .iter()
                            .enumerate()
                            .skip(progress.done)
                            .filter(|(j, _)| *j != i)
                            .map(|(_, m)| m.name.clone())
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    if let Some(v) = progress.original
                        && self.documents.nav.order.contains(&v)
                        && self.active_view() != Some(v)
                    {
                        self.activate(v);
                    }
                    progress.result = Some(Err(self.status.clone()));
                } else {
                    progress.done += 1;
                    if progress.done == total {
                        if progress.chooser && total == 1 {
                            return true;
                        }
                        self.status = format!("Opened {total} documents");
                        progress.result = Some(Ok(Instant::now()));
                    }
                }
            }
            let mut close = false;
            let response = surface::dialog(ctx, "opening documents").show(ctx, |ui| {
                ui.set_width(340.);
                ui.heading("Opening Project Documents");
                ui.add(
                    egui::ProgressBar::new(progress.done as f32 / total as f32).show_percentage(),
                );
                match &progress.result {
                    None => {
                        ui.label(&progress.items[progress.done].name);
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    }
                    Some(Err(msg)) => {
                        ui.label(msg);
                        close = ui.button("OK").clicked();
                    }
                    Some(Ok(start)) => {
                        ui.label(format!("Opened {total} documents"));
                        close = start.elapsed() >= Duration::from_millis(450);
                    }
                }
            });
            if (close || response.should_close()) && progress.result.is_none() {
                if let Some(v) = progress.original
                    && self.documents.nav.order.contains(&v)
                {
                    self.group.raise = None;
                    self.activate(v);
                }
                self.open_feedback(format!(
                    "Opening cancelled after {} documents",
                    progress.done
                ));
            }
            if !close && !response.should_close() {
                self.documents.nav.progress = Some(progress);
                ctx.request_repaint_after(Duration::from_millis(25));
            }
            return true;
        }
        false
    }
}
#[derive(Clone)]
pub(super) struct Member {
    pub view: EditorView,
    pub id: Id,
    pub name: String,
}
struct Progress {
    items: Vec<Member>,
    done: usize,
    chooser: bool,
    original: Option<EditorView>,
    result: Option<Result<Instant, String>>,
}
#[derive(Default)]
struct Chooser {
    current: Option<Option<Id>>,
    all: bool,
    owners: HashMap<Option<Id>, String>,
    members: Vec<Member>,
    mask: String,
    kind: Option<&'static str>,
    selected: Vec<usize>,
    anchor: Option<usize>,
}
impl Chooser {
    fn owner(v: EditorView) -> Option<Id> {
        if let Other(id, _) = v { Some(id) } else { None }
    }
    fn owner_name(&self, v: EditorView) -> &str {
        self.owners.get(&Self::owner(v)).map_or("", String::as_str)
    }

    fn filtered(&mut self) -> Vec<usize> {
        let visible = self
            .members
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                ((self.all || self.current.is_none_or(|c| c == Self::owner(m.view)))
                    && self.kind.is_none_or(|k| k == m.view.kind())
                    && matches_mask(&m.name, &self.mask))
                .then_some(i)
            })
            .collect::<Vec<_>>();
        self.selected.retain(|i| visible.contains(i));
        self.anchor = self.anchor.filter(|i| visible.contains(i));
        visible
    }
    fn click(&mut self, visible: &[usize], i: usize, ctrl: bool, shift: bool) {
        if !ctrl {
            self.selected.clear();
        }
        if shift && let Some(start) = self.anchor {
            for &n in visible {
                if (start.min(i)..=start.max(i)).contains(&n) && !self.selected.contains(&n) {
                    self.selected.push(n)
                }
            }
        } else {
            self.anchor = Some(i);
            if ctrl && self.selected.contains(&i) {
                self.selected.retain(|&n| n != i);
                return;
            }
        }
        self.selected.retain(|&n| n != i);
        self.selected.push(i);
    }
}
fn matches_mask(path: &str, mask: &str) -> bool {
    let mask = mask.trim().to_lowercase();
    if !mask.contains(['?', '*']) {
        return path.to_lowercase().contains(&mask);
    }
    let name = file_name(path).to_lowercase().chars().collect::<Vec<_>>();
    let mut row = vec![false; name.len() + 1];
    row[0] = true;
    for c in mask.chars() {
        if c == '*' {
            for i in 1..row.len() {
                row[i] |= row[i - 1];
            }
        } else {
            for i in (1..row.len()).rev() {
                row[i] = row[i - 1] && (c == '?' || name[i - 1] == c)
            }
            row[0] = false;
        }
    }
    row[name.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use eda_format::project_io::{load_project, save_all};
    use eda_session::owner::SessionMode;

    fn fixture() -> (tempfile::TempDir, DesktopApp) {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("test.edaproj");
        let mut state = load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
        )
        .unwrap();
        state.manifest.set_workflow(true);
        save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(
            Client::attach_as(&path, eda_engine::undo::Origin::Desktop).unwrap(),
            Some(host),
        );
        app.preferences = Default::default();
        (root, app)
    }
    #[test]
    fn project_tree_draws_power_io_child_once_and_preserves_parent_on_search() {
        let (_dir, mut app) = fixture();
        let before = app.revision;
        let ctx = egui::Context::default();
        surface::install(&ctx);
        for (nested, query) in [(true, ""), (true, "io.eda"), (false, ""), (true, "absent")] {
            app.preferences.files.hierarchy = nested;
            app.documents.nav.search = query.into();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(440., 600.))),
                    ..Default::default()
                },
                |ui| app.projects(ui),
            );
            output.textures_delta.clear();
            let texts = output
                .shapes
                .iter()
                .filter_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        Some((t.galley.text(), t.pos.x))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            if query == "absent" {
                assert!(texts.iter().any(|t| t.0 == "No matching documents"));
                continue;
            }
            let x = |name: &str| {
                let xs = texts.iter().filter(|t| t.0 == name).collect::<Vec<_>>();
                assert_eq!(xs.len(), 1, "{texts:?}");
                xs[0].1
            };
            assert_eq!(
                x("IO.edasch") - x("power_io.edasch"),
                if nested { 14. } else { 0. }
            );
        }
        assert_eq!(app.revision, before);
    }
    #[test]
    fn closing_messages_discards_transient_marker_even_when_reopened() {
        let (_dir, mut app) = fixture();
        app.reveal(PanelTab::Messages);
        app.diagnostics.marker = Some((app.tab, Point::new(1, 2), app.revision.unwrap()));
        let ctx = egui::Context::default();
        app.free.docks.layout.set_open(PanelTab::Messages, false);
        for open in [false, true] {
            if open {
                app.reveal(PanelTab::Messages)
            }
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.))),
                    ..Default::default()
                },
                |ui| app.panel_frame(ui),
            )
            .textures_delta
            .clear();
            assert!(app.diagnostics.marker.is_none())
        }
    }
    #[test]
    fn panel_membership_is_revision_checked_and_independent_of_sheet_order() -> anyhow::Result<()> {
        use eda_engine::commands::attachments::{Addition, Change};
        let (root, mut app) = fixture();
        let p = root.path().join("test.edaproj");
        let old = load_project(&p)?;
        let rev = app.revision.unwrap();
        let sheet = old.schematic.id;
        let child = old
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == DocumentKind::Schematic && d.id != sheet)
            .unwrap()
            .id;
        let request = Operation::SaveMembership {
            expected_revision: rev,
            change: Change::Move {
                from: child,
                to: sheet,
                after: false,
            },
        };
        let response = app.client.request(request.clone())?;
        assert_eq!(response.error_message, None);
        assert_eq!(response.project_revision, rev.next());
        assert_eq!(
            app.client.request(request)?.error_code.as_deref(),
            Some("StaleRevision")
        );
        app.refresh();
        assert_eq!(
            app.members()
                .iter()
                .find(|m| m.id == sheet || m.id == child)
                .unwrap()
                .id,
            child
        );
        let new = load_project(&p)?;
        assert_eq!(old.schematic, new.schematic);
        assert_eq!(old.manifest.documents, new.manifest.documents);
        assert_eq!(old.pcb, new.pcb);
        assert_eq!(old.output_job, new.output_job);
        let path = root.path().join("Checklist.txt");
        std::fs::write(&path, "ok")?;
        let request = Operation::SaveMembership {
            expected_revision: rev.next(),
            change: Change::Add(vec![Addition::review(&p, path.clone())?]),
        };
        let lease = eda_session::lease::Lease::acquire(&path, true)?;
        assert!(app.client.request(request.clone())?.error_code.is_some());
        drop(lease);
        assert_eq!(app.client.request(request)?.error_message, None);
        app.refresh();
        let s = load_project(&p)?;
        assert_eq!(s.manifest.attachments.len(), 1);
        assert!(app.documents.dirty.is_empty());
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ui| app.member_tree(ui))
            .textures_delta
            .clear();
        let command = Operation::SaveMembership {
            expected_revision: rev.next().next(),
            change: Change::Move {
                from: sheet,
                to: child,
                after: false,
            },
        };
        let mut changed = std::fs::read_to_string(&p)?;
        changed.push_str("# changed\n");
        std::fs::write(&p, &changed)?;
        assert_eq!(
            app.client.request(command)?.error_code.as_deref(),
            Some("ExternalChange")
        );
        assert_eq!(std::fs::read_to_string(&p)?, changed);
        Ok(())
    }
    #[test]
    fn project_and_snapshot_tabs_keep_owners_on_open_close_and_handoff() {
        let (root, mut app) = fixture();
        app.reserve_members().unwrap();
        let source = root.path().join("IO.edasch");
        let loose = root.path().join("copy.edasch");
        let link = root.path().join("alias.edasch");
        std::fs::copy(&source, &loose).unwrap();
        std::fs::hard_link(&source, &link).unwrap();
        let revision = app.revision;
        let mut files = free::Files::default();
        let errors = free::Batch::start(vec![loose.clone(), link]).finish(
            Some(&mut app),
            &mut files,
            &mut Navigation::default(),
        );
        assert!(errors.is_empty(), "{errors}");
        assert!(matches!(app.active_view(), Some(Document(Tab::Child(_)))));
        let id = app.free.existing(&loose).unwrap();
        assert_eq!(app.free.views().count(), 1);
        assert!(app.activate(Free(id)));
        let ctx = egui::Context::default();
        app.close_project_documents(&ctx);
        app.dispatch_group(&ctx);
        assert_eq!(app.documents.nav.order, vec![Free(id)]);
        assert_eq!(app.active_view(), Some(Free(id)));
        assert_eq!(app.revision, revision);
        app.close_view(&ctx, Free(id));
        assert!(app.active_view().is_none());
        let errors = free::Batch::start(vec![source, loose.clone()]).finish(
            None,
            &mut files,
            &mut Navigation::default(),
        );
        assert!(errors.is_empty(), "{errors}");
        app.adopt(files);
        assert!(matches!(app.active_view(), Some(Document(Tab::Child(_)))));
        assert!(app.free.existing(&loose).is_some());
        assert_eq!(app.free.views().count(), 1);
    }
    fn press(app: &mut DesktopApp, key: egui::Key, modifiers: egui::Modifiers) {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                },
            ],
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            app.navigation_keys(ui);
        })
        .textures_delta
        .clear();
    }
    #[test]
    fn library_tabs_are_session_owned_and_follow_last_open_sheet() {
        let (_root, mut app) = fixture();
        let before = app.revision;
        let child = app
            .members()
            .iter()
            .find_map(|m| match m.view {
                Document(t @ Tab::Child(_)) => Some(t),
                _ => None,
            })
            .unwrap();
        app.select_tab(child);
        for t in [Tab::Symbols, Tab::Footprints, Tab::Symbols] {
            app.select_tab(t);
            assert_eq!(app.active_view(), Some(Document(t)));
            assert_eq!(app.documents.tabs.iter().filter(|x| **x == t).count(), 1);
            assert_eq!(
                app.documents.nav.placement_sheet(|_| false),
                Some(Document(child))
            );
        }
        let ctx = egui::Context::default();
        app.close_view(&ctx, Document(child));
        assert_eq!(
            app.documents.nav.placement_sheet(|_| false),
            Some(Document(Tab::Schematic))
        );
        app.close_view(&ctx, Document(Tab::Schematic));
        assert_eq!(app.documents.nav.placement_sheet(|_| false), None);
        assert_eq!(app.document_status(), before);
        assert!(app.documents.dirty.is_empty());
    }
    #[test]
    fn report_manager_actions_and_columns_stay_in_view() {
        let (_root, mut app) = fixture();
        let job = app.state.as_ref().unwrap().output_job.id;
        app.activate(Document(Tab::OutputJob(job)));
        app.open_report(eda_model::outputs::Generator::Bom, false);
        for size in [egui::vec2(900., 600.), egui::vec2(1280., 800.)] {
            let ctx = egui::Context::default();
            surface::install(&ctx);
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let mut visible = vec![];
            for _ in 0..4 {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| app.report_dialog(ui.ctx()),
                );
                out.textures_delta.clear();
                visible.clear();
                for shape in &out.shapes {
                    if let egui::Shape::Text(t) = &shape.shape
                        && screen.contains(t.pos)
                        && shape.clip_rect.contains(t.pos)
                    {
                        visible.push(t.galley.text().to_string());
                    }
                }
            }
            for name in [
                "Preview PDF",
                "General",
                "Columns",
                "OK",
                "Cancel",
                "Export…",
                "Quantity",
            ] {
                assert!(
                    visible.iter().any(|s| s == name),
                    "{size:?} missing {name} in {visible:?}"
                );
            }
        }
    }
    #[test]
    fn history_branches_and_cycles_without_mutating_design() {
        let (_root, mut app) = fixture();
        let initial = app.revision;
        let a = Document(Tab::Schematic);
        let b = Document(Tab::Pcb);
        let c = Document(Tab::OutputJob(app.state.as_ref().unwrap().output_job.id));
        let child = app
            .members()
            .iter()
            .find(|m| matches!(m.view, Document(Tab::Child(_))))
            .unwrap()
            .view;
        let camera = Camera {
            vertical: 15.,
            center: egui::vec2(1., 3.),
            scale: 0.04,
        };
        app.schematic_camera = Some(camera);
        app.activate(c);
        app.activate(b);
        app.travel(false);
        assert_eq!(app.active_view(), Some(c));
        app.travel(false);
        assert_eq!(app.active_view(), Some(a));
        app.travel(true);
        assert_eq!(app.active_view(), Some(c));
        app.activate(child);
        app.travel(true);
        assert_eq!(app.active_view(), Some(child));
        assert!(app.schematic_camera.is_none());
        use egui::{Key, Modifiers};
        press(&mut app, Key::Tab, Modifiers::CTRL);
        assert_eq!(app.active_view(), Some(a));
        assert!(app.schematic_camera == Some(camera));
        app.preferences.last_tab = true;
        press(&mut app, Key::Tab, Modifiers::CTRL);
        assert_eq!(app.active_view(), Some(child));
        press(&mut app, Key::Tab, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(app.active_view(), Some(b));
        press(&mut app, Key::F4, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(app.active_view(), Some(b));
        press(&mut app, Key::F4, Modifiers::CTRL);
        assert_eq!(app.active_view(), Some(child));
        assert!(!app.documents.nav.history.contains(&b));
        app.activate(b);
        assert_eq!(app.documents.nav.order, vec![a, c, child, b]);
        app.preferences.previous_close = false;
        app.activate(c);
        app.close_view(&egui::Context::default(), c);
        assert_eq!(app.active_view(), Some(child));
        assert_eq!(app.document_status(), initial);
        assert!(app.documents.dirty.is_empty());
    }
    #[test]
    fn constraints_share_order_without_duplicate_or_phantom_members() {
        let (_root, mut app) = fixture();
        let before = app.revision;
        app.select_tab(Tab::Pcb);
        app.open_requirement(0);
        app.open_requirement(1);
        app.open_requirement(0);
        assert_eq!(
            app.documents.nav.order,
            vec![
                Document(Tab::Schematic),
                Document(Tab::Pcb),
                Constraint(0),
                Constraint(1)
            ]
        );
        assert!(
            !app.members()
                .iter()
                .any(|m| matches!(m.view, Constraint(_)))
        );
        press(&mut app, egui::Key::F4, egui::Modifiers::CTRL);
        assert_eq!(app.active_view(), Some(Constraint(1)));
        press(&mut app, egui::Key::F4, egui::Modifiers::CTRL);
        assert_eq!(app.active_view(), Some(Document(Tab::Pcb)));
        assert_eq!(app.document_status(), before);
    }
    #[test]
    fn chooser_selection_tracks_visible_order_and_last_selected() {
        let (_root, mut app) = fixture();
        press(
            &mut app,
            egui::Key::O,
            egui::Modifiers::CTRL | egui::Modifiers::ALT,
        );
        let mut c = app.documents.nav.chooser.take().unwrap();
        let all = c.filtered();
        assert_eq!(all.len(), 6);
        let last = *all.last().unwrap();
        c.click(&all, last, false, false);
        c.click(&all, 1, true, false);
        c.click(&all, 0, true, false);
        c.click(&all, 0, true, false);
        assert_eq!(c.selected, vec![last, 1]);
        c.click(&all, last, false, true);
        assert_eq!(c.selected, all);
        c.kind = Some("Schematic");
        c.mask = "i?.EDAsch".into();
        assert_eq!(c.filtered().len(), 1);
        assert_eq!(c.members[c.selected[0]].name, "IO.edasch");
        c.mask = "*edapcb".into();
        assert!(c.filtered().is_empty());
        c.mask = "POWER".into();
        assert_eq!(c.filtered().len(), 1);
        assert!(c.selected.is_empty());
        c.kind = None;
        c.mask = "*.EDA*LIB".into();
        let libraries = c.filtered();
        assert_eq!(libraries.len(), 2);
        c.click(&libraries, libraries[0], false, false);
        c.click(&libraries, libraries[1], false, true);
        assert_eq!(c.selected, libraries);
        c.kind = Some("Schematic Library");
        let symbols = c.filtered();
        assert_eq!(symbols.len(), 1);
        assert_eq!(c.selected, symbols);
        assert_eq!(c.members[symbols[0]].view, Document(Tab::Symbols));
        c.kind = Some("PCB Library");
        let footprints = c.filtered();
        assert_eq!(footprints.len(), 1);
        assert!(c.selected.is_empty());
        assert_eq!(c.members[footprints[0]].view, Document(Tab::Footprints));
        assert!(matches_mask("Inputs/Meter.edasch", "M?*SCH"));
        assert!(!matches_mask("Inputs/Meter.edasch", "Inputs*"));
    }
    #[test]
    fn insight_mixed_open_refuses_external_attachment_before_any_activation() {
        let (_root, mut app) = fixture();
        let before = app.documents.nav.travel();
        let mut members = app.members();
        members.push(Member {
            id: Id::new_v4(),
            name: "Notes.txt".into(),
            view: Free(Id::new_v4()),
        });
        app.batch(members);
        assert_eq!(before, app.documents.nav.travel());
        assert!(!app.documents.nav.has_progress());
        assert!(app.status.contains("Notes.txt"));
    }
    #[test]
    fn stale_batch_preflight_does_not_open_earlier_members() {
        let (_root, mut app) = fixture();
        let mut members = app.members();
        members.last_mut().unwrap().id = Id::new_v4();
        let before = app.documents.tabs.clone();
        app.batch(members);
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |_| {
            app.navigation_dialog(&ctx);
        })
        .textures_delta
        .clear();
        assert_eq!(app.documents.tabs, before);
        assert!(app.status.contains("Document removed") && app.status.contains("Skipped"));
    }

    #[test]
    fn pcb_focused_split_restores_peer_camera_after_close_or_external_removal() {
        for (external, keyboard) in [(false, false), (true, false), (false, true)] {
            let (root, mut app) = fixture();
            let other = Client::attach_as(
                &root.path().join("test.edaproj"),
                eda_engine::undo::Origin::Cli,
            )
            .unwrap();
            if external {
                let parent = app.state.as_ref().unwrap().schematic.sheets[0].id;
                let response = other
                    .execute(
                        app.revision.unwrap(),
                        Command::AddChildSheet {
                            parent,
                            name: "Transient".into(),
                            position: coordinate(Point::new(100000, 100000)),
                        },
                    )
                    .unwrap();
                assert_eq!(response.error_message, None);
                app.refresh();
            }
            let child = app
                .members()
                .into_iter()
                .find(|m| {
                    m.name
                        == if external {
                            "Transient.cfsch"
                        } else {
                            "IO.edasch"
                        }
                })
                .unwrap()
                .view;
            let camera = Camera {
                vertical: 20.,
                center: egui::vec2(17., -3.),
                scale: 2.,
            };
            let previous = Camera {
                scale: 1.,
                ..camera
            };
            app.schematic_camera = Some(camera);
            app.zoom_history[0].remember(previous, false);
            assert!(app.activate(child));
            app.schematic_camera = Some(Camera {
                scale: 7.,
                ..camera
            });
            app.panes.live = app.documents.tabs.clone();
            app.panes.live.push(Tab::Pcb);
            app.select_tab(Tab::Pcb);
            assert!(app.split_visible());
            if external {
                let transaction_id = app.history_actions[0].as_ref().unwrap().transaction_id;
                let response = other
                    .execute(app.revision.unwrap(), Command::Undo { transaction_id })
                    .unwrap();
                assert_eq!(response.error_message, None);
                app.refresh();
            } else if keyboard {
                assert!(app.activate(child));
                press(&mut app, egui::Key::F4, egui::Modifiers::CTRL);
            } else {
                app.close_view(&egui::Context::default(), child);
            }
            assert!(app.split_visible());
            assert_eq!(app.active_view(), Some(Document(Tab::Pcb)));
            assert_eq!(app.sheet_pane_tab(), Tab::Schematic);
            assert!(app.schematic_camera == Some(camera));
            assert!(!app.documents.nav.cameras.contains_key(&Tab::Schematic));
            assert!(app.zoom_history[0].pop() == Some(previous));
            app.select_tab(Tab::Schematic);
            assert!(app.schematic_camera == Some(camera));
        }
    }
}

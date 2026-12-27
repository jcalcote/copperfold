use super::*;
use egui::{Key, Modifiers, RichText};
use std::collections::HashSet;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Scope {
    #[default]
    Nonmasked,
    All,
    Selected,
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct Cell(pub Id, pub Col);
pub(super) const ROW: &str = "#";
#[derive(Default)]
pub(super) struct Grid {
    owner: Option<(Id, Tab)>,
    cache: Option<(ProjectRevision, Arc<Vec<Row>>)>,
    pub scope: Scope,
    pub matches_only: bool,
    pub documents: usize,
    pub types: Option<BTreeSet<Col>>,
    pub query: String,
    pub trim: Option<HashSet<Id>>,
    pub layout: Layout,
    pub sort: Option<(Col, bool)>,
    pub edit: bool,
    pub focus: Option<Cell>,
    anchor: Option<Cell>,
    pub cells: Option<HashSet<Cell>>,
    last: HashSet<Id>,
    drag: Option<Col>,
    dragging: bool,
    pub message: String,
    pub inline: Option<Inline>,
    pub dialog: Option<Dialog>,
    pub waiting: Option<(Instant, bool, Guard)>,
    pub next: Option<Cell>,
    rect: Option<Rect>,
    viewport: Option<egui::ViewportId>,
    active: bool,
    pub block_click: bool,
    action: Option<Action>,
    pub scroll: bool,
    offset: Vec2,
    height: f32,
    pub property: Option<Property>,
}
pub(super) enum Dialog {
    Columns(Setup),
    Types(Option<BTreeSet<Col>>),
    Smart(Smart),
    Paste(paste::Paste),
}
enum Action {
    Mode,
    Edit,
    Smart,
    Copy(bool),
    Paste(bool),
    Received(String, bool),
    Rows,
    Columns,
    All,
    Zoom,
    Properties,
    Filter,
    Clear,
    Trim,
    Choose,
    Move(Key, Modifiers),
    History(bool),
}
pub(super) struct ViewRows<'a> {
    pub rows: Vec<&'a Row>,
    pub blocked: HashSet<Id>,
    pub selected: HashSet<Id>,
    pub attrs: Attributes,
    pub cols: Vec<Col>,
    pub total: usize,
}
impl<'a> ViewRows<'a> {
    pub fn selection(&self) -> Vec<&'a Row> {
        self.rows
            .iter()
            .copied()
            .filter(|r| self.selected.contains(&r.id))
            .collect()
    }
    fn locate(&self, c: Cell) -> Option<(usize, usize)> {
        let y = self.rows.iter().position(|r| r.id == c.0)?;
        Some((
            y,
            if c.1 == ROW {
                0
            } else {
                self.cols.iter().position(|&k| k == c.1)? + 1
            },
        ))
    }
    fn at(&self, y: usize, x: usize) -> Cell {
        Cell(self.rows[y].id, if x == 0 { ROW } else { self.cols[x - 1] })
    }
}
fn column_width(k: Col) -> f32 {
    match k {
        ROW => 40.,
        "Type" => 88.,
        "Object" => 104.,
        "Document" => 196.,
        "ID" => 288.,
        "X (mm)" | "Y (mm)" => 86.,
        _ => 116.,
    }
}
fn pick(app: &mut DesktopApp, rows: &[&Row], ids: &HashSet<Id>, multi: bool) {
    let mut groups: HashMap<Tab, Vec<Id>> = HashMap::new();
    for r in rows.iter().filter(|r| ids.contains(&r.id)) {
        groups.entry(r.tab).or_default().push(r.id);
    }
    app.documents.cross.requested = true;
    let prior = app.selection.in_pick_order();
    let mut next = groups.remove(&app.tab).unwrap_or_default();
    next.sort_by_key(|id| prior.iter().position(|i| i == id).unwrap_or(usize::MAX));
    app.selection.regroup(next);
    if multi {
        for &tab in &app.documents.tabs {
            if tab != app.tab && tab.is_schematic() {
                app.documents
                    .selections
                    .insert(tab, groups.remove(&tab).unwrap_or_default());
            }
        }
    }
}
impl Grid {
    pub fn cancel(&mut self) {
        if self.inline.take().is_some()
            | self.dialog.take().is_some()
            | self.waiting.take().is_some()
        {
            self.message = "Edit canceled. Check document and selection.".into();
        }
        self.active = false;
        self.block_click = false;
        self.action = None;
        self.property = None;
        self.next = None;
    }
    pub fn ensure(&mut self, app: &DesktopApp) {
        let owner = (app.session(), app.tab);
        if self.owner != Some(owner) {
            let mut fresh = Self {
                owner: Some(owner),
                layout: Layout::load(app.tab == Tab::Pcb),
                ..Self::default()
            };
            if self.owner.is_some_and(|(session, tab)| {
                session == owner.0 && tab.is_schematic() && app.tab.is_schematic()
            }) {
                fresh.documents = self.documents;
                fresh.edit = self.edit;
            }
            if self.inline.is_some() || self.dialog.is_some() {
                fresh.message = "Document changed. Edit canceled.".into();
            }
            *self = fresh;
        }
    }
    pub fn source(&mut self, app: &DesktopApp) -> Arc<Vec<Row>> {
        let rev = app.revision.unwrap();
        if let Some((r, rows)) = &self.cache
            && *r == rev
        {
            return rows.clone();
        }
        let s = app.state.as_ref().unwrap();
        let mut rows = app.object_list.rows.clone();
        if app.tab.is_schematic()
            && let Some(full) = &app.documents.full_schematic
        {
            let mut seen = HashSet::from([app.tab]);
            for page in &full.sheets {
                let tab = page.file.map_or(Tab::Schematic, |p| Tab::Child(p.0));
                if seen.insert(tab)
                    && let Some(sheet) = full.document(full.file_id(page))
                {
                    for mut row in sheet_objects(s, &sheet) {
                        row.tab = tab;
                        rows.push(row);
                    }
                }
            }
        }
        let rows = Arc::new(rows);
        self.cache = Some((rev, rows.clone()));
        rows
    }
    pub fn selected(&self, app: &DesktopApp) -> HashSet<Id> {
        let mut selected: HashSet<_> = app.selection.ids.iter().copied().collect();
        if self.documents > 0 {
            for (&tab, ids) in &app.documents.selections {
                if tab.is_schematic() && tab != app.tab && app.documents.tabs.contains(&tab) {
                    selected.extend(ids);
                }
            }
        }
        selected
    }
    pub fn view<'a>(&self, app: &DesktopApp, source: &'a [Row]) -> ViewRows<'a> {
        let selection = self.selected(app);
        let mut blocked = HashSet::new();
        let mut selected = HashSet::new();
        let query = self.query.to_lowercase();
        let visible = app.pick_mask();
        let mut total = 0;
        let mut rows: Vec<_> = source
            .iter()
            .filter(|r| {
                let open = app.documents.tabs.contains(&r.tab);
                if r.tab != app.tab && (self.documents == 0 || self.documents == 1 && !open) {
                    return false;
                }
                total += 1;
                if app.object_list.excluded.contains(&r.id)
                    || !r.pickable(r.tab, app.pcb_ui.filter, app.sch_filter, visible)
                    || self
                        .types
                        .as_ref()
                        .is_some_and(|types| !types.contains(r.kind))
                    || self.trim.as_ref().is_some_and(|ids| !ids.contains(&r.id))
                    || !query
                        .split_whitespace()
                        .all(|w| r.search.contains(w) || r.file.to_lowercase().contains(w))
                {
                    return false;
                }
                if self.matches_only
                    && app
                        .documents
                        .filters
                        .get(&r.tab)
                        .is_some_and(|f| f.ids.binary_search(&r.id).is_err())
                {
                    return false;
                }
                let masked = app
                    .documents
                    .filters
                    .get(&r.tab)
                    .is_some_and(|f| !f.allows(r.id))
                    || !app.documents.cross.allows(r.tab, r.id);
                if masked && self.scope != Scope::All {
                    return false;
                }
                if masked || !open || app.tab.is_schematic() && app.sch_filter.text.active() {
                    blocked.insert(r.id);
                } else if selection.contains(&r.id) {
                    selected.insert(r.id);
                }
                self.scope != Scope::Selected || selected.contains(&r.id)
            })
            .collect();
        if let Some((key, desc)) = self.sort {
            rows.sort_by_cached_key(|r| {
                let s = r.text(key);
                let n = s.parse::<f64>().ok().map(|v| {
                    if v < 0. {
                        !v.to_bits()
                    } else {
                        v.to_bits() | 1 << 63
                    }
                });
                (n, s)
            });
            if desc {
                rows.reverse();
                for ties in rows.chunk_by_mut(|a, b| a.text(key) == b.text(key)) {
                    ties.reverse();
                }
            }
        }
        let attrs = Attributes::new(&rows, self.documents > 0);
        let cols = self.layout.visible(&attrs);
        ViewRows {
            rows,
            blocked,
            selected,
            attrs,
            cols,
            total,
        }
    }
    fn select(&mut self, app: &mut DesktopApp, v: &ViewRows<'_>, cell: Cell, m: Modifiers) {
        if v.blocked.contains(&cell.0) {
            self.message =
                "Masked, closed or excluded row. Clear the mask or open the document.".into();
            return;
        }
        let Some((y, x)) = v.locate(cell) else { return };
        let (a, b) = if m.shift {
            self.anchor.and_then(|c| v.locate(c)).unwrap_or((y, x))
        } else {
            self.anchor = Some(cell);
            (y, x)
        };
        let mut ids = HashSet::new();
        if x == 0 {
            self.cells = None;
            if m.command {
                ids.clone_from(&v.selected);
            }
            for r in &v.rows[a.min(y)..=a.max(y)] {
                if !v.blocked.contains(&r.id) && !(m.command && !m.shift && ids.remove(&r.id)) {
                    ids.insert(r.id);
                }
            }
        } else {
            let cells = self.cells.get_or_insert_default();
            if !m.command {
                cells.clear();
            }
            let b = if b == 0 { x } else { b };
            for row in &v.rows[a.min(y)..=a.max(y)] {
                if v.blocked.contains(&row.id) {
                    continue;
                }
                for &key in &v.cols[b.min(x) - 1..b.max(x)] {
                    let target = Cell(row.id, key);
                    if !(m.command && !m.shift && cells.remove(&target)) {
                        cells.insert(target);
                    }
                }
            }
            ids.extend(cells.iter().map(|c| c.0));
        }
        let retained = |c: &Cell| {
            ids.contains(&c.0) && self.cells.as_ref().is_none_or(|cells| cells.contains(c))
        };
        self.focus = Some(cell)
            .filter(retained)
            .or_else(|| self.focus.filter(retained))
            .or_else(|| {
                v.rows.iter().find_map(|r| {
                    std::iter::once(ROW)
                        .chain(v.cols.iter().copied())
                        .map(|k| Cell(r.id, k))
                        .find(retained)
                })
            });
        if self.focus != Some(cell) {
            self.anchor = self.focus;
        }
        app.documents.cross.deliberate = v.rows[a.min(y)..=a.max(y)]
            .iter()
            .any(|r| r.kind == "Component" && ids.contains(&r.id) && !v.blocked.contains(&r.id));
        self.last.clone_from(&ids);
        pick(app, &v.rows, &ids, self.documents > 0);
        let r = v.rows[self.focus.and_then(|c| v.locate(c)).map_or(y, |p| p.0)];
        if r.tab == app.tab {
            app.focused = Some((r.tab, r.at));
            app.jump_marker = app.focused;
        }
        self.message.clear();
        self.active = true;
    }
    fn move_focus(&mut self, app: &mut DesktopApp, v: &ViewRows<'_>, key: Key, m: Modifiers) {
        if v.rows.is_empty() {
            return;
        }
        let (mut y, mut x) = self.focus.and_then(|c| v.locate(c)).unwrap_or((0, 0));
        let last = v.rows.len() - 1;
        let page = (self.height / 22.).floor().max(1.) as usize;
        let first = (self.offset.y / 22.).ceil() as usize;
        match key {
            Key::ArrowUp => y = y.saturating_sub(1),
            Key::ArrowDown => y = (y + 1).min(last),
            Key::ArrowRight => x = (x + 1).min(v.cols.len()),
            Key::ArrowLeft => x = x.saturating_sub(1),
            Key::Tab if m.shift => x = x.saturating_sub(1).max(1),
            Key::Tab => x = (x + 1).min(v.cols.len()),
            Key::PageDown => {
                y = if y >= first + page - 1 {
                    y + page
                } else {
                    first + page - 1
                }
                .min(last)
            }
            Key::PageUp => {
                y = if y <= first {
                    y.saturating_sub(page)
                } else {
                    first
                }
                .min(last)
            }
            Key::Home => y = 0,
            Key::End => y = last,
            _ => return,
        }
        self.select(
            app,
            v,
            v.at(y, x),
            if key == Key::Tab { Modifiers::NONE } else { m },
        );
        self.scroll = true;
    }
    pub fn save(&mut self, app: &DesktopApp) {
        if let Err(e) = self.layout.save(app.tab == Tab::Pcb) {
            self.message = format!("Cannot save List settings · {e}");
        }
    }
    fn menu(&mut self, ui: &mut egui::Ui, app: &DesktopApp, v: &ViewRows<'_>) {
        let any = !v.selected.is_empty();
        for (label, action, enabled) in [
            (
                if self.edit { "View mode" } else { "Edit mode" },
                Action::Mode,
                true,
            ),
            ("Edit     F2", Action::Edit, self.edit && any),
            ("Smart Edit…", Action::Smart, self.edit && any),
            ("Properties", Action::Properties, any),
            ("Copy", Action::Copy(false), any),
            ("Copy With Header", Action::Copy(true), any),
            ("Paste", Action::Paste(false), self.edit && any),
            ("Smart Grid Paste…", Action::Paste(true), self.edit && any),
            ("Select All", Action::All, true),
            ("Select Row(s)", Action::Rows, any),
            (
                "Select Column(s)",
                Action::Columns,
                self.cells.is_some() && any,
            ),
            ("Zoom Selected", Action::Zoom, any),
            ("Remove Non-Selected", Action::Trim, any),
            ("Apply Filter", Action::Filter, any && app.tab == Tab::Pcb),
            ("Clear Filter", Action::Clear, true),
            ("Choose Columns…", Action::Choose, true),
        ] {
            if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                self.action = Some(action);
                ui.close();
            }
        }
    }
    fn dispatch(
        &mut self,
        ui: &mut egui::Ui,
        app: &mut DesktopApp,
        v: &ViewRows<'_>,
        action: Action,
    ) -> Result<(), String> {
        let ids: Vec<_> = v.selection().iter().map(|r| r.id).collect();
        self.message.clear();
        self.active = true;
        match action {
            Action::Mode => self.edit = !self.edit,
            Action::Choose => self.dialog = Some(Dialog::Columns(Setup::new(self.layout.clone()))),
            Action::Edit | Action::Smart => self.begin(app, v, matches!(action, Action::Smart))?,
            Action::History(redo) => app.change_history(redo),
            Action::Move(key, m) => self.move_focus(app, v, key, m),
            Action::Copy(header) => self.copy(ui, v, header)?,
            Action::Paste(smart) => {
                if !self.edit {
                    return Err("Switch to Edit mode to paste".into());
                }
                self.waiting = Some((Instant::now(), smart, self.guard(app, v)));
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            Action::Received(text, smart) => self.paste(app, v, &text, smart)?,
            Action::Rows => {
                self.cells = None;
                self.focus = self.focus.map(|c| Cell(c.0, ROW));
            }
            Action::All | Action::Columns => {
                let all: HashSet<_> = v
                    .rows
                    .iter()
                    .map(|r| r.id)
                    .filter(|id| !v.blocked.contains(id))
                    .collect();
                self.cells = if matches!(action, Action::Columns) {
                    let keys: HashSet<_> = self.cells.iter().flatten().map(|c| c.1).collect();
                    Some(
                        all.iter()
                            .flat_map(|&id| keys.iter().map(move |&k| Cell(id, k)))
                            .collect(),
                    )
                } else {
                    None
                };
                app.documents.cross.deliberate = v
                    .rows
                    .iter()
                    .any(|r| r.kind == "Component" && all.contains(&r.id));
                pick(app, &v.rows, &all, self.documents > 0);
                self.last = all;
            }
            Action::Trim => self.trim = Some(v.selected.clone()),
            Action::Filter => {
                let mut options = app.queries[1].options.unwrap_or_default();
                options.select = true;
                options.clear = true;
                self.trim = Some(v.selected.clone());
                app.apply_results(ids, options, None, None);
            }
            Action::Clear => {
                self.trim = None;
                self.matches_only = false;
                app.clear_filter();
            }
            Action::Properties | Action::Zoom => {
                let mut tabs = v.selection().into_iter().map(|r| r.tab);
                let tab = tabs.next().ok_or("Select an object")?;
                if tabs.any(|t| t != tab) {
                    return Err("Select one document".into());
                }
                pick(app, &v.rows, &v.selected, self.documents > 0);
                if tab != app.tab {
                    app.select_tab(tab);
                }
                if app.tab == tab {
                    if matches!(action, Action::Zoom) {
                        app.fit_view = Some(FitTarget::Selected);
                    } else {
                        app.reveal(PanelTab::Properties);
                    }
                }
            }
        }
        Ok(())
    }
    pub fn tab_after(&mut self, ui: &egui::Ui) {
        self.action = Some(Action::Move(Key::Tab, ui.input(|i| i.modifiers)));
    }
    fn controls(&mut self, ui: &mut egui::Ui, app: &DesktopApp) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if ui.link(if self.edit { "Edit" } else { "View" }).clicked() {
                self.edit = !self.edit;
            }
            let scope = match self.scope {
                Scope::All => "all objects",
                Scope::Selected => "selected objects",
                Scope::Nonmasked => "non-masked objects",
            };
            ui.menu_button(
                RichText::new(scope).color(ui.visuals().hyperlink_color),
                |ui| {
                    for (s, name) in [
                        (Scope::Nonmasked, "Non-masked"),
                        (Scope::All, "All objects"),
                        (Scope::Selected, "Selected objects"),
                    ] {
                        if ui.selectable_value(&mut self.scope, s, name).clicked() {
                            self.matches_only = false;
                            ui.close();
                        }
                    }
                },
            );
            ui.label("in");
            if app.tab == Tab::Pcb {
                ui.label("current PCB");
            } else {
                let names = ["current document", "open sheets", "all project sheets"];
                ui.menu_button(
                    RichText::new(names[self.documents]).color(ui.visuals().hyperlink_color),
                    |ui| {
                        for (i, name) in names.into_iter().enumerate() {
                            if ui.selectable_value(&mut self.documents, i, name).clicked() {
                                ui.close();
                            }
                        }
                    },
                );
            }
            if ui
                .link(self.types.as_ref().map_or("All types".into(), |t| {
                    if t.is_empty() {
                        "No types".to_owned()
                    } else {
                        t.iter().copied().collect::<Vec<_>>().join(", ")
                    }
                }))
                .clicked()
            {
                self.dialog = Some(Dialog::Types(self.types.clone()));
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width((ui.available_width() - 96.).max(75.))
                    .hint_text("Filter by name or property"),
            );
            if ui.button("Columns…").clicked() {
                self.action = Some(Action::Choose);
            }
        });
    }
    fn table(&mut self, ui: &mut egui::Ui, app: &mut DesktopApp, v: &ViewRows<'_>) {
        let columns: Vec<_> = std::iter::once(ROW).chain(v.cols.iter().copied()).collect();
        let width: f32 = columns.iter().map(|&k| column_width(k)).sum();
        let height = (ui.available_height() - 42.).clamp(92., 1800.);
        let (header, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.), Sense::hover());
        self.rect = Some(
            header
                .expand2(Vec2::new(0., height))
                .intersect(ui.clip_rect())
                .intersect(Rect::from_min_size(
                    header.min,
                    Vec2::new(header.width(), height + 22.),
                )),
        );
        self.viewport = Some(ui.ctx().viewport_id());
        let mut left = header.left() - self.offset.x;
        for &key in &columns {
            let rect = Rect::from_min_size(
                Pos2::new(left, header.top()),
                Vec2::new(column_width(key), 22.),
            );
            left = rect.right();
            let clip = rect.intersect(header);
            if !clip.is_positive() {
                continue;
            }
            let resp = ui.interact(clip, response.id.with(key), Sense::click_and_drag());
            let painter = ui.painter_at(clip);
            painter.rect_filled(rect.shrink(0.5), 0., ui.visuals().widgets.hovered.bg_fill);
            if let Some((k, desc)) = self.sort
                && k == key
            {
                let c = rect.right_center() - Vec2::new(9., 0.);
                let dy = if desc { 3. } else { -3. };
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        c + Vec2::new(-4., -dy),
                        c + Vec2::new(4., -dy),
                        c + Vec2::new(0., dy),
                    ],
                    ui.visuals().strong_text_color(),
                    Stroke::NONE,
                ));
            }
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                key,
                egui::FontId::proportional(13.),
                ui.visuals().strong_text_color(),
            );
            if key != ROW {
                if resp.clicked() {
                    self.sort = Some((key, self.sort == Some((key, false))));
                }
                if resp.drag_started() {
                    self.drag = Some(key);
                }
                if resp.contains_pointer()
                    && let Some(src) = self.drag
                {
                    painter.vline(rect.left(), rect.y_range(), (3., Color32::LIGHT_BLUE));
                    if ui.input(|i| i.pointer.primary_released()) {
                        self.layout.reorder(src, key);
                        self.save(app);
                    }
                }
            }
            resp.context_menu(|ui| {
                if ui.button("Choose Columns…").clicked() {
                    self.action = Some(Action::Choose);
                    ui.close();
                }
            });
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag = None;
        }
        let mut area = egui::ScrollArea::both()
            .id_salt("List cells")
            .auto_shrink([false, false])
            .max_height(height);
        if std::mem::take(&mut self.scroll)
            && let Some((y, x)) = self.focus.and_then(|c| v.locate(c))
        {
            let top = y as f32 * 22.;
            let left: f32 = columns[..x].iter().map(|&k| column_width(k)).sum();
            self.offset.y = self
                .offset
                .y
                .clamp((top + 22. - self.height).max(0.).min(top), top);
            self.offset.x = self.offset.x.clamp(
                (left + column_width(columns[x]) - header.width() + 14.)
                    .max(0.)
                    .min(left),
                left,
            );
            area = area.scroll_offset(self.offset);
        }
        let result = area.show_rows(
            ui,
            22. - ui.spacing().item_spacing.y,
            v.rows.len(),
            |ui, range| {
                ui.set_min_width(width);
                for i in range {
                    let r = v.rows[i];
                    let (row, _) = ui.allocate_exact_size(
                        Vec2::new(width, 22. - ui.spacing().item_spacing.y),
                        Sense::hover(),
                    );
                    let mut left = row.left();
                    for &key in &columns {
                        let rect = Rect::from_min_size(
                            Pos2::new(left, row.top()),
                            Vec2::new(column_width(key), 22.),
                        );
                        left = rect.right();
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let cell = Cell(r.id, key);
                        if let Some(inline) = &mut self.inline
                            && inline.cell == cell
                        {
                            inline.show(ui, rect);
                            continue;
                        }
                        let resp = ui.interact(
                            rect,
                            ui.scope_id().with((r.id, key)),
                            Sense::click_and_drag(),
                        );
                        let masked = v.blocked.contains(&r.id);
                        let selected = v.selected.contains(&r.id);
                        let highlight =
                            selected && self.cells.as_ref().is_none_or(|c| c.contains(&cell));
                        let editable = self.edit && r.field(key).is_some() && !masked;
                        let painter = ui.painter_at(rect);
                        let color = if highlight {
                            Color32::from_rgb(36, 102, 176)
                        } else if selected {
                            Color32::from_rgb(47, 74, 104)
                        } else if editable {
                            ui.visuals().extreme_bg_color
                        } else {
                            ui.visuals().widgets.inactive.bg_fill
                        };
                        painter.rect_filled(rect.shrink(0.5), 0., color);
                        painter.vline(
                            rect.left(),
                            rect.y_range(),
                            (1., ui.visuals().widgets.noninteractive.bg_stroke.color),
                        );
                        let text = if key == ROW {
                            (i + 1).to_string()
                        } else {
                            r.text(key)
                        };
                        let fg = if masked {
                            ui.visuals().weak_text_color()
                        } else if selected {
                            Color32::WHITE
                        } else {
                            ui.visuals().text_color()
                        };
                        painter.text(
                            rect.left_center() + Vec2::new(4., 0.),
                            egui::Align2::LEFT_CENTER,
                            &text,
                            egui::FontId::proportional(13.),
                            fg,
                        );
                        if self.focus == Some(cell) {
                            for (a, b) in [
                                (rect.left_top(), rect.right_top()),
                                (rect.left_bottom(), rect.right_bottom()),
                                (rect.left_top(), rect.left_bottom()),
                                (rect.right_top(), rect.right_bottom()),
                            ] {
                                let delta = (b - a).normalized();
                                for j in (1..a.distance(b) as usize).step_by(4) {
                                    painter.circle_filled(
                                        a + delta * j as f32
                                            + Vec2::new(
                                                (rect.center() - a).x.signum(),
                                                (rect.center() - a).y.signum(),
                                            ) * 1.5,
                                        0.9,
                                        fg,
                                    );
                                }
                            }
                        }
                        if resp.hovered() {
                            resp.clone().on_hover_text(format!(
                                "{key} · {text}\n{}\n{}",
                                r.identity(),
                                if masked {
                                    "Masked or closed"
                                } else if r.field(key).is_none() {
                                    "Read only · use object Properties where supported"
                                } else if self.edit {
                                    "Click again or press F2 to edit"
                                } else {
                                    "Switch to Edit mode"
                                }
                            ));
                        }
                        let dragging = self.dragging
                            && resp.contains_pointer()
                            && ui.input(|i| i.pointer.primary_down())
                            && self.focus != Some(cell);
                        if resp.drag_started() {
                            self.dragging = true;
                        }
                        if resp.clicked()
                            || resp.secondary_clicked()
                            || resp.drag_started()
                            || dragging
                        {
                            let secondary = resp.secondary_clicked();
                            let mut m = ui.input(|i| i.modifiers);
                            if dragging {
                                m.shift = true;
                            }
                            if secondary {
                                m = Modifiers::NONE;
                            }
                            if !masked && secondary && (highlight || key == ROW && selected) {
                                self.focus = Some(cell);
                                self.active = true;
                            } else if !masked
                                && !secondary
                                && resp.clicked()
                                && m.is_none()
                                && self.edit
                                && self.focus == Some(cell)
                                && highlight
                                && key != ROW
                            {
                                self.action = Some(Action::Edit);
                            } else {
                                self.select(app, v, cell, m);
                                if !masked && resp.double_clicked() && !self.edit {
                                    self.action = Some(Action::Properties);
                                }
                            }
                        }
                        if !masked {
                            resp.context_menu(|ui| self.menu(ui, app, v));
                        }
                    }
                }
            },
        );
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = false;
        }
        self.offset = result.state.clamped_offset();
        self.height = result.inner_rect.height();
    }
    fn panel(&mut self, ui: &mut egui::Ui, app: &mut DesktopApp) {
        let source = self.source(app);
        self.controls(ui, app);
        let v = self.view(app, &source);
        if self.selected(app) != self.last {
            self.cells = None;
            self.focus = None;
            self.anchor = None;
            self.last = self.selected(app);
        }
        if let Some(cells) = &mut self.cells {
            cells.retain(|c| v.selected.contains(&c.0) && v.cols.contains(&c.1));
        }
        if let Some(c) = self.next.take()
            && v.locate(c).is_some()
            && !v.blocked.contains(&c.0)
        {
            self.select(app, &v, c, Modifiers::NONE);
            self.scroll = true;
            self.action = Some(Action::Edit);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy Table").clicked()
                && let Err(e) = self.copy_table(ui, &v)
            {
                self.message = e;
            }
            if ui
                .add_enabled(!v.selected.is_empty(), egui::Button::new("Properties"))
                .clicked()
            {
                self.action = Some(Action::Properties);
            }
            if self.edit
                && ui
                    .add_enabled(!v.selected.is_empty(), egui::Button::new("Smart Edit…"))
                    .clicked()
            {
                self.action = Some(Action::Smart);
            }
        });
        if !self.message.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &self.message);
        }
        self.table(ui, app, &v);
        ui.label(format!(
            "{} of {} objects · {} selected",
            v.rows.len(),
            v.total,
            v.selected.len()
        ));
        if let Some(action) = self.action.take() {
            let v = self.view(app, &source);
            if let Err(e) = self.dispatch(ui, app, &v, action) {
                self.message = e;
            }
            ui.ctx().request_repaint();
        }
        if !self.property_dialog() {
            self.dialogs(ui, app, &v, &source);
        }
    }
    fn keys(&mut self, ui: &mut egui::Ui, app: &mut DesktopApp) {
        if self.viewport != Some(ui.ctx().viewport_id()) {
            return;
        }
        if self.block_click {
            self.block_click = ui.input(|i| i.pointer.any_down());
            if self.block_click || ui.input(|i| i.pointer.any_released()) {
                self.block_outside(ui, app);
                return;
            }
        }
        if self.inline.is_some() {
            self.inline_keys(ui, app);
            return;
        }
        if self.dialog.is_some() {
            return;
        }
        if ui.input(|i| {
            i.pointer.any_pressed()
                && !i
                    .pointer
                    .interact_pos()
                    .is_some_and(|p| self.rect.is_some_and(|r| r.contains(p)))
        }) {
            self.active = false;
        }
        if self
            .waiting
            .as_ref()
            .is_some_and(|(started, ..)| started.elapsed() > Duration::from_secs(2))
        {
            self.waiting = None;
            self.message = "Clipboard unavailable. Copy plain text and try again.".into();
        }
        if self.waiting.is_none()
            && (!self.active
                || ui.ctx().text_edit_focused()
                || ui.memory(|m| m.top_modal_layer().is_some()))
        {
            return;
        }
        ui.input_mut(|i| {
            i.events.retain(|event| {
                let action = match event {
                    egui::Event::Copy => Action::Copy(false),
                    egui::Event::Paste(text) => {
                        Action::Received(text.clone(), i.modifiers.shift && i.modifiers.command)
                    }
                    egui::Event::Key {
                        key,
                        modifiers: m,
                        pressed: true,
                        ..
                    } => match key {
                        Key::C | Key::Insert if m.command => Action::Copy(false),
                        Key::V if m.command => Action::Paste(m.shift),
                        Key::Insert if m.shift => Action::Paste(false),
                        Key::Z | Key::Y if m.command => Action::History(*key == Key::Y || m.shift),
                        Key::A if m.command => Action::All,
                        Key::F2 | Key::Space => Action::Edit,
                        Key::ArrowDown
                        | Key::ArrowUp
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::PageDown
                        | Key::PageUp
                        | Key::Home
                        | Key::End
                        | Key::Tab => Action::Move(*key, *m),
                        _ => return true,
                    },
                    _ => return true,
                };
                self.action = Some(action);
                false
            })
        });
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn list_panel(&mut self, ui: &mut egui::Ui) {
        if !self.tab.is_design() || self.revision.is_none() || self.state.is_none() {
            return;
        }
        self.refresh_selection();
        self.prepare_eligibility();
        let mut grid = std::mem::take(&mut self.object_list.grid);
        grid.ensure(self);
        if std::mem::take(&mut self.object_list.matches_requested) {
            grid.scope = Scope::Nonmasked;
            grid.documents = 0;
            grid.query.clear();
            grid.types = None;
            grid.trim = None;
            grid.matches_only = true;
        }
        if ui.ctx().viewport_id() != egui::ViewportId::ROOT {
            grid.keys(ui, self);
        }
        grid.panel(ui, self);
        self.object_list.grid = grid;
    }
    pub(in crate::desktop::ui) fn list_keys(&mut self, ui: &mut egui::Ui) {
        if !self.tab.is_design() || self.revision.is_none() || self.state.is_none() {
            return;
        }
        let mut grid = std::mem::take(&mut self.object_list.grid);
        if grid.owner == Some((self.session(), self.tab))
            && self.free.docks.showing(if self.tab == Tab::Pcb {
                PanelTab::PcbList
            } else {
                PanelTab::SchList
            })
        {
            grid.keys(ui, self);
        } else {
            grid.active = false;
            grid.inline = None;
            grid.waiting = None;
        }
        self.object_list.grid = grid;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> (tempfile::TempDir, DesktopApp) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        eda_format::project_io::save_all(&path, &eda_engine::fixture::power_io()).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.prepare_eligibility();
        (dir, app)
    }
    #[test]
    fn control_removal_follows_focus_and_guards_stale_edits() {
        let (_dir, mut app) = app();
        let mut g = Grid {
            edit: true,
            query: "component".into(),
            ..Default::default()
        };
        let source = g.source(&app);
        let cell = |name: &str| Cell(source.iter().find(|r| r.name == name).unwrap().id, "Value");
        let (a, b, c) = (cell("C1"), cell("C2"), cell("C3"));
        for (target, m) in [
            (a, Modifiers::NONE),
            (c, Modifiers::SHIFT),
            (b, Modifiers::COMMAND),
        ] {
            let v = g.view(&app, &source);
            g.select(&mut app, &v, target, m);
        }
        let v = g.view(&app, &source);
        assert_eq!(v.selected, HashSet::from([a.0, c.0]));
        assert_eq!(g.focus, Some(c));
        g.begin(&app, &v, false).unwrap();
        let guard = g.guard(&app, &v);
        let rev = app.revision;
        g.sort = Some(("Value", true));
        assert!(g.check(&app, &v, &guard).is_err());
        g.sort = None;
        g.documents = 1;
        assert!(g.check(&app, &v, &guard).is_err());
        g.documents = 0;
        app.selection.replace(Some(a.0));
        assert!(g.check(&app, &v, &guard).is_err());
        app.selection.regroup(vec![a.0, c.0]);
        let edits = vec![
            Edit {
                id: a.0,
                field: Field::Value,
                value: "10n".into(),
            },
            Edit {
                id: c.0,
                field: Field::Value,
                value: "22n".into(),
            },
        ];
        g.apply(&mut app, &v, &guard, edits.clone()).unwrap();
        assert_eq!(app.revision, rev.map(ProjectRevision::next));
        assert!(g.apply(&mut app, &v, &guard, edits).is_err());
        app.change_history(false);
        assert_eq!(
            app.state
                .as_ref()
                .unwrap()
                .schematic
                .components
                .iter()
                .find(|p| p.id == a.0)
                .unwrap()
                .value,
            source.iter().find(|r| r.id == a.0).unwrap().text("Value")
        );
    }
    #[test]
    fn virtualized_grid_reaches_last_object_and_has_bounded_paint() {
        let (_dir, mut app) = app();
        let mut g = Grid::default();
        let row = app.object_list.rows[0].clone();
        let source: Vec<_> = (0..10000)
            .map(|i| Row {
                id: Id::new_v4(),
                name: format!("test-{i}"),
                ..row.clone()
            })
            .collect();
        let v = g.view(&app, &source);
        let ctx = egui::Context::default();
        let mut last = false;
        for i in 0..3 {
            if i == 1 {
                g.move_focus(&mut app, &v, Key::End, Modifiers::NONE);
            }
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(440., 370.))),
                    ..Default::default()
                },
                |ui| g.table(ui, &mut app, &v),
            );
            out.textures_delta.clear();
            assert!(out.shapes.len() < 1000);
            last |= out
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="test-9999"));
        }
        assert!(last);
    }
    #[test]
    fn panel_shortcuts_do_not_reach_canvas() {
        let (_dir, mut app) = app();
        let mut g = Grid {
            active: true,
            viewport: Some(egui::ViewportId::ROOT),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        for (key, m) in [
            (Key::C, Modifiers::COMMAND),
            (Key::Insert, Modifiers::COMMAND),
            (Key::V, Modifiers::COMMAND),
            (Key::V, Modifiers::COMMAND | Modifiers::SHIFT),
            (Key::Insert, Modifiers::SHIFT),
            (Key::F2, Modifiers::NONE),
            (Key::Space, Modifiers::NONE),
            (Key::ArrowRight, Modifiers::NONE),
            (Key::Tab, Modifiers::NONE),
            (Key::PageUp, Modifiers::NONE),
            (Key::PageDown, Modifiers::NONE),
            (Key::A, Modifiers::COMMAND),
        ] {
            ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: m,
                    }],
                    ..Default::default()
                },
                |ui| {
                    g.keys(ui, &mut app);
                    assert!(!ui.input(|i| i.key_pressed(key)));
                },
            )
            .textures_delta
            .clear();
            match g.action.take().unwrap() {
                Action::Copy(false) => assert!(key == Key::C || key == Key::Insert),
                Action::Paste(smart) => assert_eq!(smart, key == Key::V && m.shift),
                Action::Edit => assert!(key == Key::F2 || key == Key::Space),
                Action::Move(k, _) => assert_eq!(k, key),
                Action::All => assert_eq!(key, Key::A),
                _ => panic!("Unexpected shortcut"),
            }
        }
    }
    #[test]
    fn grid_paste_preview_narrow_and_guard_changes() {
        let (_dir, mut app) = app();
        let mut g = Grid {
            edit: true,
            query: "component".into(),
            ..Default::default()
        };
        let source = g.source(&app);
        let ids: Vec<_> = source
            .iter()
            .filter(|r| r.name == "C1" || r.name == "C3")
            .map(|r| r.id)
            .collect();
        app.selection.regroup(ids.clone());
        g.cells = Some(ids.iter().map(|&id| Cell(id, "Value")).collect());
        let v = g.view(&app, &source);
        let guard = g.guard(&app, &v);
        g.paste(&mut app, &v, "Value\r\n1uF\r\n2uF\r\n", true)
            .unwrap();
        let ctx = egui::Context::default();
        let mut labels = HashSet::new();
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(492., 498.))),
                    ..Default::default()
                },
                |ui| g.dialogs(ui, &mut app, &v, &source),
            );
            out.textures_delta.clear();
            for clipped in out.shapes {
                if let egui::Shape::Text(t) = clipped.shape
                    && clipped.clip_rect.intersects(t.visual_bounding_rect())
                {
                    labels.insert(t.galley.text().to_owned());
                }
            }
        }
        assert!(
            labels.contains("OK") && labels.contains("Cancel") && labels.contains("1uF"),
            "{labels:?}"
        );
        assert!(g.check(&app, &v, &guard).is_ok());
        g.layout.reorder("Value", "Object");
        assert!(g.check(&app, &v, &guard).is_err());
        g.layout = Default::default();
        app.group.inactive = true;
        assert!(g.check(&app, &v, &guard).is_err());
        app.group.inactive = false;
        app.apply_results(ids, Default::default(), None, None);
        assert!(g.check(&app, &v, &guard).is_err());
        g.cancel();
        assert!(g.dialog.is_none());
    }
    #[test]
    fn project_scope_protects_closed_sheets_and_rejects_cross_document_write() {
        let state = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        eda_format::project_io::save_all(&path, &state).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        app.prepare_eligibility();
        let mut g = Grid {
            documents: 2,
            edit: true,
            query: "component".into(),
            ..Default::default()
        };
        let source = g.source(&app);
        let a = source
            .iter()
            .find(|r| r.tab == app.tab && r.kind == "Component")
            .unwrap();
        let b = source
            .iter()
            .find(|r| r.tab != app.tab && r.kind == "Component")
            .unwrap();
        assert!(g.view(&app, &source).blocked.contains(&b.id));
        app.select_tab(b.tab);
        app.select_tab(a.tab);
        app.prepare_eligibility();
        app.selection.regroup(vec![a.id]);
        app.documents.selections.insert(b.tab, vec![b.id]);
        app.documents.cross.masked.insert(b.tab, HashSet::new());
        assert!(g.view(&app, &source).rows.iter().all(|r| r.id != b.id));
        let original_scope = g.scope;
        g.scope = Scope::All;
        assert!(g.view(&app, &source).blocked.contains(&b.id));
        assert!(!app.edit_targets_allowed(&Command::EditCells {
            document_id: b.document,
            edits: vec![Edit {
                id: b.id,
                field: Field::Value,
                value: "blocked".into()
            }],
        }));
        g.scope = original_scope;
        app.clear_filter();
        let v = g.view(&app, &source);
        assert!(v.cols.contains(&"Document"));
        assert!(g.check(&app, &v, &g.guard(&app, &v)).is_err());
        app.selection.replace(None);
        let v = g.view(&app, &source);
        let guard = g.guard(&app, &v);
        g.apply(
            &mut app,
            &v,
            &guard,
            vec![Edit {
                id: b.id,
                field: Field::Value,
                value: "updated".into(),
            }],
        )
        .unwrap();
        assert!(
            app.documents
                .full_schematic
                .as_ref()
                .unwrap()
                .components
                .iter()
                .any(|c| c.id == b.id && c.value == "updated")
        );
    }
    fn labels(ctx: &egui::Context, mut paint: impl FnMut(&mut egui::Ui)) -> Vec<(String, Rect)> {
        let mut items = vec![];
        for _ in 0..3 {
            let mut frame = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 820.))),
                    ..Default::default()
                },
                |ui| paint(ui),
            );
            frame.textures_delta.clear();
            items.clear();
            for clipped in frame.shapes {
                if let egui::Shape::Text(t) = clipped.shape
                    && clipped.clip_rect.intersects(t.visual_bounding_rect())
                {
                    items.push((t.galley.text().to_owned(), t.visual_bounding_rect()));
                }
            }
        }
        items
    }
    #[test]
    fn empty_types_and_dialog_switches_keep_controls_visible() {
        let (_dir, mut app) = app();
        let mut g = Grid {
            types: Some(BTreeSet::new()),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let controls = labels(&ctx, |ui| g.controls(ui, &app));
        assert!(controls.iter().any(|(s, _)| s == "No types"));
        g.types = None;
        let source = g.source(&app);
        let view = g.view(&app, &source);
        for dialog in [
            Dialog::Types(None),
            Dialog::Columns(Setup::new(Layout::default())),
        ] {
            g.dialog = Some(dialog);
            let items = labels(&ctx, |ui| g.dialogs(ui, &mut app, &view, &source));
            for button in ["OK", "Cancel"] {
                assert!(items.iter().any(|(s, _)| s == button), "{items:?}");
            }
            if matches!(g.dialog, Some(Dialog::Types(_))) {
                let row =
                    |label: &str| items.iter().find(|(s, _)| s == label).unwrap().1.center().y;
                assert!(
                    row("OK") - row("Object Types") < 280.,
                    "Dialog footer stretched: {items:?}"
                );
            }
            if matches!(g.dialog, Some(Dialog::Columns(_))) {
                for control in ["Default", "Designator", "Value", "ID"] {
                    assert!(items.iter().any(|(s, _)| s == control), "{items:?}");
                }
            }
        }
        g.dialog = None;
        let part = source.iter().find(|r| r.name == "C1").unwrap();
        let id = part.id;
        app.selection.replace(Some(id));
        let controls = labels(&ctx, |ui| app.properties(ui));
        assert!(
            controls.iter().filter(|(s, _)| s == "…").count() >= 2,
            "{controls:?}"
        );
        let mut request = Some("Designator");
        let items = labels(&ctx, |ui| app.single_smart(ui, request.take()));
        let column = |name: &str| items.iter().find(|(s, _)| s == name).unwrap().1.center().x;
        assert!(column("To") - column("From") > 150.);
        assert!(items.iter().any(|(s, _)| s.contains("1 selected")));
        app.object_list.cancel_transaction();
        if let Some(label) = source.iter().find(|r| r.kind == "Net Label") {
            app.selection.replace(Some(label.id));
            let mut request = Some("Name");
            let items = labels(&ctx, |ui| app.single_smart(ui, request.take()));
            assert!(items.iter().any(|(s, _)| s.contains("Smart Edit · Name")));
        }
    }
    #[test]
    fn invalid_inline_edit_intercepts_press_and_release() {
        let (_dir, mut app) = app();
        let mut g = Grid {
            edit: true,
            query: "component".into(),
            ..Default::default()
        };
        let source = g.source(&app);
        let cell = Cell(
            source.iter().find(|r| r.name == "C1").unwrap().id,
            "Designator",
        );
        let before = g.view(&app, &source);
        g.select(&mut app, &before, cell, Modifiers::NONE);
        let v = g.view(&app, &source);
        g.begin(&app, &v, false).unwrap();
        let ctx = egui::Context::default();
        let pos = Pos2::new(930., 620.);
        for n in 0..6 {
            let events = match n {
                2 => vec![egui::Event::Text("C3".into())],
                3 | 4 => vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: n == 3,
                        modifiers: Modifiers::NONE,
                    },
                ],
                _ => vec![],
            };
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 820.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    g.keys(ui, &mut app);
                    if matches!(n, 3 | 4) {
                        assert!(!ui.is_enabled(), "{n} {}", g.message);
                    }
                    g.table(ui, &mut app, &v);
                },
            )
            .textures_delta
            .clear();
        }
        assert!(g.message.contains("Duplicate"), "{}", g.message);
        assert!(g.inline.is_some());
        assert_eq!(app.selection.single(), Some(cell.0));
    }
}

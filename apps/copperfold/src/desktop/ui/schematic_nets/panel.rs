use super::*;
use egui::Key as K;
use model::Key;

#[derive(Default)]
pub(super) struct Panel {
    pub active: Option<Key>,
    pub highlighted: Vec<Key>,
    history: Vec<Event>,
    pub validated: Option<ProjectRevision>,
    current: usize,
    pub(super) expanded: HashSet<Key>,
    signals: bool,
    rows: [usize; 4],
    area: Option<usize>,
    focus_id: Option<egui::Id>,
    prefix: String,
    typed: f64,
    reverse: [bool; 4],

    pub focus: Option<(Tab, Point)>,
    pub board: Option<(Id, Point)>,
}
#[derive(Clone, PartialEq)]
struct Event {
    key: Key,
    // Preserve the row's exact validated occurrences across Back/Forward.
    validated: Option<(ProjectRevision, Vec<Key>)>,
}
struct Row {
    key: Key,
    label: String,
    child: bool,
    branch: bool,
}
impl Row {
    fn new(key: Key, label: String) -> Self {
        Self {
            key,
            label,
            child: false,
            branch: false,
        }
    }
    fn branch(mut self) -> Self {
        self.branch = true;
        self
    }
    fn child(mut self) -> Self {
        self.child = true;
        self
    }
}
impl NetNavigator {
    pub(in crate::desktop::ui) fn keyboard_focus(&self, ui: &egui::Ui) -> bool {
        self.panel
            .focus_id
            .is_some_and(|id| ui.memory(|m| m.has_focus(id)))
    }

    fn panel_rows(
        &self,
        full: &eda_model::Schematic,
        state: &ProjectState,
        show: [bool; 7],
    ) -> [Vec<Row>; 4] {
        let m = &self.model;
        let panel = &self.panel;
        let mut docs = vec![];
        let mut parts = vec![];
        let mut signals = vec![];
        let mut detail = vec![];
        for row in document_rows(full, self.scope == 0) {
            if self.scope == 2 && row.channel.is_some() {
                continue;
            }
            let name = row.name.as_ref().unwrap_or(&row.page.name);
            let key = Key::Document(row.page.id, row.channel);
            let file = state
                .manifest
                .documents
                .iter()
                .find(|d| d.id == full.file_id(row.page))
                .map_or("", |d| d.path.as_str());
            let number = full
                .sheets
                .iter()
                .position(|p| p.id == row.page.id)
                .unwrap_or_default()
                + 1;
            docs.push(Row::new(
                key,
                format!("{}{}   {number}   {file}", "   ".repeat(row.depth), name),
            ));
        }
        let on_page = |k: &Key| {
            let s = &m.sites[k];
            self.page.is_none_or(|id| s.page == id)
                && self.channel.is_none_or(|id| s.instance == Some(id))
        };
        let mut owners = m
            .sites
            .keys()
            .filter(|k| matches!(k, Key::Part(_)) && on_page(k))
            .copied()
            .collect::<Vec<_>>();
        owners.sort_by_cached_key(|k| (m.sites[k].name.clone(), m.owner(*k)));
        if panel.reverse[1] {
            owners.reverse()
        }
        for key in owners {
            let Key::Part(id) = key else { continue };
            let site = &m.sites[&key];
            let Some(c) = full.components.iter().find(|v| v.id == site.source) else {
                continue;
            };
            let sym = state.symbols.symbols.iter().find(|s| s.id == c.symbol_id);
            parts.push(
                Row::new(
                    key,
                    format!(
                        "{}   {}   {}  · {}",
                        site.name,
                        site.detail,
                        sym.map_or("", |s| &s.name),
                        m.owner(key)
                    ),
                )
                .branch(),
            );
            if panel.expanded.contains(&key) {
                parts.push(Row::new(key, "Parameters".into()).child());
                for (n, v) in &c.part_options.source_parameters {
                    parts.push(Row::new(key, format!("    {n} = {v}")).child())
                }
                for f in &c.part_options.fields {
                    parts.push(
                        Row::new(
                            key,
                            format!(
                                "    {} = {}",
                                f.name,
                                c.part_options.field_values.get(&f.id).unwrap_or(&f.value)
                            ),
                        )
                        .child(),
                    )
                }
                if let Some(origin) = sym.and_then(|s| s.import.as_ref()) {
                    for (n, v) in &origin.parameters {
                        parts.push(Row::new(key, format!("    {n} = {v}")).child())
                    }
                }
                let fp = state
                    .footprints
                    .footprints
                    .iter()
                    .find(|f| Some(f.id) == c.footprint_id)
                    .map_or("Unassigned", |f| &f.name);
                parts.push(Row::new(key, format!("Implementations · {fp}")).child());
                if show[0]
                    && let Some(pins) = m.pins.get(&id)
                {
                    parts.push(Row::new(key, format!("Pins ({})", pins.len())).child());
                    for &pin in pins {
                        parts.push(Row::new(pin, m.label(pin)).child())
                    }
                }
            }
        }
        let mut nets = (0..self.nets.len()).collect::<Vec<_>>();
        if panel.reverse[2] {
            nets.reverse()
        }
        let active = panel.active.map(Key::base);
        for i in nets {
            let members = &m.members[i];
            let Some(&anchor) = members.iter().find(|k| on_page(k)) else {
                continue;
            };
            let key = anchor.net();
            let count = self.nets[i].pins.len();
            let scope = if members.iter().all(|k| m.sites[k].on(&m.sites[&anchor])) {
                "Local"
            } else {
                "Global"
            };
            let label = if panel.signals {
                format!("{}    1    {scope}", self.net_name(i))
            } else {
                format!("{}   {scope}   {count}", self.net_name(i))
            };
            signals.push(Row::new(key, label).branch());
            let selected = active.is_some_and(|k| m.group.get(&k) == Some(&i));
            let expanded = panel.expanded.contains(&key);
            if selected || expanded {
                for &k in members {
                    let site = &m.sites[&k];
                    let enabled = show.get(site.kind).copied().unwrap_or(false);
                    let label = || format!("{}   · {}", m.label(k), m.owner(k));
                    if expanded && (enabled || panel.signals && site.kind != 6) {
                        signals.push(Row::new(k, label()).child());
                    }
                    if selected
                        && enabled
                        && site.kind != 6
                        && !(matches!(active, Some(Key::Pin(..))) && Some(k) == active)
                    {
                        detail.push(Row::new(k, label()));
                    }
                }
            }
        }
        for (name, keys, members) in &m.buses {
            let Some(&Key::Drawing(id)) = keys.iter().find(|k| on_page(k)) else {
                continue;
            };
            let key = Key::Bus(id);
            signals.push(Row::new(key, format!("{name}    Bus   {}", members.len())).branch());
            for &i in members {
                if let Some(k) = m.members[i].first() {
                    let label =
                        format!("{}   · {} pins", self.net_name(i), self.nets[i].pins.len());
                    if panel.expanded.contains(&key) {
                        signals.push(Row::new(k.net(), label.clone()).child())
                    }
                    if active.is_some_and(|k| keys.contains(&k)) {
                        detail.push(Row::new(k.net(), label))
                    }
                }
            }
            if panel.expanded.contains(&key) {
                for &k in keys {
                    if show[m.sites[&k].kind] || panel.signals {
                        signals.push(Row::new(k, m.label(k)).child())
                    }
                }
            }
        }
        for (&k, s) in &m.sites {
            if on_page(&k)
                && !m.group.contains_key(&k)
                && matches!(s.kind, 1..=5)
                && (show[s.kind] || panel.signals)
                && !m.buses.iter().any(|v| v.1.contains(&k))
            {
                signals.push(Row::new(k, m.label(k)))
            }
        }
        if panel.reverse[0] {
            docs.reverse()
        }
        detail.sort_by(|a, b| a.label.cmp(&b.label));
        if panel.reverse[3] {
            detail.reverse()
        }
        [docs, parts, signals, detail]
    }
    fn active(&self, key: Key) -> bool {
        if let Key::Document(p, c) = key {
            return self.page == Some(p) && self.channel == c;
        }
        let Some(active) = self.panel.active else {
            return false;
        };
        if let Key::Net(..) = key {
            return self
                .model
                .group
                .get(&key.base())
                .is_some_and(|i| self.model.group.get(&active.base()) == Some(i));
        }
        if let (Key::Part(c), Key::Pin(id, _)) = (key, active) {
            return c == id;
        }
        key == active || self.panel.highlighted.contains(&key)
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn schematic_nets_panel(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.state else { return };
        self.sch_nets
            .update(s, self.documents.full_schematic.as_ref(), self.revision);
        let full = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&s.schematic);
        let active = self.tool == Tool::Select
            && !self.documents.hierarchy.gesture()
            && !self.documents.hierarchy.navigate
            && !self.block_editor.busy()
            && !self.dragging;
        let nav = &mut self.sch_nets;
        let mut prefs = self.preferences.clone();
        let mut target = None;
        let mut history = None;
        let mut refresh = false;
        let mut validate = false;
        let mut options = false;
        let mut clear = false;
        let mut entered = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.checkbox(&mut nav.panel.signals, "Show Signals");
            if ui.link("All").on_hover_text("All documents").clicked() {
                nav.page = None;
                nav.channel = None
            }
            if ui.small_button("Refresh").clicked() {
                refresh = true
            }
            if ui
                .small_button("…")
                .on_hover_text("System – Navigation")
                .clicked()
            {
                options = true
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            if ui
                .add_enabled(nav.panel.current > 0, egui::Button::new("<"))
                .on_hover_text("Back")
                .clicked()
            {
                history = Some(false)
            }
            if ui
                .add_enabled(
                    active,
                    egui::Button::selectable(nav.interactive, "Interactive Navigation"),
                )
                .clicked()
            {
                nav.interactive = !nav.interactive
            }
            if ui
                .add_enabled(
                    nav.panel.current + 1 < nav.panel.history.len(),
                    egui::Button::new(">"),
                )
                .on_hover_text("Forward")
                .clicked()
            {
                history = Some(true)
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            for (i, name) in ["Full Tree", "Flattened", "Compiled"].iter().enumerate() {
                if ui
                    .selectable_value(&mut nav.scope, i as u8, *name)
                    .clicked()
                {
                    nav.page = None;
                    nav.channel = None;
                    nav.selected = None;
                }
            }
        });
        let areas = nav.panel_rows(full, s, prefs.highlight.show);
        let h = ((ui.available_height() - 110.) / 4.).clamp(52., 200.);
        let mut scroll = false;
        if let Some(area) = nav.panel.area
            && ui.memory(|m| m.has_focus(ui.scope_id().with(("navigator", area))))
            && !egui::Popup::is_any_open(ui.ctx())
        {
            let rows = &areas[area];
            let i = &mut nav.panel.rows[area];
            let n = rows.len().saturating_sub(1);
            *i = (*i).min(n);
            ui.input_mut(|input| {
                let key =
                    |input: &mut egui::InputState, k| input.consume_key(egui::Modifiers::NONE, k);
                if key(input, K::Home) {
                    *i = 0;
                    scroll = true
                }
                if key(input, K::End) {
                    *i = n;
                    scroll = true
                }
                if key(input, K::ArrowDown) {
                    *i = (*i + 1).min(n);
                    scroll = true
                }
                if key(input, K::ArrowUp) {
                    *i = i.saturating_sub(1);
                    scroll = true
                }
                if key(input, K::Enter) {
                    entered = true;
                    scroll = true
                }
                if key(input, K::Escape) {
                    nav.panel.prefix.clear();
                    nav.panel.area = None;
                }
                for event in &input.events {
                    if let egui::Event::Text(text) = event
                        && !text.is_empty()
                    {
                        if input.time - nav.panel.typed > 1.2 {
                            nav.panel.prefix.clear()
                        }
                        nav.panel.typed = input.time;
                        nav.panel.prefix.push_str(&text.to_lowercase());
                        if let Some(j) = rows.iter().position(|v| {
                            v.label
                                .trim_start()
                                .to_lowercase()
                                .starts_with(&nav.panel.prefix)
                        }) {
                            *i = j;
                            scroll = true
                        }
                    }
                }
            });
            if scroll {
                target = rows.get(*i).map(|r| r.key)
            }
        }
        if !nav.panel.prefix.is_empty() {
            ui.label(format!("Find · {}", nav.panel.prefix));
        }
        let titles = [
            "Documents   #   File",
            "Instance   Comment   Type",
            if nav.panel.signals {
                "Signal   Width   Scope"
            } else {
                "Net / Bus   Scope   Pins"
            },
            "Related objects",
        ];
        for (area, rows) in areas.iter().enumerate() {
            let id = ui.scope_id().with(("navigator", area));
            ui.interact(Rect::NOTHING, id, Sense::focusable_noninteractive());
            if ui
                .small_button(format!(
                    "{}   {}",
                    titles[area],
                    if nav.panel.reverse[area] { "v" } else { "^" }
                ))
                .clicked()
            {
                nav.panel.reverse[area] ^= true
            }
            egui::ScrollArea::both()
                .id_salt(("nav", area))
                .max_height(h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(2., 1.);
                    for (index, row) in rows.iter().enumerate() {
                        let selected = nav.active(row.key);
                        ui.horizontal(|ui| {
                            if row.child {
                                ui.add_space(13.)
                            }
                            if row.branch {
                                let open = nav.panel.expanded.contains(&row.key);
                                let (_, mut toggle) =
                                    ui.allocate_exact_size(Vec2::splat(16.), Sense::click());
                                toggle.rect =
                                    Rect::from_center_size(toggle.rect.center(), Vec2::splat(10.));
                                egui::collapsing_header::paint_default_icon(
                                    ui,
                                    if open { 1. } else { 0. },
                                    &toggle,
                                );
                                if toggle.clicked() {
                                    if open {
                                        nav.panel.expanded.remove(&row.key);
                                    } else {
                                        nav.panel.expanded.insert(row.key);
                                    }
                                }
                            }
                            let r = ui
                                .add(
                                    egui::Button::selectable(
                                        selected,
                                        egui::RichText::new(format!("      {}", row.label))
                                            .size(12.),
                                    )
                                    .wrap_mode(egui::TextWrapMode::Extend),
                                )
                                .on_hover_text(&row.label);
                            let c = r.rect.left_center() + Vec2::new(11., 0.);
                            let p = ui.painter();
                            match row.key {
                                Key::Document(..) => surface::document_icon(
                                    p,
                                    c,
                                    "Schematic",
                                    ui.visuals().text_color(),
                                ),
                                Key::Part(_) => {
                                    p.rect_filled(
                                        Rect::from_center_size(c, Vec2::new(10., 8.)),
                                        1.,
                                        Color32::from_rgb(238, 186, 70),
                                    );
                                }
                                Key::Pin(..) => {
                                    p.circle_filled(c, 3., Color32::LIGHT_GREEN);
                                }
                                _ => {
                                    p.line_segment(
                                        [c - Vec2::new(5., 0.), c + Vec2::new(5., 0.)],
                                        (2., Color32::LIGHT_BLUE),
                                    );
                                    p.circle_filled(c, 2.5, Color32::LIGHT_BLUE);
                                }
                            }
                            if r.clicked() {
                                nav.panel.area = Some(area);
                                nav.panel.focus_id = Some(id);
                                nav.panel.rows[area] = index;
                                nav.panel.prefix.clear();
                                ui.memory_mut(|m| m.request_focus(id));
                                target = Some(row.key);
                                entered = r.double_clicked();
                            }
                            if nav.panel.area == Some(area)
                                && nav.panel.rows[area] == index
                                && scroll
                            {
                                r.scroll_to_me(None)
                            }
                            r.context_menu(|ui| {
                                if ui.button("Jump to").clicked() {
                                    target = Some(row.key);
                                    entered = true;
                                    ui.close()
                                }
                                let h = &mut prefs.highlight;
                                ui.checkbox(&mut h.graph, "Show Graph");
                                ui.checkbox(&mut h.zoom, "Zoom on Objects");
                                ui.checkbox(&mut h.dim, "Mask Objects");
                                ui.checkbox(&mut h.select, "Select Objects");
                                ui.menu_button("Show", |ui| h.display(ui));
                                if ui.button("Clear Filter").clicked() {
                                    clear = true;
                                    ui.close()
                                }
                                if ui.button("Validate Project").clicked() {
                                    validate = true;
                                    ui.close()
                                }
                            });
                        });
                    }
                    if rows.is_empty() {
                        ui.weak("—");
                    }
                });
        }
        if prefs != self.preferences {
            match prefs.save_checked(&self.preferences) {
                Ok(()) => self.preferences = prefs,
                Err(e) => self.status = e.to_string(),
            }
        }
        if clear {
            self.clear_navigation()
        }
        if options {
            self.navigation_preferences()
        }
        if validate {
            self.check(Operation::ErcRun)
        }
        if refresh {
            self.sch_nets.revision = None;
            self.status = "Refreshing Navigator".into();
            ui.ctx().request_repaint()
        }
        if let Some(forward) = history {
            self.travel_event(forward)
        }
        if let Some(k) = target {
            if let Key::Document(page, channel) = k {
                self.sch_nets.page = Some(page);
                self.sch_nets.channel = channel;
                self.sch_nets.selected = None;
                if !entered {
                    return;
                }
                if !self.sch_nets.model.sites.contains_key(&k) {
                    if let Some(s) = self
                        .documents
                        .full_schematic
                        .as_ref()
                        .and_then(|s| s.sheets.iter().find(|p| p.id == page))
                    {
                        let tab = s.file.map_or(Tab::Schematic, |f| Tab::Child(f.0));
                        self.select_tab(tab);
                        if self.tab == tab {
                            self.set_hierarchy_channel(None)
                        }
                    }
                    return;
                }
            }
            let mods = ui.input(|i| i.modifiers);
            self.visit(k, mods.alt, mods.ctrl || mods.shift, true);
        }
    }
    fn travel_event(&mut self, forward: bool) {
        let panel = &self.sch_nets.panel;
        let mut i = panel.current;
        while let Some(j) = if forward {
            i.checked_add(1)
        } else {
            i.checked_sub(1)
        } {
            let Some(event) = panel.history.get(j) else {
                break;
            };
            if self.sch_nets.model.sites.contains_key(&event.key.base())
                && event
                    .validated
                    .as_ref()
                    .is_none_or(|(rev, _)| Some(*rev) == self.revision)
            {
                if self.visit_event(event.clone(), false, false, false) {
                    self.sch_nets.panel.current = j
                }
                return;
            }
            i = j;
        }
        self.status = "No further available navigation events".into()
    }
    pub(in crate::desktop::ui) fn clear_navigation(&mut self) {
        self.sch_nets.panel.highlighted.clear();
        self.sch_nets.panel.active = None;
        self.sch_nets.panel.board = None;
        self.sch_nets.selected = None;
        self.sch_nets.panel.validated = None;
    }
    pub(in crate::desktop::ui) fn clear_project_navigation(&mut self) {
        if self.sch_nets.panel.validated.is_some() {
            self.clear_navigation()
        }
    }
    pub(in crate::desktop::ui) fn navigate_project_object(
        &mut self,
        key: Key,
        net: bool,
        matches: impl Iterator<Item = Key>,
    ) {
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            return;
        };
        self.sch_nets
            .update(s, self.documents.full_schematic.as_ref(), self.revision);
        // A pin occurrence identifies the net by component AND symbol pin.
        // Preserve the clicked occurrence as the camera target.
        let key = if net { key.net() } else { key };
        let group = if net { vec![] } else { matches.collect() };
        self.visit_event(
            Event {
                key,
                validated: Some((rev, group)),
            },
            false,
            false,
            true,
        );
    }
    pub(super) fn visit(&mut self, k: Key, board: bool, append: bool, remember: bool) -> bool {
        self.visit_event(
            Event {
                key: k,
                validated: None,
            },
            board,
            append,
            remember,
        )
    }
    fn visit_event(&mut self, event: Event, board: bool, append: bool, remember: bool) -> bool {
        let k = event.key;
        let Some(site) = self.sch_nets.model.sites.get(&k.base()).cloned() else {
            self.status = "Navigation target unavailable".into();
            return false;
        };
        if self.snapshot_busy() || self.selection.pending_edit() || self.drawing.busy() {
            self.status = "Finish the current edit before navigating".into();
            return false;
        }
        let interactive = self.sch_nets.interactive;
        let cross = self.preferences.cross_select;
        self.preferences.cross_select = false;
        self.select_tab(site.tab);
        self.preferences.cross_select = cross;
        if self.tab != site.tab {
            return false;
        }
        self.sch_nets.interactive = interactive;
        self.documents.hierarchy.compiled = site.instance;
        let nav = &mut self.sch_nets;
        nav.page = Some(site.page);
        nav.channel = site.instance;
        let panel = &mut nav.panel;
        if remember && panel.history.get(panel.current) != Some(&event) {
            panel.history.truncate(panel.current + 1);
            panel.history.push(event.clone());
            if panel.history.len() > 128 {
                panel.history.remove(0);
            }
            panel.current = panel.history.len() - 1;
        }
        if !append {
            panel.highlighted.clear()
        }
        panel.validated = event.validated.as_ref().map(|(rev, _)| *rev);
        if let Some((_, matches)) = event.validated {
            panel.highlighted = matches;
        }
        if !panel.highlighted.contains(&k) {
            panel.highlighted.push(k)
        }
        panel.active = Some(k);
        if let Key::Pin(id, _) = k {
            panel.expanded.insert(Key::Part(id));
        }
        let m = &nav.model;
        nav.selected = m
            .group
            .get(&k.base())
            .and_then(|&i| nav.nets[i].drawing_ids.first().copied());
        let prefs = &self.preferences.highlight;
        if prefs.zoom && !matches!(k, Key::Document(..)) {
            self.focused = Some((site.tab, site.at));
            panel.focus = self.focused;
        }
        panel.board = None;
        if board
            && self.panes.live.contains(&Tab::Pcb)
            && let Some(s) = &self.state
        {
            let id = match k.base() {
                Key::Pin(id, pin) => m.packages.get(&id).and_then(|owner| {
                    let part = s
                        .pcb
                        .components
                        .iter()
                        .find(|c| c.source_component_id == *owner)?;
                    let number = nav
                        .nets
                        .get(*m.group.get(&k.base())?)?
                        .pins
                        .iter()
                        .find(|p| p.component_id == id && p.symbol_pin_id == pin)?
                        .number
                        .as_str();
                    let pads = eda_engine::eco::mapped_footprint_pads(s, site.source, pin, number);
                    s.pcb
                        .pads
                        .iter()
                        .find(|p| p.component_id == part.id && pads.contains(&p.footprint_pad_id))
                        .map(|p| p.id)
                }),
                Key::Part(id) => s
                    .pcb
                    .components
                    .iter()
                    .find(|c| Some(&c.source_component_id) == m.packages.get(&id))
                    .map(|c| c.id),
                _ => m
                    .group
                    .get(&k.base())
                    .and_then(|&i| {
                        s.pcb
                            .nets
                            .iter()
                            .find(|n| nav.nets[i].names.contains(&n.name))
                    })
                    .and_then(|n| {
                        n.member_pad_ids.first().copied().or_else(|| {
                            s.pcb.tracks.iter().find(|t| t.net_id == n.id).map(|t| t.id)
                        })
                    }),
            };
            if let Some(id) = id
                && let Some(p) = object_position(s, Tab::Pcb, id)
            {
                panel.board = Some((id, p));
                if prefs.zoom
                    && let Some(camera) = &mut self.pcb_camera
                {
                    camera.center_on(p)
                }
                if prefs.select {
                    self.documents.selections.insert(Tab::Pcb, vec![id]);
                }
            }
        }
        self.status = format!("{} · {}", m.owner(k), site.name);
        if cross && !board && remember {
            match k {
                Key::Pin(_, pin) => {
                    self.select_pin((site.source, pin), append);
                    self.transfer(false, None);
                    self.documents.cross.suppress = true;
                    return true;
                }
                Key::Net(..)
                    if self.preferences.cross.nets && !self.preferences.cross.reposition =>
                {
                    if let Some(&index) = m.group.get(&k.base()) {
                        let pins = nav.nets[index]
                            .pins
                            .iter()
                            .map(|p| (p.component_id, p.symbol_pin_id))
                            .collect();
                        self.navigator_network(pins, append);
                        return true;
                    }
                }
                _ => {}
            }
        }
        if prefs.select && !matches!(k, Key::Document(..)) {
            let keys = if matches!(k, Key::Net(..) | Key::Bus(_)) {
                m.related(k)
            } else if panel.validated.is_some() {
                panel.highlighted.clone()
            } else {
                vec![k.base()]
            };
            let mut ids = keys
                .iter()
                .filter_map(|k| {
                    let v = m.sites.get(k)?;
                    (site.on(v) && (!matches!(k, Key::Pin(..)) || keys.len() == 1))
                        .then_some(v.source)
                })
                .collect::<Vec<_>>();
            if ids.is_empty() {
                ids.push(site.source)
            }
            if !append {
                self.selection.replace(None)
            }
            let mut order = self.selection.in_pick_order();
            order.extend(ids);
            self.selection.restore_ids(order);
            self.refresh_selection();
        }
        true
    }
}

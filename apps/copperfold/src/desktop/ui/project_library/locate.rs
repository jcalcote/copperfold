//! Library positions and primitive indices are valid only within one definition
//! and revision. Changing the active item never edits or bulk-selects its peers.
use super::*;

#[derive(Default)]
pub(super) struct Locate {
    query: Option<QueryResult>,
    transfer: Option<(String, query_panel::Options, usize)>,
    pub picking: bool,
    pub reference: Option<usize>,
    reviewing: Option<Id>,
    all: bool,
    criteria: Option<similar::Criteria>,
    create: bool,
    properties: bool,
    options: Option<query_panel::Options>,
    applied: Option<Applied>,
    open: bool,
    coords: [String; 2],
    focus: bool,
    mil: bool,
    message: String,
    pub marker: Option<Point>,
    pub cursor: Option<Point>,
    pub marks: [Option<Point>; 10],
    pending: Option<Point>,
    next: usize,
}
#[derive(Clone)]
struct Applied {
    revision: u64,
    origin: Id,
    reference: usize,
    criteria: Option<similar::Criteria>,
    create: bool,
    all: bool,
    hits: Vec<(Id, usize, String)>,
    options: query_panel::Options,
}
impl Locate {
    pub(super) fn clear_applied(&mut self) {
        self.applied = None;
        self.query = None;
    }
    fn review(&mut self) {
        if let Some(a) = &self.applied {
            self.reviewing = Some(a.origin);
            self.reference = Some(a.reference);
            self.criteria = a.criteria.clone();
            self.create = a.create;
            self.options = Some(a.options);
            self.all = a.all;
        }
    }
    pub(super) fn begin_jump(&mut self) {
        self.focus = true;
        self.open = true
    }
    pub(super) fn reset_item(&mut self) {
        self.marker = None;
        self.cursor = None;
        self.pending = None;
        self.next = 0;
        self.open = false;
        self.reference = None;
        self.criteria = None;
        self.create = false;
        self.properties = false;
        self.reviewing = None;
        self.picking = false;
    }
    fn jump(&mut self, p: Point) {
        self.pending = Some(p);
        self.open = false;
        self.message = super::geometry::xy(p);
    }
    fn dialog(
        &mut self,
        ctx: &egui::Context,
        pcb: bool,
        selected: &[usize],
        items: &[Primitive<'_>],
    ) {
        let menu = surface::dialog(ctx, "library jump").show(ctx, |ui| {
            surface::title(ui, "Jump", surface::Size::Form);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(if pcb { "Reference" } else { "Origin" })
                    .clicked()
                {
                    self.jump(Point::default())
                }
                if ui.button("Selection").clicked() {
                    if let Some(&p) = selected
                        .get(self.next % selected.len().max(1))
                        .and_then(|&i| items.get(i)?.points.first())
                    {
                        self.next += 1;
                        self.jump(p)
                    } else {
                        self.message = "Select a library primitive".into()
                    }
                }
                for set in [true, false] {
                    ui.menu_button(
                        if set {
                            "Set Location Marks"
                        } else {
                            "Location Marks"
                        },
                        |ui| {
                            for slot in 0..10 {
                                if ui
                                    .button(format!(
                                        "{slot}   {}",
                                        self.marks[slot]
                                            .map_or_else(|| "Empty".into(), geometry::xy)
                                    ))
                                    .clicked()
                                {
                                    if set {
                                        if let Some(p) = self.marker.or(self.cursor) {
                                            self.marks[slot] = Some(p);
                                            self.open = false;
                                            self.message = format!("Set Location Mark {slot}")
                                        } else {
                                            self.message = "Point at the canvas first".into()
                                        }
                                    } else if let Some(p) = self.marks[slot] {
                                        self.jump(p)
                                    } else {
                                        self.message = "Empty mark".into()
                                    }
                                    ui.close();
                                }
                            }
                        },
                    );
                }
            });
            ui.strong("New Location");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.mil, false, "mm");
                ui.radio_value(&mut self.mil, true, "mil");
            });
            for (i, label) in ["X", "Y"].iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(*label);
                    let edit = ui.text_edit_singleline(&mut self.coords[i]);
                    if std::mem::take(&mut self.focus) {
                        edit.request_focus()
                    }
                });
            }
            ui.label(&self.message);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    if let [Some(x), Some(y)] = self
                        .coords
                        .each_ref()
                        .map(|v| schematic_length(v, self.mil))
                    {
                        self.jump(Point::new(x, y))
                    } else {
                        self.message = "Enter valid coordinates".into()
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.open = false
                }
            });
        });
        self.open &= !menu.should_close()
    }
    pub(super) fn position(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &mut View,
    ) -> Option<Pos2> {
        if let Some(p) = self.pending.take() {
            if !v.rect.contains(v.screen(p)) {
                v.camera.center_on(p)
            }
            self.marker = Some(p);
        } else if !self.open
            && ui.input(|i| i.pointer.delta() != Vec2::ZERO || i.key_pressed(Key::Escape))
        {
            self.marker = None
        }
        if let Some(at) = r.hover_pos()
            && !self.open
            && !egui::Popup::is_any_open(ui.ctx())
        {
            self.cursor = Some(v.native_at_step(at, 1))
        }
        self.marker.map(|p| v.screen(p)).or_else(|| r.hover_pos())
    }
}
impl Browser {
    pub(in crate::desktop::ui) fn locate_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Jump…    J").clicked() {
            self.locate.focus = true;
            self.locate.open = true;
            ui.close()
        }
        if ui.button("Find Similar Objects…    Shift+F").clicked() {
            self.locate.picking = true;
            ui.close()
        }
    }
    pub(super) fn restore_results(&mut self, id: Id, revision: u64) {
        self.restore_query(id, revision);
        if let Some(a) = self
            .locate
            .applied
            .take()
            .filter(|a| a.revision == revision)
        {
            if a.all || id == a.origin || a.hits.iter().any(|h| h.0 == id) {
                self.apply_library(id, &a);
            }
            self.locate.applied = Some(a);
        }
    }
    fn apply_library(&mut self, id: Id, applied: &Applied) {
        let opt = applied.options;
        let ids = applied
            .hits
            .iter()
            .filter(|h| h.0 == id)
            .map(|v| v.1)
            .collect::<Vec<_>>();
        if opt.clear {
            self.details.selected.clear()
        }
        if opt.select {
            self.details.selected.extend(&ids);
            self.details.selected.sort_unstable();
            self.details.selected.dedup();
            self.details.active = ids.first().copied();
            self.details.reveal = true;
        }
        self.filter.query = true;
        self.filter.cleared = false;
        self.filter.mode = match opt.display {
            query_panel::Display::Mask => 1,
            query_panel::Display::Dim => 2,
            _ => 0,
        };
        self.filter.applied = Some(ids.into_iter().collect());
        self.zoom_to = opt.zoom
            && self
                .filter
                .applied
                .as_ref()
                .is_some_and(|ids| !ids.is_empty());
    }
    pub(super) fn locate_controls(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        id: Id,
        items: &[Primitive<'_>],
        pcb: bool,
        keyboard: bool,
    ) {
        let revision = if pcb {
            s.footprints.revision
        } else {
            s.symbols.revision
        };
        if keyboard {
            if free::exact_key(ui, Key::J, |m| m.is_none()) {
                self.locate.focus = true;
                self.locate.open = true
            }
            if free::exact_key(ui, Key::Home, |m| m.ctrl && !m.shift && !m.alt) {
                self.locate.jump(Point::default())
            }
            if free::exact_key(ui, Key::F, |m| m.shift && !m.ctrl && !m.alt) {
                self.locate.picking = true
            }
            if free::exact_key(ui, Key::C, |m| m.shift && !m.ctrl && !m.alt) {
                self.clear_query()
            }
        }
        if self.locate.open {
            self.locate
                .dialog(ui.ctx(), pcb, &self.details.selected, items)
        }
        if self.locate.picking {
            ui.label("Find Similar Objects · click reference · Esc cancels");
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.locate.picking = false
            }
        }
        if self
            .locate
            .applied
            .as_ref()
            .is_some_and(|a| a.revision != revision)
        {
            self.locate.applied = None
        }
        if let Some(a) = &self.locate.applied
            && ui
                .small_button(query_panel::match_count(a.hits.len()))
                .on_hover_text("Review applied matches")
                .clicked()
        {
            self.locate.review();
        }
        let Some(reference) = self.locate.reference else {
            return;
        };
        let origin = self.locate.reviewing.unwrap_or(id);
        let source = (origin != id).then(|| geometry::items(s, origin, pcb));
        let Some(seed) = source.as_deref().unwrap_or(items).get(reference) else {
            return;
        };
        let mut apply = false;
        let mut close = false;
        let mut follow = None;
        let mut hits = vec![];
        let mut expression = String::new();
        let rows = self.query_rows(s, pcb, origin, true);
        if self.locate.criteria.is_none() {
            let seed_row = query_row(
                s,
                origin,
                reference,
                seed,
                pcb,
                self.details.selected.contains(&reference),
            );
            self.locate.criteria = Some(similar::Criteria::new(
                &seed_row,
                rows.iter().map(|(_, r)| r),
            ));
        }
        let dialog = surface::dialog(ui.ctx(), "library similar").show(ui.ctx(), |ui| {
            let bounds = surface::title(ui, "Find Similar Objects", surface::Size::Review);
            egui::ScrollArea::vertical()
                .max_height(bounds.y - 56.)
                .show(ui, |ui| {
                    ui.strong(format!("{} {}", seed.kind, seed.name));
                    let criteria = self.locate.criteria.as_mut().expect("seed");
                    criteria.show(ui);
                    if pcb {
                        ui.checkbox(&mut self.locate.all, "Whole Library");
                    } else {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.locate.all, false, "Current Component");
                            ui.radio_value(&mut self.locate.all, true, "All Components");
                        });
                    }
                    if let Ok(expr) = criteria.expression() {
                        let q = eda_engine::filter::Query::parse(&expr, true).expect("validated");
                        expression = expr;
                        ui.monospace(&expression);
                        for (hit, r) in &rows {
                            if (self.locate.all || hit.0 == origin)
                                && q.matches(r, s.manifest.exact_names())
                            {
                                hits.push(hit.clone())
                            }
                        }
                    } else if let Err(e) = criteria.expression() {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    if let Some(a) = &self.locate.applied {
                        ui.weak(format!("Applied total · {}", a.hits.len()));
                    }
                    ui.label(query_panel::match_count(hits.len()));
                    egui::ScrollArea::vertical()
                        .id_salt("results")
                        .max_height(125.)
                        .show(ui, |ui| {
                            for (owner, index, label) in &hits {
                                if ui.link(label).clicked() {
                                    follow = Some((*owner, *index))
                                }
                            }
                        });
                    let options = self.locate.options.get_or_insert(query_panel::Options {
                        select: true,
                        clear: true,
                        ..Default::default()
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut options.select, "Select Matches");
                        ui.checkbox(&mut options.clear, "Clear Existing");
                        ui.checkbox(&mut options.zoom, "Zoom");
                        ui.checkbox(&mut self.locate.properties, "Open Properties");
                        options.display.controls(ui, pcb);
                    });
                    if !self.loose {
                        ui.checkbox(&mut self.locate.create, "Create Expression");
                    }
                    ui.horizontal(|ui| {
                        apply = ui
                            .add_enabled(!expression.is_empty(), egui::Button::new("Apply"))
                            .clicked();
                        if ui
                            .add_enabled(!expression.is_empty(), egui::Button::new("OK"))
                            .clicked()
                        {
                            apply = true;
                            close = true
                        }
                        close |= ui.button("Cancel").clicked();
                    });
                });
        });
        if apply {
            if let Some(prev) = &self.locate.applied
                && self.locate.options.is_some_and(|o| !o.clear)
            {
                let mut seen = hits
                    .iter()
                    .map(|(t, i, _)| (*t, *i))
                    .collect::<HashSet<_>>();
                hits.extend(
                    prev.hits
                        .iter()
                        .filter(|(t, i, _)| seen.insert((*t, *i)))
                        .cloned(),
                );
            }
            if self.locate.options.is_some_and(|o| !o.clear) {
                for (hit, _) in rows {
                    if (hit.0 == id && self.details.selected.contains(&hit.1)
                        || self
                            .locate
                            .query
                            .as_ref()
                            .is_some_and(|q| q.hits.iter().any(|h| h.0 == hit.0 && h.1 == hit.1)))
                        && !hits.iter().any(|v| v.0 == hit.0 && v.1 == hit.1)
                    {
                        hits.push(hit)
                    }
                }
            }
            self.locate.query = None;
            let a = Applied {
                origin,
                reference,
                criteria: self.locate.criteria.clone(),
                create: self.locate.create,
                all: self.locate.all,
                revision,
                hits,
                options: self.locate.options.unwrap_or_default(),
            };
            if a.origin == id || a.all || a.hits.iter().any(|h| h.0 == id) {
                self.apply_library(id, &a);
            } else if a.options.clear {
                self.filter = Default::default();
                self.details = Default::default();
            }
            if self.locate.properties
                && let Some(hit) = a.hits.iter().find(|hit| hit.0 == id)
                && hit.1 < items.len()
            {
                self.inspect(items, hit.1)
            }
            if a.create {
                self.locate.transfer = Some((expression, a.options, usize::from(a.all)))
            }
            self.locate.applied = Some(a);
        }
        if close || dialog.should_close() {
            self.locate.criteria = None;
            self.locate.create = false;
            self.locate.properties = false;
            self.locate.reviewing = None;
            self.locate.reference = None
        }
        if let Some((target, index)) = follow {
            self.locate.criteria = None;
            self.locate.create = false;
            self.locate.properties = false;
            self.locate.reviewing = None;
            self.locate.reference = None;
            self.entries.mask.clear();
            self.collapsed.clear();
            self.select(target);
            let chosen = self.sync(s, target, pcb);
            self.details.selected = vec![index];
            self.details.active = Some(index);
            self.details.reveal = true;
            if let Some(&point) = chosen.get(index).and_then(|i| i.points.first()) {
                self.locate.jump(point)
            }
            self.entries.reveal = true;
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn review_restores_the_applied_seed_scope_and_criteria() {
    let origin = Id::new_v4();
    let mut locate = Locate {
        applied: Some(Applied {
            origin,
            reference: 4,
            revision: 2,
            all: false,
            criteria: None,
            create: true,
            hits: vec![(origin, 7, String::new())],
            options: query_panel::Options {
                select: true,
                clear: true,
                ..Default::default()
            },
        }),
        all: true,
        criteria: None,
        create: false,
        options: Some(Default::default()),
        ..Default::default()
    };
    locate.review();
    assert_eq!(locate.reference, Some(4));
    assert_eq!(locate.reviewing, Some(origin));
    assert!(!locate.all);
    assert!(locate.create);
    assert!(locate.options.unwrap().select);
}

fn query_row(
    s: &ProjectState,
    id: Id,
    index: usize,
    p: &Primitive<'_>,
    pcb: bool,
    selected: bool,
) -> eda_engine::filter::Row {
    use eda_engine::filter::Row;
    let mut r = Row::new(p.kind, p.points.first().copied());
    r.flag("Selected", selected);
    if !p.name.is_empty() {
        r.text("Name", &p.name)
    }
    if pcb {
        if let Some(f) = s.footprints.footprints.iter().find(|f| f.id == id) {
            r.text("Footprint", &f.name);
            r.text("FootprintId", id.to_string());
            if let Some(land) = f.pads.get(index) {
                r.land(land, land.frame.angle(0, false))
            } else if p.kind == "Hole" {
                r.length("HoleDiameter", p.size.0)
            } else {
                if p.size.0 > 0 {
                    r.length("Width", p.size.0)
                }
                if p.size.1 > 0 {
                    r.length("Height", p.size.1)
                }
            }
        }
        if !p.layer.is_empty() {
            let name = match p.layer.as_str() {
                "Top" => "Top Layer",
                "Bottom" => "Bottom Layer",
                n => n,
            };
            r.text("Layer", name);
            if name == "Multi-Layer" {
                r.spans = vec!["Top Layer".into(), "Bottom Layer".into()]
            }
        }
    } else {
        r.text("PinName", &p.layer);
        if let Some(sym) = s.symbols.symbols.iter().find(|f| f.id == id) {
            r.text("Symbol", &sym.name);
            r.text("SymbolId", id.to_string())
        }
    }
    r
}
type Hit = (Id, usize, String);
struct QueryResult {
    revision: u64,
    origin: Id,
    whole: bool,
    hits: Vec<Hit>,
    options: query_panel::Options,
}
impl Browser {
    pub(in crate::desktop::ui) fn query_idle(&self) -> bool {
        !self.locate.picking
            && !self.locate.open
            && self.locate.reference.is_none()
            && self.magnify.is_none()
    }
    pub(in crate::desktop::ui) fn has_selection(&self) -> bool {
        !self.details.selected.is_empty()
    }
    pub(in crate::desktop::ui) fn take_expression(
        &mut self,
    ) -> Option<(String, query_panel::Options, usize)> {
        self.locate.transfer.take()
    }
    pub(in crate::desktop::ui) fn clear_query(&mut self) {
        self.filter.applied = None;
        self.filter.cleared = false;
        self.filter.query = false;
        self.locate.applied = None;
        self.locate.query = None;
    }
    pub(in crate::desktop::ui) fn query_layers(
        &self,
        s: &ProjectState,
        whole: bool,
    ) -> Vec<(String, String)> {
        let mut names = std::collections::BTreeSet::from([
            String::from("Top Layer"),
            String::from("Bottom Layer"),
        ]);
        for f in s
            .footprints
            .footprints
            .iter()
            .filter(|f| whole || Some(f.id) == self.entries.active)
        {
            for item in geometry::items(s, f.id, true) {
                match item.layer.as_str() {
                    "Top" => {
                        names.insert("Top Layer".into());
                    }
                    "Bottom" => {
                        names.insert("Bottom Layer".into());
                    }
                    "Multi-Layer" => {
                        names.extend([
                            "Top Layer".into(),
                            "Bottom Layer".into(),
                            "Multi-Layer".into(),
                        ]);
                    }
                    "" => (),
                    _ => {
                        names.insert(item.layer);
                    }
                }
            }
        }
        names
            .into_iter()
            .map(|n| {
                let expr = format!("ExistsOnLayer({})", eda_engine::filter::quoted(&n));
                (n, expr)
            })
            .collect()
    }
    fn query_rows(
        &self,
        s: &ProjectState,
        pcb: bool,
        origin: Id,
        whole: bool,
    ) -> Vec<(Hit, eda_engine::filter::Row)> {
        let mut rows = vec![];
        for owner in entries(s, pcb, &HashSet::new()) {
            if !whole && owner.key != origin {
                continue;
            }
            for (i, p) in geometry::items(s, owner.key, pcb).iter().enumerate() {
                if self.filter.excluded.contains(p.kind) {
                    continue;
                }
                let r = query_row(
                    s,
                    owner.key,
                    i,
                    p,
                    pcb,
                    self.entries.active == Some(owner.key) && self.details.selected.contains(&i),
                );
                rows.push((
                    (
                        owner.key,
                        i,
                        format!("{} · {} {} · {}", owner.cells[0], p.kind, p.name, i + 1),
                    ),
                    r,
                ));
            }
        }
        rows
    }
    pub(in crate::desktop::ui) fn apply_query(
        &mut self,
        s: &ProjectState,
        pcb: bool,
        q: &eda_engine::filter::Query,
        options: query_panel::Options,
        whole: bool,
        subset: usize,
    ) -> Result<(), String> {
        let origin = self.entries.active.ok_or("Choose a library definition")?;
        self.sync(s, origin, pcb);
        let revision = if pcb {
            s.footprints.revision
        } else {
            s.symbols.revision
        };
        let hits = self
            .query_rows(s, pcb, origin, whole)
            .into_iter()
            .filter_map(|(h, row)| {
                let selected = h.0 == origin && self.details.selected.contains(&h.1);
                ((subset == 0 || (subset == 1) == selected)
                    && q.matches(&row, s.manifest.exact_names()))
                .then_some(h)
            })
            .collect::<Vec<_>>();
        self.clear_query();
        self.locate.query = Some(QueryResult {
            revision,
            origin,
            whole,
            hits,
            options,
        });
        self.restore_query(origin, revision);
        Ok(())
    }
    fn restore_query(&mut self, id: Id, revision: u64) {
        let Some(q) = &self.locate.query else { return };
        if q.revision != revision {
            self.locate.query = None;
            return;
        }
        if !q.whole && q.origin != id {
            return;
        }
        let options = q.options;
        let ids = q
            .hits
            .iter()
            .filter_map(|(owner, i, _)| (*owner == id).then_some(*i))
            .collect::<HashSet<_>>();
        if options.clear || options.display == query_panel::Display::Mask {
            self.details.selected.retain(|i| ids.contains(i))
        }
        if options.select {
            self.details.selected.extend(&ids);
            self.details.selected.sort_unstable();
            self.details.selected.dedup();
        }
        self.details.active = self.details.selected.first().copied();
        self.details.reveal = true;
        self.filter.mode = match options.display {
            query_panel::Display::Mask => 1,
            query_panel::Display::Dim => 2,
            _ => 0,
        };
        self.filter.query = true;
        self.filter.cleared = false;
        self.zoom_to = options.zoom && !ids.is_empty();
        self.filter.applied = Some(ids);
    }
    pub(in crate::desktop::ui) fn query_summary(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        pcb: bool,
    ) {
        ui.weak("Only addressable library rows. Internal geometry has no separate IDs.");
        let revision = if pcb {
            s.footprints.revision
        } else {
            s.symbols.revision
        };
        let Some(hits) = self
            .locate
            .query
            .as_ref()
            .filter(|q| {
                q.revision == revision && (q.whole || Some(q.origin) == self.entries.active)
            })
            .map(|q| &q.hits)
            .or_else(|| {
                self.locate
                    .applied
                    .as_ref()
                    .filter(|a| {
                        a.revision == revision
                            && (a.all
                                || Some(a.origin) == self.entries.active
                                || a.hits.iter().any(|h| Some(h.0) == self.entries.active))
                    })
                    .map(|a| &a.hits)
            })
        else {
            ui.weak("Not filtered");
            return;
        };
        ui.strong(format!(
            "{} passing · {} selected here",
            hits.len(),
            self.details.selected.len()
        ));
        let mut follow = None;
        egui::ScrollArea::vertical()
            .id_salt("query results")
            .max_height(98.)
            .show(ui, |ui| {
                for (id, index, name) in hits {
                    if ui.link(name).clicked() {
                        follow = Some((*id, *index))
                    }
                }
            });
        if let Some((id, i)) = follow {
            self.entries.mask.clear();
            self.collapsed.clear();
            self.select(id);
            let rows = self.sync(s, id, pcb);
            self.details.selected = vec![i];
            self.details.active = Some(i);
            self.details.reveal = true;
            self.entries.reveal = true;
            if let Some(&pt) = rows.get(i).and_then(|p| p.points.first()) {
                self.locate.jump(pt)
            }
        }
    }
}

#[test]
fn filter_follows_only_its_definition_and_revision() {
    let mut s = eda_engine::fixture::power_io();
    for pcb in [false, true] {
        let mut browser = Browser::default();
        let keys = entries(&s, pcb, &HashSet::new())
            .into_iter()
            .filter(|e| !geometry::items(&s, e.key, pcb).is_empty())
            .map(|e| e.key)
            .collect::<Vec<_>>();
        assert!(keys.len() >= 2);
        let (a, b) = (keys[0], keys[1]);
        let q =
            eda_engine::filter::Query::parse(if pcb { "IsPad" } else { "IsPin" }, true).unwrap();
        let options = query_panel::Options {
            select: true,
            clear: true,
            display: query_panel::Display::Mask,
            ..Default::default()
        };
        browser.select(a);
        browser.apply_query(&s, pcb, &q, options, false, 0).unwrap();
        assert!(!browser.details.selected.is_empty());
        browser.select(b);
        browser.sync(&s, b, pcb);
        assert!(!browser.filter.query && browser.details.selected.is_empty());
        browser.apply_query(&s, pcb, &q, options, true, 0).unwrap();
        browser.select(a);
        let items = browser.sync(&s, a, pcb);
        let expected = items
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind == if pcb { "Pad" } else { "Pin" })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        assert_eq!(browser.details.selected, expected);
        browser
            .apply_query(
                &s,
                pcb,
                &eda_engine::filter::Query::parse("False", true).unwrap(),
                options,
                true,
                0,
            )
            .unwrap();
        assert!(!browser.filter.allowed(0) && browser.details.selected.is_empty());
        if pcb {
            s.footprints.revision += 1
        } else {
            s.symbols.revision += 1
        }
        browser.sync(&s, a, pcb);
        assert!(browser.locate.query.is_none() && browser.filter.allowed(0))
    }
}

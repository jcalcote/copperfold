//! One scope identity per selection, including repeated class members.
use super::*;
use eda_model::Layer;
const INVALID: Color32 = Color32::from_rgb(255, 100, 95);
pub(super) struct WidthRow {
    pub id: Id,
    name: String,
    storage: [Id; 3],
    own: req::Width,
    fallback: [Option<(i64, String)>; 3],
    error: Option<String>,
    layers: Vec<(Layer, WidthRow)>,
}
impl WidthRow {
    pub fn new(
        s: &ProjectState,
        rows: &[Constraint],
        id: Id,
        name: &str,
        class: Option<&Group>,
    ) -> Self {
        let mut row = Self::on(s, rows, id, name, class, None);
        if req::Stack::linked(s).is_none() {
            return row;
        }
        let b = &s.pcb.board;
        for l in b.layers().into_iter().filter(|l| b.signal(*l)) {
            let layer = Self::on(s, rows, id, name, class, Some(l));
            if let Some(e) = &layer.error {
                row.error = Some(format!("{} · {e}", b.title(l)));
            }
            row.layers.push((l, layer));
        }
        row
    }
    fn on(
        s: &ProjectState,
        rows: &[Constraint],
        id: Id,
        name: &str,
        class: Option<&Group>,
        layer: Option<Layer>,
    ) -> Self {
        let project = id == s.manifest.id;
        let net = !project && class.is_none();
        let scope = rows
            .iter()
            .find(|r| r.scope_id == id && r.rule_id == req::GROUP)
            .and_then(req::group)
            .unwrap_or_default();
        let mut own = scope.local(layer);
        let mut storage = [id; 3];
        let mut fallback = req::project_cells(rows, layer);
        let min = req::inherited_minimum(
            s,
            if net { name } else { "" },
            fallback[0].as_ref().map(|x| x.0),
        );
        if fallback[0].as_ref().is_none_or(|x| x.0 != min) {
            fallback[0] = Some((min, "default".into()));
        }
        let mut error = None;
        let cells = if net {
            req::scoped_on(rows, id, layer)
        } else {
            Ok(scope.contributions(rows, layer))
        };
        match cells {
            Err(e) => error = Some(e),
            Ok(cells) => {
                for (f, c) in fallback.iter_mut().zip(cells) {
                    if c.is_some() {
                        *f = c;
                    }
                }
            }
        }
        let legacy = if project {
            Some(id)
        } else if net {
            s.pcb.nets.iter().find(|n| n.name == name).map(|n| n.id)
        } else {
            None
        };
        for (i, key) in WIDTH.into_iter().enumerate() {
            if let Some(c) = rows
                .iter()
                .find(|r| Some(r.scope_id) == legacy && r.rule_id == key)
                && let Some(v) = req::number(c)
            {
                if layer.is_none() {
                    own[i] = Some(v);
                    storage[i] = c.scope_id;
                } else {
                    fallback[i] = Some((v, name.into()));
                }
            }
        }
        let mut out = Self {
            id,
            name: name.into(),
            storage,
            own,
            fallback,
            error,
            layers: Vec::new(),
        };
        if !req::valid_width(out.values()) {
            out.error = Some("Use positive widths with Min ≤ Preferred ≤ Max".into());
        }
        out
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    fn values(&self) -> req::Width {
        std::array::from_fn(|i| self.own[i].or_else(|| self.fallback[i].as_ref().map(|x| x.0)))
    }
    fn cells(&self, ui: &mut egui::Ui, source: &mut Source, summary: bool) {
        for (i, key) in WIDTH.into_iter().enumerate() {
            if summary && (source.defaults || self.own[i].is_some()) {
                let mut values = self
                    .layers
                    .iter()
                    .map(|(_, r)| r.values()[i])
                    .collect::<Vec<_>>();
                values.sort();
                values.dedup();
                let show = |v: Option<i64>| v.map_or("—".into(), |n| length(n, source.mm));
                if values.len() > 1 {
                    source.studio.range = Some(format!(
                        "{}–{}",
                        show(values[0]),
                        show(*values.last().unwrap())
                    ));
                } else if values.first().is_some_and(|x| *x != self.values()[i]) {
                    source.studio.range = Some(show(values[0]));
                }
            }
            source.cell(
                ui,
                self.storage[i],
                key,
                self.own[i],
                self.fallback[i].clone(),
                Some((self.id, self.error.is_some())),
            );
        }
    }
    pub fn detail(
        &self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        source: &mut Source,
        rows: &[Constraint],
    ) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "{} · Width ({})",
                self.name,
                if source.mm { "mm" } else { "mil" }
            ));
            if source.studio.stack.is_some() {
                let ids = source.targets(self.id);
                ui.add_enabled_ui(
                    source.edit.as_ref().is_none_or(|c| c.text == c.initial),
                    |ui| source.studio.detail(ui, &ids, source.mm),
                );
            }
            if let Some(error) = &self.error {
                ui.colored_label(INVALID, error);
            }
        });
        egui::ScrollArea::both()
            .id_salt("width details")
            .max_height((ui.available_height() - 35.).max(60.))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(280.);
                        egui::Grid::new("width detail")
                            .min_col_width(86.)
                            .show(ui, |ui| {
                                for k in ["Min Width", "Preferred Width", "Max Width"] {
                                    ui.strong(k);
                                }
                                ui.end_row();
                                self.cells(ui, source, true);
                                ui.end_row();
                            });
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(278., 72.), egui::Sense::hover());
                        let painter = ui.painter();
                        let color = Color32::from_rgb(227, 179, 55);
                        for (i, h) in [9., 21., 37.].into_iter().enumerate() {
                            let center = rect.left_center() + egui::vec2(46. + 92. * i as f32, 0.);
                            painter.rect_filled(
                                egui::Rect::from_center_size(center, egui::vec2(92., h)),
                                0.,
                                color,
                            );
                            for sign in [-1., 1.] {
                                let y = sign * h / 2.;
                                painter.line_segment(
                                    [center + egui::vec2(-18., y), center + egui::vec2(18., y)],
                                    egui::Stroke::new(0.8, Color32::WHITE),
                                );
                                painter.arrow(
                                    center + egui::vec2(0., sign * 34.),
                                    egui::vec2(0., y - sign * 34.),
                                    egui::Stroke::new(1., Color32::WHITE),
                                );
                            }
                        }
                    });
                    if self.layers.is_empty() {
                        ui.weak("Link a PCB to edit signal-layer widths.");
                        return;
                    }
                    egui::Grid::new("width layers")
                        .striped(true)
                        .show(ui, |ui| {
                            for label in [
                                "Values by Layer",
                                "Min Width",
                                "Preferred Width",
                                "Max Width",
                            ] {
                                ui.strong(label);
                            }
                            ui.end_row();
                            for (l, row) in &self.layers {
                                ui.horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(9., 9.),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(rect, 1., pcb_copper_color(*l));
                                    ui.label(s.pcb.board.title(*l));
                                });
                                if source.studio.stack.is_some() {
                                    source.studio.drawing = Some(*l);
                                    row.cells(ui, source, false);
                                    source.studio.drawing = None;
                                } else {
                                    for v in row.values() {
                                        ui.label(v.map_or("—".into(), |v| length(v, source.mm)));
                                    }
                                }
                                ui.end_row();
                            }
                            if let Some(net) = s.pcb.nets.iter().find(|n| n.name == self.name)
                                && !rows
                                    .iter()
                                    .any(|r| r.scope_kind == "class" && r.scope_id == self.id)
                            {
                                let base = eda_engine::checks::constraints(s);
                                for (l, _) in &self.layers {
                                    ui.weak(format!("PCB · {}", s.pcb.board.title(*l)))
                                        .on_hover_text(
                                            "Transferred widths before PCB-local overrides",
                                        );
                                    for v in
                                        eda_engine::checks::applied_on(s, net.id, &base, Some(*l))
                                    {
                                        ui.weak(v.map_or("—".into(), |v| length(v, source.mm)));
                                    }
                                    ui.end_row();
                                }
                            }
                        });
                });
            });
    }
}
impl Source {
    pub fn targets(&self, id: Id) -> Vec<Id> {
        if !self.selected.contains(&id) {
            return vec![id];
        }
        let mut ids = self.selected.iter().copied().collect::<Vec<_>>();
        ids.sort();
        ids
    }
    fn scope_menu(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        pending: bool,
        nets: &BTreeMap<Id, String>,
    ) {
        let ids = self.targets(id);
        if nets.contains_key(&id) && ui.button("Cross Probe").clicked() {
            self.rows.probe = Some(id);
            ui.close();
        }
        if pending {
            return;
        }
        self.studio.menu(ui, &ids);
        if ids.iter().all(|id| nets.contains_key(id)) {
            ui.menu_button("Classes", |ui| {
                ui.menu_button("Add Selected to Class", |ui| {
                    if ui.button("New Class").clicked() {
                        self.edit = None;
                        self.focus_class = true;
                        self.class = Some((
                            Id::new_v4(),
                            Group {
                                nets: ids,
                                ..Default::default()
                            },
                        ));
                        ui.close();
                    }
                });
            });
        }
    }
    pub fn physical_grid(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        rows: &[Constraint],
        nets: &BTreeMap<Id, String>,
        pending: bool,
    ) {
        let project = s.manifest.id;
        let query = self.filter.trim().to_lowercase();
        let scopes = &self.studio.scopes;
        let visible = |id: &Id| {
            let g = &scopes[id].group;
            g.name.to_lowercase().contains(&query)
                && (!self.studio.custom || !g.empty() || !g.comment.is_empty())
        };
        let mut list = Vec::new();
        if visible(&project) {
            list.push((project, false));
        }
        if !self.studio.collapsed || !query.is_empty() {
            for (&id, scope) in scopes
                .iter()
                .filter(|(id, s)| s.kind == "class" && visible(id))
            {
                list.push((id, false));
                if self.expanded.contains(&id) {
                    let mut members = scope
                        .group
                        .nets
                        .iter()
                        .filter(|n| nets.contains_key(n) && visible(n))
                        .copied()
                        .collect::<Vec<_>>();
                    members.sort_by_key(|n| &nets[n]);
                    list.extend(members.into_iter().map(|n| (n, true)));
                }
            }
            let mut sorted = nets
                .keys()
                .filter(|n| visible(n))
                .copied()
                .collect::<Vec<_>>();
            sorted.sort_by_key(|n| &nets[n]);
            list.extend(sorted.into_iter().map(|n| (n, false)));
        }
        let ids = list.iter().map(|r| r.0).collect::<HashSet<_>>();
        let old = self.selected.len();
        self.selected.retain(|id| ids.contains(id));
        if old != self.selected.len() {
            self.rows.changed = true;
            self.studio.anchor = None;
        }
        if self
            .active
            .as_ref()
            .is_some_and(|(id, key)| WIDTH.contains(&key.as_str()) && !ids.contains(id))
            && !pending
        {
            self.edit = None;
            self.active = None;
        }
        for label in [
            "Scope",
            "Constraint Set",
            "Min Width",
            "Preferred Width",
            "Max Width",
            "Via Style · Diameter",
            "Hole",
        ] {
            ui.strong(label);
        }
        ui.end_row();
        if !ui.input(|i| i.pointer.primary_down()) {
            self.studio.dragging = false;
        }
        for (index, &(id, child)) in list.iter().enumerate() {
            let scope = self.studio.scopes[&id].clone();
            let g = &scope.group;
            let class = scope.kind == "class";
            let selected = self.selected.contains(&id);
            let r = ui
                .horizontal(|ui| {
                    if id == project || class {
                        let open = if class {
                            self.expanded.contains(&id)
                        } else {
                            !self.studio.collapsed
                        };
                        let disclosure = ui.add_enabled(
                            !pending,
                            egui::Button::new("").min_size(egui::vec2(15., 15.)).small(),
                        );
                        let center = disclosure.rect.center();
                        let points = if open {
                            [(-4., -2.), (4., -2.), (0., 3.)]
                        } else {
                            [(-2., -4.), (-2., 4.), (3., 0.)]
                        };
                        ui.painter().add(egui::Shape::convex_polygon(
                            points.map(|(x, y)| center + egui::vec2(x, y)).to_vec(),
                            Color32::LIGHT_GRAY,
                            egui::Stroke::NONE,
                        ));
                        if disclosure.clicked() {
                            if !class {
                                self.studio.collapsed = open;
                            } else if !self.expanded.insert(id) {
                                self.expanded.remove(&id);
                            }
                        }
                    }
                    if child {
                        ui.add_space(14.);
                    }
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(10., 10.), egui::Sense::hover());
                    if class || id == project {
                        ui.painter().rect_stroke(
                            rect,
                            1.,
                            egui::Stroke::new(1.5, Color32::LIGHT_GREEN),
                            egui::StrokeKind::Inside,
                        );
                    } else {
                        ui.painter().line_segment(
                            [rect.left_bottom(), rect.right_top()],
                            egui::Stroke::new(2., Color32::LIGHT_BLUE),
                        );
                    }
                    let label = if child {
                        format!("    - {}", g.name)
                    } else {
                        g.name.clone()
                    };
                    let r = ui.add(
                        egui::Button::new(label)
                            .selected(selected)
                            .frame(selected)
                            .sense(egui::Sense::click_and_drag()),
                    );
                    if class
                        && ui
                            .add_enabled(!pending, egui::Button::new("Members…").small())
                            .clicked()
                    {
                        self.edit = None;
                        self.class = Some((id, g.clone()));
                    }
                    r
                })
                .inner;
            if self.rows.scroll && selected {
                r.scroll_to_me(Some(egui::Align::Center));
                self.rows.scroll = false;
            }
            if !pending {
                if r.drag_started() {
                    self.studio.dragging = true;
                    self.studio.anchor = Some(index);
                }
                let drag = self.studio.dragging && r.contains_pointer();
                if r.clicked() || r.drag_started() || drag {
                    let m = ui.input(|i| i.modifiers);
                    if drag || m.shift {
                        let anchor = self.studio.anchor.unwrap_or(index).min(list.len() - 1);
                        self.selected = list[anchor.min(index)..=anchor.max(index)]
                            .iter()
                            .map(|r| r.0)
                            .collect();
                    } else {
                        self.studio.anchor = Some(index);
                        if !m.command {
                            self.selected.clear();
                        }
                        if !self.selected.insert(id) {
                            self.selected.remove(&id);
                        }
                    }
                    self.edit = None;
                    self.rows.changed = true;
                    self.active = self.selected.contains(&id).then(|| (id, WIDTH[1].into()));
                    self.studio.active_layer = None;
                }
            }
            if s.manifest.managed() == Some(true) {
                r.context_menu(|ui| self.scope_menu(ui, id, pending, nets));
            }
            let set = g.set.and_then(|k| self.studio.sets.get(&k));
            let title = set.map_or("—".to_owned(), |set| set.name.clone());
            let link = ui.add_sized([110., 20.], egui::Button::new(title).frame(false));
            let border = egui::Stroke::new(0.5, Color32::from_gray(86));
            ui.painter()
                .line_segment([link.rect.left_top(), link.rect.left_bottom()], border);
            if s.manifest.managed() == Some(true) {
                link.context_menu(|ui| self.scope_menu(ui, id, pending, nets));
                if link.clicked() && !pending {
                    self.edit = None;
                    self.active = Some((id, WIDTH[1].into()));
                    if !selected {
                        self.selected = HashSet::from([id]);
                    }
                }
            }
            WidthRow::new(s, rows, id, &g.name, class.then_some(g)).cells(ui, self, true);
            if id == project {
                for key in ["VIA_DIAMETER_PREFERRED", "VIA_DRILL_PREFERRED"] {
                    let v = rows
                        .iter()
                        .find(|c| c.scope_kind == "project" && c.rule_id == key)
                        .and_then(req::number);
                    self.cell(ui, id, key, v, None, None);
                }
            }
            ui.end_row();
        }
        for c in rows
            .iter()
            .filter(|c| c.scope_kind == "source_net" && !nets.contains_key(&c.scope_id))
        {
            ui.colored_label(Color32::ORANGE, "Missing net · review");
            ui.label(&c.value);
            ui.end_row();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn member_override_equal_to_class_survives_changes_until_cleared() {
        let mut s = eda_engine::fixture::power_io();
        s.manifest.set_workflow(true);
        let nets = req::nets(&s);
        let member = |name: &str| *nets.iter().find(|(_, n)| *n == name).unwrap().0;
        let vin = member("VIN12");
        let gnd = member("GND");
        let class = Id::new_v4();
        let mm = |v: &str| parse_length(v, Unit::Millimeter).unwrap();
        let group = Group {
            name: "Power".into(),
            nets: vec![vin, gnd],
            width: ["0.25", "0.50", "0.50"].map(|v| Some(mm(v))),
            ..Default::default()
        };
        let mut d = Draft::default();
        d.load(vec![group.row(class, false)], 1, nets);
        let mut source = Source {
            page: 1,
            mm: true,
            defaults: true,
            ..Default::default()
        };
        let set = |source: &mut Source,
                   d: &mut Draft<Vec<Constraint>>,
                   id,
                   key: usize,
                   initial: &str,
                   text: &str| {
            let before = d.value.clone();
            source.active = Some((id, WIDTH[key].into()));
            source.edit = Some(Cell {
                scope: id,
                rule: WIDTH[key].into(),
                initial: initial.into(),
                text: text.into(),
                mm: true,
                focus: false,
                error: String::new(),
                history: None,
            });
            assert!(source.commit(&mut d.value, s.manifest.id, &d.nets));
            d.edit(before);
        };
        set(&mut source, &mut d, vin, 1, "", "0.5");
        set(&mut source, &mut d, class, 1, "0.5", "0.45");
        set(&mut source, &mut d, vin, 0, "", "0.30");
        let row =
            |d: &Draft<Vec<Constraint>>, id| WidthRow::new(&s, &d.value, id, &d.nets[&id], None);
        assert_eq!(
            row(&d, vin).values(),
            ["0.30", "0.50", "0.50"].map(|v| Some(mm(v)))
        );
        assert_eq!(row(&d, gnd).values()[1], Some(mm("0.45")));
        set(&mut source, &mut d, vin, 1, "0.5", "0.51");
        assert!(row(&d, vin).error.is_some());
        assert!(req::replace(&mut s.clone(), d.value.clone()).is_err());
        d.history(false);
        assert!(row(&d, vin).error.is_none());
        d.history(true);
        assert!(row(&d, vin).error.is_some());
        set(&mut source, &mut d, vin, 1, "0.51", "");
        assert_eq!(row(&d, vin).own, [Some(mm("0.30")), None, None]);
        assert_eq!(row(&d, vin).values()[1], Some(mm("0.45")));
        req::replace(&mut s.clone(), d.value).unwrap();
    }
}

//! PCB Physical spreadsheet. Addresses survive ordering, filtering and scrolling.
//! A pending entry belongs to one address, never to a visual row number.
use super::*;
use eda_model::RuleSettings;

const HEADINGS: [&str; 4] = ["Min width", "Preferred", "Max width", "Clearance"];
#[derive(Clone, Copy, PartialEq, Eq)]
struct Address {
    net: Id,
    layer: Layer,
    col: usize,
}
struct Entry {
    at: Address,
    initial: String,
    text: String,
    mm: Option<bool>,
    focus: bool,
}
#[derive(Default)]
pub(super) struct Cells {
    active: Option<Address>,
    edit: Option<Entry>,
    custom: bool,
    copied: Option<Microns>,
    drag: Option<(Address, f32)>,
}

pub(super) fn units(mm: Option<bool>) -> &'static str {
    match mm {
        Some(true) => "mm",
        Some(false) => "mil",
        None => "µm",
    }
}
pub(super) fn parse(text: &str, mm: Option<bool>) -> Option<Microns> {
    Microns::parse(text, units(mm)).filter(|v| v.valid())
}

struct Value {
    exact: Option<Microns>,
    source: Option<usize>,
    local: bool,
    default: bool,
    custom: bool,
    label: String,
    owner: String,
}
impl Value {
    fn um(&self) -> Option<Microns> {
        self.exact
    }
    fn text(&self, mm: Option<bool>) -> String {
        self.um().map_or_else(|| "+".into(), |v| display(v, mm))
    }
}
struct Row {
    values: [Value; 4],
    conflict: Option<String>,
}
impl Row {
    fn new(s: &ProjectState, base: &RuleSettings, net: Id, layer: Layer) -> Self {
        let p = &s.pcb.board.routing;
        let r = eda_engine::checks::physical::resolve(s, net, layer.bit(), base);
        let v = &r.settings;
        let values = [
            Some(v.default_track_width),
            v.preferred_track_width,
            v.maximum_track_width,
            Some(v.copper_clearance),
        ];
        let applied =
            eda_engine::requirements::scoped_on(&s.pcb.applied_constraints, net, Some(layer))
                .unwrap_or_default();
        let inherited = eda_engine::checks::applied_on(s, net, base, Some(layer));
        let cells = std::array::from_fn(|col| {
            let native = values[col];
            let source = if col == 3 {
                r.clearance
            } else {
                r.sources[0][col]
            };
            let mut local = false;
            let mut custom = false;
            let mut default = false;
            let (mut label, mut owner, stored) = if let Some(i) = source {
                let rule = &p.rules[i];
                local = rule.set.is_none() && rule.local_cell(net, layer);
                custom = rule.net == Some(net);
                let kind = if local {
                    "Local"
                } else if custom {
                    "Net"
                } else if rule.class.is_some() {
                    "Class"
                } else {
                    "Shared"
                };
                let raw = if col == 3 {
                    rule.clearance
                } else {
                    rule.width.unwrap()[col]
                };
                (
                    format!("{kind} #{}", i + 1),
                    match p.group(rule.set) {
                        Some(set) => format!(
                            "{kind} #{} {} · {} · Edit under All Rules",
                            i + 1,
                            rule.name,
                            set.name
                        ),
                        None => format!("{kind} #{} {}", i + 1, rule.name),
                    },
                    raw.map(Microns::native),
                )
            } else if let Some(Some((n, name))) = applied.get(col) {
                custom = s.pcb.applied_constraints.iter().any(|c| {
                    (c.scope_kind == "net"
                        && c.scope_id == net
                        && c.rule_id == eda_engine::requirements::WIDTH[col])
                        || (c.scope_kind == "source_net"
                            && eda_engine::requirements::group(c).is_some_and(|g| {
                                g.nets.contains(&net)
                                    && g.contributions(&s.pcb.applied_constraints, Some(layer))[col]
                                        .is_some()
                            }))
                });
                let kind = if custom { "Source net" } else { "Source class" };
                (kind.into(), format!("{kind} · {name}"), Some(*n))
            } else {
                default = true;
                (
                    "Inherited".into(),
                    "Inherited · project".into(),
                    inherited.get(col).copied().flatten(),
                )
            };
            if let Some(n) = native {
                let profile = p.profile().filter(|f| match col {
                    0 | 1 => f.width.native() == n,
                    3 => f.clearance.native() == n,
                    _ => false,
                });
                if stored.is_some_and(|v| v < n)
                    || (col == 3 && source.is_none() && profile.is_some())
                {
                    let floor = if let Some(f) = profile {
                        format!("profile {}", f.name)
                    } else if col == 1 {
                        r.sources[0][0].map_or("inherited minimum".into(), |i| {
                            format!("minimum #{} {}", i + 1, p.rules[i].name)
                        })
                    } else {
                        "project minimum".into()
                    };
                    if let Some(raw) = stored {
                        owner.push_str(&format!(
                            " ({} mm)",
                            super::super::requirements::length(raw, true)
                        ));
                    }
                    owner.push_str(&format!(" → {floor}"));
                    label.push_str(" ↑");
                    default = false;
                }
            }
            Value {
                exact: if col == 3 {
                    Some(r.gap)
                } else {
                    r.sizes[0][col]
                },
                source,
                local,
                default,
                custom,
                label,
                owner,
            }
        });
        Self {
            values: cells,
            conflict: r.conflict.map(|(_, reason)| reason),
        }
    }
}
impl Editor {
    pub(in crate::desktop::ui) fn cancel_cell(&mut self) {
        self.pair = None;
        self.report_pair = None;
        self.cells.edit = None;
        self.cells.drag = None;
    }
    pub(in crate::desktop::ui) fn pending_cell(&self) -> bool {
        self.pair.is_some()
            || self
                .cells
                .edit
                .as_ref()
                .is_some_and(|e| e.initial != e.text)
    }
    pub(in crate::desktop::ui) fn view_options(&mut self, ui: &mut egui::Ui) {
        let mut show = !self.hide_defaults;
        ui.checkbox(&mut show, "Show Default Values");
        self.hide_defaults = !show;
        ui.checkbox(&mut self.cells.custom, "Show Only Object Custom Values");
    }

    fn entry(&mut self, ui: &mut egui::Ui, s: &ProjectState, base: &RuleSettings, p: &mut Policy) {
        let Some(e) = &mut self.cells.edit else {
            ui.small("Click or drag a cell · Enter sets a value · Esc cancels · Right-click for Copy, Paste or Reset");
            return;
        };
        let a = e.at;
        let Some(net) = s.pcb.nets.iter().find(|n| n.id == a.net) else {
            self.cancel_cell();
            return;
        };
        if e.mm != self.mm && e.text == e.initial && !e.text.is_empty() {
            let row = Row::new(s, base, a.net, a.layer);
            e.text = row.values[a.col].text(self.mm);
            e.initial = e.text.clone();
            e.mm = self.mm;
        } else if e.text.is_empty() {
            e.mm = self.mm;
        }
        let mut set = false;
        let mut cancel = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!(
                "{} · {} · {}",
                net.name,
                s.pcb.board.title(a.layer),
                HEADINGS[a.col]
            ));
            let r = ui.add(
                egui::TextEdit::singleline(&mut e.text)
                    .id_salt(("width-entry", a.net, a.layer.bit(), a.col))
                    .desired_width(105.),
            );
            if e.focus {
                r.request_focus();
                let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(e.text.chars().count()),
                    )));
                state.store(ui.ctx(), r.id);
                e.focus = false;
            }
            ui.label(units(e.mm));
            let parsed = parse(&e.text, e.mm);
            set = ui
                .add_enabled(parsed.is_some(), egui::Button::new("Set"))
                .clicked()
                || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            cancel =
                ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
            if let Some(n) = parsed {
                ui.small(format!("Stores {n} µm · this layer only"));
            } else {
                ui.colored_label(Color32::ORANGE, "Enter 0.001–100000 µm, mm or mil");
            }
        });
        if cancel {
            self.cancel_cell();
        } else if set && let Some(n) = parse(&e.text, e.mm) {
            if e.initial != e.text {
                let row = Row::new(s, base, a.net, a.layer);
                scoped_cell(p, a.net, a.layer, a.col, row.values[a.col].source, Some(n));
            }
            self.cancel_cell();
        }
    }
}

impl Editor {
    fn activate(&mut self, a: Address) {
        self.net = Some(a.net);
        self.layer = Some(a.layer);
        self.cells.active = Some(a);
        self.cells.edit = None;
    }
    fn cell(&mut self, ui: &mut egui::Ui, p: &mut Policy, a: Address, v: &Value, detail: bool) {
        let selected = self.cells.active == Some(a);
        let hidden =
            !detail && ((self.hide_defaults && v.default) || (self.cells.custom && !v.custom));
        let um = v.um().filter(|n| n.valid());
        let primary = egui::PointerButton::Primary;
        let text = if let Some((at, delta)) = self.cells.drag
            && at == a
            && let Some(n) = um
        {
            let next = n.nm() as i64 + delta.round() as i64 * 1000;
            if (1..=100000000).contains(&next) {
                display(Microns::from_nm(next as u64).unwrap(), self.mm)
            } else {
                format!("{} µm", next as f64 / 1000.)
            }
        } else if hidden {
            "+".to_owned()
        } else {
            v.text(self.mm)
        };
        let mut edit = None;
        let mut start = None;
        ui.vertical(|ui| {
            let r = ui
                .add_sized(
                    [94., 21.],
                    egui::Button::new(&text)
                        .selected(selected)
                        .sense(egui::Sense::click_and_drag()),
                )
                .on_hover_text(&v.owner);
            if detail || !hidden {
                ui.weak(&v.label).on_hover_text(&v.owner);
            }
            if r.clicked() {
                self.activate(a);
                start = Some(if hidden || um.is_none() {
                    String::new()
                } else {
                    text.clone()
                });
            }
            if r.drag_started_by(primary) && !hidden && um.is_some() {
                self.activate(a);
                self.cells.drag = Some((a, 0.));
            }
            if let Some((at, delta)) = &mut self.cells.drag
                && *at == a
                && let Some(n) = um
            {
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.cells.drag = None;
                    return;
                }
                if r.dragged_by(primary) {
                    *delta += r.drag_delta().x - r.drag_delta().y;
                    if r.drag_delta() != egui::Vec2::ZERO {
                        ui.ctx().request_repaint();
                    }
                }
                if r.drag_stopped_by(primary) {
                    let next = n.nm() as i64 + delta.round() as i64 * 1000;
                    if next != n.nm() as i64 {
                        if (1..=100000000).contains(&next) {
                            edit = Some(Some(Microns::from_nm(next as u64).unwrap()));
                        } else {
                            start = Some(format!("{} µm", next as f64 / 1000.));
                        }
                    }
                    self.cells.drag = None;
                }
            }
            let keyboard = selected
                && !detail
                && self.cells.edit.is_none()
                && !ui.ctx().egui_wants_keyboard_input();
            let mut copy = keyboard && ui.input(|i| i.events.contains(&egui::Event::Copy));
            if keyboard
                && let Some(t) = ui.input(|i| {
                    i.events.iter().find_map(|e| {
                        if let egui::Event::Paste(t) = e {
                            Some(t.clone())
                        } else {
                            None
                        }
                    })
                })
            {
                if let Some(n) = parse(&t, self.mm) {
                    edit = Some(Some(n));
                } else {
                    start = Some(t);
                }
            }
            r.context_menu(|ui| {
                ui.label(&v.owner);
                copy |= ui
                    .add_enabled(um.is_some(), egui::Button::new("Copy (µm)"))
                    .clicked();
                if let Some(value) = self.cells.copied
                    && ui.button("Paste copied cell").clicked()
                {
                    edit = Some(Some(value));
                    ui.close();
                }
                if v.source
                    .and_then(|i| p.rules.get(i))
                    .is_some_and(|r| r.set.is_some())
                {
                    ui.add_enabled(false, egui::Button::new("Remove rule for this cell"))
                        .on_disabled_hover_text("Edit this set member under All Rules.");
                }
                if v.local && ui.button("Remove rule for this cell").clicked() {
                    edit = Some(None);
                    ui.close();
                }
                if self.mm.is_some() {
                    ui.menu_button("View Options", |ui| self.view_options(ui));
                }
                if copy {
                    ui.close();
                }
            });
            if copy && let Some(n) = um {
                self.cells.copied = Some(n);
                ui.ctx().copy_text(format!("{n} µm"));
            }
        });
        if let Some(t) = start {
            self.activate(a);
            self.cells.edit = Some(Entry {
                at: a,
                initial: if parse(&t, self.mm).is_some() {
                    t.clone()
                } else {
                    String::new()
                },
                text: t,
                mm: self.mm,
                focus: true,
            });
        }
        if let Some(value) = edit {
            self.activate(a);
            scoped_cell(p, a.net, a.layer, a.col, v.source, value);
        }
    }

    fn net_link(
        &mut self,
        ui: &mut egui::Ui,
        n: &eda_model::pcb::Net,
        p: &mut Policy,
        s: &ProjectState,
    ) {
        let selected = self.selected_nets.contains(&n.id);
        let r = ui
            .selectable_label(selected, format!("     {}", n.name))
            .on_hover_text(
                "Applicable Rules · Ctrl-click multiple nets, then right-click to create a class",
            );
        let center = r.rect.left_center() + egui::vec2(9., 0.);
        let color = ui.style().interact(&r).fg_stroke.color;
        let points =
            [(0., -4.), (4., 0.), (0., 4.), (-4., 0.)].map(|(x, y)| center + egui::vec2(x, y));
        ui.painter().add(egui::Shape::closed_line(
            points.to_vec(),
            egui::Stroke::new(1., color),
        ));
        if self.rows.scroll && selected {
            r.scroll_to_me(Some(egui::Align::Center));
            self.rows.scroll = false;
        }
        let managed = s.manifest.managed() == Some(true);
        let pending = self.pending_cell();
        if r.clicked() && (managed || !pending) {
            self.rows.changed = managed;
            if ui.input(|i| i.modifiers.command || i.modifiers.ctrl || i.modifiers.shift) {
                if selected {
                    self.selected_nets.retain(|id| *id != n.id);
                } else {
                    self.selected_nets.push(n.id);
                }
            } else {
                self.selected_nets = vec![n.id];
                if self.cross_mode || pending {
                    return;
                }
                self.net = Some(n.id);
                self.tab = 3;
                self.cells.active = None;
                self.cancel_cell();
            }
        }
        r.context_menu(|ui| {
            if managed && ui.button("Cross Probe").clicked() {
                self.rows.probe = Some(n.id);
                ui.close();
            }
            if pending {
                return;
            }
            if ui.button("Applicable Rules").clicked() {
                self.net = Some(n.id);
                self.tab = 3;
                self.cancel_cell();
                ui.close();
            }
            ui.menu_button("Classes", |ui| {
                ui.menu_button("Add Selected to Class", |ui| {
                    if ui.button("New Class").clicked() {
                        let mut nets = if selected {
                            self.selected_nets.clone()
                        } else {
                            vec![n.id]
                        };
                        nets.retain(|id| s.pcb.nets.iter().any(|n| n.id == *id));
                        self.class = p.classes.len();
                        p.classes.push(NetClass {
                            name: unique("Class", p.classes.iter().map(|c| c.name.clone())),
                            nets,
                        });
                        self.filter.clear();
                        self.tab = 1;
                        self.cancel_cell();
                        ui.close();
                    }
                });
            });
        });
    }

    pub(super) fn sheet(&mut self, ui: &mut egui::Ui, s: &ProjectState, p: &mut Policy) {
        let b = &s.pcb.board;
        let mut layer = self
            .layer
            .filter(|l| b.mask() & l.bit() != 0)
            .unwrap_or(b.layers()[0]);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("active layer")
                .selected_text(b.title(layer))
                .show_ui(ui, |ui| {
                    for l in b.layers() {
                        ui.selectable_value(&mut layer, l, b.title(l));
                    }
                });
            ui.label(format!("This layer only · {}", units(self.mm)));
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter nets")
                    .desired_width(145.),
            );
            if ui.button("Clear").clicked() {
                self.filter.clear();
            }
            if self.mm.is_some() {
                ui.menu_button("View Options", |ui| self.view_options(ui));
            }
        });
        if self
            .cells
            .active
            .is_some_and(|a| a.layer != layer || Some(a.net) != self.net)
        {
            self.cells.active = None;
            self.cancel_cell();
        }
        if self.layer != Some(layer) {
            self.layer = Some(layer);
            self.cells.active = None;
            self.cancel_cell();
        }
        let base = eda_engine::checks::constraints(s);
        let query = self.filter.to_lowercase();
        let mut nets: Vec<_> = s
            .pcb
            .nets
            .iter()
            .filter(|n| n.name.to_lowercase().contains(&query))
            .map(|n| (n, Row::new(s, &base, n.id, layer)))
            .filter(|(_, r)| !self.cells.custom || r.values.iter().any(|c| c.custom))
            .collect();
        nets.sort_by_key(|(n, _)| &n.name);
        if self
            .net
            .is_some_and(|id| !nets.iter().any(|(n, _)| n.id == id))
        {
            self.net = None;
            self.cells.active = None;
            self.cancel_cell();
        }
        if nets.is_empty() {
            ui.label("No matching nets · clear search or change View Options.");
            return;
        }
        self.entry(ui, s, &base, p);
        let pending = self.pending_cell();
        ui.scope(|ui| {
            let height = (ui.ctx().content_rect().height() * 0.25).max(112.);
            let scroll = egui::ScrollArea::vertical().id_salt("net rows").max_height(height);
            scroll.show(ui, |ui| {
                let grid = egui::Grid::new("effective_net_table").striped(true).min_col_width(82.);
                grid.show(ui, |ui| {
                    ui.strong("Net");
                    for h in HEADINGS {
                        ui.strong(h);
                    }
                    ui.strong("Limits");
                    ui.end_row();
                    for (n, row) in &nets {
                        self.net_link(ui,n,p,s);
                        for (col, v) in row.values.iter().enumerate() {
                            let at = Address { net: n.id, layer, col };
                            ui.add_enabled_ui(!pending,|ui| self.cell(ui, p, at, v, false));
                        }
                        if let Some(reason) = &row.conflict {
                            ui.colored_label(Color32::ORANGE, "Conflict").on_hover_text(reason);
                        } else if row.values.iter().any(|c| c.custom) {
                            ui.label("Custom");
                        } else if row.values.iter().any(|c| !c.default) {
                            ui.label("Shared");
                        } else {
                            ui.label("Inherited");
                        }
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            let Some((n, _)) = nets.iter().find(|(n, _)| Some(n.id) == self.net) else {
                ui.label("Select a width or clearance to compare layers. Net names open Applicable Rules.");
                return;
            };
            ui.add_enabled_ui(!pending,|ui|self.detail(ui, s, p, n, &base));
        });
    }

    fn detail(
        &mut self,
        ui: &mut egui::Ui,
        s: &ProjectState,
        p: &mut Policy,
        n: &eda_model::pcb::Net,
        base: &RuleSettings,
    ) {
        let b = &s.pcb.board;
        let layer = self.layer.unwrap_or(b.layers()[0]);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(132.);
                ui.strong(&n.name);
                ui.label("Width");
                let (rect, _) = ui.allocate_exact_size(egui::vec2(120., 48.), egui::Sense::hover());
                for (i, h) in [8., 20., 36.].into_iter().enumerate() {
                    let center = rect.left_center() + egui::vec2(20. + 40. * i as f32, 0.);
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(center, egui::vec2(40., h)),
                        0.,
                        pcb_copper_color(layer),
                    );
                }
                ui.small("Min     Pref     Max");
                if ui.link("Applicable Rules").clicked() {
                    self.tab = 3;
                    self.cancel_cell();
                }
            });
            egui::Grid::new("physical_layers")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Signal layer");
                    for h in HEADINGS {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for (i, l) in b.layers().into_iter().enumerate() {
                        let row = Row::new(s, base, n.id, l);
                        ui.horizontal(|ui| {
                            let (swatch, _) =
                                ui.allocate_exact_size(egui::vec2(9., 9.), egui::Sense::hover());
                            ui.painter().rect_filled(swatch, 1., pcb_copper_color(l));
                            if ui
                                .selectable_label(
                                    layer == l,
                                    format!(
                                        "{}{} {}",
                                        if layer == l { "> " } else { "" },
                                        i + 1,
                                        b.title(l)
                                    ),
                                )
                                .clicked()
                            {
                                self.activate(Address {
                                    net: n.id,
                                    layer: l,
                                    col: self.cells.active.map_or(0, |a| a.col),
                                });
                            }
                            if let Some(msg) = row.conflict {
                                ui.colored_label(Color32::ORANGE, "Conflict")
                                    .on_hover_text(msg);
                            }
                        });
                        for (col, v) in row.values.iter().enumerate() {
                            self.cell(
                                ui,
                                p,
                                Address {
                                    net: n.id,
                                    layer: l,
                                    col,
                                },
                                v,
                                true,
                            );
                        }
                        ui.end_row();
                    }
                });
        });
        let row = Row::new(s, base, n.id, layer);
        ui.horizontal_wrapped(|ui| {
            ui.strong(b.title(layer));
            for (h, v) in HEADINGS.into_iter().zip(row.values) {
                ui.small(format!("{h} · {}", v.owner));
            }
        });
        if let Some(reason) = row.conflict {
            ui.colored_label(Color32::ORANGE, reason);
        }
        ui.small(
            "Clearance is a floor. The larger limit on either net or the object pair applies.",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_entry_is_bounded_and_preserves_clipboard_units() {
        for bad in [
            "",
            " ",
            "+1",
            "-10",
            "NaN",
            "1.2.3",
            "1mm!",
            "0.0001",
            "100000.1",
            "100.001mm",
            "3e5",
            "0",
        ] {
            assert_eq!(parse(bad, None), None, "{bad}");
        }
        for um in [1, 150, 250, 292, 360, 500, 99999, 100000] {
            let um = Microns::whole(um);
            for mm in [None, Some(false), Some(true)] {
                assert_eq!(parse(&display(um, mm), mm), Some(um));
                assert_eq!(parse(&format!("{um} µm"), mm), Some(um));
            }
        }
        assert_eq!(parse("0.36 MM", Some(false)), Some(Microns::whole(360)));
        assert_eq!(parse("10mil", Some(true)), Some(Microns::whole(254)));
    }
    #[test]
    fn set_width_is_owned_by_set_even_on_exact_net_and_layer() {
        let mut s = eda_engine::fixture::power_io();
        let net = Id::new_v4();
        let layer = Layer::TopCopper;
        let id = Id::new_v4();
        let p = &mut s.pcb.board.routing;
        p.sets.push(eda_model::routing::RuleSet {
            id,
            name: "Manufacturer".into(),
            force: false,
            disabled: false,
        });
        p.rules = vec![Rule {
            name: "Exact".into(),
            net: Some(net),
            layer: Some(layer),
            set: Some(id),
            width: Some([Some(Microns::whole(360)), None, None]),
            ..Default::default()
        }];
        let row = Row::new(&s, &eda_engine::checks::constraints(&s), net, layer);
        assert!(!row.values[0].local);
        assert!(row.values[0].owner.contains("Manufacturer"));
    }
    #[test]
    fn physical_clearance_reset_preserves_sibling_and_shared_floor() {
        let mut s = eda_engine::fixture::power_io();
        let net = Id::new_v4();
        let layer = Layer::TopCopper;
        let shared = Rule {
            name: "Board".into(),
            clearance: Some(eda_model::Microns::whole(350)),
            ..Default::default()
        };
        let local = Rule {
            name: "IO".into(),
            net: Some(net),
            layer: Some(layer),
            width: Some([Some(eda_model::Microns::whole(360)), None, None]),
            ..Default::default()
        };
        let p = &mut s.pcb.board.routing;
        p.rules = vec![local.clone(), shared.clone()];
        scoped_cell(
            p,
            net,
            layer,
            3,
            Some(0),
            Some(eda_model::Microns::whole(1)),
        );
        let read = |s: &ProjectState| Row::new(s, &eda_engine::checks::constraints(s), net, layer);
        let row = read(&s);
        assert!(row.values[3].local && row.values[3].owner.contains("project minimum"));
        scoped_cell(
            &mut s.pcb.board.routing,
            net,
            layer,
            3,
            row.values[3].source,
            None,
        );
        assert_eq!(s.pcb.board.routing.rules, [local, shared]);
        let row = read(&s);
        assert_eq!(row.values[3].um(), Some(Microns::whole(350)));
        assert!(!row.values[3].local && !row.values[3].default);
    }
    #[test]
    fn physical_grid_retains_identity_and_clears_hidden_entry() {
        let mut s = eda_format::project_io::load_project(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_preview/power_io.edaproj"),
        )
        .unwrap();
        s.manifest.set_workflow(true);
        let net = s.pcb.nets.iter().find(|n| n.name == "IO_IN").unwrap().id;
        let at = Address {
            net,
            layer: Layer::TopCopper,
            col: 0,
        };
        let mut ed = Editor {
            tab: 8,
            filter: "io_in".into(),
            ..Default::default()
        };
        ed.activate(at);
        let mut p = s.pcb.board.routing.clone();
        let ctx = egui::Context::default();
        let mut render = |ed: &mut Editor, width: f32| {
            let mut labels = vec![];
            for _ in 0..3 {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 700.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        ed.document(ui, s.clone(), &mut p, false);
                    },
                );
                out.textures_delta.clear();
                labels = out
                    .shapes
                    .iter()
                    .filter_map(|shape| {
                        if let egui::epaint::Shape::Text(t) = &shape.shape {
                            Some((t.galley.text().to_string(), t.pos))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>();
            }
            labels
        };
        for width in [530., 900.] {
            for mm in [Some(true), Some(false), None] {
                ed.mm = mm;
                let labels = render(&mut ed, width);
                assert!(ed.cells.active == Some(at));
                for title in [
                    "Routing Costs",
                    "Routing Topology",
                    "Clearance & Escape",
                    if mm.is_some() {
                        "Show Default Values"
                    } else {
                        "µm"
                    },
                ] {
                    assert!(
                        labels
                            .iter()
                            .any(|(text, pos)| text == title && pos.x < width && pos.y < 110.),
                        "{title} {labels:?}"
                    );
                }
                assert!(
                    labels.iter().any(|(text, pos)| text.contains("Bottom")
                        && pos.x < width
                        && pos.y < 650.),
                    "{labels:?}"
                );
            }
        }
        ed.cells.edit = Some(Entry {
            at,
            initial: "".into(),
            text: "360".into(),
            mm: None,
            focus: false,
        });
        ed.filter = "not-a-net".into();
        render(&mut ed, 530.);
        assert!(ed.cells.active.is_none() && ed.cells.edit.is_none());
        assert_eq!(s.pcb.board.routing, p);
    }

    #[test]
    fn physical_only_primary_drag_previews_then_commits_unless_canceled() {
        use egui::{
            Event,
            PointerButton::{Middle, Primary, Secondary},
        };
        for (button, cancel) in [
            (Primary, false),
            (Primary, true),
            (Secondary, false),
            (Middle, false),
        ] {
            let ctx = egui::Context::default();
            let mut ed = Editor::default();
            let at = Address {
                net: Id::new_v4(),
                layer: Layer::TopCopper,
                col: 0,
            };
            let value = Value {
                exact: Some(Microns::whole(360)),
                source: None,
                local: false,
                default: true,
                custom: false,
                label: "Inherited".into(),
                owner: "Project".into(),
            };
            let mut p = Policy::default();
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| ed.cell(ui, &mut p, at, &value, false),
                );
                output.textures_delta.clear();
                let labels = output
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                (labels, p.rules.len())
            };
            let pos = egui::pos2(28., 12.);
            let end = pos + egui::vec2(36., 0.);
            let mouse = |pos, pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![]);
            frame(vec![Event::PointerMoved(pos)]);
            frame(vec![mouse(pos, true)]);
            frame(vec![Event::PointerMoved(end)]);
            let (held, count) = frame(vec![]);
            assert_eq!(count, 0);
            let expected = if button == Primary { "396" } else { "360" };
            assert!(held.iter().any(|v| v == expected), "{button:?} {held:?}");
            if cancel {
                frame(vec![Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }]);
                frame(vec![Event::PointerMoved(pos)]);
            }
            frame(vec![mouse(end, false)]);
            if button == Primary && !cancel {
                assert_eq!(
                    p.rules[0].width,
                    Some([Some(Microns::whole(396)), None, None])
                );
            } else {
                assert!(p.rules.is_empty());
            }
        }
    }
}

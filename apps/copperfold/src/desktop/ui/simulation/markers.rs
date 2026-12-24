//! Probe overlays belong to a saved experiment, never to the electrical drawing.
use super::*;

#[derive(Clone)]
struct Site {
    id: Id,
    at: Point,
    net: String,
    pin: Option<sim::PinProbe>,
}

impl Dashboard {
    pub(in super::super) fn is_placing(&self) -> bool {
        self.placing.is_some() || self.editor.placing.is_some() || self.editor.moving.is_some()
    }

    fn place(&mut self, tool: ProbeTool, site: &Site) -> Result<String, &'static str> {
        use sim::PinMode;
        if !self.setup.parts.iter().any(|b| {
            !b.instance.excluded
                && !self.targets.circuit.skipped.contains(&b.reference)
                && self.parts.get(&b.reference).is_some_and(|p| {
                    b.pins()
                        .iter()
                        .any(|key| p.pins.get(*key) == Some(&site.net))
                })
        }) {
            return Err("Not Available · choose a net on an active model in scope");
        }
        let old = self.setup.clone();
        let label = match tool {
            ProbeTool::Voltage => {
                if site.net == self.setup.ground {
                    return Err("Reference node is already 0 V · choose another net");
                }
                if self
                    .setup
                    .differential
                    .iter()
                    .any(|[a, b]| format!("{a} − {b}") == site.net)
                {
                    return Err("Ambiguous voltage label · check differential probes");
                }
                if !self.setup.probes.contains(&site.net) {
                    if self.setup.probes.len() >= 32 {
                        return Err("Maximum 32 voltage probes");
                    }
                    self.setup.probes.push(site.net.clone());
                }
                self.setup
                    .voltage_anchors
                    .insert(site.net.clone(), (site.id, site.at));
                format!("{} [V]", site.net)
            }
            ProbeTool::Difference => {
                let Some((id, at, net)) = &self.probe.first else {
                    self.probe.first = Some((site.id, site.at, site.net.clone()));
                    return Ok(format!("VD+ {} · now click VD−", site.net));
                };
                if !self.targets.voltage_at(net, *id, *at) {
                    return Err("Lost VD+ · cancel and place again");
                }
                if *net == site.net {
                    return Err("Same net · choose a different VD−");
                }
                let pair = [net.clone(), site.net.clone()];
                let label = sim::difference_label(&pair);
                if self
                    .setup
                    .probes
                    .iter()
                    .any(|n| format!("{n} [V]") == label)
                    || self
                        .setup
                        .differential
                        .iter()
                        .any(|p| p != &pair && sim::difference_label(p) == label)
                {
                    return Err("Ambiguous differential voltage · choose distinct net names");
                }
                if !self.setup.differential.contains(&pair) {
                    if self.setup.differential.len() >= 16 {
                        return Err("Maximum 16 voltage differences");
                    }
                    self.setup.differential.push(pair);
                }
                self.setup
                    .difference_anchors
                    .insert(label.clone(), [(*id, *at), (site.id, site.at)]);
                label
            }
            ProbeTool::Current | ProbeTool::Power => {
                let pin = site
                    .pin
                    .as_ref()
                    .ok_or("Not Available · choose a modeled pin endpoint")?;
                if self
                    .parts
                    .get(&pin.reference)
                    .and_then(|p| p.pins.get(&pin.pin))
                    != Some(&site.net)
                    || !self.setup.parts.iter().any(|b| {
                        !b.instance.excluded
                            && !self.targets.circuit.skipped.contains(&b.reference)
                            && b.reference == pin.reference
                            && b.pins().contains(&pin.pin.as_str())
                    })
                {
                    return Err("Not Available · check modeled pin assignment and scope");
                }
                let current = tool == ProbeTool::Current;
                let label = if current {
                    pin.label()
                } else {
                    pin.power_label()
                };
                let mut mode = if current {
                    PinMode::Current
                } else {
                    PinMode::Power
                };
                if !self.setup.currents.contains(pin) {
                    if self.setup.currents.len() >= 32 {
                        return Err("Maximum 32 pin sensors");
                    }
                    if self.setup.currents.iter().any(|p| p.label() == pin.label()) {
                        return Err("Ambiguous pin probe label");
                    }
                    self.setup.currents.push(pin.clone());
                } else if self.setup.pin_modes.get(&pin.label()) != Some(&mode) {
                    if current && !self.setup.pin_modes.contains_key(&pin.label()) {
                        mode = PinMode::Both;
                        if !self.setup.analyses().contains(&Analysis::OperatingPoint) {
                            mode = PinMode::Current;
                        }
                    } else {
                        mode = PinMode::Both;
                    }
                }
                self.setup.pin_modes.insert(pin.label(), mode);
                self.targets.track_probe(&mut self.setup, pin);
                self.setup.current_anchors.insert(pin.label(), site.id);
                label
            }
        };
        let moving = self.probe.retarget.clone();
        if let Some(previous) = &moving
            && previous != &label
        {
            let new = std::mem::replace(&mut self.setup, old.clone());
            if self.probe_rows().iter().any(|(_, n)| n == &label) {
                return Err("Already measured · choose another target");
            }
            self.setup = new;
            self.remove_probe(previous);
        }
        if let Some(previous) = &moving
            && old.disabled_probes.contains(previous)
        {
            self.setup.disabled_probes.insert(label.clone());
        } else {
            self.setup.disabled_probes.remove(&label);
        }
        if moving.is_some() || self.probe.style != Default::default() {
            self.setup
                .display
                .styles
                .insert(label.clone(), self.probe.style.clone());
        }
        self.probe.first = None;
        self.probe.retarget = None;
        if moving.is_some() {
            self.placing = None;
            self.probe.selected = Some(label.clone());
        }
        self.remember(old);
        Ok(format!("{label} placed · F9 to run · Esc to finish"))
    }
    pub(super) fn marker_location(
        &self,
        schematic: &eda_model::Schematic,
        label: &str,
    ) -> Option<(Id, Option<Id>, Point)> {
        use eda_engine::channels;
        let pair = self
            .setup
            .differential
            .iter()
            .find(|p| sim::difference_label(p) == label);
        let voltage = pair
            .map(|p| p[0].as_str())
            .or_else(|| label.strip_suffix(" [V]"));
        let original = |sheet| {
            schematic
                .repeated(sheet)
                .then(|| {
                    schematic
                        .instances(sheet)
                        .find(|sym| sym.channel.is_none())
                        .map(|sym| sym.id)
                })
                .flatten()
        };
        let current = self
            .setup
            .currents
            .iter()
            .find(|p| p.label() == label || p.power_label() == label);
        if let Some(net) = voltage
            && let Some(&(id, at)) = if pair.is_some() {
                self.setup.difference_anchors.get(label).map(|p| &p[0])
            } else {
                self.setup.voltage_anchors.get(net)
            }
        {
            let net = self.targets.anchored_net(net, id, at)?;
            if let Some((c, channel, _)) = channels::locate(schematic, id) {
                let point = self
                    .targets
                    .pins
                    .get(&id)?
                    .iter()
                    .find(|(p, _, n)| n == net && *p == at)?
                    .0;
                return Some((c.id, channel.or_else(|| original(c.sheet_id)), point));
            }
            if self.targets.wires.get(&id)? != net {
                return None;
            }
            for wire in &schematic.wires {
                if wire.id == id {
                    return Some((id, original(wire.sheet_id), at));
                }
                for (instance, _) in channels::views(schematic, wire.sheet_id) {
                    if channels::scoped(instance, wire.id) == id {
                        return Some((wire.id, Some(instance), at));
                    }
                }
            }
            return None;
        }
        for (&id, pins) in &self.targets.pins {
            for (at, number, net) in pins {
                if voltage != Some(net) && !current.is_some_and(|p| p.pin == *number) {
                    continue;
                }
                let Some((component, channel, name)) = channels::locate(schematic, id) else {
                    continue;
                };
                if voltage == Some(net)
                    || current.is_some_and(|p| {
                        p.reference == name
                            && p.pin == *number
                            && self.targets.current_at(&self.setup, p, id)
                    })
                {
                    return Some((
                        component.id,
                        channel.or_else(|| original(component.sheet_id)),
                        *at,
                    ));
                }
            }
        }
        None
    }
    pub(super) fn show_trace(&mut self, label: &str) {
        self.open = true;
        self.reveal = true;
        let trace = self.resolved(label);
        if self.disabled(label) {
            self.page = 1;
            self.message = format!("{label} disabled · enable before running");
        } else if let Some(index) = self.plot.as_ref().and_then(|p| {
            p.traces
                .iter()
                .position(|t| Some(&t.label) == trace.as_ref())
        }) {
            if self.empty || self.trace != index {
                self.select_wave(index);
            }
            self.page = 2;
            self.measured.clear();
        } else {
            self.page = 1;
            self.message = "Run simulation (F9) to measure this probe".into();
        }
    }
}

fn tag_rect(bounds: Rect, pos: Pos2, size: Vec2, occupied: &[Rect]) -> Option<Rect> {
    if size.x > bounds.width() || size.y > bounds.height() {
        return None;
    }
    let x = (pos.x + 13.).clamp(bounds.left(), bounds.right() - size.x);
    let y = (pos.y - size.y - 11.).clamp(bounds.top(), bounds.bottom() - size.y);
    let mut columns = vec![x, bounds.left(), bounds.right() - size.x];
    let mut rows = vec![y, bounds.top(), bounds.bottom() - size.y];
    for other in occupied {
        columns.extend([other.left() - size.x - 2., other.right() + 2.]);
        rows.extend([other.top() - size.y - 2., other.bottom() + 2.]);
    }
    for (values, origin) in [(&mut columns, x), (&mut rows, y)] {
        values.sort_by(|a, b| {
            (a - origin)
                .abs()
                .total_cmp(&(b - origin).abs())
                .then(a.total_cmp(b))
        });
        values.dedup();
    }
    // Exhaust each column before moving sideways. A tag that cannot fit
    // has no painted label and must not participate in picking.
    for left in columns {
        for top in &rows {
            let rect = Rect::from_min_size(Pos2::new(left, *top), size);
            if bounds.contains_rect(rect) && !occupied.iter().any(|other| other.intersects(rect)) {
                return Some(rect);
            }
        }
    }
    None
}

fn nearest(wire: &eda_model::Wire, view: &View, pos: Pos2) -> Option<Point> {
    wire.vertices
        .windows(2)
        .filter_map(|edge| segment_snap(view, pos, 0., edge))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

impl DesktopApp {
    pub(in super::super) fn simulation_markers(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        state: &ProjectState,
    ) -> bool {
        let painter = &ui.painter_at(view.rect);
        let d = &mut self.simulation;
        if !d.initialized
            || d.revision != self.revision
            || self.tool != Tool::Select
            || self.dragging
        {
            return false;
        }
        let full = self
            .documents
            .full_schematic
            .as_ref()
            .unwrap_or(&state.schematic);
        let scope = eda_engine::channels::drawing_scope(full, self.documents.hierarchy.compiled);
        let physical = |id| scope.map_or(id, |instance| eda_engine::channels::scoped(instance, id));
        let pins: Vec<_> = state
            .schematic
            .components
            .iter()
            .flat_map(|c| {
                let id = physical(c.id);
                d.targets
                    .pins
                    .get(&id)
                    .into_iter()
                    .flatten()
                    .map(move |(at, pin, net)| Site {
                        id,
                        at: *at,
                        net: net.clone(),
                        pin: Some(sim::PinProbe {
                            reference: c.designator.clone(),
                            pin: pin.clone(),
                        }),
                    })
            })
            .collect();
        let wires = &state.schematic.wires;
        d.editor.hits.clear();
        d.editor.captions.clear();
        let mut occupied = Vec::new();
        if d.editor.placing.is_some() || d.editor.moving.is_some() || !d.setup.sources.is_empty() {
            let mut nearby = vec![];
            if let Some(pos) = response.hover_pos() {
                nearby.extend(
                    pins.iter()
                        .filter(|p| view.screen(p.at).distance(pos) <= 8.)
                        .cloned(),
                );
                if nearby.is_empty() {
                    for wire in wires {
                        let id = physical(wire.id);
                        if let Some(at) = nearest(wire, view, pos)
                            && let Some(net) = d.targets.wires.get(&id)
                        {
                            nearby.push(Site {
                                id,
                                at,
                                net: net.clone(),
                                pin: None,
                            });
                        }
                    }
                }
                nearby.sort_by(|a, b| {
                    view.screen(a.at)
                        .distance(pos)
                        .total_cmp(&view.screen(b.at).distance(pos))
                });
            }
            let candidate = nearby.first().filter(|a| {
                nearby.iter().all(|b| {
                    a.net == b.net
                        || response.hover_pos().is_some_and(|p| {
                            view.screen(b.at).distance(p) - view.screen(a.at).distance(p) > 0.5
                        })
                })
            });
            let ids = wires.iter().map(|w| physical(w.id)).collect();
            let (handled, status) =
                d.drive_overlay(painter, response, view, &pins, &ids, candidate);
            occupied = drive_captions(painter, view.rect, &d.editor.captions);
            if let Some(msg) = status {
                if !d.is_placing() {
                    self.selection.replace(None);
                }
                self.status = msg
            }
            if handled {
                d.probe.selected = None;
                return true;
            }
        }
        if d.hidden {
            d.probe.drag = None;
            return false;
        }
        let mut readings = Vec::new();
        let net_site = |net: &str, anchor: Option<&(Id, Point)>| -> Option<Point> {
            if let Some(&(id, pt)) = anchor {
                let net = d.targets.anchored_net(net, id, pt)?;
                return (wires.iter().any(|w| physical(w.id) == id)
                    || pins
                        .iter()
                        .any(|p| p.id == id && p.at == pt && p.net == net))
                .then_some(pt);
            }
            let target = d.targets.pins.iter().find_map(|(id, sites)| {
                sites
                    .iter()
                    .find(|(_, _, n)| n == net)
                    .map(|(at, _, _)| (*id, *at))
            });
            pins.iter()
                .find(|p| Some((p.id, p.at)) == target)
                .map(|p| p.at)
        };
        for (tool, label) in d.probe_rows() {
            let mut add = |pt: Option<Point>, symbol: &str| {
                let Some(at) = pt else {
                    return;
                };
                let style = d
                    .setup
                    .display
                    .styles
                    .get(&label)
                    .cloned()
                    .unwrap_or_default();
                let mut text = String::new();
                if !style.hide_name {
                    text = if style.alias.trim().is_empty() {
                        label.clone()
                    } else {
                        style.alias
                    };
                }
                if !style.hide_value
                    && let Some(value) = d.last_value(&label)
                {
                    text = format!("{text} {value}").trim().into();
                }
                let color = probes::color(&d.setup, &label);
                readings.push(Reading {
                    at,
                    key: if symbol == "VD−" {
                        format!("minus {label}")
                    } else {
                        label.clone()
                    },
                    label: Some(label.clone()),
                    symbol: symbol.into(),
                    text,
                    color: if d.disabled(&label) {
                        color.lerp_to_gamma(Color32::from_gray(225), 0.6)
                    } else {
                        color
                    },
                });
            };
            match tool {
                ProbeTool::Voltage => {
                    let net = label.strip_suffix(" [V]").unwrap();
                    add(net_site(net, d.setup.voltage_anchors.get(net)), "V");
                }
                ProbeTool::Difference => {
                    let pair = d
                        .setup
                        .differential
                        .iter()
                        .find(|p| sim::difference_label(p) == label)
                        .unwrap();
                    let anchors = d.setup.difference_anchors.get(&label);
                    for i in 0..2 {
                        add(
                            net_site(&pair[i], anchors.map(|a| &a[i])),
                            ["VD+", "VD−"][i],
                        );
                    }
                }
                ProbeTool::Current | ProbeTool::Power => {
                    let site = pins.iter().find(|site| {
                        site.pin.as_ref().is_some_and(|pin| {
                            (pin.label() == label || pin.power_label() == label)
                                && d.targets.current_at(&d.setup, pin, site.id)
                        })
                    });
                    add(
                        site.map(|s| s.at),
                        if tool == ProbeTool::Current { "I" } else { "P" },
                    );
                }
            }
        }
        d.probe.omitted = 0;
        if let Some(plot) = d.plot.as_ref().and_then(|p| {
            if p.analysis == Analysis::OperatingPoint {
                p.passes().nth(d.pass)
            } else {
                d.studies.results.get(&Analysis::OperatingPoint)
            }
        }) && let Some(op) = &plot.operating
        {
            // Use the solved branch, including the actual sweep pass. A current
            // generator does not have a saved voltage-source branch.
            for (slot, src) in d
                .setup
                .sources
                .iter()
                .enumerate()
                .filter(|(_, s)| s.enabled)
            {
                let Some(t) = plot
                    .traces
                    .iter()
                    .find(|t| t.label == format!("I(V{}) [A]", slot + 1))
                else {
                    d.probe.omitted += usize::from(d.setup.display.operating[1])
                        + 2 * usize::from(d.setup.display.operating[2]);
                    continue;
                };
                let endpoint = |i: usize, n: &str| {
                    if let Some(a) = &src.drive.anchors[i] {
                        let (pt, net) = d.targets.resolve_drive(a)?;
                        let here = pins.iter().any(|s| s.id == a.id)
                            || wires.iter().any(|w| physical(w.id) == a.id);
                        Some((here.then_some(pt), *op.volts.get(net)?))
                    } else {
                        Some((
                            pins.iter().find(|s| s.net == n).map(|s| s.at),
                            *op.volts.get(n)?,
                        ))
                    }
                };
                let plus = endpoint(0, &src.positive);
                let minus = endpoint(1, &src.negative);
                let current = t.values[0];
                let watts = plus.zip(minus).map(|((_, p), (_, n))| (p - n) * current);
                for (kind, site, value, title, unit, color) in [
                    (
                        1,
                        plus.or(minus),
                        watts,
                        "total",
                        "W",
                        Color32::from_rgb(123, 55, 172),
                    ),
                    (
                        2,
                        plus,
                        Some(-current),
                        "+ out",
                        "A",
                        Color32::from_rgb(0, 109, 101),
                    ),
                    (
                        2,
                        minus,
                        Some(current),
                        "− out",
                        "A",
                        Color32::from_rgb(0, 109, 101),
                    ),
                ] {
                    if !d.setup.display.operating[kind] {
                        continue;
                    }
                    let (Some((Some(at), _)), Some(v)) = (site, value.filter(|v| v.is_finite()))
                    else {
                        d.probe.omitted += 1;
                        continue;
                    };
                    readings.push(Reading {
                        at,
                        label: None,
                        symbol: String::new(),
                        key: format!("source {slot} {title}"),
                        text: format!(
                            "{} {title} {}",
                            src.name(slot),
                            probes::number_unit(v, unit)
                        ),
                        color,
                    });
                }
            }
            for (i, (map, unit, color)) in [
                (&op.volts, "V", Color32::from_rgb(184, 80, 6)),
                (&op.watts, "W", Color32::from_rgb(123, 55, 172)),
                (&op.outward, "A", Color32::from_rgb(0, 109, 101)),
            ]
            .into_iter()
            .enumerate()
            {
                if !d.setup.display.operating[i] {
                    continue;
                }
                for (name, &value) in map {
                    let Some(site) = pins.iter().find(|site| match i {
                        0 => site.net == *name,
                        1 => site.pin.as_ref().is_some_and(|p| p.reference == *name),
                        _ => site.pin.as_ref().is_some_and(|p| p.label() == *name),
                    }) else {
                        d.probe.omitted += 1;
                        continue;
                    };
                    let prefix = match i {
                        0 => name.clone(),
                        1 => format!("{name} total"),
                        _ => format!("{} out", name.trim_end_matches(" [A]")),
                    };
                    readings.push(Reading {
                        at: site.at,
                        label: None,
                        symbol: String::new(),
                        key: format!("op {unit} {name}"),
                        text: format!("{prefix} {}", probes::number_unit(value, unit)),
                        color,
                    });
                }
            }
        }
        if d.paint_readings(ui, response, view, readings, &mut occupied) {
            // The native floating Dashboard is always on top of this editor.
            // Stow it just as we do when locating a probe from its list.
            if d.probe.selected.is_some() && ui.input(|i| i.pointer.primary_clicked()) {
                d.open = false;
                self.free.docks.layout.set_open(PanelTab::Simulation, false);
            }
            self.selection.replace(None);
            return true;
        }
        let Some(tool) = d.placing else { return false };
        if d.probe.paused {
            return true;
        }
        if let Some((_, pt, _)) = &d.probe.first {
            painter.text(
                view.screen(*pt),
                egui::Align2::LEFT_BOTTOM,
                "↗ VD+",
                egui::FontId::proportional(15.),
                Color32::from_rgb(0, 130, 99),
            );
        }
        let step = if tool == ProbeTool::Difference {
            if d.probe.first.is_some() {
                "VD−"
            } else {
                "VD+"
            }
        } else if tool.terminal() {
            "Modeled pin"
        } else {
            "Voltage"
        };
        if painter.ctx().input(|i| i.pointer.delta() != Vec2::ZERO) {
            self.status = format!("{step} · click target · Tab Properties · Esc finish");
        }
        if response.secondary_clicked() {
            d.cancel_probe();
            d.editor.history_focus = true;
            self.status = "Probe placement canceled".into();
            return true;
        }
        let Some(pos) = response.hover_pos() else {
            return true;
        };
        painter.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let mut candidates: Vec<_> = pins
            .into_iter()
            .filter(|p| view.screen(p.at).distance(pos) <= 8.)
            .collect();
        candidates.sort_by(|a, b| {
            view.screen(a.at)
                .distance_sq(pos)
                .total_cmp(&view.screen(b.at).distance_sq(pos))
        });
        let mut ambiguous = candidates.first().is_some_and(|first| {
            candidates.iter().skip(1).any(|p| {
                (view.screen(p.at).distance(pos) - view.screen(first.at).distance(pos)).abs() < 0.5
                    && (tool.terminal() || p.net != first.net)
            })
        });
        if candidates.is_empty() && !tool.terminal() {
            for wire in wires {
                let Some(at) = nearest(wire, view, pos) else {
                    continue;
                };
                let id = physical(wire.id);
                let Some(net) = d.targets.wires.get(&id) else {
                    ambiguous = true;
                    continue;
                };
                candidates.push(Site {
                    id,
                    at,
                    net: net.clone(),
                    pin: None,
                });
            }
            ambiguous |= candidates
                .first()
                .is_some_and(|p| candidates.iter().any(|q| p.net != q.net));
        }
        if ambiguous {
            self.status =
                "Ambiguous or unsupported probe target · choose a distinct wire or pin".into();
            return true;
        }
        let site = candidates.into_iter().next();
        if let Some(site) = site {
            let at = view.screen(site.at);
            painter.circle_stroke(at, 7., Stroke::new(2., Color32::from_rgb(0, 130, 99)));
            let name = if let Some(pin) = &site.pin {
                format!("{} pin {} · {}", pin.reference, pin.pin, site.net)
            } else {
                format!("{} [V]", site.net)
            };
            painter.text(
                at + Vec2::new(10., -9.),
                egui::Align2::LEFT_BOTTOM,
                format!("{step} · {name}"),
                egui::FontId::proportional(14.),
                Color32::from_rgb(0, 88, 99),
            );
            if response.clicked() {
                self.status = d.place(tool, &site).unwrap_or_else(String::from);
            }
        } else if response.clicked() {
            self.status = "Empty Probe · choose a compiled wire or modeled pin in scope".into();
        }
        true
    }
}

struct Reading {
    at: Point,
    key: String,
    label: Option<String>,
    symbol: String,
    text: String,
    color: Color32,
}
impl Dashboard {
    fn paint_readings(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        readings: Vec<Reading>,
        occupied: &mut Vec<Rect>,
    ) -> bool {
        let paint = ui.painter_at(view.rect);
        let mut tags = vec![];
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let released = ui.input(|i| i.pointer.primary_released() && i.focused);
        let mut commit = None;
        for reading in readings {
            let pos = view.screen(reading.at);
            let op = reading.label.is_none();
            if !view.rect.contains(pos) {
                self.probe.omitted += usize::from(op);
                continue;
            }
            let font = egui::FontId::proportional(13.);
            let ink = if op {
                Color32::WHITE
            } else {
                probes::contrast(reading.color)
            };
            let text = paint.layout_no_wrap(reading.text.clone(), font.clone(), ink);
            let symbol = paint.layout_no_wrap(reading.symbol.clone(), font, reading.color);
            let needle = if op { 0. } else { symbol.size().x + 10. };
            let size = Vec2::new(
                needle
                    + if reading.text.is_empty() {
                        0.
                    } else {
                        text.size().x + 10.
                    },
                22.,
            );
            let mut target = pos;
            if let Some(offset) = self.setup.display.offsets.get(&reading.key) {
                target += view.screen(*offset) - view.screen(Point::default());
            }
            if let Some((key, grab)) = &self.probe.drag
                && *key == reading.key
                && let Some(mouse) = pointer
            {
                target = mouse + *grab;
                if released {
                    commit = Some((
                        key.clone(),
                        view.native_at_step(view.screen(Point::default()) + (target - pos), 1),
                    ));
                }
            }
            let Some(rect) = tag_rect(view.rect, target, size, occupied) else {
                self.probe.omitted += usize::from(op);
                continue;
            };
            occupied.push(rect);
            let end = if op {
                rect.clamp(pos)
            } else {
                rect.left_center()
            };
            if op {
                paint.extend(egui::Shape::dotted_line(&[pos, end], reading.color, 4., 1.));
            } else {
                let selected = self.probe.selected.as_ref() == reading.label.as_ref();
                if selected {
                    paint.line_segment([pos, end], Stroke::new(4., Color32::from_rgb(0, 194, 70)));
                }
                if !selected && probes::contrast(reading.color) == Color32::BLACK {
                    paint.line_segment([pos, end], Stroke::new(3., Color32::from_gray(65)));
                }
                paint.line_segment([pos, end], Stroke::new(1.6, reading.color));
                paint.circle_filled(pos, 2.5, reading.color);
            }
            tags.push((reading, rect, symbol, text, needle));
        }
        // The badge stays distinct when several needles share a tip.
        let hit_line = if let Some(mouse) = response.interact_pointer_pos().filter(|pt| {
            self.placing.is_none()
                && response.clicked()
                && !occupied.iter().any(|r| r.contains(*pt))
        }) {
            tags.iter()
                .filter_map(|(r, rect, _, _, _)| {
                    let label = r.label.as_ref()?;
                    let start = view.screen(r.at);
                    let line = rect.left_center() - start;
                    let nearest =
                        start + line * ((mouse - start).dot(line) / line.length_sq()).clamp(0., 1.);
                    let distance = mouse.distance(nearest);
                    (distance < 3.).then_some((distance, label))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, l)| l.clone())
        } else {
            None
        };
        if let Some(label) = hit_line.clone() {
            self.probe.selected = Some(label);
            self.editor.selected.clear();
            self.editor.history_focus = true;
        }
        let mut handled = self.probe.drag.is_some() || hit_line.is_some();
        if !ui.input(|i| i.focused && i.pointer.primary_down()) {
            self.probe.drag = None;
            if let Some((key, offset)) = commit {
                let old = self.setup.clone();
                self.setup.display.offsets.insert(key, offset);
                self.remember(old);
            }
        }
        for (r, rect, symbol, text, width) in tags {
            let needle = Rect::from_min_size(rect.min, Vec2::new(width, rect.height()));
            if let Some(label) = &r.label {
                paint.rect_filled(needle, 2., probes::contrast(r.color));
                paint.galley(needle.center() - symbol.size() / 2., symbol, r.color);
                if self.probe.selected.as_ref() == Some(label) {
                    paint.rect_stroke(
                        needle,
                        2.,
                        Stroke::new(2., Color32::from_rgb(0, 194, 70)),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            if !r.text.is_empty() {
                let mut body = rect;
                body.min.x += width;
                paint.rect_filled(body, 3., r.color);
                if r.label.is_some() && probes::contrast(r.color) == Color32::BLACK {
                    paint.rect_stroke(
                        body,
                        3.,
                        Stroke::new(1., Color32::from_gray(65)),
                        egui::StrokeKind::Inside,
                    );
                }
                paint.galley(body.center() - text.size() / 2., text, Color32::WHITE);
            }
            if self.placing.is_some() {
                continue;
            }
            // Register only painted tags, above the sheet. A sheet-level
            // drag_started check runs too late: a wire can already be moving.
            // Keep registering the same widget until release, even outside it.
            let hit = ui.interact(
                rect,
                ui.scope_id().with(("simulation reading", &r.key)),
                Sense::click_and_drag(),
            );
            handled |= hit.is_pointer_button_down_on() || hit.drag_stopped() || hit.clicked();
            if hit.drag_started_by(egui::PointerButton::Primary)
                && let Some(p) = ui.input(|i| i.pointer.press_origin())
                && !(r.label.is_some() && needle.contains(p))
            {
                self.probe.drag =
                    Some((r.key, rect.min - p + Vec2::new(-13., rect.height() + 11.)));
            }
            if let Some(p) = hit.hover_pos().or_else(|| hit.interact_pointer_pos()) {
                let pick = r.label.is_some() && needle.contains(p);
                paint.ctx().set_cursor_icon(if pick {
                    egui::CursorIcon::PointingHand
                } else if hit.dragged() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                });
                if hit.clicked()
                    && let Some(label) = r.label
                {
                    self.editor.selected.clear();
                    if pick {
                        self.probe.selected = Some(label);
                        self.editor.history_focus = true;
                    } else {
                        self.probe.selected = None;
                        self.show_trace(&label);
                    }
                }
            }
        }
        if !handled && response.clicked() && self.placing.is_none() {
            self.probe.selected = None;
        }
        handled
    }
}

fn drive_body(
    captions: &mut Vec<(Pos2, String, Color32)>,
    paint: &egui::Painter,
    s: &Source,
    center: Pos2,
    ends: [Option<Pos2>; 2],
    selected: bool,
) {
    let ink = if !s.enabled {
        Color32::from_gray(165)
    } else if selected {
        Color32::from_rgb(227, 102, 8)
    } else {
        Color32::from_rgb(10, 91, 164)
    };
    let stroke = Stroke::new(if selected { 2.7 } else { 1.8 }, ink);
    let direction = [Vec2::Y, Vec2::X, -Vec2::Y, -Vec2::X][s.drive.turns as usize % 4]
        * if s.drive.mirror { -1. } else { 1. };
    let font = egui::FontId::proportional(13.);
    for (i, sign) in ["+", "−"].into_iter().enumerate() {
        let pin = center + direction * if i == 0 { -15. } else { 15. };
        if let Some(end) = ends[i] {
            paint.line_segment([pin, end], stroke);
            paint.circle_filled(end, 3., ink);
            paint.text(
                end + Vec2::new(4., 0.),
                egui::Align2::LEFT_BOTTOM,
                sign,
                font.clone(),
                ink,
            );
        }
    }
    paint.circle(center, 15., Color32::from_rgb(241, 246, 255), stroke);
    if s.current {
        paint.arrow(center - direction * 8., direction * 16., stroke);
    }
    for (i, sign) in ["+", "−"].into_iter().enumerate() {
        let radius = if s.current { 22. } else { 7. };
        paint.text(
            center + direction * if i == 0 { -radius } else { radius },
            egui::Align2::CENTER_CENTER,
            sign,
            font.clone(),
            ink,
        );
    }
    let label = format!(
        "{}   + {}  − {}",
        s.drive.designator, s.positive, s.negative
    );
    captions.push((center, label, ink));
}

// Reserve the bodies first, then stagger their captions. Probe tags use
// the same occupied rectangles, so they cannot cover a source caption.
fn drive_captions(
    paint: &egui::Painter,
    bounds: Rect,
    captions: &[(Pos2, String, Color32)],
) -> Vec<Rect> {
    let mut occupied = captions
        .iter()
        .map(|(p, _, _)| Rect::from_center_size(*p, Vec2::splat(34.)))
        .collect::<Vec<_>>();
    let mut tags = vec![];
    for (center, label, ink) in captions {
        if !bounds.contains(*center) {
            continue;
        }
        let g = paint.layout_no_wrap(label.clone(), egui::FontId::proportional(13.), *ink);
        let Some(rect) = tag_rect(bounds, *center + Vec2::new(6., 0.), g.size(), &occupied) else {
            continue;
        };
        if rect.distance_to_pos(*center) > 28. {
            let end = rect.clamp(*center);
            let start = *center + (end - *center).normalized() * 15.;
            paint.line_segment([start, end], Stroke::new(1., *ink));
        }
        occupied.push(rect);
        tags.push((rect, g, *ink));
    }
    for (rect, g, ink) in tags {
        paint.rect_filled(rect, 2., Color32::from_rgb(241, 246, 255));
        paint.galley(rect.min, g, ink);
    }
    occupied
}
fn body_center(view: &View, ends: [Option<Pos2>; 2], offset: Point) -> Option<Pos2> {
    let mid = match ends {
        [Some(a), Some(b)] => a.lerp(b, 0.5),
        [Some(p), _] | [_, Some(p)] => p,
        _ => return None,
    };
    Some(mid + (view.screen(offset) - view.screen(Point::default())) + Vec2::new(-40., -32.))
}

impl Dashboard {
    fn drive_overlay(
        &mut self,
        paint: &egui::Painter,
        response: &egui::Response,
        view: &View,
        sites: &[Site],
        wire_ids: &BTreeSet<Id>,
        candidate: Option<&Site>,
    ) -> (bool, Option<String>) {
        let pos = response.hover_pos();
        let active = self.editor.placing.is_some() || self.editor.moving.is_some();
        self.editor.hits.clear();
        for (i, s) in self.setup.sources.iter().enumerate() {
            let mut src = s.clone();
            src.drive.designator = s.name(i);
            let mut ends = [None, None];
            for (k, n) in [&mut src.positive, &mut src.negative]
                .into_iter()
                .enumerate()
            {
                if let Some(a) = &src.drive.anchors[k] {
                    if let Some((at, net)) = self.targets.resolve_drive(a) {
                        *n = net.into();
                        if sites.iter().any(|p| p.id == a.id) || wire_ids.contains(&a.id) {
                            ends[k] = Some(view.screen(at));
                        }
                    } else {
                        n.push_str(" ?");
                    }
                } else if let Some(site) = sites.iter().find(|p| p.net == *n) {
                    ends[k] = Some(view.screen(site.at));
                }
            }
            let Some(center) = body_center(view, ends, s.drive.offset) else {
                continue;
            };
            if self.editor.moving.as_ref().is_some_and(|(k, _)| *k == i) {
                if self.editor.reattach {
                    continue;
                }
                if let Some(p) = pos {
                    let mut draft = self.editor.moving.as_ref().unwrap().1.clone();
                    let zero = body_center(view, ends, Point::default()).unwrap();
                    draft.drive.offset =
                        view.native_at_step(view.screen(Point::default()) + (p - zero), 1);
                    draft.drive.designator = s.name(i);
                    drive_body(&mut self.editor.captions, paint, &draft, p, ends, true);
                    if response.clicked() || response.drag_stopped() {
                        let old = self.setup.clone();
                        self.setup.sources[i] = draft;
                        self.editor.moving = None;
                        self.remember(old);
                        return (true, Some("Source moved".into()));
                    }
                }
            } else {
                drive_body(
                    &mut self.editor.captions,
                    paint,
                    &src,
                    center,
                    ends,
                    self.editor.selected.contains(&i),
                );
                self.editor.hits.push((i, center));
            }
        }
        if self.drafting() {
            return (true, None);
        }
        if active {
            if response.secondary_clicked() {
                self.cancel_source();
                self.editor.history_focus = true;
                return (true, Some("Source placement finished".into()));
            }
            let Some(p) = pos else { return (true, None) };
            paint.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            if let Some(at) = self.editor.repeat_at {
                if p.distance(at) < 6. && !response.clicked() {
                    return (
                        true,
                        Some(
                            "Source attached · click + to repeat · Esc or right-click to finish"
                                .into(),
                        ),
                    );
                }
                self.editor.repeat_at = None;
            }
            let Some(mut src) = self
                .editor
                .placing
                .clone()
                .or_else(|| self.editor.moving.as_ref().map(|(_, s)| s.clone()))
            else {
                return (true, None);
            };
            if self.editor.moving.is_some() && !self.editor.reattach {
                return (
                    true,
                    Some("Move source · click to finish · Esc cancels".into()),
                );
            }
            let first = src.drive.anchors[0]
                .as_ref()
                .and_then(|a| self.targets.resolve_drive(a));
            if src.drive.anchors[0].is_some() && first.is_none() {
                return (true, Some("Lost + anchor · cancel and place again".into()));
            }
            let k = usize::from(first.is_some());
            if let Some((_, net)) = first {
                src.positive = net.into();
            }
            let sign = ["+", "−"][k];
            let at = candidate.map_or(p, |site| view.screen(site.at));
            let ends = if let Some((pt, _)) = first {
                [Some(view.screen(pt)), Some(at)]
            } else {
                [Some(at), None]
            };
            drive_body(
                &mut self.editor.captions,
                paint,
                &src,
                body_center(view, ends, src.drive.offset).unwrap(),
                ends,
                true,
            );
            let mut msg = format!(
                "{} · attach {sign} to wire or pin · Tab properties · Space rotate · X/Y flip · Esc finish",
                src.drive.designator
            );
            if let Some(site) = candidate {
                let ink = Color32::from_rgb(0, 121, 100);
                paint.circle_stroke(at, 8., Stroke::new(2., ink));
                paint.text(
                    at + Vec2::new(10., 8.),
                    egui::Align2::LEFT_TOP,
                    format!("{sign} {}", site.net),
                    egui::FontId::proportional(15.),
                    ink,
                );
                if response.clicked() {
                    src.drive.anchors[k] = Some(self.targets.drive_anchor(
                        site.id,
                        site.at,
                        site.pin.as_ref().map(|p| p.pin.clone()),
                    ));
                    if k == 0 {
                        src.positive.clone_from(&site.net);
                        if let Some((_, s)) = &mut self.editor.moving {
                            *s = src
                        } else {
                            self.editor.placing = Some(src)
                        }
                        msg = "Attach − to a different net".into();
                    } else if src.positive == site.net {
                        msg = "Same net · choose a different − terminal".into();
                    } else {
                        src.negative.clone_from(&site.net);
                        msg = match self.complete_pair(src) {
                            Ok(()) => {
                                if self.editor.placing.is_some() {
                                    self.editor.repeat_at = Some(p);
                                }
                                "Source attached · verify before running".into()
                            }
                            Err(e) => format!("{e:#}"),
                        };
                    }
                }
            } else if response.clicked() {
                msg = "Choose a distinct compiled wire or pin in scope".into();
            }
            return (true, Some(msg));
        }
        if self.placing.is_some() || self.probe.drag.is_some() {
            return (false, None);
        }
        let Some(p) = pos else { return (false, None) };
        let origin = if response.drag_started() {
            paint.ctx().input(|i| i.pointer.press_origin()).unwrap_or(p)
        } else {
            p
        };
        let hits = self
            .editor
            .hits
            .iter()
            .filter(|(_, c)| c.distance(origin) < 20.)
            .map(|(i, _)| *i)
            .collect::<Vec<_>>();
        if let Some(&first) = hits.first() {
            let i = if response.double_clicked()
                || response.secondary_clicked()
                || response.drag_started()
            {
                hits.iter()
                    .find(|i| self.editor.selected.contains(i))
                    .copied()
                    .unwrap_or(first)
            } else {
                hits.iter()
                    .find(|i| !self.editor.selected.contains(i))
                    .copied()
                    .unwrap_or(first)
            };
            paint.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            if response.clicked() || response.secondary_clicked() || response.drag_started() {
                if !paint.ctx().input(|i| i.modifiers.shift || i.modifiers.ctrl) {
                    self.editor.selected.clear();
                }
                self.editor.selected.insert(i);
                if response.double_clicked() {
                    self.edit_source(i)
                } else if response.secondary_clicked() {
                    self.editor.context = Some((i, p));
                } else if response.drag_started() {
                    self.editor.moving = Some((i, self.setup.sources[i].clone()));
                }
                return (
                    true,
                    Some("Simulation source · double-click for Properties".into()),
                );
            }
        } else if response.clicked() {
            self.editor.selected.clear();
            self.editor.history_focus = false;
        }
        (false, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearby_drive_captions_clear_both_bodies_and_each_other() {
        let ctx = egui::Context::default();
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(550., 340.));
        let captions = [
            (
                Pos2::new(180., 140.),
                "VSS   + IO_OUT  − GND".into(),
                Color32::BLUE,
            ),
            (
                Pos2::new(115., 140.),
                "VIN   + IO_IN  − GND".into(),
                Color32::BLUE,
            ),
        ];
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let reserved = drive_captions(ui.painter(), bounds, &captions);
                assert_eq!(reserved.len(), 4);
                for i in 2..4 {
                    assert!(!reserved[..i].iter().any(|r| r.intersects(reserved[i])));
                }
            },
        )
        .textures_delta
        .clear();
    }
    #[test]
    fn bottom_edge_probe_tags_are_visible_and_independent() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(300., 130.));
        let mut occupied = vec![];
        for width in [110., 145., 130.] {
            let tag = tag_rect(bounds, bounds.max, Vec2::new(width, 20.), &occupied).unwrap();
            assert!(bounds.contains_rect(tag));
            assert!(occupied.iter().all(|other| !tag.intersects(*other)));
            occupied.push(tag);
        }
    }

    #[test]
    fn full_probe_column_wraps_and_overflow_has_no_hit_box() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 300.));
        let mut occupied = vec![];
        let size = Vec2::new(130., 22.);
        while let Some(tag) = tag_rect(bounds, bounds.max, size, &occupied) {
            assert!(bounds.contains_rect(tag));
            assert!(occupied.iter().all(|other| !tag.intersects(*other)));
            occupied.push(tag);
        }
        assert!(occupied.len() >= 14);
        assert!(occupied.iter().any(|tag| tag.right() < occupied[0].left()));
        assert!(tag_rect(bounds, bounds.max, bounds.size() + Vec2::splat(1.), &[]).is_none());
    }

    #[test]
    fn power_io_two_click_source_repeats_cancels_and_tracks_physical_pins() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let state =
            eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
                .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        eda_format::project_io::save_all(&path, &state).unwrap();
        let setup = path.with_extension("edasim");
        std::fs::copy(root.join("simulation/power-io-divider.edasim"), &setup).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let revision = app.revision;
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 850.));
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.editor_keys(ui);
                    app.editor(ui);
                    app.simulation_window(ui.ctx());
                },
            )
            .textures_delta
            .clear();
        };
        let click = |app: &mut DesktopApp, pos| {
            frame(app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                );
            }
        };
        app.simulation.request_source("Voltage Source");
        frame(&mut app, vec![]);
        let id = state
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "J3")
            .unwrap()
            .id;
        let view = View {
            pcb_origin: None,
            rect,
            camera: app.schematic_camera.unwrap(),
        };
        let pins = &app.simulation.targets.pins[&id];
        let site = |n: &str| view.screen(pins.iter().find(|(_, key, _)| key == n).unwrap().0);
        let (a, b) = (site("1"), site("2"));
        assert!(app.simulation.editor.placing.is_some());
        app.simulation.setup.sources.clear();
        click(&mut app, a);
        assert_eq!(
            app.simulation.editor.placing.as_ref().unwrap().positive,
            "+5V",
            "{}",
            app.status
        );
        click(&mut app, a);
        assert!(app.simulation.setup.sources.is_empty());
        let key = |app: &mut DesktopApp, key| {
            for pressed in [true, false] {
                frame(
                    app,
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                );
            }
        };
        key(&mut app, egui::Key::Space);
        assert_ne!(
            app.simulation.editor.placing.as_ref().unwrap().drive.turns,
            0
        );
        key(&mut app, egui::Key::Tab);
        assert!(app.simulation.source_pending());
        key(&mut app, egui::Key::Escape);
        assert!(!app.simulation.source_pending());
        assert!(app.simulation.setup.sources.is_empty());
        app.simulation.start_source("Voltage Source");
        app.simulation.editor.placing.as_mut().unwrap().dc = 5.;
        click(&mut app, a);
        click(&mut app, b);
        assert_eq!(app.simulation.setup.sources.len(), 1, "{}", app.status);
        assert_eq!(
            app.simulation.editor.placing.as_ref().unwrap().name(0),
            "V2"
        );
        key(&mut app, egui::Key::Escape);
        frame(&mut app, vec![]);
        let body = app.simulation.editor.hits[0].1;
        click(&mut app, body);
        assert!(app.simulation.editor.selected.contains(&0));
        assert_eq!(app.revision, revision);
        let d = &mut app.simulation;
        sim::save(&setup, &d.setup).unwrap();
        let saved = sim::load(&setup).unwrap();
        assert!(d.targets.prepare(&d.parts, &saved).is_ok());
        let pin = d
            .targets
            .pins
            .get_mut(&id)
            .unwrap()
            .iter_mut()
            .find(|(_, n, _)| n == "1")
            .unwrap();
        pin.0.x += 5000;
        let moved = pin.0;
        let anchor = saved.sources[0].drive.anchors[0].as_ref().unwrap();
        assert_eq!(d.targets.resolve_drive(anchor), Some((moved, "+5V")));
        d.targets.pins.remove(&id);
        assert!(d.targets.prepare(&d.parts, &saved).is_err());
    }

    #[test]
    fn differential_anchors_and_shared_sensor_edits_are_atomic() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let state =
            eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
                .unwrap();
        let (parts, targets) = sim::schematic_targets(&state);
        let mut d = Dashboard {
            parts,
            targets,
            setup: sim::load(&root.join("simulation/power-io-bypass.edasim")).unwrap(),
            ..Default::default()
        };
        d.setup.analysis = Analysis::OperatingPoint;
        let site = |name: &str, number: &str| {
            let id = state
                .schematic
                .components
                .iter()
                .find(|c| c.designator == name)
                .unwrap()
                .id;
            let (at, _, net) = d.targets.pins[&id]
                .iter()
                .find(|(_, n, _)| n == number)
                .unwrap();
            Site {
                id,
                at: *at,
                net: net.clone(),
                pin: Some(sim::PinProbe {
                    reference: name.into(),
                    pin: number.into(),
                }),
            }
        };
        let a = site("R1", "2");
        let b = site("R1", "1");
        let ground = site("C2", "2");
        assert_eq!(ground.net, d.setup.ground);
        let before = d.setup.clone();
        d.place(ProbeTool::Difference, &a).unwrap();
        assert!(d.place(ProbeTool::Difference, &a).is_err());
        assert_eq!(d.setup, before);
        d.cancel_probe();
        assert!(d.probe.first.is_none());
        for (plus, minus) in [(&ground, &a), (&a, &ground), (&a, &b)] {
            d.place(ProbeTool::Difference, plus).unwrap();
            d.place(ProbeTool::Difference, minus).unwrap();
            assert!(d.probe.first.is_none());
        }
        let pair = sim::difference_label(&d.setup.differential[0]);
        assert!(d.targets.prepare(&d.parts, &d.setup).is_ok());
        d.setup.difference_anchors.get_mut(&pair).unwrap()[1].0 = Id::nil();
        assert!(d.targets.prepare(&d.parts, &d.setup).is_err());
        d.set_enabled(&pair, false);
        assert!(d.targets.prepare(&d.parts, &d.setup).is_ok());
        let pin = a.pin.as_ref().unwrap();
        d.place(ProbeTool::Current, &a).unwrap();
        assert!(d.setup.measures_current(pin) && !d.setup.measures_power(pin));
        d.place(ProbeTool::Power, &a).unwrap();
        assert_eq!(d.setup.currents.len(), 1);
        assert!(d.setup.measures_current(pin) && d.setup.measures_power(pin));
        d.remove_probe(&pin.label());
        assert!(!d.setup.measures_current(pin) && d.setup.measures_power(pin));
        assert_eq!(d.setup.current_anchors[&pin.label()], a.id);
        d.place(ProbeTool::Current, &a).unwrap();
        d.remove_probe(&pin.power_label());
        assert!(d.setup.measures_current(pin) && !d.setup.measures_power(pin));
        d.probe.retarget = Some(pin.label());
        d.place(ProbeTool::Current, &b).unwrap();
        assert_eq!(&d.setup.currents[0], b.pin.as_ref().unwrap());
        assert!(!d.setup.current_anchors.contains_key(&pin.label()));
        assert!(d.targets.prepare(&d.parts, &d.setup).is_ok());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("probes.cfsim");
        sim::save(&path, &d.setup).unwrap();
        assert_eq!(d.setup, sim::load(&path).unwrap());
    }

    #[test]
    fn power_io_canvas_places_and_reopens_probes_without_editing_design() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
        let state =
            eda_format::project_io::load_project(&root.join("power_io_routed/power_io.edaproj"))
                .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("power_io.edaproj");
        eda_format::project_io::save_all(&path, &state).unwrap();
        let setup = path.with_extension("edasim");
        std::fs::copy(root.join("simulation/power-io-bypass.edasim"), &setup).unwrap();
        let host = Host::start(&path, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
        let revision = app.revision;
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 850.));
        let frame = |app: &mut DesktopApp, events| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.editor_keys(ui);
                    app.editor(ui);
                    app.simulation_window(ui.ctx());
                },
            )
            .textures_delta
            .clear();
        };
        let click = |app: &mut DesktopApp, pos| {
            frame(app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                );
            }
        };
        app.simulation.requested = Some(ProbeTool::Current);
        frame(&mut app, vec![]);
        let r = state
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "R1")
            .unwrap();
        let pin = app.simulation.targets.pins[&r.id][0].clone();
        let view = View {
            pcb_origin: None,
            rect,
            camera: app.schematic_camera.unwrap(),
        };
        click(&mut app, view.screen(pin.0));
        assert_eq!(app.simulation.setup.currents.len(), 1, "{}", app.status);
        app.simulation.requested = Some(ProbeTool::Voltage);
        frame(&mut app, vec![]);
        let edge = state
            .schematic
            .wires
            .iter()
            .filter(|w| {
                app.simulation
                    .targets
                    .wires
                    .get(&w.id)
                    .is_some_and(|n| n == "+5V")
            })
            .flat_map(|w| w.vertices.windows(2))
            .max_by_key(|p| p[0].x.abs_diff(p[1].x) + p[0].y.abs_diff(p[1].y))
            .unwrap();
        let mid = view.screen(edge[0]).lerp(view.screen(edge[1]), 0.5);
        click(&mut app, mid);
        assert!(
            app.simulation.setup.voltage_anchors.contains_key("+5V"),
            "{}",
            app.status
        );
        assert_eq!(app.revision, revision);
        sim::save(&setup, &app.simulation.setup).unwrap();
        app.simulation.read(setup);
        let d = &mut app.simulation;
        assert_eq!(d.setup.currents.len(), 1);
        assert!(d.targets.prepare(&d.parts, &d.setup).is_ok());
        let label = d.setup.currents[0].label();
        assert_eq!(d.setup.current_anchors[&label], r.id);
        d.setup.current_anchors.insert(label.clone(), Id::nil());
        assert!(d.targets.prepare(&d.parts, &d.setup).is_err());
        assert!(d.marker_location(&state.schematic, &label).is_none());
        d.setup.current_anchors.insert(label, r.id);
        let original = d.setup.voltage_anchors["+5V"];
        d.setup
            .voltage_anchors
            .insert("+5V".into(), (original.0, Point::new(-12345, -98765)));
        assert!(d.targets.prepare(&d.parts, &d.setup).is_err());
        assert!(d.marker_location(&state.schematic, "+5V [V]").is_none());
        d.setup.voltage_anchors.insert("+5V".into(), original);
        assert!(d.marker_location(&state.schematic, "I(V1) [A]").is_none());
        d.plot = Some(Plot {
            operating: None,
            more: vec![],
            varied: Default::default(),
            readings: vec![],
            comparisons: vec![],
            analysis: Analysis::Ac,
            axis: vec![1., 10.],
            traces: vec![sim::Trace {
                label: "+5V [V]".into(),
                values: vec![0.1, 0.2],
                phase_deg: vec![0., 0.],
            }],
        });
        assert_eq!(
            d.last_value("+5V [V]").as_deref(),
            Some("200.000 mV ∠0.00°")
        );
        let old = d.setup.clone();
        d.setup.display.styles.insert(
            "+5V [V]".into(),
            sim::ProbeStyle {
                alias: "Rail".into(),
                color: Some([10, 144, 245]),
                hide_name: false,
                hide_value: true,
            },
        );
        d.remember(old);
        assert!(d.plot.is_some());
        assert_eq!(d.trace_color("+5V [V]"), Color32::from_rgb(10, 144, 245));
        // Force the body directly over a wire that the block editor
        // would pick up on the first movement past the drag threshold.
        assert!(wire_at(&state, &view, mid).is_some());
        let offset = view.native_at_step(view.screen(Point::default()) + Vec2::new(-42., 22.), 1);
        d.setup.display.offsets.insert("+5V [V]".into(), offset);
        let start = mid;
        let end = start + Vec2::new(110., -80.);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![egui::Event::PointerMoved(start)]);
        frame(&mut app, vec![button(start, true)]);
        frame(&mut app, vec![egui::Event::PointerMoved(end)]);
        assert!(!app.block_editor.busy());
        assert!(app.simulation.probe.drag.is_some());
        frame(&mut app, vec![button(end, false)]);
        assert_ne!(app.simulation.setup.display.offsets["+5V [V]"], offset);
        assert!(app.simulation.plot.is_some());
        assert_eq!(app.revision, revision);
        assert_eq!(app.simulation.setup.voltage_anchors["+5V"], original);
        // Repeat over the same wire with an independent operating-point
        // annotation. Hold without moving first, then drag and release.
        let op_key = "op A I(R1-2) [A]";
        let d = &mut app.simulation;
        let pin2 = d.targets.pins[&r.id]
            .iter()
            .find(|(_, key, _)| key == "2")
            .unwrap()
            .0;
        let op_offset = view.native_at_step(
            view.screen(Point::default()) + (mid - view.screen(pin2)) + Vec2::new(-42., 22.),
            1,
        );
        d.setup.display.offsets.insert(op_key.into(), op_offset);
        d.setup.display.operating = [false, false, true];
        let plot = d.plot.as_mut().unwrap();
        plot.analysis = Analysis::OperatingPoint;
        plot.operating = Some(sim::OperatingReadings {
            outward: [("I(R1-2) [A]".into(), -0.001)].into(),
            ..Default::default()
        });
        let drop = mid + Vec2::new(95., 70.);
        frame(&mut app, vec![egui::Event::PointerMoved(mid)]);
        frame(&mut app, vec![button(mid, true)]);
        frame(&mut app, vec![]);
        frame(&mut app, vec![egui::Event::PointerMoved(drop)]);
        assert!(!app.block_editor.busy());
        assert_eq!(
            app.simulation
                .probe
                .drag
                .as_ref()
                .map(|(key, _)| key.as_str()),
            Some(op_key)
        );
        frame(&mut app, vec![button(drop, false)]);
        assert_ne!(app.simulation.setup.display.offsets[op_key], op_offset);
        assert_eq!(app.revision, revision);
        let plot = app.simulation.plot.as_mut().unwrap();
        plot.analysis = Analysis::Ac;
        plot.operating = None;
        app.simulation.setup.display.operating = [false; 3];
        click(&mut app, end);
        assert!(app.simulation.open && app.simulation.page == 2);
        // A badge click stows the always-on-top Dashboard, even after F9.
        click(&mut app, end - Vec2::new(20., 0.));
        assert_eq!(app.simulation.probe.selected.as_deref(), Some("+5V [V]"));
        assert!(!app.simulation.open);
        click(&mut app, end);
        assert!(app.simulation.open && app.simulation.page == 2);
        app.simulation.locate = Some("+5V [V]".into());
        frame(&mut app, vec![]);
        assert!(!app.simulation.open);
        assert_eq!(
            app.focused.unwrap().1,
            app.simulation.setup.voltage_anchors["+5V"].1
        );
    }
}

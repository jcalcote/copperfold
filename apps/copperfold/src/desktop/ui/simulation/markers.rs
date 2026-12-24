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
        let old = self.setup.clone();
        let label = match tool {
            ProbeTool::Voltage => {
                if site.net == self.setup.ground {
                    return Err("Reference node is already 0 V · choose another net");
                }
                if !self.setup.parts.iter().any(|b| {
                    !b.instance.excluded
                        && self.parts.get(&b.reference).is_some_and(|p| {
                            b.pins()
                                .into_iter()
                                .any(|key| p.pins.get(key) == Some(&site.net))
                        })
                }) {
                    return Err("Outside simulation scope · select the connected model in Models");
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
            ProbeTool::Current => {
                let pin = site.pin.as_ref().ok_or("Choose a pin endpoint")?;
                if self
                    .parts
                    .get(&pin.reference)
                    .and_then(|p| p.pins.get(&pin.pin))
                    != Some(&site.net)
                {
                    return Err("Missing or ambiguous physical pin · check component designators");
                }
                if !self.setup.parts.iter().any(|b| {
                    !b.instance.excluded
                        && b.reference == pin.reference
                        && b.pins().contains(&pin.pin.as_str())
                }) {
                    return Err("Pin outside simulation scope · check Models and pin assignment");
                }
                if !self.setup.currents.contains(pin) {
                    if self.setup.currents.len() >= 32 {
                        return Err("Maximum 32 current probes");
                    }
                    if self.setup.currents.iter().any(|p| p.label() == pin.label()) {
                        return Err("Ambiguous current probe label");
                    }
                    self.setup.currents.push(pin.clone());
                }
                self.targets.track_probe(&mut self.setup, pin);
                self.setup.current_anchors.insert(pin.label(), site.id);
                pin.label()
            }
        };
        self.setup.disabled_probes.remove(&label);
        if old != self.setup {
            self.remember(old);
        }
        self.placing = None;
        Ok(format!(
            "{label} placed · F9 to run · Save setup as… to retain probes"
        ))
    }

    pub(super) fn marker_location(
        &self,
        schematic: &eda_model::Schematic,
        label: &str,
    ) -> Option<(Id, Option<Id>, Point)> {
        use eda_engine::channels;
        let voltage = label.strip_suffix(" [V]");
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
            && let Some(&(id, at)) = self.setup.voltage_anchors.get(net)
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
    fn show_trace(&mut self, label: &str) {
        self.open = true;
        self.reveal = true;
        if self.setup.disabled_probes.contains(label) {
            self.page = 1;
            self.message = format!("{label} disabled · enable before running");
        } else if let Some(index) = self
            .plot
            .as_ref()
            .and_then(|p| p.traces.iter().position(|t| t.label == label))
        {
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
        painter: &egui::Painter,
        response: &egui::Response,
        view: &View,
        state: &ProjectState,
    ) -> bool {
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
                return true;
            }
        }
        if d.hidden {
            return false;
        }
        let mut markers = vec![];
        for net in &d.setup.probes {
            let anchor = d.setup.voltage_anchors.get(net);
            let at = if let Some((id, pt)) = anchor {
                let Some(net) = d.targets.anchored_net(net, *id, *pt) else {
                    continue;
                };
                wires
                    .iter()
                    .find(|w| {
                        physical(w.id) == *id
                            && d.targets.wires.get(id).map(String::as_str) == Some(net)
                    })
                    .map(|_| *pt)
                    .or_else(|| {
                        pins.iter()
                            .find(|p| p.id == *id && p.net == net && p.at == *pt)
                            .map(|p| p.at)
                    })
            } else {
                // Use the same deterministic pin as dashboard navigation.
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
            if let Some(p) = at {
                markers.push((p, format!("{net} [V]"), Color32::from_rgb(0, 100, 128)))
            }
        }
        for pin in &d.setup.currents {
            if let Some(p) = pins
                .iter()
                .find(|p| p.pin.as_ref() == Some(pin) && d.targets.current_at(&d.setup, pin, p.id))
            {
                markers.push((p.at, pin.label(), Color32::from_rgb(153, 61, 8)));
                if !d.setup.disabled_probes.contains(&pin.label())
                    && d.plot
                        .as_ref()
                        .is_some_and(|plot| plot.analysis == Analysis::OperatingPoint)
                {
                    markers.push((p.at, pin.power_label(), Color32::from_rgb(100, 59, 140)));
                }
            }
        }
        let mut tags = vec![];
        for (pt, label, color) in markers {
            let pos = view.screen(pt);
            if !view.rect.contains(pos) {
                continue;
            }
            let disabled = d.setup.disabled_probes.contains(&label);
            let color = if disabled {
                color.gamma_multiply(0.45)
            } else {
                color
            };
            let mut text = label.clone();
            if !disabled
                && let Some(plot) = d.plot.as_ref().and_then(|root| root.passes().nth(d.pass))
                && plot.analysis == Analysis::OperatingPoint
                && let Some(t) = plot.traces.iter().find(|t| t.label == label)
            {
                let (name, unit) = label.rsplit_once(' ').unwrap_or((&label, ""));
                let value = t.values[0];
                let (scale, prefix) = match value.abs() {
                    0. => (1., ""),
                    x if x < 0.001 => (1e6, "µ"),
                    x if x < 1. => (1e3, "m"),
                    _ => (1., ""),
                };
                text = format!(
                    "{name}  {:.3} {prefix}{}",
                    value * scale,
                    unit.trim_matches(['[', ']'])
                );
            }
            let galley =
                painter.layout_no_wrap(text, egui::FontId::proportional(13.), Color32::WHITE);
            let size = galley.size() + Vec2::new(12., 6.);
            let Some(rect) = tag_rect(view.rect, pos, size, &occupied) else {
                painter.circle_filled(pos, 4., color);
                continue;
            };
            occupied.push(rect);
            painter.line_segment([pos, rect.left_center()], Stroke::new(1.5, color));
            painter.circle_filled(pos, 4., color);
            tags.push((rect, color, galley, label));
        }
        // Keep leaders behind every label, including those in other columns.
        for (rect, color, galley, label) in tags {
            painter.rect_filled(rect, 4., color);
            painter.galley(rect.min + Vec2::new(6., 3.), galley, Color32::WHITE);
            if d.placing.is_none() && response.hover_pos().is_some_and(|p| rect.contains(p)) {
                painter
                    .ctx()
                    .set_cursor_icon(egui::CursorIcon::PointingHand);
                if response.clicked() {
                    d.show_trace(&label);
                    return true;
                }
            }
        }
        let Some(tool) = d.placing else { return false };
        if response.secondary_clicked() {
            d.cancel_probe();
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
                    && (tool == ProbeTool::Current || p.net != first.net)
            })
        });
        if candidates.is_empty() && tool == ProbeTool::Voltage {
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
                name,
                egui::FontId::proportional(14.),
                Color32::from_rgb(0, 88, 99),
            );
            if response.clicked() {
                self.status = d.place(tool, &site).unwrap_or_else(String::from);
            }
        } else if response.clicked() {
            self.status = "No compiled probe target · check the sheet or select a channel".into();
        }
        true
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
        if self.placing.is_some() {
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
        click(&mut app, mid + Vec2::new(21., -22.));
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

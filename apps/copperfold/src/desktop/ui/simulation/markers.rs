//! Probe overlays belong to a saved experiment, never to the electrical drawing.
use super::*;

struct Site {
    id: Id,
    at: Point,
    net: String,
    pin: Option<sim::PinProbe>,
}

impl Dashboard {
    pub(in super::super) fn is_placing(&self) -> bool {
        self.placing.is_some()
    }

    fn place(&mut self, tool: ProbeTool, site: &Site) -> Result<String, &'static str> {
        let label = match tool {
            ProbeTool::Voltage => {
                if site.net == self.setup.ground {
                    return Err("Reference node is already 0 V · choose another net");
                }
                if !self.setup.parts.iter().any(|b| {
                    self.parts.get(&b.reference).is_some_and(|p| {
                        b.pins()
                            .into_iter()
                            .any(|key| p.pins.get(key) == Some(&site.net))
                    })
                }) {
                    return Err("Outside simulation scope · select the connected model in Models");
                }
                if !self.setup.probes.contains(&site.net) {
                    self.setup.probes.push(site.net.clone());
                    self.invalidate();
                }
                self.setup
                    .voltage_anchors
                    .insert(site.net.clone(), (site.id, site.at));
                format!("{} [V]", site.net)
            }
            ProbeTool::Current => {
                let pin = site.pin.as_ref().ok_or("Choose a pin endpoint")?;
                if !self
                    .setup
                    .parts
                    .iter()
                    .any(|b| b.reference == pin.reference && b.pins().contains(&pin.pin.as_str()))
                {
                    return Err("Pin outside simulation scope · check Models and pin assignment");
                }
                if !self.setup.currents.contains(pin) {
                    self.setup.currents.push(pin.clone());
                    self.invalidate();
                }
                pin.label()
            }
        };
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
        let current = self
            .setup
            .currents
            .iter()
            .find(|p| p.label() == label || p.power_label() == label);
        if let Some(net) = voltage
            && let Some(&(id, at)) = self.setup.voltage_anchors.get(net)
        {
            if let Some((c, channel, _)) = channels::locate(schematic, id) {
                let point = self
                    .targets
                    .pins
                    .get(&id)?
                    .iter()
                    .find(|(p, _, n)| n == net && *p == at)?
                    .0;
                return Some((c.id, channel, point));
            }
            if self.targets.wires.get(&id)? != net {
                return None;
            }
            for wire in &schematic.wires {
                if wire.id == id {
                    return Some((id, None, at));
                }
                for sym in schematic.instances(wire.sheet_id) {
                    if channels::scoped(sym.id, wire.id) == id {
                        return Some((wire.id, Some(sym.id), at));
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
                    || current.is_some_and(|p| p.reference == name && p.pin == *number)
                {
                    return Some((component.id, channel, *at));
                }
            }
        }
        None
    }
    fn show_trace(&mut self, label: &str) {
        self.open = true;
        self.reveal = true;
        if let Some(index) = self
            .plot
            .as_ref()
            .and_then(|p| p.traces.iter().position(|t| t.label == label))
        {
            if self.trace != index {
                self.trace = index;
                self.record_waveforms();
            }
            self.page = 2;
            self.measured.clear();
        } else {
            self.page = 1;
            self.message = "Run simulation (F9) to measure this probe".into();
        }
    }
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
        if d.hidden
            || !d.initialized
            || d.revision != self.revision
            || self.tool != Tool::Select
            || self.dragging
        {
            return false;
        }
        let physical = |id| {
            self.documents
                .hierarchy
                .compiled
                .map_or(id, |instance| eda_engine::channels::scoped(instance, id))
        };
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
        let mut markers = vec![];
        for net in &d.setup.probes {
            let anchor = d.setup.voltage_anchors.get(net);
            let at = if let Some((id, pt)) = anchor {
                wires
                    .iter()
                    .find(|w| physical(w.id) == *id && d.targets.wires.get(id) == Some(net))
                    .and_then(|w| nearest(w, view, view.screen(*pt)))
                    .or_else(|| {
                        pins.iter()
                            .find(|p| p.id == *id && &p.net == net && p.at == *pt)
                            .map(|p| p.at)
                    })
            } else {
                pins.iter().find(|p| &p.net == net).map(|p| p.at)
            };
            if let Some(p) = at {
                markers.push((p, format!("{net} [V]"), Color32::from_rgb(0, 100, 128)))
            }
        }
        for pin in &d.setup.currents {
            if let Some(p) = pins.iter().find(|p| p.pin.as_ref() == Some(pin)) {
                markers.push((p.at, pin.label(), Color32::from_rgb(153, 61, 8)));
                if d.plot
                    .as_ref()
                    .is_some_and(|plot| plot.analysis == Analysis::OperatingPoint)
                {
                    markers.push((p.at, pin.power_label(), Color32::from_rgb(100, 59, 140)));
                }
            }
        }
        let mut occupied: Vec<Rect> = vec![];
        for (pt, label, color) in markers {
            let pos = view.screen(pt);
            if !view.rect.contains(pos) {
                continue;
            }
            let mut text = label.clone();
            if let Some(plot) = d.plot.as_ref().and_then(|root| root.passes().nth(d.pass))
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
            let x = (pos.x + 13.).min(view.rect.right() - size.x);
            let mut rect = Rect::from_min_size(
                Pos2::new(x, (pos.y - size.y - 11.).max(view.rect.top())),
                size,
            );
            while occupied.iter().any(|r| r.intersects(rect)) {
                rect = rect.translate(Vec2::new(0., size.y + 2.));
            }
            occupied.push(rect);
            painter.line_segment([pos, rect.left_center()], Stroke::new(1.5, color));
            painter.circle_filled(pos, 4., color);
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
        let pin = pins
            .into_iter()
            .filter(|p| view.screen(p.at).distance(pos) <= 8.)
            .min_by(|a, b| {
                view.screen(a.at)
                    .distance_sq(pos)
                    .total_cmp(&view.screen(b.at).distance_sq(pos))
            });
        let site = pin.or_else(|| {
            if tool != ProbeTool::Voltage {
                return None;
            }
            let id = wire_at(state, view, pos)?;
            let wire = wires.iter().find(|w| w.id == id)?;
            let id = physical(id);
            Some(Site {
                id,
                at: nearest(wire, view, pos)?,
                net: d.targets.wires.get(&id)?.clone(),
                pin: None,
            })
        });
        if let Some(site) = site {
            let at = view.screen(site.at);
            painter.circle_stroke(at, 7., Stroke::new(2., Color32::from_rgb(0, 130, 99)));
            let name = if tool == ProbeTool::Current {
                site.pin.as_ref().unwrap().label()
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(sim::prepare(&d.parts, &d.setup).is_ok());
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

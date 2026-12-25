use super::*;

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    #[default]
    Square,
    Diagonal,
    Free,
    Auto,
}
use Mode::*;
impl Mode {
    const ALL: [Self; 4] = [Square, Diagonal, Free, Auto];
    pub(super) fn next(self) -> Self {
        match self {
            Square => Diagonal,
            Diagonal => Free,
            Free => Auto,
            Auto => Square,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Square => "90°",
            Diagonal => "45°",
            Free => "Any Angle",
            Auto => "Auto Wire",
        }
    }
    pub(super) fn lookahead(self) -> bool {
        matches!(self, Square | Diagonal)
    }
    fn plan(
        self,
        s: &ProjectState,
        path: &[Point],
        target: Point,
        forward: bool,
        avoid: bool,
    ) -> Option<Vec<Point>> {
        let Some(&from) = path.last() else {
            return Some(vec![target]);
        };
        if from == target {
            return Some(Vec::new());
        }
        Some(match self {
            Square => corner_path(from, target, CornerStyle::Orthogonal, forward),
            Diagonal => corner_path(from, target, CornerStyle::Track45, forward),
            Free => vec![target],
            Auto => eda_engine::schematic_selection::auto_wire(
                s,
                s.schematic.sheets.first()?.id,
                path,
                target,
                avoid,
            )?,
        })
    }
}
impl DesktopApp {
    pub(super) fn wire_status(&self) -> String {
        if self.bus.is_some_and(|b| b.harness_entry) {
            return "Harness Entry · choose a signal harness · Space rotate · X/Y mirror · Tab settings · Esc exit".into();
        }
        if self.bus.is_some_and(|b| b.entry) {
            return "Bus Entry · click bus end · Space rotate · X/Y mirror · Esc exit".into();
        }
        let sub = match (self.wire_mode, self.wire_forward) {
            (Square, true) => " · horizontal first",
            (Square, false) => " · vertical first",
            (Diagonal, true) => " · diagonal first",
            (Diagonal, false) => " · diagonal last",
            _ => "",
        };
        format!(
            "{} · {}{} · {} · Shift+Space mode · Shift+E snap {} · Tab settings",
            if self.harness.is_some() {
                "Signal Harness"
            } else if self.bus.is_some() {
                "Bus"
            } else {
                "Wire"
            },
            self.wire_mode.name(),
            sub,
            if self.path.is_empty() {
                "click to start"
            } else {
                "Backspace retracts · Esc finishes"
            },
            if self.preferences.wiring.electrical {
                "on"
            } else {
                "off"
            }
        )
    }
    pub(super) fn wire_options(&mut self, ui: &mut egui::Ui) {
        if self.bus.is_none() {
            ui.strong("Wire");
        }
        for mode in Mode::ALL {
            ui.radio_value(&mut self.wire_mode, mode, mode.name());
        }
        ui.separator();
        match self.wire_mode {
            Auto => {
                ui.strong("Point to Point Router");
                ui.checkbox(&mut self.avoid_crossings, "Avoid crossing wires");
                ui.weak(
                    "Blocked paths stay unplaced. Click intermediate points to guide the route.",
                );
            }
            Free => {
                ui.label("Click to place each segment.");
            }
            mode => {
                let labels = if mode == Square {
                    ["Horizontal first", "Vertical first"]
                } else {
                    ["Diagonal first", "Diagonal last"]
                };
                ui.radio_value(&mut self.wire_forward, true, labels[0]);
                ui.radio_value(&mut self.wire_forward, false, labels[1]);
                ui.weak("Click to fix the solid segment. The dashed segment follows the cursor until you connect.");
            }
        }
        if ui
            .checkbox(
                &mut self.preferences.wiring.electrical.clone(),
                "Snap to electrical objects (Shift+E)",
            )
            .changed()
        {
            self.toggle_electrical()
        }
    }
    pub(super) fn planned_wire(
        &self,
        s: &ProjectState,
        target: Point,
        finish: bool,
    ) -> Option<Vec<Point>> {
        let mut points = self.wire_mode.plan(
            s,
            &self.path,
            target,
            self.wire_forward,
            self.avoid_crossings,
        )?;
        if !finish && self.wire_mode.lookahead() {
            points.truncate(1);
        }
        Some(points)
    }
    pub(super) fn wire_hotspot(&self, s: &ProjectState, v: &View, p: Pos2) -> Option<Point> {
        if !self.preferences.wiring.electrical {
            return None;
        }
        if (self.tool == Tool::Label && eda_engine::bus::indexed(&self.label))
            || self.bus.is_some_and(|b| b.entry)
        {
            let snapped = buses::snap(s, v, p, self.grid);
            if snapped.is_some() || self.tool != Tool::Label || !s.manifest.exact_names() {
                return snapped;
            }
        }
        let radius = f32::from(self.preferences.wiring.radius.clamp(1, 64));
        schematic_hotspot_radius(s, v, p, self.snap_step(), None, radius).or_else(|| {
            if self.tool != Tool::Wire
                || self.bus.is_some()
                || !self.preferences.wiring.automatic_entries
            {
                return None;
            }
            let grid = v.native(p, self.snap_step());
            s.schematic
                .sheets
                .first()?
                .symbols
                .iter()
                .filter_map(|sym| eda_engine::hierarchy::edge_point(sym, grid).ok())
                .map(|q| (v.screen(q).distance(p), q))
                .filter(|(dist, _)| *dist <= radius)
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, q)| q)
        })
    }
    pub(super) fn wire_entry_preview(&self, s: &ProjectState, tail: &[Point]) -> Option<String> {
        let sheet = s.schematic.sheets.first()?;
        let start = *self.path.first()?;
        let end = *tail.last()?;
        if ![start, end].into_iter().any(|p| {
            sheet
                .symbols
                .iter()
                .any(|sym| eda_engine::hierarchy::edge_point(sym, p).ok() == Some(p))
        }) {
            return None;
        }
        let mut preview = s.clone();
        if let Some(full) = &self.documents.full_schematic {
            preview.schematic = full.clone();
        }
        preview.schematic.wires.push(eda_model::Wire {
            id: Id::new_v4(),
            sheet_id: sheet.id,
            vertices: self.path.iter().chain(tail).copied().collect(),
            width_um: None,
            color: Default::default(),
        });
        match eda_engine::hierarchy::wire_entries(&preview, preview.schematic.wires.last()?) {
            Ok(entries) => entries
                .first()
                .map(|(_, _, name, _)| format!("Sheet Entry · {name}")),
            Err(e) => Some(e.to_string()),
        }
    }
}

// The compiler requires an exact integer point on the wire. Floating-point
// projection followed by independent x/y rounding can miss a diagonal.
pub(super) fn project(a: Point, b: Point, fraction: f64) -> Point {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let (mut n, mut m) = (dx.unsigned_abs(), dy.unsigned_abs());
    while m != 0 {
        (n, m) = (m, n % m)
    }
    if n == 0 {
        return a;
    }
    let step = (fraction * n as f64).round() as i64;
    Point::new(a.x + dx / n as i64 * step, a.y + dy / n as i64 * step)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_entry_snap_preview_cancel_commit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Wires.edaproj");
        let state = eda_engine::fixture::empty_project("Wires");
        let parent = state.schematic.sheets[0].id;
        let mut engine = eda_engine::Engine::new(state);
        engine
            .execute(
                engine.revision(),
                Command::AddChildSheet {
                    parent,
                    name: "MID".into(),
                    position: coordinate(Point::new(60_000_000, 40_000_000)),
                },
            )
            .unwrap();
        eda_format::project_io::save_all(&file, engine.snapshot()).unwrap();
        let host = Host::start(&file, SessionMode::Visible).unwrap();
        let mut app = DesktopApp::new(Client::attach(&file).unwrap(), Some(host));
        app.select_tab(Tab::Schematic);
        app.bar_tool(Tool::Wire);
        app.grid = 1.;
        app.preferences.wiring = wire_settings::Settings::default();
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1400.)),
            camera: Camera {
                scale: 10.,
                vertical: 1.,
                center: Vec2::ZERO,
            },
        };
        let snapped = view.native(
            view.screen(Point::new(60_000_000, 42_000_000)),
            app.snap_step(),
        );
        let to = Point::new(60_000_000, snapped.y);
        let near = view.screen(to) - Vec2::new(6., 0.);
        assert_eq!(
            app.wire_hotspot(app.state.as_ref().unwrap(), &view, near),
            None
        );
        app.preferences.wiring.automatic_entries = true;
        assert_eq!(
            app.wire_hotspot(app.state.as_ref().unwrap(), &view, near),
            Some(to)
        );
        app.path.push(to);
        app.commit_path();
        assert!(
            app.state.as_ref().unwrap().schematic.sheets[0].symbols[0]
                .entries
                .is_empty()
        );
        app.path.push(Point::new(20_000_000, 42_000_000));
        assert_eq!(
            app.wire_entry_preview(app.state.as_ref().unwrap(), &[to])
                .as_deref(),
            Some("Sheet Entry · Net1")
        );
        app.path.push(to);
        app.commit_path();
        assert_eq!(
            app.state.as_ref().unwrap().schematic.sheets[0].symbols[0].entries[0].name,
            "Net1"
        );
    }
    #[test]
    fn mode_cycle_and_exact_projection() {
        let mut mode = Square;
        let s = eda_engine::fixture::empty_project("Wires");
        let a = Point::new(0, 0);
        let b = Point::new(60, 30);
        for m in Mode::ALL {
            assert_eq!(mode, m);
            let points = mode.plan(&s, &[a], b, true, true).unwrap();
            assert_eq!(points.last(), Some(&b));
            match mode {
                Square => assert_eq!(points[0], Point::new(60, 0)),
                Diagonal => assert_eq!(points[0], Point::new(30, 30)),
                Free => assert_eq!(points, [b]),
                Auto => assert!(points.len() >= 2),
            }
            mode = mode.next();
        }
        assert_eq!(mode, Square);
        assert_eq!(project(a, b, 0.51), Point::new(30, 15));
    }
}

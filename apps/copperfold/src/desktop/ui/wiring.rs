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
            if self.bus.is_some() && mode == Auto {
                continue;
            }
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
            return buses::snap(s, v, p, self.grid);
        }
        schematic_hotspot_radius(
            s,
            v,
            p,
            self.snap_step(),
            None,
            f32::from(self.preferences.wiring.radius.clamp(1, 64)),
        )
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

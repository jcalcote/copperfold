//! Explicit selection tools own the canvas from arming through completion.
//! Geometry is evaluated in the final view. Samples remain unsnapped world points.
use super::*;
use eda_engine::geometry::{inside_polygon, penetrates};
use egui::{Event, Key, PointerButton::Primary};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Inside,
    Outside,
    Crossing,
    Line,
    Lasso,
}
use Mode::*;
pub(in crate::desktop::ui) struct Gesture {
    mode: Mode,
    select: bool,
    tab: Tab,
    revision: Option<ProjectRevision>,
    points: Vec<Vec2>,
    poly: bool,
    down: bool,
    shift: bool,
    ctrl: bool,
}

fn valid(points: &[P]) -> bool {
    let Some(&a) = points.first() else {
        return false;
    };
    let Some(b) = points.iter().find(|&&b| b != a) else {
        return false;
    };
    points
        .iter()
        .any(|q| (q.x - a.x) * (b.y - a.y) != (q.y - a.y) * (b.x - a.x))
}
fn enclosed(s: Shape, points: &[P]) -> bool {
    // Each part is convex. Test a point inside it, then reject any edge
    // entering its interior, including a concavity between two included ends.
    inside_polygon(s.midpoint(), points)
        && !points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .any(|(&a, &b)| penetrates(s, a, b))
}
struct Region {
    mode: Mode,
    rect: Rect,
    line: Shape,
    points: Vec<P>,
}
impl Region {
    fn new(mode: Mode, path: &[Pos2]) -> Option<Self> {
        let (&a, &b) = (path.first()?, path.last()?);
        let rect = Rect::from_two_pos(a, b);
        let points = path.iter().copied().map(p).collect::<Vec<_>>();
        match mode {
            Lasso if !valid(&points) => return None,
            Line if a == b => return None,
            Inside | Outside | Crossing if !rect.is_positive() => return None,
            _ => {}
        }
        Some(Self {
            mode,
            rect,
            line: Shape::Capsule(p(a), p(b), 0.),
            points,
        })
    }
    fn filled(&self, parts: &[Shape], contains: bool) -> bool {
        match self.mode {
            Outside => !contains && self.matches(parts),
            Line | Crossing => contains || self.matches(parts),
            _ => self.matches(parts),
        }
    }
    fn matches(&self, parts: &[Shape]) -> bool {
        match self.mode {
            Inside => parts.iter().all(|&s| self.rect.contains_rect(extent(s))),
            Outside => parts
                .iter()
                .all(|&s| separation(s, rect_shape(self.rect)) > 0.),
            Crossing => parts
                .iter()
                .any(|&s| separation(s, rect_shape(self.rect)) == 0.),
            Line => parts.iter().any(|&s| separation(s, self.line) == 0.),
            Lasso => parts.iter().all(|&s| enclosed(s, &self.points)),
        }
    }
}
impl Gesture {
    fn prompt(&self) -> String {
        let verb = if self.select { "Select" } else { "Deselect" };
        let instruction = match self.mode {
            Lasso if self.poly => {
                "Lasso · Polyline · click vertices · Enter or double-click finishes · Space Free-form"
            }
            Lasso if self.tab == Tab::Pcb => {
                "Lasso · Free-form · drag and release · Space Polyline"
            }
            Lasso => "Lasso · drag and release",
            Inside => "Inside Area · drag a rectangle",
            Outside => "Outside Area · drag a rectangle",
            Crossing => "Touching Rectangle · drag a rectangle",
            Line => "Touching Line · drag a line",
        };
        format!("{verb} {instruction} · Esc cancels")
    }
    fn push(&mut self, point: Vec2) {
        if self.points.last() != Some(&point) {
            self.points.push(point);
        }
    }
    fn event(&mut self, event: &Event, view: &View, over: bool, double: bool) -> bool {
        match *event {
            Event::Key {
                key: Key::Space,
                pressed: true,
                repeat: false,
                ..
            } if self.tab == Tab::Pcb && self.mode == Lasso => self.poly = !self.poly,
            Event::Key {
                key: Key::Enter,
                pressed: true,
                ..
            } if self.poly => return true,
            Event::PointerButton {
                pos,
                button: Primary,
                pressed: true,
                modifiers,
            } if over && view.rect.contains(pos) => {
                if self.points.is_empty() {
                    self.shift = modifiers.shift;
                    self.ctrl = modifiers.ctrl && self.tab == Tab::Pcb;
                }
                self.down = true;
                self.push(view.world_mm(pos));
            }
            Event::PointerMoved(pos) if self.mode == Lasso && self.down && !self.poly => {
                self.push(view.world_mm(pos))
            }
            Event::PointerButton {
                pos,
                button: Primary,
                pressed: false,
                ..
            } if self.down => {
                self.down = false;
                if !self.poly {
                    self.push(view.world_mm(pos));
                }
                return !self.poly || double;
            }
            _ => {}
        }
        false
    }
}
impl DesktopApp {
    pub(super) fn area_commands(&mut self, ui: &mut egui::Ui, select: bool) {
        for (mode, name) in [
            (Inside, "Inside Area"),
            (Outside, "Outside Area"),
            (
                Lasso,
                if select {
                    "Lasso Select"
                } else {
                    "Lasso Deselect"
                },
            ),
            (Crossing, "Touching Rectangle"),
            (Line, "Touching Line"),
        ] {
            if ui
                .add_enabled(
                    !(self.tab.is_schematic() && self.sch_filter.text.active()),
                    egui::Button::new(name),
                )
                .clicked()
            {
                let gesture = Gesture {
                    mode,
                    select,
                    tab: self.tab,
                    revision: self.revision,
                    points: vec![],
                    down: false,
                    poly: false,
                    shift: false,
                    ctrl: false,
                };
                self.status = gesture.prompt();
                self.selection.rectangle = Some(gesture);
                ui.close();
            }
        }
        if select
            && ui
                .add_enabled(
                    self.selection.segments.is_empty()
                        && !(self.tab.is_schematic() && self.sch_filter.text.active()),
                    egui::Button::new("Toggle Selection"),
                )
                .clicked()
        {
            if let (Some(s), Some(rev)) = (&self.state, self.revision) {
                self.object_list.update(s, rev, self.tab);
                let ids = self
                    .object_list
                    .rows
                    .iter()
                    .filter(|r| !self.selection.contains(r.id))
                    .map(|r| r.id)
                    .collect();
                self.selection.replace(None);
                self.selection.restore_ids(ids);
                self.refresh_selection();
                self.status = self.selection.selected_count();
            }
            ui.close();
        }
    }
    pub(in crate::desktop::ui) fn area_canvas(
        &mut self,
        ui: &egui::Ui,
        r: &egui::Response,
        v: &View,
        s: &ProjectState,
    ) {
        let painter = ui.painter_at(v.rect);
        let hits = if self.tab == Tab::Pcb {
            painter.rect_filled(v.rect, 0., self.workspace_color);
            self.paint_board(&painter, s, v, &self.selection, self.grid, false);
            draw_pcb_components(&painter, s, v, &self.selection, self.pcb_options());
            captions::SheetHits::default()
        } else {
            painter.rect_filled(v.rect, 0., Color32::from_rgb(188, 196, 201));
            self.paint_sheet(&painter, s, v, &self.selection)
        };
        self.prepare_selection(&painter, s, v, &hits, r);
        let mut gesture = self.selection.rectangle.take().unwrap();
        let cancel = gesture.tab != self.tab
            || gesture.revision != self.revision
            || self.tool != Tool::Select
            || self.tab.is_schematic() && self.documents.hierarchy.compiled.is_some()
            || ui.input(|i| {
                !i.focused
                    || i.key_pressed(Key::Escape)
                    || i.pointer.secondary_down()
                    || i.pointer.secondary_released()
            });
        if cancel {
            if ui.input(|i| i.pointer.any_down()) {
                self.swallow_release();
            }
            ui.ctx().stop_dragging();
            self.status = "Area selection canceled".into();
            return;
        }
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        let over = r.hovered() || r.is_pointer_button_down_on() || r.clicked();
        let double = r.double_clicked();
        let finish = ui.input(|i| {
            i.events
                .iter()
                .any(|event| gesture.event(event, v, over, double))
        });
        let mut path = gesture
            .points
            .iter()
            .map(|q| {
                v.rect.center()
                    + (*q - v.camera.center) * Vec2::new(1., v.camera.vertical) * v.camera.scale
            })
            .collect::<Vec<_>>();
        if !finish {
            self.status = gesture.prompt();
            if let (Some(&start), Some(end)) =
                (path.first(), ui.input(|i| i.pointer.interact_pos()))
            {
                let color = if gesture.mode == Crossing {
                    Color32::from_rgb(45, 185, 95)
                } else {
                    Color32::from_rgb(50, 140, 250)
                };
                let stroke = Stroke::new(1.8, color);
                match gesture.mode {
                    Lasso => {
                        path.push(end);
                        painter.add(egui::Shape::closed_line(path, stroke));
                    }
                    Line => {
                        painter.line_segment([start, end], stroke);
                    }
                    _ => {
                        let rect = Rect::from_two_pos(start, end);
                        painter.rect_filled(rect, 0., color.gamma_multiply(0.18));
                        painter.rect_stroke(rect, 0., stroke, egui::StrokeKind::Inside);
                    }
                }
            }
            self.selection.rectangle = Some(gesture);
            return;
        }
        let Some(region) = Region::new(gesture.mode, &path) else {
            self.status = "Invalid selection outline · unchanged".into();
            return;
        };
        let Some((_, geom)) = &self.selection.geometry else {
            return;
        };
        let ids = geom
            .0
            .iter()
            .filter_map(|(&id, parts)| {
                if !self.allows(id)
                    || self.tab == Tab::Pcb
                        && (self.protected_route(s, id)
                            || board_move::locked(s, id)
                            || gesture.ctrl && !is_pad(s, id))
                {
                    return None;
                }
                let mut inside = false;
                if self.tab == Tab::Pcb && matches!(region.mode, Outside | Line | Crossing) {
                    let at = p(path[0]);
                    let in_ring = |ring: &[Point]| {
                        inside_polygon(
                            at,
                            &ring.iter().map(|&q| p(v.screen(q))).collect::<Vec<_>>(),
                        )
                    };
                    if let Some(z) = s.pcb.board.pours.polygons.iter().find(|z| z.id == id) {
                        inside = in_ring(&z.outline) && !z.voids.iter().any(|r| in_ring(r));
                    } else if let Some(f) = s.pcb.board.fixed_copper.iter().find(|f| f.id == id) {
                        inside = in_ring(&f.vertices);
                    }
                }
                region.filled(parts, inside).then_some(id)
            })
            .collect::<Vec<_>>();
        if ids.is_empty() {
            if self.tab.is_schematic()
                && let Some(sheet) = s.schematic.sheets.first()
                && self.drawing_outline(
                    sheet,
                    &painter,
                    v,
                    gesture.select,
                    gesture.shift,
                    |parts, outline| {
                        region.filled(
                            parts,
                            inside_polygon(
                                p(path[0]),
                                &outline.iter().copied().map(p).collect::<Vec<_>>(),
                            ),
                        )
                    },
                )
            {
                return;
            }
            self.status = "No matching objects · selection unchanged".into();
            return;
        }
        let mut next = self.selected_members();
        if gesture.select {
            self.documents.cross.deliberate = self.tab.is_schematic()
                && s.schematic.components.iter().any(|c| ids.contains(&c.id));
            if !gesture.shift {
                next.clear();
            }
            next.extend(ids);
        } else {
            next.retain(|id| ids.binary_search(id).is_err());
        }
        for sym in s.schematic.sheets.iter().flat_map(|sheet| &sheet.symbols) {
            if next.contains(&sym.id) {
                next.retain(|id| !sym.entries.iter().any(|t| t.id == *id));
            }
        }
        self.drawing = Default::default();
        self.fixed = Default::default();
        self.primitive = Default::default();
        self.graphics = Default::default();
        self.selection.regroup(next);
        self.refresh_selection();
        self.status = self.selection.selected_count();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concave_lasso_both_windings_rejects_bridge_and_cut_pad() {
        let mut outline = [
            (-10., -8.),
            (10., -8.),
            (10., 9.),
            (2., 9.),
            (2., -3.),
            (-2., -3.),
            (-2., 9.),
            (-10., 9.),
        ]
        .map(|(x, y)| Pos2::new(x, y));
        for _ in 0..2 {
            let region = Region::new(Lasso, &outline).unwrap();
            let a = P { x: -6., y: 4. };
            let b = P { x: 6., y: 5. };
            let pad = Shape::Circle(a, 3.);
            assert!(region.matches(&[pad, Shape::Circle(b, 1.)]));
            assert!(!region.matches(&[pad, Shape::Capsule(a, b, 0.4)]));
            assert!(!region.matches(&[Shape::Circle(a, 4.1)]));
            assert!(!region.matches(&[Shape::Rect(P { x: -5., y: -4. }, P { x: 3., y: 3. })]));
            assert!(region.matches(&[Shape::Capsule(a, P { x: -3., y: -6. }, 0.4)]));
            outline.reverse();
        }
        let a = Pos2::new(-3., -4.);
        assert!(Region::new(Lasso, &[a, a, a + Vec2::splat(1.), a + Vec2::splat(2.)]).is_none());
        let bow = [(-5., -5.), (5., 5.), (-5., 5.), (5., -5.)].map(|(x, y)| Pos2::new(x, y));
        let region = Region::new(Lasso, &bow).unwrap();
        assert!(region.matches(&[Shape::Circle(P { x: 0., y: -3. }, 0.25)]));
        assert!(!region.matches(&[Shape::Circle(P { x: -3., y: 0. }, 0.25)]));
    }
    #[test]
    fn explicit_area_tests_real_ink() {
        let path = [Pos2::ZERO, Pos2::new(10., 10.)];
        let shape = [Shape::Circle(P { x: 1., y: 9. }, 1.)];
        assert!(Region::new(Inside, &path).unwrap().matches(&shape));
        assert!(Region::new(Crossing, &path).unwrap().matches(&shape));
        assert!(!Region::new(Outside, &path).unwrap().matches(&shape));
        assert!(!Region::new(Line, &path).unwrap().matches(&shape));
        assert!(
            Region::new(Line, &path)
                .unwrap()
                .matches(&[Shape::Circle(P { x: 5., y: 4. }, 1.)])
        );
    }
    #[test]
    fn mixed_outline_keeps_world_samples_and_initial_modifiers() {
        let mut g = Gesture {
            mode: Lasso,
            tab: Tab::Pcb,
            revision: None,
            select: true,
            points: vec![],
            poly: false,
            down: false,
            shift: false,
            ctrl: false,
        };
        let mut v = View {
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.)),
            camera: Camera {
                scale: 10.,
                vertical: -1.,
                center: Vec2::ZERO,
            },
            pcb_origin: None,
        };
        let click = |x, pressed| Event::PointerButton {
            button: Primary,
            pressed,
            pos: Pos2::new(x, 30.),
            modifiers: if x == 10. {
                egui::Modifiers::CTRL
            } else {
                egui::Modifiers::NONE
            },
        };
        let space = Event::Key {
            key: Key::Space,
            pressed: true,
            repeat: false,
            physical_key: None,
            modifiers: egui::Modifiers::NONE,
        };
        for e in [
            click(10., true),
            Event::PointerMoved(Pos2::new(20., 40.)),
            space.clone(),
            click(20., false),
            click(40., true),
            click(40., false),
            space,
        ] {
            assert!(!g.event(&e, &v, true, false));
        }
        v.camera.scale = 20.;
        assert!(!g.event(&click(70., true), &v, true, false));
        assert!(g.event(&click(90., false), &v, true, false));
        assert!(g.ctrl);
        assert_eq!(
            g.points,
            [
                Vec2::new(-4., 2.),
                Vec2::new(-3., 1.),
                Vec2::new(-1., 2.),
                Vec2::new(1., 1.),
                Vec2::new(2., 1.)
            ]
        );
    }
}

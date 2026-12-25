use super::*;
use std::f64::consts::TAU;

pub(super) fn place_arc(center: Point, start: Point, end: Point) -> Sweep {
    let mut s = Sweep {
        center: [center.x as f64, center.y as f64],
        radius: 0.,
        start: 0.,
        angle: 0.,
    };
    (s.radius, s.start) = s.vector(start);
    s.angle = Sweep::sweep(s.start, s.vector(end).1, false);
    s
}
/// Return true to advance using the common atomic commit path.
pub(super) fn place(
    f: &mut SheetGraphic,
    previous: &mut Vec<Point>,
    bend: usize,
    q: Point,
    click: bool,
    status: &mut String,
) -> bool {
    f.collapsed = false;
    f.controls.clear();
    let Some(&a) = previous.first() else {
        if click {
            previous.push(q);
            *status = match f.kind {
                Line => format!(
                    "Line · {} · Space mode · Backspace retract · Esc finish",
                    gesture::BENDS[bend].0
                ),
                Polygon => "Polygon · click next vertex · Esc finish".into(),
                Arc => "Arc · choose radius and start angle".into(),
                Circle => "Full Circle · choose radius".into(),
                Bezier => "Bezier · choose first control".into(),
                _ => "Click opposite corner · Esc cancels".into(),
            };
        }
        return false;
    };
    f.start = a;
    f.end = q;
    match f.kind {
        Line | Polygon => {
            let (_, style, forward) = gesture::BENDS[bend];
            let last = *previous.last().unwrap();
            let next = if f.kind == Line {
                corner_path(last, q, style, forward)
                    .first()
                    .copied()
                    .unwrap_or(q)
            } else {
                q
            };
            if click && last != next {
                if previous.len() >= SheetGraphic::MAX_POINTS {
                    *status = "Maximum vertices reached · finish or retract".into();
                    return false;
                }
                if f.kind == Polygon && next == a && previous.len() >= 3 {
                    f.set_points(previous);
                    return true;
                }
                previous.push(next);
                *status = format!(
                    "{} · {} vertices · Backspace retract · Esc finish",
                    kind_name(f.kind),
                    previous.len()
                );
            }
            false
        }
        Arc if previous.len() == 1 => {
            if click && q != a {
                previous.push(q);
                *status = "Arc · finish counterclockwise · equal angles close".into()
            }
            false
        }
        Arc => {
            if q == a {
                if click {
                    *status = "Choose an angle away from the center".into()
                }
                return false;
            }
            let sweep = place_arc(a, previous[1], q);
            sweep.apply(f);
            f.start = previous[1];
            if sweep.angle.abs() == TAU {
                f.end = f.start;
            }
            true
        }
        Bezier if previous.len() < 3 => {
            if click {
                previous.push(q);
                *status = if previous.len() == 2 {
                    "Bezier · choose second control"
                } else {
                    "Bezier · choose end point"
                }
                .into();
            }
            false
        }
        Bezier => {
            f.controls = previous[1..].to_vec();
            true
        }
        RoundRectangle => {
            f.corner_radius = f.corner_radius.map(|r| r.min(f.max_corner()));
            true
        }
        _ => true,
    }
}
pub(super) fn preview(
    p: &egui::Painter,
    v: &View,
    f: &SheetGraphic,
    previous: &[Point],
    bend: usize,
    q: Point,
) {
    let Some(&a) = previous.first() else { return };
    let mut pts = previous.to_vec();
    let last = *pts.last().unwrap();
    let c = Color32::from_rgb(34, 108, 205);
    let line = Stroke::new(1., c);
    let guide = |a, b| {
        p.extend(egui::Shape::dashed_line(
            &[v.screen(a), v.screen(b)],
            line,
            5.,
            3.,
        ));
    };
    match f.kind {
        Image => {
            p.rect_stroke(
                Rect::from_two_pos(v.screen(a), v.screen(q)),
                0.,
                line,
                egui::StrokeKind::Middle,
            );
        }
        Line | Polygon => {
            let (_, style, forward) = gesture::BENDS[bend];
            let next = if f.kind == Line {
                corner_path(last, q, style, forward)
                    .first()
                    .copied()
                    .unwrap_or(q)
            } else {
                q
            };
            if next != last {
                pts.push(next);
            }
            if pts.len() >= 2 {
                let mut temp = f.clone();
                temp.collapsed = false;
                temp.set_points(&pts);
                if temp.kind == Polygon && pts.len() < 3 {
                    temp.kind = Line
                }
                if temp.valid() {
                    render::paint(p, v, &temp);
                }
            }
            if next != q {
                guide(next, q);
            }
        }
        Bezier => {
            guide(a, pts.get(1).copied().unwrap_or(q));
            if pts.len() == 2 {
                guide(last, q)
            }
            if pts.len() == 3 {
                guide(pts[2], q)
            }
            if pts.len() == 2 {
                let mut temp = f.clone();
                temp.set_points(&[a, pts[1], q, q]);
                if temp.valid() {
                    render::paint(p, v, &temp);
                }
            }
        }
        Arc | Circle => {
            guide(a, q);
            if let Some(&b) = pts.get(1) {
                guide(a, b);
            } else if f.kind == Arc {
                p.circle_stroke(v.screen(a), v.screen(a).distance(v.screen(q)), line);
            }
        }
        _ => {}
    }
    for pt in pts {
        p.circle_filled(v.screen(pt), 3., c);
    }
}

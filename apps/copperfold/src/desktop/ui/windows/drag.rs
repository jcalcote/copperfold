use super::*;
// X11 may send PointerGone immediately before ButtonRelease. Resolve
// the root position only at drop, retaining the last motion elsewhere.
#[cfg(target_os = "linux")]
pub(in crate::desktop::ui) fn release_position(scale: f32) -> Option<Pos2> {
    use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
    let (c, root) = x11rb::connect(None).ok()?;
    let p = c
        .query_pointer(c.setup().roots[root].root)
        .ok()?
        .reply()
        .ok()?;
    Some(egui::pos2(p.root_x as f32, p.root_y as f32) / scale)
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub view: ViewKey,
    pub source: Id,
    point: Option<Pos2>,
    waiting: bool,
    preview: Option<Pos2>,
    shown: Option<Guide>,
}
impl Drag {
    pub fn new(view: ViewKey, source: Id) -> Self {
        Self {
            view,
            source,
            point: None,
            waiting: false,
            preview: None,
            shown: None,
        }
    }
}

// One sample per immediate viewport, discarded after this pass. Winit cannot
// supply an inner position on Wayland. All target rects remain surface-local.
pub(super) struct Surface {
    id: Id,
    area: Rect,
    desktop: Option<Rect>,
    arrival: Option<Pos2>,
    release: bool,
    release_point: Option<Pos2>,
    painted: Option<Guide>,
}
impl Surface {
    fn read(ui: &egui::Ui, id: Id) -> Self {
        ui.input(|i| {
            let area = i.content_rect();
            let mut arrival = None;
            let mut release_point = None;
            // Winit synthesizes a move on entry. More motion can arrive
            // before we render, both after entry and after button release.
            for event in &i.raw.events {
                match event {
                    egui::Event::PointerMoved(p) if arrival.is_none() => arrival = Some(*p),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } if release_point.is_none() => release_point = Some(*pos),
                    egui::Event::PointerGone => arrival = None,
                    _ => {}
                }
            }
            Self {
                id,
                area,
                desktop: i.viewport().inner_rect,
                arrival: arrival.filter(|p| area.contains(*p)),
                release: i.pointer.primary_released(),
                release_point,
                painted: None,
            }
        })
    }
}

pub(super) struct Projection {
    host: Id,
    region: Id,
    tree: Tree<ViewKey>,
    preview: Rect,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}
impl Side {
    fn offset(self) -> Vec2 {
        match self {
            Self::Left => -Vec2::X,
            Self::Right => Vec2::X,
            Self::Top => -Vec2::Y,
            Self::Bottom => Vec2::Y,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Guide {
    host: Id,
    region: Id,
    rect: Rect,
    vertical: bool,
    horizontal: bool,
}

struct Destination<'a> {
    target: &'a Target,
    preview: Rect,
    marks: Vec<(Rect, Side)>,
    split: Option<Projection>,
}
fn mark(center: Pos2) -> Rect {
    Rect::from_center_size(center, vec2(30., 30.))
}

impl Windows {
    fn projection(&self, v: ViewKey, t: &Target, side: Option<Side>) -> Option<Projection> {
        let host = self.hosts.iter().find(|h| h.id == t.host)?;
        let mut tree = host.tree.map(&mut |&k| (k != v).then_some(k))?;
        let leaf = tree.leaf(t.region)?;
        let mut region = t.region;
        if let Some(side) = side {
            region = Id::new_v4();
            let moving = Tabs {
                region,
                views: vec![v],
                selected: v,
            };
            let mut children = [leaf.clone(), moving];
            if matches!(side, Side::Left | Side::Top) {
                children.swap(0, 1)
            }
            *leaf = Split {
                vertical: matches!(side, Side::Left | Side::Right),
                fraction: 0.5,
                children: Box::new(children),
            };
        }
        let panes = self
            .targets
            .iter()
            .filter(|r| r.host == t.host && r.before.is_none());
        if panes.clone().count() != host.tree.leaves().len() || self.fullscreen.contains(&t.host) {
            return None;
        }
        let bounds = panes.fold(Rect::NOTHING, |b, r| b.union(r.rect));
        let min = tree.minimum();
        if min.x > bounds.width() || min.y > bounds.height() {
            return None;
        }
        let mut areas = vec![];
        tree.areas(None, bounds, &mut areas);
        let preview = areas.into_iter().find(|a| a.0 == region)?.1;
        Some(Projection {
            host: t.host,
            region,
            tree,
            preview,
        })
    }
    pub(super) fn apply_split(&mut self, v: ViewKey, p: Projection, kind: &str) {
        self.prune(|k| k != v);
        let host = self.hosts.iter_mut().find(|h| h.id == p.host).unwrap();
        host.tree = p.tree;
        host.current = p.region;
        self.remember.insert(kind.into(), p.host);
        self.focus = Some(p.host);
    }
    fn destination_at(&self, v: ViewKey, id: Id, p: Pos2) -> Option<Destination<'_>> {
        if id == MAIN && self.covered.iter().any(|r| r.contains(p)) {
            return None;
        }
        let t = self
            .targets
            .iter()
            .find(|t| t.host == id && t.rect.contains(p))?;
        if t.before == Some(v) {
            return None;
        }
        let mut dest = Destination {
            target: t,
            preview: t.rect,
            marks: vec![],
            split: None,
        };
        if t.before.is_some() {
            if let Some(projected) = self.projection(v, t, None) {
                dest.preview = projected.preview;
            }
            return Some(dest);
        }
        if let Some(projected) = self.projection(v, t, None) {
            dest.preview = projected.preview;
            for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
                let rect = mark(t.rect.center() + side.offset() * 34.);
                if let Some(projected) = self.projection(v, t, Some(side)) {
                    dest.marks.push((rect, side));
                    if rect.contains(p) {
                        dest.preview = projected.preview;
                        dest.split = Some(projected);
                    }
                }
            }
        }
        // Explicit arrows are painted above the floating Active Bar on short panes.
        if dest.split.is_none()
            && self
                .chrome
                .iter()
                .any(|(host, r)| *host == id && r.contains(p))
        {
            return None;
        }
        Some(dest)
    }
}
impl Destination<'_> {
    fn guide(&self) -> Guide {
        Guide {
            host: self.target.host,
            region: self.target.region,
            rect: self.target.rect,
            vertical: self.marks.iter().any(|m| m.1 == Side::Left),
            horizontal: self.marks.iter().any(|m| m.1 == Side::Top),
        }
    }
    fn paint(&self, painter: &egui::Painter, point: Pos2) -> &'static str {
        let blue = Color32::from_rgb(97, 178, 251);
        let base = Color32::from_rgb(38, 54, 73);
        let t = self.target;
        super::super::drop_feedback::highlight(painter, self.preview);
        if t.before.is_some() {
            painter.vline(t.rect.left() + 1., t.rect.y_range(), (3., blue));
            return "Insert";
        }
        let tile = |r: Rect, on: bool| {
            painter.rect_filled(
                r,
                4.,
                if on {
                    Color32::from_rgb(24, 113, 194)
                } else {
                    base
                },
            );
            painter.rect_stroke(
                r,
                4.,
                (1., if on { Color32::WHITE } else { blue }),
                egui::StrokeKind::Inside,
            );
        };
        let c = mark(t.rect.center());
        tile(c, self.split.is_none());
        painter.rect_stroke(
            c.shrink(7.),
            1.,
            (1.5, Color32::WHITE),
            egui::StrokeKind::Inside,
        );
        painter.hline(c.shrink(7.).x_range(), c.top() + 11., (2., Color32::WHITE));
        for &(r, side) in &self.marks {
            tile(r, r.contains(point));
            let d = side.offset();
            let wing = vec2(d.y, -d.x) * 6.;
            let tip = r.center() + d * 7.;
            painter.line_segment([tip, r.center() - d * 7.], (2., Color32::WHITE));
            painter.line(
                vec![r.center() + wing, tip, r.center() - wing],
                (2., Color32::WHITE),
            );
        }
        match self
            .marks
            .iter()
            .find(|(r, _)| r.contains(point))
            .map(|(_, s)| s)
        {
            Some(Side::Left) => "Split left",
            Some(Side::Right) => "Split right",
            Some(Side::Top) => "Split above",
            Some(Side::Bottom) => "Split below",
            None => "Stack as tab",
        }
    }
}

type Drop = (
    ViewKey,
    Option<(Id, Id, Option<ViewKey>)>,
    Option<Pos2>,
    Option<Projection>,
);
impl Windows {
    fn receiver_at(&self, d: &Drag, raw: &egui::RawInput) -> bool {
        let Some(point) = d.preview else { return false };
        std::iter::once(MAIN)
            .chain(self.hosts.iter().map(|h| h.id))
            .any(|id| {
                id != d.source
                    && raw.viewports.get(&viewport(id)).is_some_and(|v| {
                        v.minimized != Some(true)
                            && !v.close_requested()
                            && v.inner_rect.is_some_and(|r| r.contains(point))
                    })
            })
    }
    pub(super) fn track_drag(&mut self, ui: &egui::Ui, id: Id, bar: &mut bar::Bar<'_>) {
        let surface = Surface::read(ui, id);
        bar.surfaces.push(surface);
        let Some(mut d) = self.drag else { return };
        let surface = bar.surfaces.last().unwrap();
        if ui.input(|i| {
            i.pointer.secondary_pressed()
                || i.raw.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: egui::Key::Escape,
                            pressed: true,
                            ..
                        }
                    )
                })
                || d.waiting && i.pointer.any_pressed()
        }) {
            self.drag = None;
            return;
        }
        let source = d.source == id;
        let point = if source {
            if !d.waiting
                && ui.input(|i| {
                    !i.pointer.primary_released() && (!i.pointer.primary_down() || !i.focused)
                })
            {
                self.drag = None;
                return;
            }
            if !d.waiting {
                d.point = surface
                    .release_point
                    .or_else(|| ui.input(|i| i.pointer.latest_pos().or(i.pointer.interact_pos())))
                    .or(d.point);
            }
            #[cfg(target_os = "linux")]
            if surface.release
                && surface.release_point.is_none()
                && let Some(r) = surface.desktop
                && let Some(p) = release_position(ui.ctx().pixels_per_point())
            {
                d.point = Some(p - r.min.to_vec2())
            }
            // The destination may render first. Use the last desktop point
            // only to paint its preview, never to decide where to drop.
            d.preview = d
                .point
                .filter(|p| !surface.area.contains(*p))
                .zip(surface.desktop)
                .map(|(p, r)| p + r.min.to_vec2());
            self.drag = Some(d);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            // Only one surface should show the moving tab. Check current
            // bounds even if the receiving viewport renders after the source.
            if ui.input(|i| self.receiver_at(&d, &i.raw)) {
                return;
            }
            d.point
        } else {
            surface.arrival.or_else(|| {
                let r = surface.desktop?;
                let global = d.preview?;
                r.contains(global).then_some(global - r.min.to_vec2())
            })
        };
        let Some(p) = point else { return };
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.scope_id().with("drag"),
        ));
        let dest = self.destination_at(d.view, id, p);
        let intent = if let Some(ref dest) = dest {
            dest.paint(&painter, p)
        } else if surface.area.contains(p) {
            "Cancel"
        } else {
            if let Some(desktop) = surface.desktop {
                // Clip the requested frame to our own surface. Final placement
                // belongs to the window manager, especially across monitors.
                let preview = super::detached_bounds(Some(p + desktop.min.to_vec2()));
                let r = Rect::from_min_size(
                    egui::pos2(preview[0], preview[1]) - desktop.min.to_vec2(),
                    vec2(preview[2], preview[3]),
                );
                super::super::drop_feedback::highlight(&painter, r);
            }
            "New window · release over editor to dock"
        };
        let guide = dest
            .as_ref()
            .filter(|a| a.target.before.is_none())
            .map(Destination::guide);
        if let Some(i) = bar.items.iter().find(|i| i.key == d.view) {
            let galley = painter.layout_no_wrap(
                bar::caption(i),
                egui::FontId::proportional(13.),
                Color32::WHITE,
            );
            let cue = painter.layout_no_wrap(
                intent.into(),
                egui::FontId::proportional(12.),
                Color32::WHITE,
            );
            let size = vec2(
                (galley.size().x + 34.)
                    .max(cue.size().x + 12.)
                    .min(surface.area.width()),
                46.,
            );
            let blocked = guide.map(|g| Rect::from_center_size(g.rect.center(), vec2(104., 104.)));
            let fit = |pos: Pos2| {
                Rect::from_min_size(
                    pos.min(surface.area.max - size - vec2(3., 3.))
                        .max(surface.area.min),
                    size,
                )
            };
            let mut ghost = fit(p + vec2(14., 18.));
            for y in [
                p.y + 18.,
                p.y - size.y - 18.,
                p.y + 68.,
                p.y - size.y - 68.,
                surface.area.top(),
                surface.area.bottom() - size.y,
            ] {
                let r = fit(egui::pos2(p.x + 14., y));
                if !r.expand(5.).contains(p) && !blocked.is_some_and(|g| g.intersects(r)) {
                    ghost = r;
                    break;
                }
            }
            let painter = painter.with_clip_rect(ghost);
            painter.rect_filled(ghost, 3., Color32::from_rgba_unmultiplied(68, 72, 79, 218));
            surface::document_icon(&painter, ghost.min + vec2(13., 12.), i.kind, Color32::WHITE);
            painter.galley(ghost.min + vec2(26., 4.), galley, Color32::WHITE);
            painter.rect_filled(
                Rect::from_min_max(ghost.min + vec2(0., 24.), ghost.max),
                2.,
                Color32::from_rgba_unmultiplied(26, 65, 104, 220),
            );
            painter.galley(ghost.min + vec2(6., 26.), cue, Color32::WHITE);
        }
        bar.surfaces.last_mut().unwrap().painted = guide;
    }

    pub(super) fn finish_drag(&mut self, surfaces: &[Surface]) -> Option<Drop> {
        let mut d = self.drag.take()?;
        let source = surfaces.iter().find(|s| s.id == d.source)?;
        if !source.release && !d.waiting {
            // A receiving viewport may render before the source or only learn
            // the pointer position on release. Trust only the previous frame.
            d.shown = surfaces.iter().find_map(|s| s.painted);
            self.drag = Some(d);
            return None;
        }
        let p = d.point?;
        let desktop = source.desktop.map(|r| p + r.min.to_vec2());
        let receiver = surfaces
            .iter()
            .filter(|s| s.id != d.source)
            .find_map(|s| Some((s.id, s.arrival?)));
        let (host, local) = if let Some(hit) = receiver {
            hit
        } else if source.area.contains(p) {
            (d.source, p)
        } else if let Some(global) = desktop {
            let Some((id, r)) = surfaces
                .iter()
                .find_map(|s| Some((s.id, s.desktop.filter(|r| r.contains(global))?)))
            else {
                return Some((d.view, None, desktop, None));
            };
            (id, global - r.min.to_vec2())
        } else if !d.waiting {
            // A Wayland implicit grab can end one frame before enter is
            // dispatched to the receiving viewport. Never retain old hovers.
            d.waiting = true;
            self.drag = Some(d);
            return None;
        } else {
            return Some((d.view, None, None, None));
        };
        let dest = self.destination_at(d.view, host, local)?;
        let t = dest.target;
        let seen = d.shown == Some(dest.guide());
        let split = dest.split.filter(|_| seen);
        Some((d.view, Some((host, t.region, t.before)), desktop, split))
    }
}

#[cfg(test)]
mod tests {
    fn layout(w: &mut Windows, area: Rect) {
        let mut areas = vec![];
        w.hosts[0].tree.areas(None, area, &mut areas);
        w.targets = areas
            .into_iter()
            .map(|(region, rect)| Target {
                host: MAIN,
                rect,
                region,
                before: None,
            })
            .collect();
    }
    #[test]
    fn insertion_highlights_the_destination_pane_and_preserves_the_tab_marker() {
        let (mut w, _) = setup();
        let moving = Free(Id::new_v4());
        let peer = Free(Id::new_v4());
        let mut host = Host::new(MAIN, peer);
        host.insert(host.current, moving, None);
        let region = host.current;
        w.hosts = vec![host];
        let area = Rect::from_min_size(Pos2::ZERO, vec2(900., 600.));
        layout(&mut w, area);
        w.targets.insert(
            0,
            Target {
                host: MAIN,
                region,
                rect: Rect::from_min_size(Pos2::ZERO, vec2(80., 24.)),
                before: Some(peer),
            },
        );
        let dest = w.destination_at(moving, MAIN, pos2(10., 10.)).unwrap();
        assert_eq!(dest.preview, area);
        assert_eq!(dest.target.before, Some(peer));
        assert!(dest.split.is_none());
        w.covered.push(area);
        assert!(w.destination_at(moving, MAIN, pos2(10., 10.)).is_none());
    }

    #[test]
    fn projected_guides_match_committed_layout_after_collapse_and_nested_moves() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1050., 640.));
        let moving = Free(Id::new_v4());
        let peer = Free(Id::new_v4());
        let other = Free(Id::new_v4());
        for nested in [false, true] {
            for collapse in [false, true] {
                for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
                    let mut h = Host::new(MAIN, peer);
                    h.insert(h.current, moving, None);
                    if nested {
                        h.insert(h.current, other, None);
                    }
                    let mut w = Windows {
                        hosts: vec![h],
                        ..Default::default()
                    };
                    if nested {
                        w.split(other, false);
                    }
                    if collapse {
                        w.split(peer, true);
                    }
                    layout(&mut w, area);
                    let region = w.find(peer).unwrap().1;
                    let target = w.targets.iter().find(|t| t.region == region).unwrap().rect;
                    let before = w.hosts[0].tree.clone();
                    let point = target.center() + side.offset() * 34.;
                    let dest = w.destination_at(moving, MAIN, point).unwrap();
                    assert_eq!(dest.marks.len(), 4);
                    assert_eq!(before, w.hosts[0].tree);
                    let preview = dest.preview;
                    if !nested && side == Side::Left {
                        assert_eq!(preview, Rect::from_min_size(Pos2::ZERO, vec2(522., 640.)))
                    }
                    w.apply_split(moving, dest.split.unwrap(), "Test");
                    assert_eq!(w.hosts[0].active(), moving);
                    assert_eq!(w.hosts[0].views().len(), 2 + usize::from(nested));
                    layout(&mut w, area);
                    let actual = w
                        .targets
                        .iter()
                        .find(|t| t.region == w.hosts[0].current)
                        .unwrap()
                        .rect;
                    assert_eq!(actual, preview);
                    let peer_rect = w.targets.iter().find(|t| t.region == region).unwrap().rect;
                    assert!((actual.center() - peer_rect.center()).dot(side.offset()) > 0.);
                }
            }
        }
    }
    #[test]
    fn invisible_or_stale_arrow_stacks_and_release_rechecks_direction() {
        for visible in [false, true] {
            for resized in [false, true] {
                let (mut w, mut surfaces) = setup();
                let moving = w.drag.unwrap().view;
                let area = surfaces[1].area;
                w.hosts.push(Host::new(MAIN, Free(Id::new_v4())));
                layout(&mut w, area);
                if visible {
                    surfaces[1].painted = Some(
                        w.destination_at(moving, MAIN, area.center() - Vec2::X * 34.)
                            .unwrap()
                            .guide(),
                    );
                }
                assert!(w.finish_drag(&surfaces).is_none());
                if resized {
                    layout(&mut w, area.shrink(5.))
                }
                surfaces[0].release = true;
                surfaces[1].arrival = Some(area.center() + Vec2::X * 34.);
                let split = w.finish_drag(&surfaces).unwrap().3;
                assert_eq!(split.is_some(), visible && !resized);
                if let Some(p) = split {
                    assert!(p.preview.left() > area.center().x)
                }
                assert!(w.finish_drag(&surfaces).is_none());
            }
        }
    }
    #[test]
    fn small_panes_and_sole_views_suppress_unusable_marks() {
        let (mut w, surfaces) = setup();
        let moving = w.drag.unwrap().view;
        let area = surfaces[1].area;
        assert!(
            w.destination_at(moving, MAIN, area.center())
                .unwrap()
                .marks
                .is_empty()
        );
        w.hosts.push(Host::new(MAIN, moving));
        layout(&mut w, area);
        assert!(
            w.destination_at(moving, MAIN, area.center())
                .unwrap()
                .marks
                .is_empty()
        );
        w.hosts[0] = Host::new(MAIN, Free(Id::new_v4()));
        for (size, count) in [
            (vec2(425., 295.), 0),
            (vec2(426., 295.), 2),
            (vec2(425., 296.), 2),
            (vec2(426., 296.), 4),
        ] {
            layout(&mut w, Rect::from_center_size(area.center(), size));
            let d = w.destination_at(moving, MAIN, area.center()).unwrap();
            assert_eq!(d.marks.len(), count);
            assert!(d.split.is_none());
        }
    }
    use super::*;
    use egui::pos2;

    #[test]
    fn edge_cue_yields_only_to_current_visible_receiver() {
        let (w, mut surfaces) = setup();
        let mut d = w.drag.unwrap();
        let mut raw = egui::RawInput::default();
        surfaces[1].desktop = Some(surfaces[1].area.translate(vec2(300., 200.)));
        raw.viewports.get_mut(&viewport(MAIN)).unwrap().inner_rect = surfaces[1].desktop;
        // Unknown Wayland point, exposed blank main, then outside again.
        assert!(!w.receiver_at(&d, &raw));
        d.preview = Some(pos2(450., 270.));
        assert!(w.receiver_at(&d, &raw));
        d.preview = Some(pos2(20., 20.));
        assert!(!w.receiver_at(&d, &raw));
        d.preview = Some(pos2(450., 270.));
        raw.viewports.get_mut(&viewport(MAIN)).unwrap().minimized = Some(true);
        assert!(!w.receiver_at(&d, &raw));
        raw.viewports.clear();
        assert!(!w.receiver_at(&d, &raw));
    }

    fn setup() -> (Windows, [Surface; 2]) {
        let source = Id::new_v4();
        let mut drag = Drag::new(Free(Id::new_v4()), source);
        drag.point = Some(pos2(-900., -300.));
        let area = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let surface = |id| Surface {
            id,
            area,
            desktop: None,
            arrival: None,
            release: false,
            release_point: None,
            painted: None,
        };
        let w = Windows {
            drag: Some(drag),
            targets: vec![Target {
                host: MAIN,
                region: MAIN,
                rect: area.shrink(30.),
                before: None,
            }],
            ..Default::default()
        };
        (w, [surface(source), surface(MAIN)])
    }

    #[test]
    fn motion_after_release_or_entry_does_not_change_drop_position() {
        use egui::Event::*;
        let at = |x| pos2(x, 100.);
        let input = egui::RawInput {
            events: vec![
                PointerMoved(at(190.)),
                PointerGone,
                PointerMoved(at(195.)),
                PointerMoved(at(205.)),
                PointerButton {
                    pos: at(150.),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
                PointerMoved(at(250.)),
            ],
            ..Default::default()
        };
        let mut output = egui::Context::default().run_ui(input, |ui| {
            let s = Surface::read(ui, MAIN);
            assert_eq!(s.arrival, Some(at(195.)));
            assert_eq!(s.release_point, Some(at(150.)));
        });
        output.textures_delta.clear();
    }

    #[test]
    fn inserting_before_self_cancels_before_selection() {
        let (mut w, mut surfaces) = setup();
        surfaces[0].release = true;
        w.drag.as_mut().unwrap().point = Some(pos2(100., 80.));
        w.targets.push(Target {
            host: surfaces[0].id,
            region: Id::new_v4(),
            rect: surfaces[0].area,
            before: Some(w.drag.unwrap().view),
        });
        assert!(w.finish_drag(&surfaces).is_none());
        assert!(w.drag.is_none());
    }

    #[test]
    fn handoff_uses_fresh_local_point_once() {
        for delayed in [false, true] {
            let (mut w, mut surfaces) = setup();
            surfaces[0].release = true;
            if delayed {
                assert!(w.finish_drag(&surfaces).is_none());
                surfaces[0].release = false;
            }
            surfaces[1].arrival = Some(pos2(455., 196.));
            assert_eq!(
                w.finish_drag(&surfaces).unwrap().1,
                Some((MAIN, MAIN, None))
            );
            assert!(w.finish_drag(&surfaces).is_none());
        }
    }

    #[test]
    fn earlier_hover_and_late_return_do_not_capture_outside_release() {
        let (mut w, mut surfaces) = setup();
        surfaces[1].arrival = Some(pos2(455., 196.));
        assert!(w.finish_drag(&surfaces).is_none());
        surfaces[0].release = true;
        surfaces[1].arrival = None;
        assert!(w.finish_drag(&surfaces).is_none());
        surfaces[0].release = false;
        assert_eq!(w.finish_drag(&surfaces).unwrap().1, None);
        surfaces[1].arrival = Some(pos2(455., 196.));
        assert!(w.finish_drag(&surfaces).is_none());
    }

    #[test]
    fn receiving_chrome_cancels_even_if_source_has_target() {
        let (mut w, mut surfaces) = setup();
        surfaces[0].release = true;
        w.drag.as_mut().unwrap().point = Some(pos2(100., 80.));
        w.targets.push(Target {
            host: surfaces[0].id,
            region: Id::new_v4(),
            rect: surfaces[0].area,
            before: None,
        });
        surfaces[1].arrival = Some(pos2(55., 5.));
        assert!(w.finish_drag(&surfaces).is_none());
        assert!(w.drag.is_none());
    }

    #[test]
    fn desktop_coordinates_resolve_current_insertion_before_body() {
        let (mut w, mut surfaces) = setup();
        surfaces[0].release = true;
        surfaces[0].desktop = Some(surfaces[0].area.translate(vec2(1200., 450.)));
        surfaces[1].desktop = Some(surfaces[1].area.translate(vec2(240., 100.)));
        let key = Free(Id::new_v4());
        let region = Id::new_v4();
        w.targets.insert(
            0,
            Target {
                host: MAIN,
                region,
                rect: Rect::from_min_max(pos2(40., 40.), pos2(120., 60.)),
                before: Some(key),
            },
        );
        assert_eq!(
            w.finish_drag(&surfaces).unwrap().1,
            Some((MAIN, region, Some(key)))
        );
    }
}

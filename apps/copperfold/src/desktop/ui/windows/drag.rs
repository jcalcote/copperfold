use super::*;
// X11 may send PointerGone immediately before ButtonRelease. Resolve
// the root position only at drop, retaining the last motion elsewhere.
#[cfg(target_os = "linux")]
fn release_position(scale: f32) -> Option<Pos2> {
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
}
impl Drag {
    pub fn new(view: ViewKey, source: Id) -> Self {
        Self {
            view,
            source,
            point: None,
            waiting: false,
            preview: None,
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
            }
        })
    }
}

type Drop = (ViewKey, Option<(Id, Id, Option<ViewKey>)>, Option<Pos2>);
impl Windows {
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
            // The destination may render first. Use the last desktop point
            // only to paint its preview, never to decide where to drop.
            d.preview = d
                .point
                .filter(|p| !surface.area.contains(*p))
                .zip(surface.desktop)
                .map(|(p, r)| p + r.min.to_vec2());
            #[cfg(target_os = "linux")]
            if surface.release
                && surface.release_point.is_none()
                && let Some(r) = surface.desktop
                && let Some(p) = release_position(ui.ctx().pixels_per_point())
            {
                d.point = Some(p - r.min.to_vec2())
            }
            self.drag = Some(d);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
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
        let stroke = Stroke::new(3., ui.visuals().selection.stroke.color);
        let intent = if let Some(t) = self
            .targets
            .iter()
            .find(|t| t.host == id && t.rect.contains(p))
        {
            if t.before == Some(d.view) {
                "Cancel"
            } else if t.before.is_some() {
                painter.vline(t.rect.left() + 1., t.rect.y_range(), stroke);
                "Insert"
            } else {
                painter.rect_stroke(t.rect, 3., stroke, egui::StrokeKind::Inside);
                "Dock"
            }
        } else if surface.area.contains(p) {
            "Cancel"
        } else {
            "Release over editor to dock · elsewhere to detach"
        };
        if source && let Some(i) = bar.items.iter().find(|i| i.key == d.view) {
            let text = format!("{}   ·   {}", intent, i.label);
            let galley = painter.layout(
                text,
                egui::FontId::proportional(14.),
                Color32::WHITE,
                (surface.area.width() - 30.).max(80.),
            );
            let size = galley.size() + vec2(16., 10.);
            let start = p + vec2(12., 18.);
            let pos = start
                .min(surface.area.max - size - vec2(4., 4.))
                .max(surface.area.min + vec2(4., 4.));
            painter.rect_filled(
                Rect::from_min_size(pos, size),
                4.,
                Color32::from_rgb(31, 67, 107),
            );
            painter.galley(pos + vec2(8., 5.), galley, Color32::WHITE);
        }
    }

    pub(super) fn finish_drag(&mut self, surfaces: &[Surface]) -> Option<Drop> {
        let mut d = self.drag.take()?;
        let source = surfaces.iter().find(|s| s.id == d.source)?;
        if !source.release && !d.waiting {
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
                return Some((d.view, None, desktop));
            };
            (id, global - r.min.to_vec2())
        } else if !d.waiting {
            // A Wayland implicit grab can end one frame before enter is
            // dispatched to the receiving viewport. Never retain old hovers.
            d.waiting = true;
            self.drag = Some(d);
            return None;
        } else {
            return Some((d.view, None, None));
        };
        let t = self
            .targets
            .iter()
            .find(|t| t.host == host && t.rect.contains(local))?;
        (t.before != Some(d.view)).then_some((d.view, Some((host, t.region, t.before)), desktop))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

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

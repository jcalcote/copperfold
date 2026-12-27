use super::*;
use crate::desktop::surface;
use eda_engine::geometry::{P, Shape};

impl DesktopApp {
    // Use the same scalar as the size picker. A native tick can represent
    // several adjacent rule values.
    fn route_context(&self, s: &ProjectState) -> Option<(Id, Layer, String)> {
        if let Some((h, _)) = self.route_drag {
            let id = h.id();
            if let Some(t) = s.pcb.tracks.iter().find(|t| t.id == id) {
                return Some((t.net_id, t.layer, selection::scalar_mm(t.width, t.width_nm)));
            }
            if let Some(v) = s.pcb.vias.iter().find(|v| v.id == id) {
                return Some((
                    v.net_id,
                    self.layer,
                    format!(
                        "Via {} / {}",
                        selection::scalar_mm(v.diameter, v.diameter_nm),
                        selection::scalar_mm(v.drill, v.drill_nm)
                    ),
                ));
            }
        }
        if self.tool != Tool::Route || self.path.is_empty() {
            return None;
        }
        Some((
            self.net?,
            self.layer,
            eda_model::Microns::parse(&self.width, "mm")?
                .mm()
                .to_string(),
        ))
    }
    pub(super) fn clearance_shading(&self, p: &egui::Painter, s: &ProjectState, view: &View) {
        if !self.clearance_visible || self.tab != Tab::Pcb {
            return;
        }
        let Some((net, side, _)) = self.route_context(s) else {
            return;
        };
        let via = self
            .route_drag
            .is_some_and(|(h, _)| s.pcb.vias.iter().any(|v| v.id == h.id()));
        let color = Color32::from_white_alpha(80);
        let screen = |a: P| view.screen(Point::new(a.x.round() as i64, a.y.round() as i64));
        let px = view.camera.scale / NATIVE_PER_MM;
        let expanded = |shape: Shape, clearance: i64| {
            let d = clearance as f64;
            match shape {
                Shape::Capsule(a, b, r) => {
                    draw_track_segment(p, [screen(a), screen(b)], 2. * (r + d) as f32 * px, color)
                }
                Shape::Circle(c, r) => {
                    p.circle_filled(screen(c), (r + d) as f32 * px, color);
                }
                Shape::Oriented(a, b, r, t) => {
                    let expanded = Shape::Oriented(
                        P {
                            x: a.x - d,
                            y: a.y - d,
                        },
                        P {
                            x: b.x + d,
                            y: b.y + d,
                        },
                        r + d,
                        t,
                    );
                    p.add(egui::Shape::convex_polygon(
                        expanded.outline(16).into_iter().map(screen).collect(),
                        color,
                        Stroke::NONE,
                    ));
                }
                Shape::Rect(a, b) | Shape::RoundedRect(a, b, _) => {
                    let radius = if let Shape::RoundedRect(_, _, r) = shape {
                        r
                    } else {
                        0.
                    };
                    let area = Rect::from_two_pos(screen(a), screen(b)).expand(d as f32 * px);
                    let mut path = Vec::new();
                    egui::epaint::tessellator::path::rounded_rectangle(
                        &mut path,
                        egui::epaint::RoundedRect::new(area, (radius + d) as f32 * px),
                    );
                    p.add(egui::Shape::convex_polygon(path, color, Stroke::NONE));
                }
            }
        };
        for (shape, clearance) in eda_engine::checks::physical::route_boundaries(s, net, side, via)
        {
            expanded(shape, clearance);
        }
    }
    pub(super) fn blocked_feedback(
        &self,
        p: &egui::Painter,
        s: &ProjectState,
        view: &View,
        cursor: Pos2,
        error: &str,
        obstruction: Option<(Id, Point)>,
    ) {
        let label = obstruction.and_then(|(id, at)| {
            let point = view.screen(at);
            p.circle_stroke(point, 8., Stroke::new(2., Color32::LIGHT_RED));
            p.line_segment([point, cursor], Stroke::new(1., Color32::LIGHT_RED));
            if let Some(pad) = s.pcb.pads.iter().find(|v| v.id == id) {
                return s
                    .pcb
                    .components
                    .iter()
                    .find(|v| v.id == pad.component_id)
                    .map(|c| format!("{}-{}", c.designator, pad.number));
            }
            if s.pcb.vias.iter().any(|v| v.id == id) {
                Some("Via".to_owned())
            } else if s.pcb.board.mounting_holes.iter().any(|h| h.id == id) {
                Some("Mounting hole".to_owned())
            } else {
                let track = s.pcb.tracks.iter().find(|t| t.id == id)?;
                let net = s.pcb.nets.iter().find(|n| n.id == track.net_id)?;
                Some(format!("{} track", net.name))
            }
        });
        let msg = label.map_or_else(|| error.to_owned(), |l| format!("{l} · {error}"));
        let galley = p.layout(
            msg,
            egui::FontId::proportional(13.),
            Color32::WHITE,
            (view.rect.width() - 16.).max(40.),
        );
        let at = (cursor + Vec2::new(10., 15.)).clamp(
            view.rect.min,
            (view.rect.max - galley.size() - Vec2::splat(4.)).max(view.rect.min),
        );
        p.rect_filled(
            Rect::from_min_size(at, galley.size()).expand(4.),
            3.,
            Color32::from_rgb(100, 39, 29),
        );
        p.galley(at, galley, Color32::WHITE);
    }
    pub(super) fn canvas_prompt(&self, p: &egui::Painter, s: &ProjectState, v: &View) {
        let text = if self.placement_paused {
            if self.tab == Tab::Pcb && self.dragging && self.route_drag.is_none() {
                "Paused · edit Properties · Resume to continue · Esc cancels move"
            } else if self.can_resume() {
                "Paused · edit Properties · Resume or Esc to continue"
            } else {
                "Paused · enter a net name or press Esc to cancel"
            }
            .into()
        } else if let Some(sequence) = &self.pcb_ui.pickup.sequence {
            sequence.notice()
        } else if self.tab == Tab::Pcb && self.dragging && self.route_drag.is_none() {
            format!(
                "{} · Shift+R toggle tracks · {} to place · Esc cancels",
                if self.pcb_ui.pickup.connected {
                    "Drag Connected Tracks"
                } else {
                    "Move · tracks stay"
                },
                if self.pcb_ui.click_to_place {
                    "click"
                } else {
                    "release"
                }
            )
        } else if let Some((net, layer, width)) = self.route_context(s) {
            let name = s
                .pcb
                .nets
                .iter()
                .find(|n| n.id == net)
                .map_or("?", |n| n.name.as_str());
            format!(
                "{name}   {}   {} mm   {}\n{} · Ctrl+W boundaries · Shift+F1 help",
                s.pcb.board.title(layer),
                width,
                self.conflict_mode().label(),
                if self.route_drag.is_some() {
                    if self.drag_free {
                        "Move · connections may break".to_string()
                    } else if self.middle {
                        "Break track".to_string()
                    } else if matches!(self.route_drag, Some((RouteHandle::Corner(..), _))) {
                        format!(
                            "Vertex · {} · Space",
                            ["Deform", "Scale", "Smooth"][self.vertex_action as usize]
                        )
                    } else {
                        format!(
                            "Slide · {} hugging",
                            ["45°", "Mixed", "Rounded"][self.hugging as usize]
                        )
                    }
                } else {
                    format!(
                        "{} · {} · {}",
                        if self.gesture.following {
                            "Follow".to_string()
                        } else if let Some(target) = self.gesture.transition {
                            format!(
                                "{} → {}",
                                s.pcb.board.via_name(self.gesture.mask),
                                s.pcb.board.title(target)
                            )
                        } else if self.corner_style.curved() {
                            format!("{} · {:.3} mm", self.corner_style.label(), self.radius_mm)
                        } else {
                            self.corner_style.label().to_string()
                        },
                        self.via_summary(s),
                        self.loop_label()
                    )
                }
            )
        } else {
            match self.tool {
                Tool::Route if !self.path.is_empty() => {
                    "No Net · single-layer copper · click to place · Esc finishes".into()
                }
                Tool::Probe => {
                    "Cross Probe · click pin or pad or Enter · Ctrl jumps · Esc finishes".into()
                }
                Tool::Wire => self.wire_status(),
                Tool::Route => "Interactive Routing · choose copper or a connection line".into(),
                Tool::Component => {
                    "Place Component · Space rotates · X/Y mirror · Tab edits properties".into()
                }
                Tool::Label if self.power_port.is_some() => format!(
                    "{} · Space rotates · X/Y mirror · Alt locks axis · Tab edits · click or Enter to place",
                    self.label
                ),
                Tool::Label
                    if !s.manifest.exact_names() && eda_engine::bus::indexed(&self.label) =>
                {
                    format!("{} · click a bus to attach", self.label)
                }
                Tool::Label => "Net Label · click a wire to attach".into(),
                Tool::Junction => "Manual Junction · click to place".into(),
                _ => return,
            }
        };
        let galley = p.layout(
            text,
            egui::FontId::proportional(12.),
            Color32::WHITE,
            (v.rect.width() - 26.).max(45.),
        );
        let at = v.rect.left_bottom() + Vec2::new(7., -galley.size().y - 9.);
        p.rect_filled(
            Rect::from_min_size(at, galley.size()).expand(4.),
            3.,
            Color32::from_black_alpha(208),
        );
        p.galley(at, galley, Color32::WHITE);
    }
    pub(super) fn shortcut_window(&mut self, ctx: &egui::Context) {
        if !self.command_help {
            return;
        }
        let routing =
            self.tab == Tab::Pcb && (self.tool == Tool::Route || self.route_drag.is_some());
        let moving = self.tab == Tab::Pcb && self.dragging && self.route_drag.is_none();
        let paused = self.placement_paused;
        let can_resume = self.can_resume();
        let mut chosen = None;
        let general = self.general_help();
        surface::tool("Interactive Shortcuts")
            .open(&mut self.command_help)
            .resizable(false)
            .show(ctx, |ui| {
                let shortcuts: &[(&str, &str)] = if paused {
                    if can_resume && !moving {
                        &[("Esc", "Resume")]
                    } else {
                        &[("Esc", "Cancel placement")]
                    }
                } else if moving {
                    if self.pcb_ui.pickup.connected {
                        &[("Tab", "Edit move properties"), ("Esc", "Cancel move")]
                    } else {
                        &[
                            ("Space", "Rotate CCW"),
                            ("Shift+Space", "Rotate CW"),
                            ("L", "Change side"),
                            ("Tab", "Edit move properties"),
                            ("Esc", "Cancel move"),
                        ]
                    }
                } else if routing {
                    if self.route_drag.is_some() {
                        &[
                            ("Ctrl+W", "Show clearance boundaries"),
                            ("Shift+R", "Change conflict mode"),
                            ("Tab", "Edit sliding properties"),
                            ("Esc", "Cancel slide"),
                        ]
                    } else if self.path.is_empty() {
                        &[
                            ("Click", "Choose copper or connection line"),
                            ("Shift+R", "Change conflict mode"),
                            ("Esc", "Leave routing"),
                        ]
                    } else {
                        &[
                            ("Click / Enter", "Place hatched run"),
                            ("1", "Toggle look-ahead"),
                            ("2", "Place via in place"),
                            ("6 / 8", "Cycle / list via types"),
                            ("Shift+F", "Follow a straight contour"),
                            ("Shift+E / Ctrl+E", "Cycle / edit snapping"),
                            (", / .", "Decrease / increase arc radius"),
                            ("Ctrl+click", "Complete connection"),
                            ("Shift+D", "Toggle loop removal"),
                            ("9", "Swap connection ends"),
                            ("7", "Next connection at start"),
                            ("3", "Cycle track width"),
                            ("4", "Cycle via size"),
                            ("Shift+W", "Choose width"),
                            ("Shift+V", "Choose via size"),
                            ("Keypad * / Ctrl+Shift+wheel", "Switch layer"),
                            ("Ctrl+W", "Show clearance boundaries"),
                            ("Shift+R", "Change conflict mode"),
                            ("Space", "Reverse bend"),
                            ("Shift+Space", "Change corner style"),
                            ("Tab", "Edit routing properties"),
                            ("Backspace", "Undo last routing click"),
                            ("Esc", "Keep placed runs and choose a new start"),
                        ]
                    }
                } else {
                    match self.tool {
                        Tool::Wire if self.path.is_empty() => &[
                            ("Click / Enter", "Start wire"),
                            ("Tab", "Edit wire properties"),
                            ("Shift+Space", "Change wire mode"),
                            ("Shift+E", "Toggle electrical snap"),
                            ("Esc", "Leave wiring"),
                        ],
                        Tool::Wire => &[
                            ("Click", "Anchor wire"),
                            ("Tab", "Edit wire properties"),
                            ("Shift+Space", "Change wire mode"),
                            ("Shift+E", "Toggle electrical snap"),
                            ("Space", "Reverse bend"),
                            ("Backspace", "Remove last point"),
                            ("Enter", "Anchor at cursor"),
                            ("Esc / right-click", "Finish this wire"),
                        ],
                        Tool::Component => &[
                            ("Click", "Place part"),
                            ("Space / Shift+Space", "Rotate left / right"),
                            ("X / Y", "Flip horizontally / vertically"),
                            ("Tab", "Edit placement properties"),
                            ("Esc", "Leave placement"),
                        ],
                        Tool::Label => &[
                            ("Click", "Place label"),
                            ("Tab", "Edit label"),
                            ("Esc", "Cancel"),
                        ],
                        _ => &[("F11", "Properties"), ("Ctrl+PgDn", "Fit All Objects")],
                    }
                };
                egui::Grid::new("context shortcuts").show(ui, |ui| {
                    if !routing && !moving && !paused && self.tool == Tool::Select {
                        for (key, title) in &general {
                            ui.monospace(key);
                            ui.label(title);
                            ui.end_row();
                        }
                    }
                    for &(key, action) in shortcuts {
                        ui.monospace(key);
                        let actionable = match key {
                            "Tab" => true,
                            "Esc" => paused,
                            "Space" => routing || moving || self.tool == Tool::Wire,
                            "Backspace" => routing || self.tool == Tool::Wire,
                            "Shift+Space" | "L" if moving => true,
                            "Shift+Space" | "Shift+E" if self.tool == Tool::Wire => true,
                            "Shift+D"
                            | "9"
                            | "7"
                            | "3"
                            | "4"
                            | "Shift+W"
                            | "Shift+V"
                            | "Ctrl+W"
                            | "Shift+R"
                            | "Shift+Space"
                            | "Keypad * / Ctrl+Shift+wheel" => routing,
                            _ => false,
                        };
                        if actionable {
                            if ui.button(action).clicked() {
                                chosen = Some(key);
                            }
                        } else {
                            ui.label(action);
                        }
                        ui.end_row();
                    }
                });
            });
        if let Some(key) = chosen {
            self.command_help = false;
            match key {
                "Shift+D" => self.toggle_loops(),
                "9" => self.change_connection(true),
                "7" => self.change_connection(false),
                "3" => self.set_width_mode(self.width_mode.next()),
                "4" => self.cycle_via_mode(),
                "Shift+W" => self.choose_width(),
                "Shift+V" => self.choose_via(),
                "Ctrl+W" => self.clearance_visible = !self.clearance_visible,
                "Shift+R" => self.cycle_conflict_mode(),
                "Esc" if paused && can_resume && !moving => self.resume_interaction(),
                "Esc" if paused => self.bar_tool(Tool::Select),
                "Shift+Space" if moving => {
                    self.set_move_rotation(self.pcb_ui.pickup.rotation - self.preferences.step())
                }
                "L" if moving => {
                    self.preview_mirrored ^= true;
                    self.set_move_rotation(-self.pcb_ui.pickup.rotation);
                }
                "Space" if moving => {
                    self.set_move_rotation(self.pcb_ui.pickup.rotation + self.preferences.step())
                }
                "Space" if self.tool == Tool::Wire => self.wire_forward = !self.wire_forward,
                "Space" => self.corner_forward = !self.corner_forward,
                "Shift+Space" if self.tool == Tool::Wire => self.wire_mode = self.wire_mode.next(),
                "Shift+E" => self.toggle_electrical(),
                "Shift+Space" => self.cycle_corner_style(),
                "Backspace" => self.retract_route_point(),
                "Keypad * / Ctrl+Shift+wheel" => self.activate_layer(self.next_layer()),
                "Tab" => self.pause_properties(),
                _ => unreachable!(),
            }
        }
    }
}

#[test]
fn hud_tracks_the_width_picker_and_retained_drag_sizes() {
    use eda_model::Microns;
    use route_pick::WidthMode;
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/kicad_rules/Dual.kicad_pro");
    let (mut state, _) = eda_engine::kicad_project::convert_project(&source).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Dual.cfproj");
    eda_format::project_io::save_all(&file, &state).unwrap();
    let host = Host::start(&file, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&file).unwrap(), Some(host));
    let track = &state.pcb.tracks[0];
    app.tab = Tab::Pcb;
    app.tool = Tool::Route;
    app.layer = track.layer;
    app.net = Some(track.net_id);
    app.path.push(track.vertices[0]);
    app.state.as_mut().unwrap().pcb.board.routing.rules.insert(
        0,
        eda_model::routing::Rule {
            name: "Scope".into(),
            net: app.net,
            width: Some([200399, 200400, 200401].map(Microns::from_nm)),
            ..Default::default()
        },
    );
    for (mode, expected) in [
        (WidthMode::Minimum, "0.200399"),
        (WidthMode::Preferred, "0.2004"),
        (WidthMode::Maximum, "0.200401"),
    ] {
        app.set_width_mode(mode);
        app.choose_width();
        let Some(route_sizes::Picker::Width(picked)) = &app.size_picker else {
            panic!("missing width picker")
        };
        assert_eq!(picked, expected);
        assert_eq!(app.route_context(&state).unwrap().2, *picked);
    }
    let track = &mut state.pcb.tracks[0];
    track.width_nm = Some(200401);
    track.width = Microns::from_nm(200401).unwrap().native();
    let at = track.vertices[0];
    app.route_drag = Some((RouteHandle::Segment(track.id, 0, at), at));
    assert_eq!(app.route_context(&state).unwrap().2, "0.200401");
    let via = &mut state.pcb.vias[0];
    via.diameter_nm = Some(700401);
    via.drill_nm = Some(300399);
    via.diameter = Microns::from_nm(700401).unwrap().native();
    via.drill = Microns::from_nm(300399).unwrap().native();
    app.route_drag = Some((RouteHandle::Via(via.id, via.position), via.position));
    assert_eq!(
        app.route_context(&state).unwrap().2,
        "Via 0.700401 / 0.300399"
    );
}

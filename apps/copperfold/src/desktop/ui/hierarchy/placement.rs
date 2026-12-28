use super::*;

#[derive(Default)]
pub(super) struct Placement {
    pub(super) symbol: bool,
    pub(super) off_sheet: bool,
    anchor: Option<Point>,
    last: Option<Point>,
    constraint: Option<Point>,
    name: String,
    filename: String,
    io: PortDirection,
    pub(super) paused: bool,
    turns: u16,
    flip: [bool; 2],
    revision: Option<ProjectRevision>,
}
pub(super) fn entry_caption(t: &SheetTerminal, direction: bool) -> String {
    if direction { caption(t) } else { t.caption() }
}
pub(super) fn caption(t: &SheetTerminal) -> String {
    let mark = match t.io {
        PortDirection::Input => "IN",
        PortDirection::Output => "OUT",
        PortDirection::Bidirectional => "I/O",
        _ => return t.caption(),
    };
    format!("{mark} {}", t.caption())
}
pub(super) fn direction(ui: &mut egui::Ui, io: &mut PortDirection) {
    egui::ComboBox::from_label("I/O Type")
        .selected_text(format!("{io:?}"))
        .show_ui(ui, |ui| {
            for v in [
                PortDirection::Unspecified,
                PortDirection::Input,
                PortDirection::Output,
                PortDirection::Bidirectional,
            ] {
                ui.selectable_value(io, v, format!("{v:?}"));
            }
        });
}
impl DesktopApp {
    pub(super) fn start_interface(&mut self, kind: usize) {
        self.reset_editor_interaction();
        self.tool = Tool::Select;
        let settings = &self.preferences.wiring;
        let mut name = settings.interface_names[kind].clone();
        if kind == 2
            && let Some(s) = &self.documents.full_schematic
            && s.channel_designator_error(&name).is_some()
        {
            name = (1..)
                .map(|n| format!("Sheet{n}"))
                .find(|n| s.channel_designator_error(n).is_none())
                .unwrap();
        }
        let h = &mut self.documents.hierarchy;
        h.placement = Placement {
            symbol: kind == 2,
            name: name.clone(),
            io: settings.interface_io[kind.min(1)],
            revision: self.revision,
            ..Default::default()
        };
        h.terminal = (kind < 2).then_some((kind == 1, name));
        h.facing = settings.port_facing;
        self.status="Click or Enter to anchor · Tab for Properties · Space rotates · X/Y mirrors · Esc cancels".into();
    }
    pub(super) fn child_filename_available(&mut self, name: &str) -> bool {
        let path = eda_format::native::SHEET.filename(name.trim());
        if let Some(root) = self.client.record.manifest_path.parent()
            && let Err(e) = eda_format::project_io::new_path(root, &path)
        {
            self.status = e.to_string();
            return false;
        }
        true
    }
    pub(super) fn interface_dialog(&mut self, ctx: &egui::Context) {
        let h = &mut self.documents.hierarchy;
        let p = &mut h.placement;
        if !p.paused {
            return;
        }
        let dialog = surface::dialog(ctx, "interface properties").show(ctx, |ui| {
            ui.heading("Properties");
            if p.symbol {
                ui.label("Sheet Symbol · Designator");
                ui.text_edit_singleline(&mut p.name);
                ui.label("File Name · blank uses designator");
                ui.text_edit_singleline(&mut p.filename);
            } else if let Some((entry, name)) = &mut h.terminal {
                ui.label(if *entry {
                    "Sheet Entry"
                } else if p.off_sheet {
                    "Off Sheet Connector"
                } else {
                    "Port"
                });
                buses::terminal_name(ui, self.documents.full_schematic.as_ref(), name);
                direction(ui, &mut p.io);
            }
            if ui.button("Resume").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                p.paused = false;
            }
        });
        if dialog.should_close() {
            h.cancel_placement();
        }
    }
    pub(super) fn interface_canvas(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        state: &ProjectState,
    ) {
        use egui::Key;
        let painter = ui.painter_at(view.rect);
        self.paint_sheet(&painter, state, view, &self.selection);
        let grid = self.snap_step();
        let h = &mut self.documents.hierarchy;
        let p = &mut h.placement;
        if p.paused {
            return;
        }
        let sync = h.sync_placement.as_ref();
        if response.secondary_clicked()
            || ui.input(|i| i.key_pressed(Key::Escape))
            || sync.is_some_and(|op| op.revision != self.revision)
            || (sync.is_none() && p.revision != self.revision)
        {
            self.end_terminal_placement();
            self.status = "Placement ended".into();
            return;
        }
        if sync.is_none() && ui.input(|i| i.key_pressed(Key::Tab)) {
            p.paused = true;
            return;
        }
        let Some(cursor) = self.navigation.hover(response) else {
            return;
        };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let mut point = view.native(cursor, grid);
        if ui.input(|i| i.modifiers.alt) {
            let a = *p.constraint.get_or_insert(p.last.unwrap_or(point));
            if a.x.abs_diff(point.x) > a.y.abs_diff(point.y) {
                point.y = a.y
            } else {
                point.x = a.x
            }
        } else {
            p.constraint = None;
            if !p.symbol && self.preferences.wiring.electrical {
                point = schematic_hotspot_radius(
                    state,
                    view,
                    cursor,
                    grid,
                    None,
                    f32::from(self.preferences.wiring.radius.clamp(1, 64)),
                )
                .unwrap_or(point);
            }
        }
        p.last = Some(point);
        let click = response.clicked() || ui.input(|i| i.key_pressed(Key::Enter));
        let sheet = &state.schematic.sheets[0];
        let mut settings = self.preferences.wiring.clone();
        if p.symbol {
            if ui.input(|i| i.key_pressed(Key::Space)) {
                p.turns = (p.turns
                    + if ui.input(|i| i.modifiers.shift) {
                        90
                    } else {
                        270
                    })
                    % 360;
            }
            for (a, k) in [Key::X, Key::Y].into_iter().enumerate() {
                if ui.input(|i| i.key_pressed(k)) {
                    p.flip[a] = !p.flip[a];
                }
            }
            let a = p.anchor.unwrap_or(point);
            let mut delta = if p.anchor.is_some() {
                Point::new(point.x - a.x, point.y - a.y)
            } else {
                Point::new(SYMBOL_WIDTH, ENTRY_PITCH * 2)
            };
            delta = eda_engine::geometry::rotate(delta, p.turns, false);
            if p.flip[0] {
                delta.x = -delta.x;
            }
            if p.flip[1] {
                delta.y = -delta.y;
            }
            let at = Point::new(a.x + delta.x.min(0), a.y + delta.y.min(0));
            let size = Point::new(delta.x.abs(), delta.y.abs());
            let r = Rect::from_two_pos(
                view.screen(a),
                view.screen(Point::new(a.x + delta.x, a.y + delta.y)),
            );
            painter.rect_stroke(
                r,
                0.,
                Stroke::new(2., Color32::DARK_BLUE),
                egui::StrokeKind::Inside,
            );
            painter.text(
                r.left_top(),
                egui::Align2::LEFT_BOTTOM,
                &p.name,
                egui::FontId::proportional(14.),
                Color32::DARK_BLUE,
            );
            if !click {
                return;
            }
            if p.anchor.is_none() {
                p.anchor = Some(point);
                self.status = "Choose opposite corner · Tab for name and file".into();
                return;
            }
            let name = p.name.clone();
            let filename = if p.filename.trim().is_empty() {
                name.clone()
            } else {
                p.filename.clone()
            };
            let page = match preferences::Preferences::load()
                .and_then(|prefs| prefs.templates.new_schematic(&prefs.new_sheet))
            {
                Ok(page) => page,
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            };
            if self.child_filename_available(&filename)
                && self.execute_result(action(Edit::Draw {
                    parent: sheet.id,
                    designator: name.clone(),
                    filename,
                    at,
                    size,
                    page: Box::new(page),
                }))
            {
                let mut next = name.clone();
                net_labels::increment(&mut next, settings.increment);
                if next == name {
                    next.push('1');
                }
                self.documents.hierarchy.placement = Placement {
                    symbol: true,
                    name: next.clone(),
                    revision: self.revision,
                    ..Default::default()
                };
                if !settings.permanent {
                    settings.interface_names[2] = next;
                    self.save_wiring(settings);
                }
            }
            return;
        }
        let Some((entry, mut name)) = h.terminal.clone() else {
            return;
        };
        let io = sync.map_or(p.io, |op| op.io);
        let bind = |point| {
            if sync.is_none()
                && !eda_engine::bus::declaration(state, sheet.id, point, &name)
                && let Some((_, h)) = eda_engine::bus::harness_at(&state.schematic, sheet.id, point)
            {
                return h.declaration();
            }
            name.clone()
        };
        let command = if entry {
            let mut hits = sheet
                .symbols
                .iter()
                .filter(|s| symbol_rect(view, s).expand(6.).contains(cursor));
            let target = hits
                .next()
                .filter(|sym| hits.next().is_none() && sync.is_none_or(|op| op.owner == sym.id));
            if let Some(sym) = target
                && let Ok(at) = eda_engine::hierarchy::edge_point(sym, point)
            {
                point = at;
            }
            let name = bind(point);
            let valid = target.filter(|sym| {
                !sym.entries.iter().any(|e| {
                    e.position == point || e.matches_name(&name, state.manifest.exact_names())
                })
            });
            let ink = if valid.is_some() {
                Color32::BLUE
            } else {
                Color32::GRAY
            };
            painter.circle_filled(view.screen(point), 4., ink);
            painter.text(
                view.screen(point) + Vec2::new(7., 0.),
                egui::Align2::LEFT_CENTER,
                eda_engine::bus::Harness::fields(&name)
                    .map_or_else(|| name.clone(), |h| h.caption()),
                egui::FontId::proportional(14.),
                ink,
            );
            let Some(sym) = valid else {
                if click {
                    self.status =
                        "Choose one free symbol edge and a unique name · Tab for Properties".into()
                }
                return;
            };
            Command::PlaceSheetTerminal {
                owner: sym.id,
                position: coordinate(point),
                name: name.clone(),
                io,
                facing: None,
            }
        } else {
            if sync.is_some_and(|op| op.owner != sheet.id) {
                return;
            }
            let at = p.anchor.unwrap_or(point);
            let name = bind(at);
            let mut t = SheetTerminal {
                off_sheet: p.off_sheet,
                hidden_reference: false,
                id: Id::nil(),
                position: at,
                io,
                facing: h.facing,
                name: name.clone(),
                length: None,
            };
            if let Some(f) = face_key(ui, resolve(state, &t)) {
                t.facing = f;
                h.facing = f;
            }
            if p.anchor.is_some() {
                let length = if matches!(resolve(state, &t), PortFacing::Up | PortFacing::Down) {
                    (point.y - at.y).abs()
                } else {
                    (point.x - at.x).abs()
                };
                t.length = (length > 0).then_some(length);
            }
            paint_port(&painter, view, state, &t, true, None);
            if click && !p.off_sheet && sync.is_none() && p.anchor.is_none() {
                p.anchor = Some(at);
                self.status = "Set port length · click again for automatic length".into();
                return;
            }
            action(Edit::Port {
                off_sheet: p.off_sheet,
                owner: sheet.id,
                at,
                name: name.clone(),
                io,
                facing: t.facing,
                length: t.length,
            })
        };
        if click && self.execute_result(command) {
            if let Some(pending) = &mut self.documents.hierarchy.sync_placement {
                if let Some(next) = pending.remaining.pop() {
                    pending.revision = self.revision;
                    pending.io = next.io;
                    self.documents.hierarchy.terminal = Some((entry, next.name));
                } else {
                    pending.review.revision = self.revision;
                    self.end_terminal_placement();
                }
            } else {
                let h = &mut self.documents.hierarchy;
                h.placement.anchor = None;
                h.placement.revision = self.revision;
                if eda_engine::bus::Harness::fields(&name).is_some() {
                    name = if entry { "Entry1" } else { "Port1" }.into();
                } else {
                    net_labels::increment(&mut name, settings.increment);
                }
                h.terminal = Some((entry, name.clone()));
                if !settings.permanent {
                    settings.interface_names[usize::from(entry)] = name;
                    settings.interface_io[usize::from(entry)] = io;
                    if !entry {
                        settings.port_facing = h.facing;
                    }
                    self.save_wiring(settings);
                }
            }
        }
    }
}

#[test]
fn off_sheet_click_or_enter_places_once_but_port_waits_for_length() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Flat.edaproj");
    let mut state = eda_engine::fixture::empty_project("Flat");
    state.manifest.set_automatic(Some(state.schematic.id));
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Schematic);
    app.preferences.wiring.permanent = true;
    let ctx = egui::Context::default();
    surface::install(&ctx);
    let frame = |app: &mut DesktopApp, events| {
        let snapshot = app.state.clone().unwrap();
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 650.))),
                events,
                ..Default::default()
            },
            |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(ui.available_size(), egui::Sense::click());
                let view = View {
                    pcb_origin: None,
                    rect,
                    camera: Camera {
                        scale: 4.,
                        vertical: 1.,
                        center: Vec2::new(95., 90.),
                    },
                };
                app.interface_canvas(ui, &response, &view, &snapshot);
            },
        )
        .textures_delta
        .clear();
    };
    app.start_interface(0);
    app.documents.hierarchy.placement.off_sheet = true;
    let pos = egui::pos2(305., 240.);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let enter = || egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, vec![egui::Event::PointerMoved(pos)]);
    frame(&mut app, vec![button(true)]);
    frame(&mut app, vec![button(false)]);
    assert_eq!(
        app.state.as_ref().unwrap().schematic.sheets[0].ports.len(),
        1,
        "{}",
        app.status
    );
    app.documents.hierarchy.terminal = Some((false, "Another".into()));
    frame(
        &mut app,
        vec![egui::Event::PointerMoved(egui::pos2(525., 350.)), enter()],
    );
    let ports = &app.state.as_ref().unwrap().schematic.sheets[0].ports;
    assert_eq!(ports.len(), 2, "{}", app.status);
    assert!(ports.iter().all(|t| t.off_sheet && t.length.is_none()));
    app.start_interface(0);
    frame(
        &mut app,
        vec![egui::Event::PointerMoved(egui::pos2(625., 450.)), enter()],
    );
    assert!(app.documents.hierarchy.placement.anchor.is_some());
    assert_eq!(
        app.state.as_ref().unwrap().schematic.sheets[0].ports.len(),
        2
    );
}

#[test]
fn hierarchy_placement_excludes_interactive_navigation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Test.edaproj");
    eda_format::project_io::save_all(&path, &eda_engine::fixture::empty_project("Test")).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Schematic);
    for tool in [0, 1, 2] {
        app.sch_nets.interactive = true;
        app.start_interface(tool);
        assert!(!app.sch_nets.interactive);
        assert!(app.documents.hierarchy.gesture());
        app.reset_editor_interaction();
        assert!(!app.documents.hierarchy.gesture());
    }
}

#[test]
fn wire_entry_direction_is_display_only() {
    let entry = SheetTerminal {
        off_sheet: false,
        hidden_reference: false,
        id: Id::new_v4(),
        name: "SIGNAL".into(),
        io: PortDirection::Bidirectional,
        position: Point::default(),
        length: None,
        facing: PortFacing::Auto,
    };
    for (io, expected) in [
        (PortDirection::Input, "IN SIGNAL"),
        (PortDirection::Output, "OUT SIGNAL"),
        (PortDirection::Bidirectional, "I/O SIGNAL"),
    ] {
        let terminal = SheetTerminal {
            off_sheet: false,
            hidden_reference: false,
            io,
            ..entry.clone()
        };
        assert_eq!(entry_caption(&terminal, true), expected);
        assert_eq!(caption(&terminal), expected);
    }
    assert_eq!(entry_caption(&entry, false), "SIGNAL");
    assert_eq!(entry.io, PortDirection::Bidirectional);
}

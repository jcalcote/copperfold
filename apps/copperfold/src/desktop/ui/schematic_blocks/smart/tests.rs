use super::*;
use eda_engine::Engine;

fn app(state: &ProjectState) -> (tempfile::TempDir, DesktopApp) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.edaproj");
    eda_format::project_io::save_all(&path, state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.preferences = Default::default();
    app.select_tab(Tab::Schematic);
    (dir, app)
}
fn plain(app: &DesktopApp, text: &str) -> Draft {
    Draft::from_clip(
        app.drawing_target().unwrap(),
        Native::default(),
        text.into(),
    )
}
fn place(state: &ProjectState, plan: Plan, at: Point) -> Command {
    Command::SmartPaste {
        sheet_id: state.schematic.sheets[0].id,
        set: Box::new(plan.set),
        transform: Transform {
            anchor: plan.anchor,
            destination: at,
            rotation: 0,
        },
    }
}
#[test]
fn array_signed_spacing_and_suffix_order() {
    let state = eda_engine::fixture::power_io();
    let (_dir, app) = app(&state);
    let mut d = plain(&app, "D09\r\n");
    d.opt.array = Array {
        enabled: true,
        cols: "3".into(),
        rows: "2".into(),
        x: "-2mil".into(),
        y: "3mil".into(),
        order: 1,
        step: "1".into(),
        strip: false,
    };
    let plan = app.paste_plan(&d).unwrap();
    assert_eq!(plan.names, ["D09", "D10", "D11", "D12", "D13", "D14"]);
    let mut engine = Engine::new(state.clone());
    let cmd = place(&state, plan, Point::new(100000, 100000));
    let tx = engine
        .execute(engine.revision(), cmd)
        .unwrap()
        .transaction_id
        .unwrap();
    let labels = &engine.snapshot().schematic.labels[state.schematic.labels.len()..];
    assert_eq!(labels[2].position, Point::new(60000, 100000));
    assert_eq!(labels[3].position, Point::new(100000, 70000));
    let after = engine.snapshot().schematic.labels.clone();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().schematic.labels, state.schematic.labels);
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().schematic.labels, after);
    d.opt.array.order = 2;
    assert_eq!(
        app.paste_plan(&d).unwrap().names,
        ["D09", "D11", "D13", "D10", "D12", "D14"]
    );
    d.opt.array.strip = true;
    d.opt.array.step = "-1".into();
    assert_eq!(
        app.paste_plan(&d).unwrap().names,
        ["D9", "D7", "D5", "D8", "D6", "D4"]
    );
    d.opt.array.step = "-2".into();
    assert!(app.paste_plan(&d).is_err());
    d.opt.array.order = 0;
    d.opt.array.x = "0".into();
    assert!(app.paste_plan(&d).is_err());
    d.opt.array.cols = usize::MAX.to_string();
    assert!(app.paste_plan(&d).is_err());
}
#[test]
fn bus_family_contacts_and_roundtrip() {
    let state = eda_engine::fixture::power_io();
    let (dir, app) = app(&state);
    let mut d = plain(&app, "LEDS[7..0]");
    d.opt.signal = 1;
    d.opt.output = Output::All;
    let plan = app.paste_plan(&d).unwrap();
    assert_eq!(plan.names.len(), 8);
    assert_eq!(plan.names[0], "LEDS7");
    let mut engine = Engine::new(state.clone());
    let cmd = place(&state, plan, Point::new(-20_000_000, -10_000_000));
    engine.execute(engine.revision(), cmd.clone()).unwrap();
    let after = engine.snapshot().clone();
    assert!(engine.execute(engine.revision(), cmd).is_err());
    assert_eq!(engine.snapshot().schematic, after.schematic);
    let sheet = &after.schematic.sheets[0];
    for i in 0..8 {
        let term = &sheet.ports[state.schematic.sheets[0].ports.len() + i];
        let name = format!("LEDS{}", 7 - i);
        let wire = &after.schematic.wires[state.schematic.wires.len() + i];
        let label = &after.schematic.labels[state.schematic.labels.len() + i];
        assert_eq!(term.name, name);
        assert_eq!(label.name, name);
        assert_eq!(wire.vertices, [term.position, label.position]);
        assert!(
            eda_engine::connectivity::drawn_islands(&after)
                .iter()
                .any(|n| n.drawing_ids.contains(&term.id)
                    && n.drawing_ids.contains(&wire.id)
                    && n.drawing_ids.contains(&label.id))
        )
    }
    let path = dir.path().join("other/new.edaproj");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    eda_format::project_io::save_all(&path, &after).unwrap();
    assert_eq!(
        eda_format::project_io::load_project(&path)
            .unwrap()
            .schematic
            .labels,
        after.schematic.labels
    );
    d.opt.signal = 4;
    d.opt.output = Output::Label;
    assert_eq!(app.paste_plan(&d).unwrap().names, ["LEDS[0..7]"]);
    for (names, mode) in [
        ("D0\nD2", 2),
        ("D0\nD0", 2),
        ("D1\nX2", 3),
        ("D01\nD02", 2),
        ("D[0..4096]", 1),
        ("X[1:0]", 0),
        ("D1\n\nD2", 0),
    ] {
        let mut d = plain(&app, names);
        d.opt.signal = mode;
        assert!(app.paste_plan(&d).is_err(), "{names}");
    }
    let mut d = plain(&app, "D10\r\nD2\r\nD1\r\n");
    d.opt.alpha = true;
    assert_eq!(app.paste_plan(&d).unwrap().names, ["D1", "D2", "D10"]);
    d.external = "D2\nD1\nD0".into();
    d.opt.signal = 3;
    assert_eq!(app.paste_plan(&d).unwrap().names, ["D[2..0]"]);
}
#[test]
fn template_filters_page_metadata_and_preserves_native_data() {
    let mut s = eda_engine::fixture::power_io();
    s.schematic.sheets[0].page.title = "DO_NOT_EXPORT".into();
    let c = &s.schematic.components[0];
    let mut n = Native::capture(&s, &[c.id], Id::new_v4()).unwrap();
    n.seal(&s, true).unwrap();
    assert!(n.marker.starts_with(SVG));
    assert!(n.marker.contains("<svg"));
    assert!(n.marker.contains("TITLE"));
    assert!(!n.marker.contains("DO_NOT_EXPORT"));
    assert!(!n.marker.contains(&s.manifest.id.to_string()));
    assert!(n.marker.contains(&c.designator));
    let options = resvg::usvg::Options::default();
    resvg::usvg::Tree::from_str(&n.marker, &options).unwrap();
    assert_eq!(n.block.unwrap().components, std::slice::from_ref(c));
}
#[test]
fn stale_and_foreign_sources_have_no_ordinary_text_fallback() {
    let s = eda_engine::fixture::power_io();
    let (_dir, mut app) = app(&s);
    for input in [
        "",
        "Copperfold schematic selection\n{}",
        "<!-- Copperfold schematic selection not this session -->",
        "X\tY",
        &"Z".repeat(LIMIT + 1),
    ] {
        assert!(app.paste_plan(&plain(&app, input)).is_err())
    }
    let mut d = plain(&app, "μA\nβ\n");
    d.opt.output = Output::Frame;
    d.opt.frame = 2;
    d.opt.ratio = "0".into();
    assert!(app.paste_plan(&d).is_err());
    d.opt.ratio = "1.25".into();
    let p = app.paste_plan(&d).unwrap();
    assert_eq!(p.names, ["μA\nβ"]);
    app.revision.as_mut().unwrap().sequence += 1;
    assert!(app.paste_plan(&d).is_err());
}

#[test]
fn native_array_resets_designators_not_values_or_bindings() {
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let (_dir, mut app) = app(&state);
    let led = eda_engine::connectivity::compile(&state)
        .into_iter()
        .find(|n| n.names == ["LED_A"])
        .unwrap();
    let ids = led
        .drawing_ids
        .into_iter()
        .chain(led.pins.iter().map(|p| p.component_id))
        .collect::<Vec<_>>();
    let mut n = Native::capture(&state, &ids, app.session()).unwrap();
    n.seal(&state, false).unwrap();
    let original = n.block.as_ref().unwrap().clone();
    let marker = n.marker.clone();
    let mut draft = Draft::from_clip(app.drawing_target().unwrap(), n, marker);
    draft.opt.array.enabled = true;
    draft.opt.array.cols = "2".into();
    draft.opt.array.x = "45mm".into();
    app.preferences.reset_designators_on_paste = true;
    let p = app.paste_plan(&draft).unwrap();
    assert_eq!(p.set.blocks.len(), 2);
    for b in &p.set.blocks {
        assert_eq!(b.bindings.len(), 4);
        for (src, c) in original.components.iter().zip(&b.components) {
            assert_eq!(src.value, c.value);
            assert!(c.designator.ends_with('?'));
        }
    }
    let cmd = place(&state, p, Point::new(-50_000_000, -40_000_000));
    let mut e = Engine::new(state.clone());
    e.execute(e.revision(), cmd).unwrap();
    let after = e.snapshot();
    assert_eq!(
        after.schematic.bindings.len(),
        state.schematic.bindings.len() + 8
    );
    assert_eq!(after.pcb, state.pcb);
    assert_eq!(
        eda_engine::connectivity::drawn_islands(after)
            .iter()
            .filter(|n| n.names == ["LED_A"])
            .count(),
        3
    );
    app.preferences.reset_designators_on_paste = false;
    let p = app.paste_plan(&draft).unwrap();
    assert_eq!(
        p.set.blocks[1].components[0].designator,
        original.components[0].designator
    );
}
#[test]
fn frozen_entry_conversion_preserves_source_and_child() {
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    let mut e = Engine::new(state);
    let root = &e.snapshot().schematic.sheets[0];
    let parent = root.id;
    let src = root.symbols[0].clone();
    let dest = e
        .execute(
            e.revision(),
            Command::AddChildSheet {
                parent,
                name: "Destination".into(),
                position: coordinate(Point::new(-60_000_000, 0)),
            },
        )
        .unwrap();
    assert!(!dest.changed_object_ids.is_empty());
    let state = e.snapshot().clone();
    let sym = state.schematic.sheets[0].symbols.last().unwrap();
    let (_dir, mut app) = app(&state);
    let ctx = egui::Context::default();
    app.selection.replace(Some(src.entries[0].id));
    app.capture_selection(&ctx, Capture::Copy, None);
    let n = app.block_editor.native.clone();
    assert_eq!(n.terms.len(), 1, "{}", app.status);
    let marker = n.marker.clone();
    app.capture_selection(&ctx, Capture::Cut, None);
    assert_eq!(app.block_editor.test_marker(), marker);
    app.selection.replace(Some(sym.id));
    let mut d = Draft::from_clip(app.drawing_target().unwrap(), n, marker);
    d.opt.output = Output::Entry;
    d.opt.same = true;
    d.opt.side = 1;
    let p = app.paste_plan(&d).unwrap();
    let at = p.anchor;
    assert_eq!(at.x, sym.position.x + sym.dimensions().x);
    let cmd = place(&state, p, at);
    e.execute(e.revision(), cmd).unwrap();
    let sch = &e.snapshot().schematic;
    assert_eq!(sch.sheets[0].symbols[0], src);
    assert_eq!(
        sch.sheets[0].symbols.last().unwrap().entries[0].name,
        src.entries[0].name
    );
    assert_eq!(&sch.sheets[1..], &state.schematic.sheets[1..]);
    app.selection.replace(Some(src.id));
    assert!(app.paste_plan(&d).is_err());
    app.selection.replace(Some(sym.id));
    d.external = "A\nB".into();
    d.chosen = BTreeSet::from([Kind::Plain]);
    d.opt.pitch = "1000".into();
    assert!(app.paste_plan(&d).is_err());
}
#[test]
fn port_sizes_pitch_and_declared_name_collision() {
    let state = eda_engine::fixture::power_io();
    let (_dir, app) = app(&state);
    let mut d = plain(&app, "D1\nLONG_NAME_2");
    d.opt.output = Output::Port;
    d.opt.port_size = 1;
    d.opt.pitch = "7".into();
    let t = app.paste_plan(&d).unwrap().set.terminals;
    assert_eq!(t[0].length, t[1].length);
    assert_eq!(t[1].position.y, 7 * grid_native_step(app.grid));
    d.opt.port_size = 2;
    let t = app.paste_plan(&d).unwrap().set.terminals;
    assert!(t[0].length < t[1].length);
    let mut d = plain(&app, "OTHER_NAME");
    d.opt.output = Output::Label;
    let mut state = state;
    let at = state.schematic.labels[0].position;
    let before = state.schematic.clone();
    let p = app.paste_plan(&d).unwrap();
    assert!(
        p.set
            .paste(
                &mut state,
                before.sheets[0].id,
                Transform {
                    anchor: p.anchor,
                    destination: at,
                    rotation: 0
                }
            )
            .is_err()
    );
    assert_eq!(state.schematic, before);
}

#[test]
fn shortcut_with_selected_part_never_reaches_align_or_pastes_through_modal() {
    let s = eda_engine::fixture::power_io();
    let (_dir, mut app) = app(&s);
    app.selection.replace(Some(s.schematic.components[0].id));
    let revision = app.revision;
    let ctx = egui::Context::default();
    let key = |key, modifiers| egui::Event::Key {
        key,
        modifiers,
        pressed: true,
        repeat: false,
        physical_key: None,
    };
    let frame = |app: &mut DesktopApp, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.))),
                events,
                ..Default::default()
            },
            |ui| {
                if ui.memory(|m| m.top_modal_layer().is_none()) {
                    app.editor_keys(ui);
                }
                app.editor(ui);
                app.smart_dialog(ui.ctx());
            },
        )
        .textures_delta
        .clear();
    };
    frame(
        &mut app,
        vec![
            key(
                egui::Key::V,
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            ),
            egui::Event::Paste("D10\nD2".into()),
        ],
    );
    assert!(app.block_editor.dialog.is_some());
    assert!(app.arrangement.is_none() && !app.drawing.busy() && !app.block_editor.busy());
    frame(&mut app, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
    assert!(app.block_editor.dialog.is_none() && app.block_editor.busy());
    assert_eq!(app.revision, revision);
    frame(&mut app, vec![]);
    frame(
        &mut app,
        vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
    );
    assert_eq!(app.revision, revision);
    assert!(!app.block_editor.busy());
}

#[test]
fn nearest_hotspot_tie_uses_position_before_id() {
    let mut s = eda_engine::fixture::power_io();
    let mut label = s.schematic.labels[0].clone();
    label.position = Point::new(2500, 0);
    let mut left = label.clone();
    left.id = Id::new_v4();
    left.position.x = -2500;
    let ids = [label.id, left.id];
    s.schematic.labels = vec![label, left];
    let mut n = Native::capture(&s, &ids, Id::new_v4()).unwrap();
    n.pickup(&s, Some(Point::default()), false);
    assert_eq!(n.at, Some(Point::default()));
    n.pickup(&s, Some(Point::default()), true);
    assert_eq!(n.at, Some(Point::new(-2500, 0)));
}

#[test]
fn visible_comment_has_its_own_target_and_follows_value_in_text_export() {
    use captions::CaptionField::{Comment, Value};
    let mut s = eda_engine::fixture::power_io();
    let part = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    part.part_options.comment = Some("Tolerance ±1%".into());
    let id = part.id;
    let value = part.value.clone();
    let (_dir, mut app) = app(&s);
    let ctx = egui::Context::default();
    let frame = |app: &mut DesktopApp, events| {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 900.))),
                events,
                ..Default::default()
            },
            |ui| {
                app.editor_keys(ui);
                app.editor(ui);
            },
        )
        .textures_delta
        .clear();
    };
    let copy = |app: &mut DesktopApp| {
        ctx.run_ui(Default::default(), |ui| app.copy_as_text(ui.ctx()))
            .platform_output
            .commands
            .into_iter()
            .find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t),
                _ => None,
            })
            .unwrap()
    };
    frame(&mut app, vec![]);
    let center = |f| {
        app.caption_edit
            .hits
            .iter()
            .find(|h| h.id == id && h.field == f)
            .unwrap()
            .rect
            .center()
    };
    let pos = center(Comment);
    assert!(pos.y > center(Value).y);
    let click = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&mut app, vec![egui::Event::PointerMoved(pos), click(true)]);
    frame(&mut app, vec![click(false)]);
    assert_eq!(app.selection.single_caption(), Some((id, Comment)));
    assert_eq!(copy(&mut app), "Tolerance ±1%");
    app.selection.replace(Some(id));
    assert_eq!(copy(&mut app), format!("R1\n{value}\nTolerance ±1%"));
}

#[test]
fn duplicate_and_ordinary_paste_block_conflicting_label_without_dropping_preview() {
    let s = eda_engine::fixture::power_io();
    let (_dir, mut app) = app(&s);
    let ctx = egui::Context::default();
    let label = |name: &str| s.schematic.labels.iter().find(|l| l.name == name).unwrap();
    let src = label("VIN_FUSED");
    let dest = label("+5V");
    let revision = app.revision;
    for mode in [Capture::Duplicate, Capture::Copy] {
        app.selection.replace(Some(src.id));
        app.capture_selection(&ctx, mode, None);
        if mode == Capture::Copy {
            app.begin_block(Action::Paste);
        }
        let view = View {
            pcb_origin: None,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::splat(1000.)),
            camera: Camera {
                scale: 10.,
                vertical: 1.,
                center: Vec2::ZERO,
            },
        };
        let mut view = view;
        view.camera.center_on(dest.position);
        let pointer = view.screen(dest.position);
        let enter = egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [vec![egui::Event::PointerMoved(pointer)], vec![enter]] {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(view.rect),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.allocate_rect(view.rect, egui::Sense::click_and_drag());
                    let mut trial = s.clone();
                    assert!(app.block_canvas(ui, &response, &view, &mut trial));
                    assert_eq!(trial.schematic.labels.len(), s.schematic.labels.len());
                },
            )
            .textures_delta
            .clear();
        }
        assert!(app.status.contains("short"), "{}", app.status);
        assert_eq!(app.revision, revision);
        assert!(app.block_editor.busy());
        app.block_editor.cancel();
    }
}

#[test]
fn numbering_is_not_copied_into_a_clipboard_template() {
    let s = eda_engine::fixture::power_io();
    let mut settings = eda_engine::numbering::load(&s.manifest, &s.schematic).unwrap();
    settings
        .numbers
        .insert(s.schematic.sheets[0].id, "PRIVATE-SHEET-IDENTITY".into());
    let mut engine = Engine::new(s);
    engine
        .execute(
            engine.revision(),
            Command::NumberSheets {
                edit: Box::new(eda_engine::numbering::Edit {
                    settings,
                    ..Default::default()
                }),
            },
        )
        .unwrap();
    let s = engine.snapshot();
    let mut clip = Native::capture(s, &[s.schematic.components[0].id], s.manifest.id).unwrap();
    clip.seal(s, true).unwrap();
    assert!(clip.marker.starts_with(SVG));
    assert!(!clip.marker.contains("PRIVATE-SHEET-IDENTITY"));
    assert!(
        s.manifest
            .extensions
            .contains_key(eda_engine::numbering::SECTION)
    );
}

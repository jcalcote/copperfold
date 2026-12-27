use super::*;
use egui::{Event, Key as K, Modifiers};
fn frame(ctx: &egui::Context, app: &mut DesktopApp, events: Vec<Event>) {
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 800.))),
            events,
            ..Default::default()
        },
        |ui| {
            ui.allocate_space(Vec2::new(995., 28.));
            app.editor_keys(ui);
            app.editor(ui);
        },
    )
    .textures_delta
    .clear();
}
fn key(k: K) -> Event {
    Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}
fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
fn setup() -> (tempfile::TempDir, DesktopApp, egui::Context) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("annotations.edaproj");
    eda_format::project_io::save_all(&path, &eda_engine::fixture::power_io()).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let mut app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    app.select_tab(Tab::Schematic);
    let ctx = egui::Context::default();
    frame(&ctx, &mut app, vec![]);
    let camera = app.schematic_camera.as_mut().unwrap();
    camera.center_on(Point::new(25_000_000, 5_000_000));
    camera.scale = 12.;
    (dir, app, ctx)
}
fn figure(kind: DrawingKind) -> SheetGraphic {
    SheetGraphic {
        kind,
        start: Point::new(0, 0),
        end: Point::new(100, 200),
        color: [18, 29, 32],
        width_um: 350,
        ..Default::default()
    }
}
#[test]
fn confirmed_lines_retract_and_finish_atomically() {
    let (_dir, mut app, ctx) = setup();
    let old = app.page().unwrap().graphics.clone();
    let at = Pos2::new(400., 350.);
    let step = Vec2::new(60., 30.);
    app.start_drawing(Item::Figure(figure(Line)), false);
    frame(&ctx, &mut app, vec![Event::PointerMoved(at), key(K::Enter)]);
    frame(&ctx, &mut app, vec![key(K::Space)]);
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(at + step), key(K::Enter)],
    );
    assert_eq!(app.page().unwrap().graphics, old);
    assert!(app.drawing.busy(), "{}", app.status);
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(at + 2. * step), key(K::Enter)],
    );
    assert_eq!(app.page().unwrap().graphics, old);
    frame(&ctx, &mut app, vec![key(K::Backspace)]);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert!(app.drawing.busy());
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert!(!app.drawing.busy());
    let g = app.page().unwrap().graphics.last().unwrap();
    assert_eq!(g.start.y, g.end.y);
    assert_eq!(g.width_um, 350);
    assert!(g.controls.is_empty());
    app.change_history(false);
    assert_eq!(app.page().unwrap().graphics, old);
    app.change_history(true);
    assert_eq!(app.page().unwrap().graphics.len(), old.len() + 1);
}
#[test]
fn text_pause_rotate_repeat_edit_and_stale_delete() {
    let (_dir, mut app, ctx) = setup();
    let n = app.page().unwrap().notes.len();
    let at = Pos2::new(400., 350.);
    app.place_string();
    frame(&ctx, &mut app, vec![Event::PointerMoved(at), key(K::Tab)]);
    assert!(app.drawing.paused);
    frame(&ctx, &mut app, vec![button(at, true), button(at, false)]);
    assert!(!app.drawing.paused);
    assert_eq!(app.page().unwrap().notes.len(), n);
    frame(&ctx, &mut app, vec![key(K::Space)]);
    assert_eq!(app.page().unwrap().notes.len(), n);
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    assert_eq!(app.page().unwrap().notes[n].rotation, 270);
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(at + Vec2::splat(80.)), key(K::Enter)],
    );
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let s = app.page().unwrap().clone();
    assert_eq!(s.notes.len(), n + 2, "{:?}", s.notes);
    app.select_drawings(&s, vec![Key::Text(n)]);
    frame(&ctx, &mut app, vec![key(K::F2)]);
    frame(&ctx, &mut app, vec![]);
    frame(&ctx, &mut app, vec![Event::Text("Bias".into())]);
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    assert_eq!(app.page().unwrap().notes[n].value, "Bias");
    let mut replacement = app.page().unwrap().clone();
    replacement.notes.remove(n);
    app.execute(update(&replacement));
    frame(&ctx, &mut app, vec![key(K::Delete)]);
    assert!(!app.drawing.selected());
    assert_eq!(app.page().unwrap().notes, replacement.notes);
}
#[test]
fn ellipse_edge_box_handle_and_outline_redraw() {
    let (_dir, mut app, ctx) = setup();
    let at = Pos2::new(400., 350.);
    let end = Pos2::new(520., 410.);
    let count = app.page().unwrap().graphics.len();
    app.start_drawing(Item::Figure(figure(Ellipse)), false);
    for q in [at, at, end] {
        frame(&ctx, &mut app, vec![Event::PointerMoved(q), key(K::Enter)]);
    }
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let original = app.page().unwrap().graphics[count].clone();
    let edge = Pos2::new(end.x, (at.y + end.y) / 2.);
    frame(
        &ctx,
        &mut app,
        vec![
            Event::PointerMoved(edge),
            button(edge, true),
            button(edge, false),
        ],
    );
    assert!(app.drawing.selected(), "{}", app.status);
    let next = edge + Vec2::new(30., 0.);
    frame(&ctx, &mut app, vec![button(edge, true)]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(next)]);
    frame(&ctx, &mut app, vec![button(next, false)]);
    let resized = app.page().unwrap().graphics[count].clone();
    assert_ne!(original.end.x, resized.end.x);
    assert_eq!(original.start, resized.start);
    app.start_drawing(Item::Figure(resized), true);
    for q in [at, end] {
        frame(&ctx, &mut app, vec![Event::PointerMoved(q), key(K::Enter)]);
    }
    assert_eq!(app.page().unwrap().graphics[count], original);
    assert_eq!(app.page().unwrap().graphics.len(), count + 1);
}

#[test]
fn mixed_selection_clipboard_and_filtered_box_keep_circuit_intact() {
    let (_dir, mut app, ctx) = setup();
    let mut s = app.page().unwrap().clone();
    let wires = app.state.as_ref().unwrap().schematic.wires.clone();
    let count = s.graphics.len();
    s.graphics.extend([figure(Rectangle), figure(Ellipse)]);
    app.execute(update(&s));
    app.select_all_on_sheet();
    assert!(!app.drawing.selected() && app.selection.ids.is_empty());
    assert!(app.status.contains("Mixed selection"));
    app.sch_filter = SchematicFilter {
        components: false,
        wires: false,
        junctions: false,
        labels: false,
        power: false,
        ports: false,
        buses: false,
        notes: false,
        ..Default::default()
    };
    app.select_all_on_sheet();
    assert_eq!(app.drawing.selected.len(), count + 2);
    frame(&ctx, &mut app, vec![Event::Cut]);
    assert!(app.page().unwrap().graphics.is_empty());
    let marker = app.block_editor.test_marker();
    frame(&ctx, &mut app, vec![Event::Paste(marker)]);
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(Pos2::new(350., 300.)), key(K::Enter)],
    );
    let after = app.page().unwrap();
    assert_eq!(after.graphics.len(), count + 2);
    assert_eq!(after.graphics[0].width_um, 350);
    assert_eq!(app.state.as_ref().unwrap().schematic.wires, wires);
}
#[test]
fn box_hits_distinguish_edges_and_inside() {
    let (_dir, app, ctx) = setup();
    let mut s = app.page().unwrap().clone();
    let v = View {
        pcb_origin: None,
        rect: Rect::from_min_max(Pos2::ZERO, Pos2::new(1000., 800.)),
        camera: app.schematic_camera.unwrap(),
    };
    let start = Pos2::new(400., 300.);
    let end = Pos2::new(600., 500.);
    s.graphics = vec![SheetGraphic {
        start: v.native(start, 0.),
        end: v.native(end, 0.),
        ..figure(Rectangle)
    }];
    let p = ctx.debug_painter();
    let hits = |r, c| matching(&s, SchematicFilter::default(), &p, &v, r, c);
    assert!(hits(Rect::from_two_pos(start, end).shrink(10.), true).is_empty());
    assert!(hits(Rect::from_center_size(start, Vec2::splat(10.)), false).is_empty());
    assert_eq!(
        hits(Rect::from_center_size(start, Vec2::splat(10.)), true),
        vec![Key::Figure(0)]
    );
    assert_eq!(
        hits(Rect::from_two_pos(start, end).expand(10.), false),
        vec![Key::Figure(0)]
    );
}
fn hierarchical() -> (tempfile::TempDir, DesktopApp, egui::Context, Id) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    let state = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &state).unwrap();
    let host = Host::start(&path, SessionMode::Visible).unwrap();
    let app = DesktopApp::new(Client::attach(&path).unwrap(), Some(host));
    let ctx = egui::Context::default();
    let child = state
        .schematic
        .sheets
        .iter()
        .find_map(|s| s.file)
        .unwrap()
        .0;
    (dir, app, ctx, child)
}
#[test]
fn hierarchy_filter_protects_child_ports_and_parent_symbols_even_without_drawing_matches() {
    let (_dir, mut app, ctx, child) = hierarchical();
    for tab in [Tab::Schematic, Tab::Child(child)] {
        app.select_tab(tab);
        app.sch_filter = SchematicFilter {
            interfaces: false,
            components: false,
            labels: false,
            power: false,
            ports: false,
            buses: false,
            junctions: false,
            wires: false,
            notes: false,
            ..Default::default()
        };
        frame(&ctx, &mut app, vec![]);
        let s = app.page().unwrap().clone();
        assert!(s.graphics.is_empty());
        let point = if tab == Tab::Schematic {
            s.symbols[0].position
        } else {
            s.ports[0].position
        };
        let camera = app.schematic_camera.as_mut().unwrap();
        camera.center_on(point);
        camera.scale = 10.;
        let at = Pos2::new(500., 400.);
        let before = app.revision;
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(at), button(at, true), button(at, false)],
        );
        assert!(app.selection.ids.is_empty());
        let a = at - Vec2::splat(150.);
        let b = at + Vec2::splat(150.);
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(a), button(a, true)],
        );
        frame(&ctx, &mut app, vec![Event::PointerMoved(b)]);
        frame(&ctx, &mut app, vec![button(b, false)]);
        assert!(app.selection.ids.is_empty());
        app.select_all_on_sheet();
        assert!(app.selection.ids.is_empty());
        frame(&ctx, &mut app, vec![key(K::Delete)]);
        assert_eq!(app.revision, before);
        app.place_string();
        frame(&ctx, &mut app, vec![Event::PointerMoved(at), key(K::Enter)]);
        frame(&ctx, &mut app, vec![key(K::Escape)]);
        app.sch_filter.notes = true;
        app.sch_filter.graphics = false;
        app.select_all_on_sheet();
        assert!(app.selection.ids.is_empty());
        assert_eq!(app.drawing.selected.len(), s.notes.len() + 1);
        frame(&ctx, &mut app, vec![key(K::Delete)]);
        let after = app.page().unwrap();
        assert!(after.notes.is_empty());
        assert_eq!(after.ports, s.ports);
        assert_eq!(after.symbols, s.symbols);
    }
}

#[test]
fn inline_child_click_away_distinguishes_tabs_from_canvas() {
    let (_dir, mut app, ctx, child) = hierarchical();
    app.select_tab(Tab::Child(child));
    let at = Pos2::new(400., 320.);
    frame(&ctx, &mut app, vec![]);
    app.place_string();
    frame(&ctx, &mut app, vec![Event::PointerMoved(at), key(K::Enter)]);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let original = app.page().unwrap().clone();
    let i = original.notes.len() - 1;
    let before = app.revision;
    for (p, text) in [
        (Pos2::new(500., 12.), "Discard"),
        (Pos2::new(800., 420.), "Accept"),
    ] {
        app.select_drawings(&original, vec![Key::Text(i)]);
        frame(&ctx, &mut app, vec![key(K::F2)]);
        frame(&ctx, &mut app, vec![Event::Text(text.into())]);
        assert!(matches!(&app.drawing.draft,Some(Item::Text(t)) if t.value==text));
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(p), button(p, true)],
        );
        frame(&ctx, &mut app, vec![button(p, false)]);
        if text == "Discard" {
            assert_eq!(app.revision, before, "outside canvas");
        }
        if text == "Discard" {
            app.select_tab(Tab::Schematic);
            app.select_tab(Tab::Child(child));
            assert_eq!(app.revision, before);
            assert_eq!(app.page().unwrap().notes, original.notes);
        } else {
            assert_eq!(app.page().unwrap().notes[i].value, text);
        }
    }
}

#[test]
fn compile_mask_pause_repeat_cancel_and_history() {
    let (_dir, mut app, ctx) = setup();
    let a = Pos2::new(410., 340.);
    let b = a + Vec2::new(156., 84.);
    let old = app.state.as_ref().unwrap().schematic.wires.clone();
    app.bar_tool(Tool::CompileMask);
    frame(&ctx, &mut app, vec![Event::PointerMoved(a), key(K::Enter)]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(b), key(K::Tab)]);
    assert!(app.placement_paused);
    assert!(app.page().unwrap().masks.is_empty());
    app.resume_interaction();
    frame(&ctx, &mut app, vec![Event::PointerMoved(b), key(K::Enter)]);
    assert_eq!(app.page().unwrap().masks.len(), 1, "{}", app.status);
    let mask = app.page().unwrap().masks[0];
    assert!(mask.valid());
    frame(&ctx, &mut app, vec![Event::PointerMoved(a), key(K::Enter)]);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert_eq!(app.page().unwrap().masks, [mask]);
    assert!(app.tool == Tool::Select);
    app.change_history(false);
    assert!(app.page().unwrap().masks.is_empty());
    app.change_history(true);
    assert_eq!(app.page().unwrap().masks, [mask]);
    let mid = a.lerp(b, 0.5);
    frame(
        &ctx,
        &mut app,
        vec![
            Event::PointerMoved(mid),
            button(mid, true),
            button(mid, false),
        ],
    );
    assert_eq!(app.selection.single(), Some(mask.id), "{}", app.status);
    let end = mid + Vec2::new(80., 0.);
    frame(&ctx, &mut app, vec![button(mid, true)]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(end)]);
    frame(&ctx, &mut app, vec![button(end, false)]);
    assert_ne!(
        app.page().unwrap().masks[0].start,
        mask.start,
        "{}",
        app.status
    );
    assert_eq!(app.state.as_ref().unwrap().schematic.wires, old);
}

#[test]
fn line_vertex_holds_and_drawing_lock() {
    let (_dir, mut app, ctx) = setup();
    let (a, b, c) = (
        Pos2::new(350., 320.),
        Pos2::new(520., 320.),
        Pos2::new(520., 464.),
    );
    let count = app.page().unwrap().graphics.len();
    app.start_drawing(Item::Figure(figure(Line)), false);
    for p in [a, b, c] {
        frame(&ctx, &mut app, vec![Event::PointerMoved(p), key(K::Enter)]);
    }
    for _ in 0..2 {
        frame(&ctx, &mut app, vec![key(K::Escape)]);
    }
    let page = app.page().unwrap().clone();
    assert_eq!(page.graphics.len(), count + 1);
    assert_eq!(page.graphics[count].controls.len(), 1);
    app.select_drawings(&page, vec![Key::Figure(count)]);
    let middle = a.lerp(b, 0.5);
    for (k, n) in [(K::Insert, 2), (K::Delete, 1)] {
        frame(
            &ctx,
            &mut app,
            vec![Event::PointerMoved(middle), button(middle, true)],
        );
        frame(&ctx, &mut app, vec![key(k)]);
        frame(&ctx, &mut app, vec![button(middle, false)]);
        assert_eq!(
            app.page().unwrap().graphics[count].controls.len(),
            n,
            "{}",
            app.status
        );
    }
    assert_eq!(app.page().unwrap().graphics, page.graphics);
    let mut locked = page;
    locked.graphics[count].style.locked = true;
    app.execute(update(&locked));
    app.select_drawings(&locked, vec![Key::Figure(count)]);
    let rev = app.revision;
    for k in [K::Space, K::X, K::Delete] {
        frame(&ctx, &mut app, vec![key(k)]);
    }
    assert_eq!(app.revision, rev);
    assert_eq!(app.page().unwrap().graphics, locked.graphics);
}
#[test]
fn chained_cubic_and_arc_placement() {
    let (_dir, mut app, ctx) = setup();
    let pts = [
        Pos2::new(360., 345.),
        Pos2::new(420., 261.),
        Pos2::new(470., 398.),
        Pos2::new(530., 310.),
    ];
    let n = app.page().unwrap().graphics.len();
    app.start_drawing(Item::Figure(figure(Bezier)), false);
    for &p in pts.iter().chain(&pts[0..3]) {
        frame(&ctx, &mut app, vec![Event::PointerMoved(p), key(K::Enter)]);
    }
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let page = app.page().unwrap();
    assert_eq!(page.graphics.len(), n + 2, "{}", app.status);
    assert_eq!(page.graphics[n].end, page.graphics[n + 1].start);
    assert_eq!(page.graphics[n].controls.len(), 2);
    app.start_drawing(Item::Figure(figure(Arc)), false);
    for p in [pts[0], pts[1], pts[1]] {
        frame(&ctx, &mut app, vec![Event::PointerMoved(p), key(K::Enter)]);
    }
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let arc = &app.page().unwrap().graphics[n + 2];
    assert_eq!(arc.kind, Arc);
    assert_eq!(arc.start, arc.end);
    assert!(sweep(arc).unwrap().angle < -6.);
}
#[test]
fn arc_constraints_linked_edges_and_polygon_row_minimum() {
    let mut arc = figure(Arc);
    arc.set_points(&[
        Point::new(1000, 0),
        Point::new(0, 1000),
        Point::new(-1000, 0),
    ]);
    let origin = Point::default();
    assert!(resize(
        &mut arc,
        Handle::Angle(true),
        origin,
        Point::new(0, 2000),
        true
    ));
    assert_eq!(
        (arc.start, arc.end),
        (Point::new(2000, 0), Point::new(-2000, 0))
    );
    assert!(resize(
        &mut arc,
        Handle::Radius,
        origin,
        Point::new(0, 3000),
        true
    ));
    assert_eq!(
        (arc.start, arc.end),
        (Point::new(2000, 0), Point::new(-2000, 0))
    );
    assert_eq!(arc.controls[0], Point::new(0, 3000));
    let mut polygon = figure(Polygon);
    polygon.set_points(&[origin, Point::new(0, 1000), Point::new(2000, 0)]);
    assert!(!edit_row(&mut polygon, 1, None));
    assert!(resize(
        &mut polygon,
        Handle::Edge(2),
        origin,
        Point::new(10, 10),
        false
    ));
    assert_eq!(polygon.start, Point::new(10, 10));
    assert_eq!(polygon.end, Point::new(2010, 10));
    let clone = polygon.controls[0];
    assert!(edit_row(&mut polygon, 1, Some(clone)));
    assert_eq!(polygon.controls, [clone, clone]);
    assert!(edit_row(&mut polygon, 1, None));
}

#[test]
fn rapid_cubic_uses_each_release_before_following_hover() {
    let (_dir, mut app, ctx) = setup();
    let pts = [
        Pos2::new(360., 345.),
        Pos2::new(420., 261.),
        Pos2::new(470., 398.),
        Pos2::new(530., 310.),
    ];
    let n = app.page().unwrap().graphics.len();
    app.start_drawing(Item::Figure(figure(Bezier)), false);
    for (i, &p) in pts.iter().enumerate() {
        let next = if i == 2 { pts[3] } else { p };
        frame(
            &ctx,
            &mut app,
            vec![
                Event::PointerMoved(p),
                button(p, true),
                button(p, false),
                Event::PointerMoved(next),
            ],
        );
    }
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let g = &app.page().unwrap().graphics[n];
    assert!(
        g.controls[1].y > g.end.y && g.controls[1].x < g.end.x,
        "{g:?}"
    );
}

#[test]
fn filled_arc_hit_and_window_include_sector_center() {
    let (_dir, app, ctx) = setup();
    let mut s = app.page().unwrap().clone();
    let mut g = figure(Arc);
    let center = Point::new(25000000, 5000000);
    g.set_points(&[
        Point::new(30000000, 5000000),
        Point::new(29000000, 8000000),
        Point::new(25000000, 10000000),
    ]);
    g.style.fill = Some(GraphicFill {
        style: FillStyle::Hatch,
        color: [20, 40, 50],
        alpha: 255,
    });
    s.graphics = vec![g];
    let v = View {
        pcb_origin: None,
        rect: Rect::from_min_max(Pos2::ZERO, Pos2::new(1000., 800.)),
        camera: app.schematic_camera.unwrap(),
    };
    let p = ctx.debug_painter();
    let hit = |at| {
        matching(
            &s,
            SchematicFilter::default(),
            &p,
            &v,
            Rect::from_center_size(at, Vec2::splat(4.)),
            true,
        )
    };
    assert_eq!(hit(v.screen(center) + Vec2::splat(20.)), [Key::Figure(0)]);
    assert!(hit(v.screen(center) - Vec2::splat(20.)).is_empty());
}
#[test]
fn directive_pause_rotate_repeat_and_blanket_finish() {
    let (_dir, mut app, ctx) = setup();
    let a = Pos2::new(350., 300.);
    let b = Pos2::new(565., 495.);
    app.start_directive(Tool::ParameterSet);
    frame(&ctx, &mut app, vec![Event::PointerMoved(a), key(K::Tab)]);
    assert!(app.placement_paused);
    app.resume_interaction();
    frame(&ctx, &mut app, vec![key(K::Space)]);
    assert!(app.page().unwrap().directives.is_empty());
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    assert_eq!(app.page().unwrap().directives.len(), 1, "{}", app.status);
    let eda_model::directives::Kind::Set(p) = &app.page().unwrap().directives[0].kind else {
        panic!()
    };
    assert_eq!(p.rotation, 270);
    frame(&ctx, &mut app, vec![Event::PointerMoved(b), key(K::Enter)]);
    assert_eq!(app.page().unwrap().directives.len(), 2, "{}", app.status);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert!(app.tool == Tool::Select);
    app.start_directive(Tool::Blanket);
    frame(&ctx, &mut app, vec![Event::PointerMoved(a), key(K::Enter)]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(b), key(K::Enter)]);
    assert_eq!(app.page().unwrap().directives.len(), 2);
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    assert_eq!(app.page().unwrap().directives.len(), 3, "{}", app.status);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    app.change_history(false);
    assert_eq!(app.page().unwrap().directives.len(), 2);
}

#[test]
fn directive_polygon_escape_closes_then_exits_cleanly() {
    let (_dir, mut app, ctx) = setup();
    app.start_directive(Tool::Blanket);
    let click = |app: &mut DesktopApp, x, y| {
        let at = Pos2::new(x, y);
        frame(
            &ctx,
            app,
            vec![Event::PointerMoved(at), button(at, true), button(at, false)],
        );
    };
    click(&mut app, 415., 360.);
    click(&mut app, 600., 400.);
    click(&mut app, 510., 460.);
    frame(&ctx, &mut app, vec![key(K::Backspace)]);
    click(&mut app, 580., 485.);
    click(&mut app, 465., 485.);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert!(app.tool == Tool::Blanket);
    assert_eq!(app.page().unwrap().directives.len(), 1, "{}", app.status);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert!(app.tool == Tool::Select);
    app.change_history(false);
    frame(&ctx, &mut app, vec![]);
    assert!(!app.status.contains("restart directive"));
}

#[test]
fn directive_placement_uses_release_before_coalesced_hover() {
    let (_dir, mut app, ctx) = setup();
    app.start_directive(Tool::Blanket);
    let a = Pos2::new(350., 300.);
    let b = Pos2::new(565., 495.);
    frame(
        &ctx,
        &mut app,
        vec![
            Event::PointerMoved(a),
            button(a, true),
            button(a, false),
            Event::PointerMoved(b),
        ],
    );
    frame(&ctx, &mut app, vec![button(b, true), button(b, false)]);
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    assert_eq!(app.page().unwrap().directives.len(), 1, "{}", app.status);
}

#[test]
fn frame_placement_rotation_multiline_recovery_and_single_undo() {
    let (_dir, mut app, ctx) = setup();
    let i = app.page().unwrap().notes.len();
    let a = Pos2::new(410., 360.);
    let b = Pos2::new(660., 460.);
    app.place_frame();
    frame(&ctx, &mut app, vec![Event::PointerMoved(a), key(K::Space)]);
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    assert_eq!(app.page().unwrap().notes.len(), i);
    frame(&ctx, &mut app, vec![Event::PointerMoved(b), key(K::Enter)]);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let s = app.page().unwrap().clone();
    let t = &s.notes[i];
    assert_eq!(t.rotation, 0);
    let f = t.frame().unwrap();
    assert_eq!(f.turn, 270);
    let size = f.size();
    assert!(size.x > size.y);
    for cancel in [true, false] {
        app.select_drawings(&s, vec![Key::Text(i)]);
        frame(&ctx, &mut app, vec![key(K::F2)]);
        frame(&ctx, &mut app, vec![Event::Text("First".into())]);
        frame(&ctx, &mut app, vec![key(K::Enter)]);
        frame(&ctx, &mut app, vec![Event::Text("12".into())]);
        assert!(
            matches!(app.drawing.draft.as_ref(),Some(Item::Text(t)) if t.value=="First\n12"),
            "{:?}",
            app.drawing.draft
        );
        if cancel {
            frame(&ctx, &mut app, vec![key(K::Escape)]);
            assert_eq!(app.page().unwrap(), &s);
        } else {
            let away = Pos2::new(800., 550.);
            frame(
                &ctx,
                &mut app,
                vec![Event::PointerMoved(away), button(away, true)],
            );
            frame(&ctx, &mut app, vec![button(away, false)]);
            assert_eq!(app.page().unwrap().notes[i].value, "First\n12");
            app.change_history(false);
            assert_eq!(app.page().unwrap().notes, s.notes);
        }
    }
    let mut item = Item::Text(t.clone());
    item.transform(t.position, t.position, 90, [true, false])
        .unwrap();
    let Item::Text(moved) = item else {
        unreachable!()
    };
    assert_eq!(moved.rotation, 0);
    assert_eq!(moved.frame().unwrap().size(), Point::new(size.y, size.x));
    assert!(moved.frame().unwrap().reflected);
}

#[test]
fn narrow_table_properties_keep_actions_below_justification() -> anyhow::Result<()> {
    let (dir, mut app, ctx) = setup();
    let file = dir.path().join("cell.kicad_sch");
    let source = include_str!("../../../../../../fixtures/kicad_rules/Channel.kicad_sch");
    let start = source.split_once("(instances").unwrap().0;
    let table = r#"(table(column_count 1)(column_widths 12)(row_heights 6)(cells(table_cell "Entry"(at 10 12 0)(size 12 6)(span 1 1))))"#;
    std::fs::write(&file, format!("{start}){table})"))?;
    let (s, _) = eda_engine::kicad_project::convert_project(&file)?;
    let mut page = app.page().unwrap().clone();
    page.notes = s.schematic.sheets[0].notes.clone();
    app.execute(update(&page));
    let page = app.page().unwrap().clone();
    let draw = |app: &mut DesktopApp, events, offset| {
        let mut size = 0.;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(264., 490.))),
                events,
                ..Default::default()
            },
            |ui| {
                let area = egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .vertical_scroll_offset(offset)
                    .show(ui, |ui| {
                        ui.set_max_width(264.);
                        ui.set_max_height(490.);
                        app.drawing_properties(ui);
                    });
                size = (area.content_size.y - area.inner_rect.height()).max(0.);
            },
        );
        out.textures_delta.clear();
        let labels = out
            .shapes
            .into_iter()
            .filter_map(|s| {
                let egui::Shape::Text(t) = s.shape else {
                    return None;
                };
                Some((
                    t.galley.text().to_string(),
                    Rect::from_min_size(t.pos, t.galley.size()),
                ))
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        (size, labels)
    };
    for action in ["Cancel", "Apply"] {
        app.select_drawings(&page, vec![Key::Text(0)]);
        draw(&mut app, vec![], 0.);
        let (_, labels) = draw(&mut app, vec![], 0.);
        let pos = labels["Entry"].right_center() + Vec2::X * 10.;
        draw(
            &mut app,
            vec![Event::PointerMoved(pos), button(pos, true)],
            0.,
        );
        draw(&mut app, vec![button(pos, false)], 0.);
        let (height, _) = draw(&mut app, vec![Event::Text("44".into())], 0.);
        assert!(height > 0.);
        draw(&mut app, vec![], height);
        let (_, labels) = draw(&mut app, vec![], height);
        for pair in ["Bottom", "Apply", "Cancel", "1 selected"].windows(2) {
            assert!(
                labels[pair[0]].bottom() <= labels[pair[1]].top(),
                "{labels:?}"
            );
        }
        let p = labels[action].center();
        draw(
            &mut app,
            vec![Event::PointerMoved(p), button(p, true)],
            height,
        );
        draw(&mut app, vec![button(p, false)], height);
        assert_eq!(
            app.page().unwrap().notes[0].table().unwrap().cells[0]
                .text
                .value,
            if action == "Apply" {
                "Entry44"
            } else {
                "Entry"
            }
        );
    }
    Ok(())
}

#[test]
fn image_frame_selection_transform_copy_and_cancel() -> anyhow::Result<()> {
    let (_dir, mut app, ctx) = setup();
    let mut sheet = app.page().unwrap().clone();
    let v = View {
        pcb_origin: None,
        rect: Rect::from_min_max(Pos2::ZERO, Pos2::new(1000., 800.)),
        camera: app.schematic_camera.unwrap(),
    };
    let mut g = figure(Image);
    g.start = v.native(Pos2::new(400., 300.), 0.);
    g.end = v.native(Pos2::new(600., 500.), 0.);
    g.style.border = false;
    let (pic, _) = eda_model::schematic::SheetImage::read(
        "sample.ppm".into(),
        b"P6\n2 1\n255\n\xff\0\0\0\xff\0",
    )?;
    g.image = Some(Box::new(pic));
    sheet.graphics = vec![g.clone()];
    let p = ctx.debug_painter();
    assert_eq!(
        matching(
            &sheet,
            SchematicFilter::default(),
            &p,
            &v,
            Rect::from_center_size(Pos2::new(500., 325.), Vec2::splat(2.)),
            true
        ),
        vec![Key::Figure(0)]
    );
    let old = g.end;
    assert!(resize(
        &mut g,
        Handle::Bounds(3),
        Point::default(),
        Point::new(100, 200),
        false
    ));
    assert_eq!(g.end, old);
    let mut item = Item::Figure(g.clone());
    item.transform(old, old, 90, [true, false]).unwrap();
    item.put(&mut sheet, None);
    let second = sheet.graphics[1].image.as_ref().unwrap();
    assert_eq!(second.turn, 90);
    assert!(second.reflected);
    assert_ne!(second.id, g.image.as_ref().unwrap().id);
    assert_eq!(second.data, g.image.as_ref().unwrap().data);
    let at = Pos2::new(400., 350.);
    app.start_drawing(item, false);
    frame(&ctx, &mut app, vec![Event::PointerMoved(at), key(K::Tab)]);
    assert!(app.drawing.paused);
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    frame(&ctx, &mut app, vec![key(K::Enter)]);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert!(app.drawing.busy());
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    assert!(!app.drawing.busy());
    Ok(())
}

#[test]
fn guarded_mask_body_cannot_move_but_selected_handle_pans_and_recenters() {
    let (_dir, mut app, ctx) = setup();
    let a = Pos2::new(410., 340.);
    let b = a + Vec2::new(156., 84.);
    let mid = a.lerp(b, 0.5);
    app.preferences.sheet_mouse.shift = true;
    app.preferences.sheet_mouse.guarded = ["Compile Mask".to_string()].into();
    app.bar_tool(Tool::CompileMask);
    frame(&ctx, &mut app, vec![Event::PointerMoved(a), key(K::Enter)]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(b), key(K::Enter)]);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    let mask = app.page().unwrap().masks[0];
    let revision = app.revision;
    frame(
        &ctx,
        &mut app,
        vec![
            Event::PointerMoved(mid),
            button(mid, true),
            button(mid, false),
        ],
    );
    assert!(app.selection.ids.is_empty());
    let dest = mid + Vec2::new(2., 120.);
    frame(&ctx, &mut app, vec![button(mid, true)]);
    frame(&ctx, &mut app, vec![Event::PointerMoved(dest)]);
    frame(&ctx, &mut app, vec![button(dest, false)]);
    assert_eq!(app.page().unwrap().masks, [mask]);
    assert_eq!(app.revision, revision);
    assert!(app.selection.ids.is_empty());
    let mut events = vec![
        Event::PointerMoved(mid),
        button(mid, true),
        button(mid, false),
    ];
    for event in &mut events {
        if let Event::PointerButton { modifiers, .. } = event {
            modifiers.shift = true;
        }
    }
    frame(&ctx, &mut app, events);
    assert_eq!(app.selection.single(), Some(mask.id));
    let camera = app.schematic_camera.unwrap();
    let edge = Pos2::new(998., b.y);
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(b), button(b, true)],
    );
    frame(&ctx, &mut app, vec![Event::PointerMoved(edge)]);
    assert!(app.compile_mask.resizing());
    for _ in 0..16 {
        frame(&ctx, &mut app, vec![]);
    }
    assert!(app.schematic_camera.unwrap().center.x > camera.center.x);
    frame(&ctx, &mut app, vec![key(K::Escape)]);
    frame(&ctx, &mut app, vec![button(edge, false)]);
    assert_eq!(app.page().unwrap().masks, [mask]);
    assert_eq!(app.selection.single(), Some(mask.id));
    app.schematic_camera = Some(camera);
    app.preferences.sheet_mouse.style = gestures::Style::Center;
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(b), button(b, true)],
    );
    frame(&ctx, &mut app, vec![Event::PointerMoved(edge)]);
    frame(&ctx, &mut app, vec![]);
    assert!(app.navigation.logical_cursor().is_some());
    let center = app.schematic_camera.unwrap().center;
    frame(&ctx, &mut app, vec![button(edge, false)]);
    let resized = app.page().unwrap().masks[0];
    assert_ne!(resized, mask);
    assert!((resized.end.x as f32 / NATIVE_PER_MM - center.x).abs() < app.grid);
    assert!((resized.end.y as f32 / NATIVE_PER_MM - center.y).abs() < app.grid);
    app.change_history(false);
    assert_eq!(app.page().unwrap().masks, [mask]);
}

#[test]
fn drawing_auto_pan_stops_while_paused() {
    let (_dir, mut app, ctx) = setup();
    let initial = app.schematic_camera.unwrap();
    app.place_string();
    frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(Pos2::new(998., 424.))],
    );
    for _ in 0..16 {
        frame(&ctx, &mut app, vec![]);
    }
    assert!(app.schematic_camera.unwrap().center.x > initial.center.x);
    frame(&ctx, &mut app, vec![key(K::Tab)]);
    assert!(app.drawing.paused);
    let paused = app.schematic_camera.unwrap();
    for _ in 0..16 {
        frame(&ctx, &mut app, vec![]);
    }
    assert_eq!(app.schematic_camera.unwrap().center, paused.center);
}

#[test]
fn guarded_mask_does_not_cover_eligible_component_and_vice_versa() {
    for (guard, pick_component) in [("Compile Mask", true), ("Component", false)] {
        let (_dir, mut app, ctx) = setup();
        let c = app
            .state
            .as_ref()
            .unwrap()
            .schematic
            .components
            .iter()
            .find(|c| c.designator == "R1")
            .unwrap();
        let id = c.id;
        app.schematic_camera.as_mut().unwrap().center_on(c.position);
        let mid = Pos2::new(500., 416.);
        let extent = Vec2::new(110., 120.);
        app.bar_tool(Tool::CompileMask);
        for p in [mid - extent, mid + extent] {
            frame(&ctx, &mut app, vec![Event::PointerMoved(p), key(K::Enter)]);
        }
        frame(&ctx, &mut app, vec![key(K::Escape)]);
        app.preferences.sheet_mouse.shift = true;
        app.preferences.sheet_mouse.guarded = [guard.to_owned()].into();
        let mask = app.page().unwrap().masks[0];
        frame(
            &ctx,
            &mut app,
            vec![
                Event::PointerMoved(mid),
                button(mid, true),
                button(mid, false),
            ],
        );
        assert_eq!(
            app.selection.single(),
            Some(if pick_component { id } else { mask.id }),
            "{guard}: {}",
            app.status
        );
    }
}

#[test]
fn copy_as_text_joins_visible_mixed_sources_without_changing_selection() {
    let (_dir, mut app, ctx) = setup();
    let mut page = app.page().unwrap().clone();
    let mut frame = default_text(true);
    frame.value = "Δ clock\nμs".into();
    frame.position = Point::new(-50_000_000, -50_000_000);
    let index = page.notes.len();
    page.notes.push(frame);
    app.execute(update(&page));
    let sch = &app.state.as_ref().unwrap().schematic;
    let label = sch.labels[0].clone();
    let part = sch.components[0].clone();
    app.selection.replace(Some(label.id));
    app.selection
        .captions
        .insert((part.id, captions::CaptionField::Designator));
    app.select_mixed_text(&page, vec![Key::Text(index)]);
    let before = app.revision;
    let result = ctx.run_ui(Default::default(), |ui| app.copy_as_text(ui.ctx()));
    let text = result
        .platform_output
        .commands
        .into_iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(t) => Some(t),
            _ => None,
        })
        .unwrap();
    assert!(text.starts_with("Δ clock\nμs\n"), "{text}");
    assert!(text.contains(&part.designator) && text.contains(&label.name));
    assert!(app.selection.contains(label.id) && app.drawing.selected());
    assert_eq!(app.revision, before);
}

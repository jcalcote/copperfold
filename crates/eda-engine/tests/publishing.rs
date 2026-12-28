use eda_engine::{Command, Engine, export, fixture, publishing::*};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Point, ProjectState, pcb::MountingHole};
fn routed() -> ProjectState {
    load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
#[test]
fn physical_pages_and_no_overwrite() {
    let s = routed();
    let pages = schematics(&s, &Print::default()).unwrap();
    assert_eq!(pages.len(), 1);
    assert!(pages[0].svg.contains("TP4"));
    let (w, h, data) = preview(&pages[0], 800).unwrap();
    assert_eq!(w, 800);
    assert!(h > 200);
    assert!(
        data.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] < 128 && px[3] > 200)
            .count()
            > 100
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.pdf");
    save_pdf(&pages, &file).unwrap();
    assert!(save_pdf(&pages, &file).is_err());
    let raw = std::fs::read(file).unwrap();
    assert!(raw.starts_with(b"%PDF"));
    assert!(String::from_utf8_lossy(&raw).contains("/Outlines"));
    let mut print = Print {
        scale: Some(1.),
        paper: Some([25., 25.]),
        ..Default::default()
    };
    assert!(schematics(&s, &print).is_err());
    assert!(eda_engine::publishing::pages(&s, "pcb", &print).is_err());
    print.paper = Some([297., 210.]);
    let a = eda_engine::publishing::pages(&s, "pcb", &print).unwrap();
    print.mirror = true;
    let b = eda_engine::publishing::pages(&s, "pcb", &print).unwrap();
    assert_ne!(a[0].svg, b[0].svg);
}
#[test]
fn linked_drawing_job_undo_and_reopen() {
    let s = routed();
    let b = Book {
        documents: vec![Drawing::standard(&s)],
        drawing_pdf: true,
        schematic_pdf: true,
        board_pdf: true,
        ..Default::default()
    };
    let mut e = Engine::new(s.clone());
    let tx = e
        .execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(b),
            },
        )
        .unwrap();
    assert_eq!(
        tx.changed_document_ids,
        [b.documents[0].id, s.manifest.id, s.output_job.id]
    );
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("power.edaproj");
    save_all(&f, e.snapshot()).unwrap();
    let restored = load_project(&f).unwrap();
    let read = Book::read(&restored).unwrap();
    assert_eq!(read, b);
    assert!(!read.documents[0].stale(&restored));
    let output = dir.path().join("cam");
    let manifest = export::generate(&restored, e.revision(), &output).unwrap();
    for file in ["Schematics.pdf", "PCB.pdf", "Drawings.pdf"] {
        assert!(manifest.files.iter().any(|f| f.path == file));
    }
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(Book::read(e.snapshot()).unwrap(), Book::default());
}
#[test]
fn drilled_targets_follow_moves_and_break_on_removal() {
    let mut s = routed();
    let id = Id::new_v4();
    let start = s.pcb.board.outline[0];
    s.pcb.board.mounting_holes.push(MountingHole {
        id,
        position: Point::new(start.x + 1000000, start.y + 1000000),
        diameter: 1000000,
        mask_open: [false, false],
    });
    let mut d = Drawing::standard(&s);
    let mut dim = Object::new(Kind::Diameter, [75., 90.]);
    dim.view = Some(d.sheets[0].items[0].id);
    dim.anchors.push(id.to_string());
    d.sheets[0].items.push(dim);
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    let drill = d.sheets[0]
        .items
        .iter()
        .find(|o| o.kind == Kind::Drill)
        .unwrap()
        .id;
    d.sheets[0].items.last_mut().unwrap().view = Some(drill);
    let first = d.render(&s, 0).unwrap();
    assert!(first.svg.contains("Ø2.540"), "{:?}", first.warnings);
    s.pcb.board.mounting_holes.last_mut().unwrap().diameter = 1500000;
    assert!(d.stale(&s));
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.refresh(&s);
    let second = d.render(&s, 0).unwrap();
    assert!(second.svg.contains("Ø3.810"));
    assert!(second.warnings.is_empty());
    s.pcb.board.mounting_holes.pop();
    d.refresh(&s);
    let broken = d.render(&s, 0).unwrap();
    assert!(broken.svg.contains("Broken reference"));
    assert!(pdf(&[broken]).is_err());
}
#[test]
fn stale_job_does_not_publish_partial_package() {
    let s = routed();
    let mut d = Drawing::standard(&s);
    d.source.clear();
    let mut e = Engine::new(s);
    let b = Book {
        documents: vec![d],
        drawing_pdf: true,
        ..Default::default()
    };
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(b),
        },
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("cam");
    assert!(export::generate(e.snapshot(), e.revision(), &output).is_err());
    assert!(!output.exists());
    assert!(
        Book::read(&fixture::empty_project("Empty"))
            .unwrap()
            .documents
            .is_empty()
    );
}
#[test]
fn template_rebinds_geometry_and_requires_new_part_targets() {
    let s = routed();
    let mut d = Drawing::standard(&s);
    d.author = "private author".into();
    d.fields.insert("Company".into(), "private value".into());
    let id = s.pcb.components[0].id.to_string();
    let mut annotation = Object::new(Kind::Balloon, [60., 60.]);
    annotation.view = Some(d.sheets[0].items[0].id);
    annotation.anchors = vec![id.clone()];
    d.sheets[0].items.push(annotation);
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    let mut assembly = Object::new(Kind::Assembly, [150., 22.]);
    assembly.bottom = !s.pcb.components[0].bottom;
    let items = &mut d.sheets[0].items;
    items.last_mut().unwrap().view = Some(assembly.id);
    items.insert(0, assembly);
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.sheets[0].items[0].bottom = s.pcb.components[0].bottom;
    let mut missing = s.clone();
    missing.pcb.components.remove(0);
    let mut check = d.clone();
    check.refresh(&missing);
    assert!(pdf(&[check.render(&missing, 0).unwrap()]).is_err());
    let bytes = d.template().unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(!text.contains("private") && !text.contains(&id) && !text.contains(&d.source));
    let mut restored = Drawing::from_template(&s, &bytes).unwrap();
    assert!(pdf(&[restored.render(&s, 0).unwrap()]).is_err());
    restored.sheets[0].items.last_mut().unwrap().anchors[0] = id;
    let p = restored.render(&s, 0).unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(pdf(&[p]).is_ok());
}
#[test]
fn view_gallery_and_associative_measurements() {
    let s = routed();
    let mut d = Drawing::new(&s, "Views");
    d.author = "Designer".into();
    for k in Kind::ALL
        .into_iter()
        .filter(|k| k.targets() == 0 && !k.graphical())
    {
        let mut o = Object::new(k, [15., 25.]);
        o.size = [256., 150.];
        d.sheets[0].items = vec![o];
        let p = d.render(&s, 0).unwrap();
        assert!(p.warnings.is_empty(), "{k:?} {:?}", p.warnings);
        assert!(pdf(&[p]).is_ok(), "{k:?}");
    }
    let mut view = Object::new(Kind::Profile, [15., 25.]);
    view.bottom = true;
    let f = features(&s);
    assert!(f[0].on_view(&view).unwrap()[0] > f[1].on_view(&view).unwrap()[0]);
    d.sheets[0].items = vec![view.clone()];
    for k in [
        Kind::Angular,
        Kind::Aligned,
        Kind::Ordinate,
        Kind::Center,
        Kind::Leader,
    ] {
        let mut o = Object::new(k, [84., 100.]);
        o.view = Some(view.id);
        o.anchors = ["TL", "TR", "BL"]
            .into_iter()
            .take(k.targets())
            .map(String::from)
            .collect();
        d.sheets[0].items.push(o);
    }
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("90.00°"));
    assert!(p.warnings.is_empty());
}

#[path = "support/controller.rs"]
mod controller;
#[test]
fn lazy_preview_matches_export_even_in_custom_order() {
    let s = controller::build();
    let mut profile = Print::default();
    for _ in 0..2 {
        let pages = schematics(&s, &profile).unwrap();
        for (i, p) in pages.iter().enumerate() {
            assert_eq!(schematic_page(&s, &profile, i).unwrap().svg, p.svg);
        }
        assert!(schematic_page(&s, &profile, pages.len()).is_err());
        profile.sheets = s
            .schematic
            .sheets
            .iter()
            .rev()
            .take(3)
            .map(|sh| sh.id)
            .collect();
    }
}

#[test]
fn slot_schedule_tracks_nc() {
    let mut s = routed();
    let mut d = Drawing::new(&s, "Slots");
    d.sheets[0].items = vec![Object::new(Kind::DrillTable, [12., 20.])];
    let before = d.render(&s, 0).unwrap();
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|fp| {
            fp.pads.iter().any(|p| p.drill > 0)
                && s.pcb.components.iter().any(|c| c.footprint_id == fp.id)
        })
        .unwrap();
    let p = fp.pads.iter().find(|p| p.drill > 0).unwrap();
    fp.details.slots.push(eda_model::schematic::PlatedSlot {
        pad: p.id,
        width: p.drill + 100000,
        height: p.drill,
    });
    d.refresh(&s);
    let after = d.render(&s, 0).unwrap();

    assert!(after.warnings.is_empty() && after.svg != before.svg);
    assert!(after.svg.contains("Slot "));
    let assembly = eda_engine::assembly_drawing::drawing(&s, false);
    assert_eq!(assembly.matches(r#"class="slot""#).count(), 4);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("outputs");
    export::generate(&s, Engine::new(s.clone()).revision(), &path).unwrap();
    assert_eq!(
        std::fs::read_to_string(path.join("plated.drl"))
            .unwrap()
            .matches("G85")
            .count(),
        2
    );
    let row = after.svg.split_once("Slot ").unwrap().1;
    assert!(
        row.split_once("</text>")
            .unwrap()
            .1
            .split_once("</text>")
            .unwrap()
            .0
            .ends_with(">2")
    );
}
#[test]
fn notes_and_schedules_cannot_silently_drop_content() {
    let s = routed();
    let mut d = Drawing::new(&s, "Complete");
    let mut note = Object::new(Kind::Note, [10., 190.]);
    note.text = (1..=10).map(|i| format!("INSTRUCTION{i:02}\n")).collect();
    d.sheets[0].items.push(note);
    let check = |d: &Drawing| pdf(&[d.render(&s, 0).unwrap()]).is_ok();
    assert!(!check(&d));
    d.sheets[0].items[0].at = [10., 25.];
    d.sheets[0].items[0].size[1] = 45.;
    assert!(check(&d));
    d.sheets[0].items[0].text = "W".repeat(150);
    assert!(!check(&d));
    let mut table = Object::new(Kind::Bom, [10., 25.]);
    table.rows = 1;
    d.sheets[0].items = vec![table.clone()];
    assert!(!check(&d));
    d.sheets[0].items[0].subset = true;
    assert!(check(&d) && d.render(&s, 0).unwrap().svg.contains("(subset)"));
    table.table_id = 7;
    d.sheets[0].items = vec![table];
    let mut rest = Object::new(Kind::Bom, [10., 25.]);
    rest.start = 1;
    rest.table_id = 7;
    let mut sh = DrawingSheet::blank("continued");
    sh.items.push(rest);
    d.sheets.push(sh);
    assert!(check(&d));
    d.sheets[1].items[0].start = 0;
    assert!(!check(&d));
    d.sheets.pop();
    assert!(!check(&d));
    let count = eda_engine::assembly::bom_for(&s, None, true).len();
    d.sheets[0].items[0].rows = count;
    assert!(check(&d));
    let mut more = s.clone();
    let mut added = more.schematic.components[0].clone();
    added.id = Id::new_v4();
    added.designator = "NEW1".into();
    added.value = "extra value".into();
    more.schematic.components.push(added);
    d.refresh(&more);
    let page = d.render(&more, 0).unwrap();
    assert!(
        page.warnings
            .iter()
            .any(|w| w.contains("missing or overlapping"))
    );
}

#[test]
fn callouts_require_matching_source_identity_and_one_bom_item() {
    let mut s = routed();
    let mut d = Drawing::new(&s, "Sources");
    let view = Object::new(Kind::Assembly, [10., 22.]);
    let mut callout = Object::new(Kind::Balloon, [160., 32.]);
    callout.view = Some(view.id);
    let mut ids = vec![];
    for name in ["J1", "J2"] {
        let c = s
            .pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap();
        ids.push(c.source_component_id);
        callout.anchors.push(c.id.to_string());
    }
    d.sheets[0].items = vec![view, callout];
    let ok = |d: &Drawing, s: &ProjectState| pdf(&[d.render(s, 0).unwrap()]).is_ok();
    assert!(!ok(&d, &s));
    let first = s
        .schematic
        .components
        .iter()
        .find(|c| c.id == ids[0])
        .unwrap()
        .clone();
    let second = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == ids[1])
        .unwrap();
    second.symbol_id = first.symbol_id;
    second.value = first.value;
    second.footprint_id = first.footprint_id;
    second.part_options = first.part_options;
    d.refresh(&s);
    assert!(ok(&d, &s));
    d.sheets[0].items[1].anchors.pop();
    s.pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "J1")
        .unwrap()
        .source_component_id = ids[1];
    d.refresh(&s);
    assert!(!ok(&d, &s));
}
#[test]
fn template_and_text_safety() {
    let s = routed();
    let mut d = Drawing::new(&s, "Previous title");
    let mut history = Object::new(Kind::Revisions, [10., 20.]);
    history.text = "B | old | previous change".into();
    let mut note = Object::new(Kind::Note, [10., 102.]);
    note.text = "{Finish}".into();
    d.fields.insert("Finish".into(), "ENIG".into());
    d.sheets[0].items = vec![history, note];
    let bytes = d.template().unwrap();
    let t = std::str::from_utf8(&bytes).unwrap();
    assert!(!t.contains("previous change") && !t.contains("Previous title"));
    let mut copy = Drawing::from_template(&s, &bytes).unwrap();
    let ok = |d: &Drawing| pdf(&[d.render(&s, 0).unwrap()]).is_ok();
    assert!(!ok(&copy));
    copy.fields.insert("Finish".into(), "HASL".into());
    assert!(ok(&copy));
    let mut table = Object::new(Kind::Custom, [222., 20.]);
    table.size[0] = 75.;
    table.text = format!("Test\n{}", "W".repeat(52));
    d.sheets[0].items = vec![table];
    assert!(!ok(&d));
    let view = Object::new(Kind::Profile, [10., 20.]);
    let mut leader = Object::new(Kind::Leader, [296., 25.]);
    leader.view = Some(view.id);
    leader.anchors.push("TL".into());
    d.sheets[0].items = vec![view, leader];
    assert!(!ok(&d));
}

#[test]
fn selection_follows_shaped_label_not_witness_lines() {
    let s = routed();
    let mut d = Drawing::new(&s, "Text bounds");
    let view = Object::new(Kind::Assembly, [35., 30.]);
    let id = view.id;
    d.sheets[0].items.push(view);
    for (kind, at, other) in [
        (Kind::Vertical, [21., 83.], "BL"),
        (Kind::Horizontal, [105., 18.], "TR"),
        (Kind::Balloon, [195., 80.], ""),
        (Kind::Center, [0., 0.], ""),
    ] {
        let mut o = Object::new(kind, at);
        o.view = Some(id);
        o.anchors = match kind {
            Kind::Balloon => vec![
                s.pcb
                    .components
                    .iter()
                    .find(|c| !c.bottom)
                    .unwrap()
                    .id
                    .to_string(),
            ],
            Kind::Center => vec!["TL".into()],
            _ => vec!["TL".into(), other.into()],
        };
        d.sheets[0].items.push(o);
    }
    let page = d.render(&s, 0).unwrap();
    assert!(page.warnings.is_empty(), "{:?}", page.warnings);
    let size = |i: usize| {
        let a = &page.annotations[&d.sheets[0].items[i].id];
        let [[x, y], [r, b]] = a.bounds;
        assert!(!a.lines.is_empty());
        [r - x, b - y]
    };
    let [w, h] = size(1);
    assert!(w < 4. && h > 7. && h < 16., "vertical {w} x {h}");
    let [w, h] = size(2);
    assert!(h < 4. && w > 7. && w < 16., "horizontal {w} x {h}");
    assert_eq!(size(3), [6., 6.]);
    assert_eq!(size(4), [4., 4.]);
}

#[test]
fn selection_uses_board_extent_inside_layout_frame() {
    let s = routed();
    let mut d = Drawing::new(&s, "Frame");
    for scale in [None, Some(2.), Some(1.)] {
        let mut o = Object::new(Kind::Assembly, [25., 25.]);
        o.scale = scale;
        let id = o.id;
        d.sheets[0].items = vec![o];
        let page = d.render(&s, 0).unwrap();
        let [[x, y], [right, bottom]] = page.board_extents[&id];
        let ratio = scale.unwrap_or(140. / 54.);
        assert!((right - x - 50. * ratio).abs() < 0.001);
        assert!((bottom - y - 30. * ratio).abs() < 0.001);
        assert!((right + x - 140.).abs() < 0.001 && (bottom + y - 100.).abs() < 0.001);
    }
}

#[test]
fn moving_a_view_translates_only_its_attached_dimensions() {
    let s = routed();
    let mut d = Drawing::new(&s, "Move view");
    let view = Object::new(Kind::Assembly, [35., 35.]);
    let other = Object::new(Kind::Profile, [160., 35.]);
    let owner = view.id;
    let items = &mut d.sheets[0].items;
    items.push(view);
    for kind in [
        Kind::Horizontal,
        Kind::Vertical,
        Kind::Aligned,
        Kind::Leader,
    ] {
        let mut o = Object::new(kind, [100.25, 90.125]);
        o.view = Some(owner);
        o.anchors = vec!["TL".into(), "BR".into()];
        o.anchors.truncate(kind.targets());
        o.text = "Attached".into();
        items.push(o);
    }
    let mut separate = Object::new(Kind::Horizontal, [190., 95.]);
    separate.anchors = items[1].anchors.clone();
    separate.view = Some(other.id);
    items.extend([other, separate, Object::new(Kind::Note, [15., 10.])]);
    let original = d.sheets[0].clone();
    let before = d.render(&s, 0).unwrap();
    d.sheets[0].move_item(0, [52., 24.]);
    let after = d.render(&s, 0).unwrap();
    assert_eq!(d.sheets[0].items[5..], original.items[5..]);
    for item in &d.sheets[0].items[1..5] {
        assert_eq!(item.at, [117.25, 79.125]);
        let a = &before.annotations[&item.id];
        let b = &after.annotations[&item.id];
        assert_eq!(a.lines.len(), b.lines.len());
        for (p, q) in a
            .lines
            .iter()
            .flatten()
            .chain(&a.bounds)
            .zip(b.lines.iter().flatten().chain(&b.bounds))
        {
            assert!(
                (q[0] - p[0] - 17.).abs() < 0.001 && (q[1] - p[1] + 11.).abs() < 0.001,
                "{p:?} -> {q:?}"
            );
        }
    }
    d.sheets[0].move_item(0, [35., 35.]);
    assert_eq!(d.sheets[0], original);
}

#[test]
fn rubber_band_keeps_references_and_matches_printed_geometry() {
    let s = routed();
    let mut d = Drawing::new(&s, "Drag");
    let view = Object::new(Kind::Profile, [35., 35.]);
    let view_id = view.id;
    d.sheets[0].items.push(view);
    for kind in [Kind::Horizontal, Kind::Vertical, Kind::Aligned] {
        let mut o = Object::new(kind, [100., 90.]);
        o.view = Some(view_id);
        o.anchors = vec!["TL".into(), "BR".into()];
        o.text = "dim-test".into();
        let id = o.id;
        d.sheets[0].items.push(o);
        let (base, labels) = d.editor_layers(&s, 0).unwrap();
        assert!(!base.svg.contains("dim-test"));
        assert!(labels[&id].pixels().iter().any(|p| p.alpha() > 0));
        let a = &base.annotations[&id];
        let drag = a.linear.unwrap();
        assert_eq!(drag.strokes([100., 90.]).as_slice(), a.lines);
        for at in [[19., 20.], [215., 166.], [100., 90.]] {
            let live = drag.strokes(at);
            assert_eq!(live[0][0], a.lines[0][0]);
            assert_eq!(live[1][0], a.lines[1][0]);
            assert_eq!(live[2], [live[0][1], live[1][1]]);
            if kind == Kind::Vertical {
                assert_eq!(live[2][0][0], at[0]);
            }
            if kind == Kind::Horizontal {
                assert_eq!(live[2][0][1], at[1]);
            }
            d.sheets[0].items.last_mut().unwrap().at = at;
            let output = d.render(&s, 0).unwrap();
            assert!(output.svg.contains("dim-test"));
            assert_eq!(live.as_slice(), output.annotations[&id].lines);
        }
        d.sheets[0].items.pop();
    }
}

#[test]
fn dimension_grid_aligns_lines_independently_of_feature_coordinates() {
    let grid = DrawingGrid {
        mm: 2.5,
        ..Default::default()
    };
    for (kind, axis) in [(Kind::Horizontal, 1), (Kind::Vertical, 0)] {
        for (x, at) in [(11.23, [25.2, 24.7]), (44.51, [24.3, 26.1])] {
            let anchors = [[x, 2.54], [x + 5.08, 7.62]];
            let linear = Linear::new(kind, anchors[0], anchors[1]);
            let [first, second, line, ..] = linear.strokes(grid.position(at));
            assert_eq!([first[0], second[0]], anchors);
            assert_eq!(line.map(|p| p[axis]), [25., 25.]);
            assert_eq!(
                DrawingGrid {
                    visible: false,
                    ..grid
                }
                .position(at),
                at
            );
            assert_eq!(
                DrawingGrid {
                    snap: false,
                    ..grid
                }
                .position(at),
                at
            );
        }
    }
    let mut drawing = Drawing::new(&routed(), "Grid");
    drawing.grid = grid;
    let mut json = serde_json::to_value(&drawing).unwrap();
    assert_eq!(
        serde_json::from_value::<Drawing>(json.clone())
            .unwrap()
            .grid,
        grid
    );
    json.as_object_mut().unwrap().remove("grid");
    assert_eq!(
        serde_json::from_value::<Drawing>(json).unwrap().grid,
        DrawingGrid::default()
    );
}

#[test]
fn view_titles_follow_visible_board_and_manual_offsets_in_editor_and_pdf() {
    let s = routed();
    let mut d = Drawing::new(&s, "Titles");
    let view = Object::new(Kind::Assembly, [30., 40.]);
    let id = view.id;
    d.sheets[0].items.push(view);
    let page = d.render(&s, 0).unwrap();
    let [x, y] = page.board_extents[&id][0];
    assert_eq!(page.titles[&id].origin, [30. + x, 40. + y - 1.8]);
    assert!(page.svg.contains("Top Assembly · 2.593 : 1"));
    let o = &mut d.sheets[0].items[0];
    o.title.template = Some("=ViewSide & =ViewType (=ViewScale) {Project}".into());
    o.scale = Some(1.);
    o.bottom = true;
    o.title.font = Some(TitleFont {
        mono: true,
        bold: true,
        mm: 4.,
        ..Default::default()
    });
    for (location, _) in TitleLocation::OPTIONS {
        d.sheets[0].items[0].title.location = location;
        let page = d.render(&s, 0).unwrap();
        assert!(
            page.svg
                .contains("Bottom &amp; Assembly (1.000 : 1) Power IO")
        );
        let (editor, labels) = d.editor_layers(&s, 0).unwrap();
        assert!(!editor.svg.contains("Bottom &amp;"));
        assert_eq!(editor.titles[&id].bounds, page.titles[&id].bounds);
        assert!(labels[&id].width() > 1);
        assert!(pdf(&[page]).unwrap().starts_with(b"%PDF"));
    }
    let o = &mut d.sheets[0].items[0];
    o.title.offset = [10., -10.];
    o.at = [80., 50.];
    let copy: Drawing = serde_json::from_value(serde_json::json!(d)).unwrap();
    assert_eq!(copy.render(&s, 0).unwrap().titles[&id].origin, [90., 40.]);
    d.sheets[0].items[0].title.hidden = true;
    let (page, labels) = d.editor_layers(&s, 0).unwrap();
    assert!(!labels.contains_key(&id) && !page.titles.contains_key(&id));
}

#[test]
fn component_caption_override_is_view_local_and_survives_reopen() {
    let mut s = routed();
    let original = s.pcb.clone();
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap()
        .id;
    let mut d = Drawing::new(&s, "Assembly");
    let mut a = Object::new(Kind::Assembly, [10., 20.]);
    a.size = [120., 100.];
    let mut b = a.clone();
    b.id = Id::new_v4();
    b.at = [144., 20.];
    a.captions.overrides.insert(
        c,
        CaptionStyle {
            position: CaptionPosition::Manual,
            rotation: 90.into(),
            offset: [8., -12.],
            ..Default::default()
        },
    );
    d.sheets[0].items = vec![a, b];
    let (p, images) = d.editor_layers(&s, 0).unwrap();
    let same: Vec<_> = p.captions.iter().filter(|v| v.component == c).collect();
    assert_eq!(same.len(), 2);
    let moved = same[0];
    assert_eq!(moved.at, [moved.center[0] + 8., moved.center[1] - 12.]);
    assert_eq!(moved.rotation, 90.into());
    assert_eq!(same[1].rotation, 0.into());
    assert!(images[&moved.image].pixels().iter().any(|p| p.alpha() > 0));
    let mut e = Engine::new(s.clone());
    let book = Book {
        documents: vec![d.clone()],
        ..Default::default()
    };
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(book),
        },
    )
    .unwrap();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("demo.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(reopened.pcb, original);
    let restored = Book::read(&reopened).unwrap();
    let pages = restored.render(&reopened).unwrap();
    assert_eq!(
        pages[0]
            .captions
            .iter()
            .find(|v| v.component == c)
            .unwrap()
            .bounds,
        moved.bounds
    );
    assert!(pdf(&pages).unwrap().starts_with(b"%PDF"));
    s.pcb
        .components
        .iter_mut()
        .find(|v| v.id == c)
        .unwrap()
        .designator = "UX".into();
    let p = d.render(&s, 0).unwrap();
    assert!(
        p.captions
            .iter()
            .any(|v| v.name == "UX" && v.rotation == 90.into())
    );
    assert!(
        serde_json::from_slice::<Drawing>(&d.template().unwrap())
            .unwrap()
            .sheets[0]
            .items[0]
            .captions
            .overrides
            .is_empty()
    );
}

#[test]
fn component_caption_positions_and_silkscreen_source() {
    let mut s = routed();
    let c = &mut s.pcb.components[0];
    c.rotation = 0.into();
    let id = c.id;
    c.legend = Some(eda_model::pcb::DesignatorStyle {
        offset: Point::new(1000000, 2000000),
        rotation: 90.into(),
        ..Default::default()
    });
    let mut d = Drawing::new(&s, "Assembly");
    let mut view = Object::new(Kind::Assembly, [35., 40.]);
    view.scale = Some(2.);
    d.sheets[0].items.push(view);
    for (pos, _) in CaptionPosition::OPTIONS {
        d.sheets[0].items[0].captions.defaults.position = pos;
        let p = d.render(&s, 0).unwrap();
        let cap = p.captions.iter().find(|v| v.component == id).unwrap();
        if pos == CaptionPosition::Assembly {
            assert!(!cap.visible);
            continue;
        }
        assert!(cap.visible && cap.bounds[1][0] > cap.bounds[0][0]);
        if pos == CaptionPosition::Silkscreen {
            assert_eq!(cap.rotation, 90.into());
            assert!((cap.at[0] - cap.center[0] - 5.08).abs() < 1e-5);
            assert!((cap.at[1] - cap.center[1] + 10.16).abs() < 1e-5);
        }
    }
}

#[test]
fn independent_drawing_history_and_save_as() {
    let s = routed();
    let mut b = Book {
        documents: vec![Drawing::new(&s, "One"), Drawing::new(&s, "Two")],
        ..Default::default()
    };
    let [a, z] = [b.documents[0].id, b.documents[1].id];
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("board.edaproj");
    save_all(&f, &s).unwrap();
    let mut e = Engine::new(s);
    let apply = |e: &mut Engine, b: &Book| {
        e.execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(b),
            },
        )
        .unwrap()
    };
    apply(&mut e, &b);
    e.save_drawing_as(&f, a, "Assembly").unwrap();
    assert_eq!(Book::read(&load_project(&f).unwrap()).unwrap(), b);
    assert!(e.dirty_documents().is_empty());
    b.documents[0].author = "A".into();
    b.documents[1].author = "B".into();
    apply(&mut e, &b);
    assert_eq!(e.related_documents(&[a]), [a]);
    eda_format::project_io::save_one(&f, e.snapshot(), a).unwrap();
    e.mark_saved(&[a]);
    let saved = Book::read(&load_project(&f).unwrap()).unwrap();
    assert_eq!(saved.documents[0].author, "A");
    assert_eq!(saved.documents[1].author, "");
    let discard = e.prepare_discard(&[z]).unwrap();
    e.commit_discard(discard).unwrap();
    assert_eq!(Book::read(e.snapshot()).unwrap(), saved);
    let old = dir.path().join("Assembly.cfdwf");
    let original = std::fs::read(&old).unwrap();
    assert!(e.save_drawing_as(&f, z, "Assembly").is_err());
    e.save_drawing_as(&f, a, "Revised").unwrap();
    assert_eq!(std::fs::read(old).unwrap(), original);
    e.rename_document(&f, a, "Release").unwrap();
    assert!(dir.path().join("Release.cfdwf").exists());
    assert_eq!(Book::read(&load_project(&f).unwrap()).unwrap(), saved);
}

#[test]
fn view_edges_define_length_and_angle_and_reject_parallel_edges() {
    let s = routed();
    let mut d = Drawing::new(&s, "Edges");
    let v = Object::new(Kind::Profile, [35., 32.]);
    let fs = features(&s);
    let edges: Vec<_> = fs.iter().filter(|f| f.edge(&v).is_some()).collect();
    let parallel = angle_sector(
        edges[0].edge(&v).unwrap(),
        edges[2].edge(&v).unwrap(),
        [140., 120.],
    );
    assert!(parallel.is_none());
    let mut a = Object::new(Kind::Angular, [93., 100.]);
    a.anchors = edges[..2].iter().map(|e| e.key.clone()).collect();
    a.view = Some(v.id);
    let mut l = Object::new(Kind::Aligned, [90., 15.]);
    l.anchors = edges[0].ends(&fs).unwrap().into();
    l.view = Some(v.id);
    d.sheets[0].items = vec![v, a, l];
    let page = d.render(&s, 0).unwrap();
    assert!(page.svg.contains("90.00°"));
    assert!(page.svg.contains("50.000") || page.svg.contains("30.000"));
}

#[test]
fn graphics_survive_editing_and_vector_publication() {
    let s = routed();
    let mut d = Drawing::new(&s, "Artwork");
    for (i, k) in Kind::ALL.into_iter().filter(|k| k.graphical()).enumerate() {
        let x = 28. + 41. * i as f64;
        let pts = [[x, 50.], [x + 10., 56.], [x, 60.]];
        let mut o = Object::graphic_from(
            k,
            &pts[..if matches!(k, Kind::Arc | Kind::Region) {
                3
            } else {
                2
            }],
        )
        .unwrap();
        if k == Kind::Picture {
            assert!(o.graphic.embed(b"not a PNG").is_err());
            o.graphic
                .embed(include_bytes!(
                    "../../../apps/copperfold/assets/icons/copperfold-32.png"
                ))
                .unwrap();
        }
        let original = o.graphic_points();
        for _ in 0..4 {
            o.transform_graphic(false);
        }
        for _ in 0..2 {
            o.transform_graphic(true);
        }
        for (a, b) in original
            .iter()
            .flatten()
            .zip(o.graphic_points().iter().flatten())
        {
            assert!((a - b).abs() < 1e-6);
        }
        d.sheets[0].items.push(o);
    }
    let restored: Drawing = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
    let page = restored.render(&s, 0).unwrap();
    assert!(page.svg.contains("data:image/png;base64,"));
    assert!(preview(&page, 1400).is_ok());
    let bytes = pdf(&[page]).unwrap();
    assert!(bytes.windows(6).any(|w| w == b"/Image"));
}

#[test]
fn tolerance_and_units_are_derived_from_true_dimensions() {
    let mut s = routed();
    let mut d = Drawing::standard(&s);
    let dim = d.sheets[0]
        .items
        .iter_mut()
        .find(|o| o.kind == Kind::Horizontal)
        .unwrap();
    let id = dim.id;
    dim.dimension = DimensionStyle {
        dual: true,
        precision: Some(2),
        tolerance: Tolerance::Bilateral,
        plus: 0.254,
        minus: 0.127,
        gap: 1.,
        overrun: 2.,
        ..Default::default()
    };
    let page = d.render(&s, 0).unwrap();
    assert!(
        page.svg
            .contains("50.00 +0.254/−0.127 mm [1.97 +0.010/−0.005 in]")
    );
    let a = &page.annotations[&id];
    assert!((a.lines[0][1][1] - a.lines[2][0][1] - 2.).abs() < 1e-6);
    assert!(pdf(&[page]).is_ok());
    s.pcb.revision += 1;
    assert!(d.stale(&s));
    d.refresh(&s);
    assert!(d.render(&s, 0).unwrap().svg.contains("+0.254/−0.127"));
    let style = &mut d.sheets[0]
        .items
        .iter_mut()
        .find(|o| o.id == id)
        .unwrap()
        .dimension;
    style.secondary_precision = Some(4);
    style.secondary_tolerance_precision = Some(4);
    style.arrows = true;
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("1.9685 +0.0100/−0.0050 in"));
    assert_eq!(p.annotations[&id].lines.len(), 7);
    assert_eq!(
        Linear::new(Kind::Horizontal, [0., 0.], [2., 0.])
            .styled(&DimensionStyle {
                arrows: true,
                ..Default::default()
            })
            .segments([1., 10.])
            .len(),
        9
    );
}

#[test]
fn linked_expansions_follow_parent_with_independent_sheet_positions() {
    let s = routed();
    let mut d = Drawing::new(&s, "Linked");
    let v = Object::new(Kind::Assembly, [20., 22.]);
    let mut detail = Object::new(Kind::Detail, [180., 40.]);
    detail.size = [55.; 2];
    detail.projection.circle = true;
    detail.scale = Some(4.);
    detail.locate(&s, &v, [77., 69.]).unwrap();
    let mut section = Object::new(Kind::Section, [30., 151.]);
    section.size = [140., 25.];
    section.projection.vertical = true;
    section.locate(&s, &v, [83., 69.]).unwrap();
    d.sheets[0].items = vec![v, detail, section];
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("clipPath") && p.svg.contains("X = "));
    assert!(pdf(&[p]).is_ok());
    let sh = &mut d.sheets[0];
    sh.move_item(0, [27., 35.]);
    assert_eq!(sh.items[1].at, [180., 40.]);
    assert_eq!(sh.items[1].marker(&s, &sh.items[0]), Some([84., 82.]));
    sh.items[0].bottom = true;
    sh.sync_projections();
    assert!(sh.items[1].bottom && sh.items[2].bottom);
    assert_eq!(sh.items[1].marker(&s, &sh.items[0]), Some([110., 82.]));
    let parent = sh.items.remove(0);
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.sheets[0].items.insert(0, parent);
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_ok());
}

#[test]
fn source_marker_uses_board_datum_and_must_fit_paper() {
    let mut s = routed();
    let mut d = Drawing::new(&s, "Target");
    let mut v = Object::new(Kind::Assembly, [20., 22.]);
    v.scale = Some(1.);
    let mut detail = Object::new(Kind::Detail, [180., 40.]);
    detail.size = [35.; 2];
    detail.scale = Some(2.);
    detail.locate(&s, &v, [90., 72.]).unwrap();
    let right = s.pcb.board.outline.iter().map(|p| p.x).max().unwrap();
    for pt in &mut s.pcb.board.outline {
        if pt.x == right {
            pt.x += 4_000_000;
        }
    }
    let marker = detail.marker(&s, &v).unwrap();
    assert!((marker[0] - 84.92).abs() < 1e-6);
    d.refresh(&s);
    d.sheets[0].items = vec![v, detail];
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_ok());
    d.sheets[0].items[1].scale = Some(0.001);
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.sheets[0].items[1].scale = Some(2.);
    d.sheets[0].items[0].projection.circle = true;
    assert!(d.check().is_err());
}

#[test]
fn sheet_format_reflow_and_named_output_are_independent() {
    let s = routed();
    let mut d = Drawing::standard(&s);
    let mut f = d.sheets[0].format();
    f.size = [420., 297.];
    f.title_block = false;
    let before = d.sheets[0].items.clone();
    d.sheets[0].apply_format(&f).unwrap();
    assert_eq!(before, d.sheets[0].items);
    d.title = "Unique drawing title".into();
    assert!(!d.render(&s, 0).unwrap().svg.contains(&d.title));
    assert!(d.render(&s, 1).unwrap().svg.contains(&d.title));
    let count = d.sheets.len();
    d.sheets[2].items[0].size[1] = 18.;
    d.reflow(&s, 2, 0).unwrap();
    assert!(d.sheets.len() > count);
    assert!(d.sheets[2].items[0].rows > 0);
    d.sheets.last_mut().unwrap().items[0].size[1] = 9.;
    d.reflow(&s, 2, 0).unwrap();
    assert_eq!(d.sheets[count].items[0].rows, 1);
    d.sheets[2].items[0].size[1] = 150.;
    d.reflow(&s, 2, 0).unwrap();
    assert!(d.sheets.last().unwrap().items.is_empty());
    let other = Drawing::new(&s, "Other");
    let mut b = Book {
        drawing_pdf: true,
        drawing_output: DrawingOutput {
            selected: vec![d.id],
            separate: true,
            name: "Fab".into(),
            paper: Some([297., 210.]),
            margin: 5.,
            ..Default::default()
        },
        documents: vec![other, d],
        ..Default::default()
    };
    let mut e = Engine::new(s.clone());
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(b),
        },
    )
    .unwrap();
    assert_eq!(Book::read(e.snapshot()).unwrap(), b);
    let dir = tempfile::tempdir().unwrap();
    let m = export::generate(e.snapshot(), e.revision(), &dir.path().join("out")).unwrap();
    assert!(m.files.iter().any(|f| f.path == "Drawings-Fab-02.pdf"));
    assert!(
        !m.document_revisions
            .contains_key(&b.documents[0].id.to_string())
    );
    b.drawing_output.scale = Some(1.);
    assert!(b.drawing_output.page(&b.documents[1], &s, 0).is_err());
    b.drawing_output.name = "../bad".into();
    assert!(b.check().is_err());
}

#[test]
fn datum_and_control_must_resolve_and_have_local_hit_boxes() {
    let s = routed();
    let mut d = Drawing::new(&s, "Inspection");
    let v = Object::new(Kind::Assembly, [25., 25.]);
    let edge = features(&s)
        .into_iter()
        .find(|f| f.edge(&v).is_some())
        .unwrap();
    let mark = |kind, at| {
        let mut o = Object::new(kind, at);
        o.view = Some(v.id);
        o.anchors.push(edge.key.clone());
        o
    };
    let mut datum = mark(Kind::Datum, [180., 80.]);
    datum.text = "A".into();
    let mut finish = mark(Kind::SurfaceFinish, [182., 120.]);
    finish.text = "Ra 1.6".into();
    let mut frame = mark(Kind::FeatureControl, [190., 48.]);
    let id = frame.id;
    frame.control.tolerance = "0.05".into();
    frame.control.references = "A".into();
    frame.control.datums.push(datum.id);
    d.sheets[0].items = vec![v, datum, finish, frame];
    let p = d.render(&s, 0).unwrap();
    let [a, b] = p.annotations[&id].bounds;
    assert!(
        a[0] >= 189. && b[0] > 210. && b[1] - a[1] < 9.,
        "{a:?} {b:?}"
    );
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(pdf(&[p]).is_ok());
    d.sheets[0].items[1].id = Id::new_v4();
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.sheets[0].items[3].control.datums = vec![d.sheets[0].items[1].id];
    d.sheets[0].items[1].text = "B".into();
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.sheets[0].items[3].control.references = "B".into();
    d.sheets[0].move_item(0, [35., 25.]);
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_ok());
    d.sheets[0].items[3].control.tolerance.clear();
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
}
#[test]
fn dxf_outlines_preserve_coordinates_and_fail_atomically() {
    let mut sh = DrawingSheet::blank("Graphics");
    for k in [
        Kind::Line,
        Kind::Circle,
        Kind::Arc,
        Kind::Region,
        Kind::Rectangle,
    ] {
        sh.items.push(
            Object::graphic_from(
                k,
                &[[35., 40.], [45., 50.], [35., 50.]][..if matches!(k, Kind::Line | Kind::Rectangle)
                {
                    2
                } else {
                    3
                }],
            )
            .unwrap(),
        );
    }
    let src = sh.graphics_dxf().unwrap();
    let mut other = DrawingSheet::blank("Result");
    assert_eq!(other.import_dxf(&src, 1., [0.; 2]).unwrap(), 5);
    for (a, b) in sh.items.iter().zip(&other.items) {
        assert_eq!(a.kind, b.kind);
        assert_eq!(a.size, b.size);
        for (p, q) in a.graphic_points().iter().zip(b.graphic_points()) {
            assert!((p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6);
        }
    }
    for bad in [
        src.replace("ARC\n", "SPLINE\n"),
        src.replace("AcDbPolyline\n", "AcDbPolyline\n43\n2\n"),
        src.replace("40\n", "210\n"),
        src.replace("CIRCLE\n", "INSERT\n"),
    ] {
        assert!(other.import_dxf(&bad, 1., [0., 0.]).is_err());
        assert_eq!(other.items.len(), 5);
    }
}

#[test]
fn print_set_order_titles_and_clipping_are_local_to_the_selection() {
    let mut state = controller::build();
    let sheets = &mut state.schematic.sheets;
    assert_eq!(sheets.len(), 4);
    sheets.sort_by_key(|sh| sh.file.is_some());
    sheets[2].page.document_number = "DOC-73".into();
    sheets[3].width = 230_000_000;
    let oversized = sheets[3].name.clone();
    let mut p = Print {
        scale: Some(1.),
        paper: Some([420., 297.]),
        sheets: vec![sheets[2].id, sheets[1].id],
        ..Default::default()
    };
    let expected = [sheets[2].name.clone(), sheets[1].name.clone()];
    let all = Print {
        sheets: vec![],
        ..p.clone()
    };
    let selected = schematics(&state, &p).unwrap();
    assert_eq!(selected.len(), 2);
    assert_eq!(selected[0].title, expected[0]);
    assert_eq!(selected[1].title, expected[1]);
    assert!(selected[0].svg.contains("DOC-73"));
    for (index, page) in selected.iter().enumerate() {
        assert_eq!(page.size, [420., 297.]);
        assert!(page.svg.contains(&format!(">{} / 2<", index + 1)));
        assert_eq!(schematic_page(&state, &p, index).unwrap().svg, page.svg);
    }
    assert!(schematic_page(&state, &all, 3).is_err());
    assert!(
        schematic_page(&state, &all, 1)
            .unwrap()
            .svg
            .contains(">2 / 4<")
    );
    p.sheets.push(state.schematic.sheets[3].id);
    let error = schematics(&state, &p).err().unwrap().to_string();
    assert!(error.contains(&oversized) && error.contains("Fit"));
    p.scale = None;
    assert_eq!(schematics(&state, &p).unwrap().len(), 3);
}

#[test]
fn label_auto_side_avoids_same_sheet_wires_and_symbol_bodies() {
    let mut state = fixture::power_io();
    state.schematic.wires.clear();
    let mut l = state.schematic.labels[0].clone();
    l.style = Default::default();
    l.power = None;
    l.name = "IO_IN".into();
    l.position = Point::new(30_000_000, 30_000_000);
    state.schematic.components.truncate(1);
    let c = &mut state.schematic.components[0];
    c.sheet_id = l.sheet_id;
    c.position = Point::new(80_000_000, 60_000_000);
    let right = |s: &ProjectState| LabelLayout::default().place(s, &l, &l.name).right;
    state.schematic.wires.push(eda_model::Wire {
        id: Id::new_v4(),
        sheet_id: Id::new_v4(),
        vertices: vec![
            Point::new(31_000_000, 29_000_000),
            Point::new(31_000_000, 31_000_000),
        ],
        color: None,
        width_um: None,
    });
    assert!(!right(&state));
    state.schematic.wires[0].sheet_id = l.sheet_id;
    assert!(right(&state));
    state.schematic.wires.clear();
    let component = &mut state.schematic.components[0];
    let sym = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == component.symbol_id)
        .unwrap();
    let corners = eda_engine::alignment::symbol_body_corners(sym)
        .map(|p| eda_engine::connectivity::pin_position(component, p));
    let dx = l.position.x + 300_000 - corners.iter().map(|p| p.x).min().unwrap();
    let dy = l.position.y - 250_000 - corners.iter().map(|p| p.y).min().unwrap();
    component.position.x += dx;
    component.position.y += dy;
    assert!(right(&state));
    state.schematic.labels = vec![l];
    let original = state.schematic.clone();
    for scale in [None, Some(0.5)] {
        let page = schematic_page(
            &state,
            &Print {
                scale,
                ..Default::default()
            },
            0,
        )
        .unwrap();
        assert!(page.svg.contains("rotate(0)\" text-anchor=\"end\""));
    }
    assert_eq!(original, state.schematic);
}

#[test]
fn explicit_net_label_overlines_render_at_each_rotated_anchor() {
    let mut state = fixture::power_io();
    state.schematic.components.clear();
    state.schematic.wires.clear();
    let mut label = state.schematic.labels[0].clone();
    label.power = None;
    label.name = "DATA".into();
    label.position = Point::new(30_000_000, 30_000_000);
    state.schematic.labels.clear();
    for (rotation, right, below) in [
        (0, false, false),
        (90, true, false),
        (180, false, true),
        (270, true, true),
    ] {
        label.style = eda_model::schematic::LabelStyle {
            rotation,
            right: Some(right),
            below,
            height_um: Some(4000),
            overline: true,
            ..Default::default()
        };
        state.schematic.labels = vec![label.clone()];
        let render = |s: &ProjectState| {
            let page = schematic_page(s, &Print::default(), 0).unwrap();
            let (w, _, pixels) = preview(&page, 1200).unwrap();
            (w as usize, w as f64 / page.size[0], pixels)
        };
        let (w, z, with) = render(&state);
        state.schematic.labels[0].style.overline = false;
        let (_, _, without) = render(&state);
        let mut diff = 0;
        for (i, (a, b)) in with
            .as_chunks::<4>()
            .0
            .iter()
            .zip(without.as_chunks::<4>().0.iter())
            .enumerate()
        {
            if a == b {
                continue;
            }
            let dx = (i % w) as f64 / z - 76.2;
            let dy = (i / w) as f64 / z - 76.2;
            let (along, across) = match rotation {
                0 => (dx, dy),
                90 => (dy, -dx),
                180 => (-dx, -dy),
                _ => (-dy, dx),
            };
            assert!((across - if below { 0. } else { -4. }).abs() < 0.6);
            assert!(if right { along < 0.6 } else { along > -0.6 });
            diff += 1;
        }
        assert!(diff > 30);
    }
}

#[test]
fn schematic_frame_and_sheet_symbols_retain_source_context_on_single_page() {
    let mut s = controller::build();
    let root = s
        .schematic
        .sheets
        .iter()
        .find(|sh| sh.file.is_none())
        .unwrap();
    let profile = Print {
        sheets: vec![root.id],
        ..Default::default()
    };
    let page = schematic_page(&s, &profile, 0).unwrap();
    assert_eq!(page.svg.matches(">Bank.cfsch<").count(), 2);
    for value in [
        "Bank",
        "BankB",
        "Interfaces.cfsch",
        "TITLE",
        "REVISION",
        "DOCUMENT",
        "DRAWN BY",
        "SHEET",
        "1 / 1",
    ] {
        assert!(page.svg.contains(&format!(">{value}<")), "{value}");
    }
    let ticks = page.svg.matches("stroke-width=\"0.18\"").count();
    let expected = usize::from(root.page.columns + root.page.rows - 2) * 2;
    let root = s
        .schematic
        .sheets
        .iter_mut()
        .find(|sh| sh.file.is_none())
        .unwrap();
    root.page.show_zones = false;
    root.page.document_number = "Board 73".into();
    let alternate = schematic_page(&s, &profile, 0).unwrap();
    assert_eq!(
        ticks - alternate.svg.matches("stroke-width=\"0.18\"").count(),
        expected
    );
    assert!(alternate.svg.contains(">NUMBER<") && alternate.svg.contains(">Board 73<"));
    assert!(!alternate.svg.contains(">DOCUMENT<"));
}

#[test]
fn linked_labels_survive_sibling_removal_and_follow_source_revisions() {
    let mut s = routed();
    let mut d = Drawing::new(&s, "Revisions");
    let mut v = Object::new(Kind::Assembly, [17., 20.]);
    let component = s.pcb.components[0].id;
    v.captions.overrides.insert(
        component,
        CaptionStyle {
            position: CaptionPosition::Manual,
            offset: [2., 3.],
            ..Default::default()
        },
    );
    let sh = &mut d.sheets[0];
    sh.size = [431.8, 279.4];
    sh.items.push(v);
    for (i, kind) in [Kind::Detail, Kind::Detail, Kind::Section, Kind::Section]
        .into_iter()
        .enumerate()
    {
        let mut child = Object::new(
            kind,
            [177. + (i % 2) as f64 * 115., 30. + (i / 2) as f64 * 100.],
        );
        child.size = if kind == Kind::Detail {
            [32.; 2]
        } else {
            [104., 25.]
        };
        child.projection.circle = i == 0;
        child.projection.vertical = i == 2;
        child.projection.label = sh.next_label();
        child
            .locate(&s, &sh.items[0], [74. + 5. * i as f64, 62. + 4. * i as f64])
            .unwrap();
        let preview = child.floating_view(&s, d.variant, sh).unwrap();
        assert_eq!(preview.size, child.size);
        assert!(preview.svg.contains(if kind == Kind::Detail {
            "clipPath"
        } else {
            "nominal"
        }));
        sh.items.push(child);
    }
    let p = d.render(&s, 0).unwrap();
    for title in ["Detail A", "Detail B", "Section C-C", "Section D-D"] {
        assert!(p.svg.contains(title));
    }
    pdf(&[p]).unwrap();
    d.sheets[0].items.remove(1);
    let mut d: Drawing = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
    let sibling = d.clone();
    s.pcb.components[0].designator = "REN2".into();
    s.pcb.components[0].position.x += 500000;
    s.pcb.tracks[0].width += 500;
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.refresh(&s);
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("Detail B") && p.svg.contains("Section C-C") && p.svg.contains("REN2"));
    assert_eq!(d.sheets, sibling.sheets);
    pdf(&[p]).unwrap();
    assert!(pdf(&[sibling.render(&s, 0).unwrap()]).is_err());
    // Replacing an instance under an identical designator must not transfer its override.
    s.pcb.components[0].id = Id::new_v4();
    d.refresh(&s);
    let p = d.render(&s, 0).unwrap();
    assert!(
        p.warnings
            .iter()
            .any(|msg| msg.contains(&component.to_string()))
    );
    assert!(pdf(&[p]).is_err());
    d.sheets[0].items[0].captions.overrides.remove(&component);
    pdf(&[d.render(&s, 0).unwrap()]).unwrap();
}

#[test]
fn automatic_assembly_title_clears_both_ends_of_the_section_cut() {
    let s = routed();
    let mut drawing = Drawing::new(&s, "Section title");
    let mut view = Object::new(Kind::Assembly, [55., 50.]);
    view.scale = Some(1.);
    view.size = [56., 36.];
    let id = view.id;
    let [a, b] = view.source_extent(&s).unwrap();
    let mut cut = Object::new(Kind::Section, [28., 120.]);
    cut.size = [115., 27.];
    cut.locate(&s, &view, view.center()).unwrap();
    cut.projection.label = 1;
    cut.projection.vertical = true;
    cut.projection.reverse = true;
    drawing.sheets[0].items = vec![view, cut];
    for (location, _) in TitleLocation::OPTIONS {
        let title = &mut drawing.sheets[0].items[0].title;
        title.location = location;
        title.offset = [-10., -15.];
        let page = drawing.render(&s, 0).unwrap();
        let (editor, _) = drawing.editor_layers(&s, 0).unwrap();
        let text = &page.titles[&id];
        assert_eq!(text.bounds, editor.titles[&id].bounds);
        match location {
            TitleLocation::LeftAbove | TitleLocation::CenterAbove | TitleLocation::RightAbove => {
                assert!(text.bounds[1][1] < a[1] - 6.)
            }
            TitleLocation::LeftBelow | TitleLocation::CenterBelow | TitleLocation::RightBelow => {
                assert!(text.bounds[0][1] > b[1] + 6.)
            }
            TitleLocation::Manual => assert_eq!(text.origin, [45., 35.]),
        }
        assert_eq!(page.svg.matches(">A</text>").count(), 2);
        pdf(&[page]).unwrap();
    }
    drawing.sheets[0].items.pop();
    drawing.sheets[0].items[0].title.location = TitleLocation::LeftAbove;
    let p = drawing.render(&s, 0).unwrap();
    assert!((p.titles[&id].origin[1] - a[1] + 1.8).abs() < 1e-8);
}

#[test]
fn staggered_dimension_projects_faces_and_starts_extensions_at_near_ends() {
    let mut s = routed();
    // 18 mm and 50 mm edges separated by 36 mm. The midpoints are
    // 16 mm apart along the edge, so the midpoint chord would give 39.395.
    s.pcb.board.outline = [(0, 0), (18, 0), (50, -36), (0, -36)]
        .into_iter()
        .map(|(x, y)| {
            Point::new(
                (x as f64 / 0.00000254).round() as i64,
                (y as f64 / 0.00000254).round() as i64,
            )
        })
        .collect();
    let fs = features(&s);
    let mut sh = DrawingSheet::blank("Staggered");
    let mut v = Object::new(Kind::Profile, [30., 30.]);
    v.scale = Some(2.);
    v.size = [120., 92.];
    let edges: Vec<_> = fs.iter().filter(|f| f.edge(&v).is_some()).collect();
    assert_eq!(linear_kind(&v, edges[0], edges[2]), Kind::Vertical);
    let mut dim = Object::new(Kind::Aligned, [160., 75.]);
    dim.view = Some(v.id);
    dim.anchors = vec![edges[0].key.clone(), edges[2].key.clone()];
    dim.dimension.gap = 1.;
    dim.dimension.overrun = 2.;
    sh.items.push(v);
    let check = |line: [[f64; 2]; 2], expected: [[f64; 2]; 2]| {
        for (a, b) in line
            .into_iter()
            .flatten()
            .zip(expected.into_iter().flatten())
        {
            assert!((a - b).abs() < 0.00001, "{line:?}");
        }
    };
    for kind in [Kind::Vertical, Kind::Aligned] {
        dim.kind = kind;
        let m = measure(&sh, &dim, &fs).unwrap();
        assert_eq!(m.value, "36.000");
        check(m.lines[0], [[77., 40.], [162., 40.]]);
        check(m.lines[1], [[141., 112.], [162., 112.]]);
        check(m.lines[2], [[160., 40.], [160., 112.]]);
        assert_eq!(m.rotation, -std::f64::consts::FRAC_PI_2);
        let other = m.linear.unwrap().segments([20., 75.]);
        check(other[0], [[39., 40.], [18., 40.]]);
        check(other[1], [[39., 112.], [18., 112.]]);
    }
    let mut mixed = dim.clone();
    mixed.kind = Kind::Vertical;
    mixed.anchors[0] = edges[0].ends(&fs).unwrap()[1].clone();
    let m = measure(&sh, &mixed, &fs).unwrap();
    check(m.lines[0], [[77., 40.], [162., 40.]]);
    check(m.lines[1], [[141., 112.], [162., 112.]]);
    mixed.at[0] = 20.;
    let m = measure(&sh, &mixed, &fs).unwrap();
    check(m.lines[0], [[75., 40.], [18., 40.]]);
    check(m.lines[1], [[39., 112.], [18., 112.]]);
    sh.items[0].bottom = true;
    check(
        measure(&sh, &dim, &fs).unwrap().lines[0],
        [[141., 40.], [162., 40.]],
    );
    dim.kind = Kind::Horizontal;
    assert!(measure(&sh, &dim, &fs).is_err());
    dim.anchors[1] = dim.anchors[0].clone();
    assert!(measure(&sh, &dim, &fs).is_err());
}

#[test]
fn diameter_spans_the_rim_radius_starts_at_the_center() {
    let mut s = routed();
    let id = Id::new_v4();
    let p = s.pcb.board.outline[0];
    s.pcb.board.mounting_holes.push(MountingHole {
        id,
        position: Point::new(p.x + 1_000_000, p.y + 1_000_000),
        diameter: 1_000_000,
        mask_open: [false; 2],
    });
    let fs = features(&s);
    let mut sh = DrawingSheet::blank("Hole");
    let mut v = Object::new(Kind::Drill, [50., 50.]);
    v.scale = Some(2.);
    v.size = [120., 90.];
    let center = fs
        .iter()
        .find(|f| f.key == id.to_string())
        .unwrap()
        .on_view(&v)
        .unwrap();
    let mut dim = Object::new(Kind::Diameter, [center[0] + 27., center[1]]);
    dim.view = Some(v.id);
    dim.anchors = vec![id.to_string()];
    sh.items.push(v);
    let m = measure(&sh, &dim, &fs).unwrap();
    assert_eq!(m.value, "Ø2.540");
    assert!((m.lines[0][1][0] - m.lines[0][0][0] - 5.08).abs() < 1e-8);
    dim.kind = Kind::Radius;
    let r = measure(&sh, &dim, &fs).unwrap();
    assert_eq!(r.value, "R1.270");
    assert_eq!(r.lines[0], [center, m.lines[0][1]]);
    dim.anchors = vec!["TL".into(), "BR".into()];
    dim.kind = Kind::Ordinate;
    assert_eq!(
        measure(&sh, &dim, &fs).unwrap().value,
        "X 50.000   Y -30.000"
    );
    dim.anchors.reverse();
    sh.items[0].bottom = true;
    assert_eq!(
        measure(&sh, &dim, &fs).unwrap().value,
        "X -50.000   Y 30.000"
    );
}

#[test]
fn picked_edge_and_corner_do_not_follow_an_empty_envelope_corner() {
    let mut s = fixture::power_io();
    let fs = features(&s);
    let mut d = Drawing::new(&s, "Outline");
    let v = Object::new(Kind::Profile, [35., 35.]);
    let top = fs
        .iter()
        .find(|f| f.edge(&v).is_some() && f.point[1].abs() < 1e-6)
        .unwrap();
    let mut dim = Object::new(Kind::Horizontal, [95., 22.]);
    dim.view = Some(v.id);
    dim.anchors = top.ends(&fs).unwrap().into();
    let mut corner = dim.clone();
    corner.anchors = ["TL", "TR"]
        .map(|key| {
            let p = fs.iter().find(|f| f.key == key).unwrap().point;
            fs.iter()
                .find(|f| f.reference_choice(Kind::Horizontal) && f.point == p)
                .unwrap()
                .key
                .clone()
        })
        .into();
    let mut overall = dim.clone();
    overall.anchors = vec!["TL".into(), "TR".into()];
    d.sheets[0].items = vec![v, dim.clone()];
    let saved = serde_json::to_vec(&d).unwrap();
    assert_eq!(measure(&d.sheets[0], &dim, &fs).unwrap().value, "50.000");
    let [_, _, tr, tl] = s.pcb.board.outline[..] else {
        unreachable!()
    };
    let x = tr.x / 2;
    s.pcb.board.outline.insert(3, Point::new(x, tr.y - 200000));
    assert!(measure(&d.sheets[0], &dim, &features(&s)).is_err());
    s.pcb.board.outline = vec![
        s.pcb.board.outline[0],
        s.pcb.board.outline[1],
        Point::new(tr.x, tr.y - 200000),
        Point::new(x, tr.y - 200000),
        Point::new(x, tr.y),
        tl,
    ];
    let fs = features(&s);
    assert!(measure(&d.sheets[0], &corner, &fs).is_err());
    assert_eq!(
        measure(&d.sheets[0], &overall, &fs).unwrap().value,
        "50.000"
    );
    let mut d: Drawing = serde_json::from_slice(&saved).unwrap();
    d.refresh(&s);
    let page = d.render(&s, 0).unwrap();
    assert!(page.svg.contains("Broken reference"));
    assert!(pdf(&[page]).is_err());
}

#[test]
fn angular_label_bounds_stay_outside_the_arc_in_all_four_sectors() {
    let s = fixture::power_io();
    let fs = features(&s);
    let mut d = Drawing::new(&s, "Angle clearance");
    let v = Object::new(Kind::Profile, [35., 35.]);
    let edges: Vec<_> = fs.iter().filter(|f| f.edge(&v).is_some()).collect();
    let (center, _, _) = angle_sector(
        edges[0].edge(&v).unwrap(),
        edges[1].edge(&v).unwrap(),
        [180., 150.],
    )
    .unwrap();
    let mut dim = Object::new(Kind::Angular, [180., 150.]);
    dim.view = Some(v.id);
    dim.anchors = edges[..2].iter().map(|f| f.key.clone()).collect();
    let id = dim.id;
    d.sheets[0].items = vec![v, dim];
    for at in [[180., 150.], [135., 150.], [135., 105.], [180., 105.]] {
        d.sheets[0].items[1].at = at;
        let p = d.render(&s, 0).unwrap();
        let a = &p.annotations[&id];
        let [lo, hi] = a.bounds;
        let nearest = [0, 1].map(|i| center[i].clamp(lo[i], hi[i]));
        let radius = |pt: [f64; 2]| (pt[0] - center[0]).hypot(pt[1] - center[1]);
        assert!(
            radius(nearest) > radius(at),
            "{at:?} {center:?} {lo:?} {hi:?}"
        );
    }
}

#[test]
fn through_arcs_and_regions_keep_the_requested_topology() {
    let a = [10., 20.];
    let b = [20., 10.];
    let c = [30., 20.];
    for points in [[a, b, c], [c, b, a]] {
        let arc = Object::arc_through(points).unwrap();
        assert_eq!(arc.at, [10., 10.]);
        assert_eq!(arc.graphic.sweep, 180.);
        assert_eq!(arc.graphic_points()[48], b);
    }
    let collinear = [a, [20., 20.], c];
    assert!(Object::arc_through(collinear).is_none());
    assert!(Object::graphic_from(Kind::Arc, &[a, b, a]).is_none());
    assert!(Object::graphic_from(Kind::Region, &collinear).is_none());
    assert!(Object::graphic_from(Kind::Region, &[a, c, b, [20., 30.]]).is_none());
    assert!(Object::graphic_from(Kind::Region, &[a, b, b, c]).is_none());
    assert!(Object::graphic_from(Kind::Region, &[a, b, c, [20., 30.]]).is_some());
}

#[test]
fn dxf_import_checks_the_last_record_before_inserting_the_first() {
    let first = "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n1\n20\n1\n11\n2\n21\n1\n";
    let poly = "0\nLWPOLYLINE\n90\n3\n10\n10\n20\n40\n10\n40\n20\n40\n10\n40\n20\n65\n";
    let text = "0\nTEXT\n10\n425\n20\n100\n40\n5\n1\nClipped text test\n";
    let end = "0\nENDSEC\n0\nEOF\n";
    let mut sh = DrawingSheet::blank("Imported");
    sh.size = [431.8, 279.4];
    let good = format!("{first}{poly}{end}");
    assert_eq!(sh.import_dxf(&good, 1., [0.; 2]).unwrap(), 3);
    let old = sh.clone();
    for bad in [
        good.replace("0\nEOF\n", ""),
        good.replace("ENDSEC", "EOF"),
        format!("{first}{text}{end}"),
        format!("{first}{poly}42\n1\n{end}"),
        format!("{first}{poly}40\n1\n{end}"),
        format!("{first}{poly}210\n1\n{end}"),
        format!("{first}{poly}38\nNaN\n{end}"),
    ] {
        assert!(sh.import_dxf(&bad, 1., [0.; 2]).is_err());
        assert_eq!(sh, old);
    }
    let header = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n";
    let literal = "0\nTEXT\n10\n1\n20\n2\n40\n0.12\n1\n";
    for invalid in [
        "Atlas\n1\nOrbit",
        "    Atlas    ",
        "Atlas  Orbit",
        "Atlas\tOrbit",
    ] {
        let data = format!("{header}{first}{literal}{invalid}\n{end}");
        assert!(sh.import_dxf(&data, 1., [0.; 2]).is_err());
        assert_eq!(sh, old);
    }
    let data = format!("{header}{first}{literal}Atlas Orbit\n{end}");
    assert_eq!(sh.import_dxf(&data, 1., [0.; 2]).unwrap(), 2);
    assert_eq!(sh.items.last().unwrap().text, "Atlas Orbit");
    let arc = "0\nARC\n10\n5\n20\n3\n40\n1\n50\n350\n51\n10\n";
    sh.import_dxf(&format!("{header}{first}{arc}{end}"), 2., [4., 2.])
        .unwrap();
    let o = sh.items.last().unwrap();
    assert_eq!(o.graphic.sweep, 20.);
    assert!(o.size.iter().all(|v| (v - 101.6).abs() < 1e-8));
    assert!((o.at[1] - (279.4 - 4. * 50.8 - 2.)).abs() < 1e-8);
}

#[test]
fn note_wrap_and_missing_fields_validate_after_expansion() {
    let s = routed();
    let mut d = Drawing::new(&s, "Notes");
    let mut note = Object::new(Kind::Note, [10., 25.]);
    note.size = [24., 26.];
    note.text = "Test\n{Finish}".into();
    d.sheets[0].items.push(note);
    let ok = |d: &Drawing| pdf(&[d.render(&s, 0).unwrap()]).is_ok();
    assert!(!ok(&d));
    d.fields
        .insert("Finish".into(), "one two three four five six seven".into());
    assert!(ok(&d));
    d.sheets[0].items[0].size[1] = 8.;
    assert!(!ok(&d));
}

#[test]
fn saved_center_mark_requires_its_round_target_after_refresh() {
    let mut s = routed();
    let mut d = Drawing::new(&s, "Center mark");
    let view = Object::new(Kind::Assembly, [25., 25.]);
    let f = features(&s).into_iter().find(|f| f.name == "U1.1").unwrap();
    let mut mark = Object::new(Kind::Center, f.target(&view, Kind::Center).unwrap());
    mark.anchors.push(f.key.clone());
    mark.view = Some(view.id);
    d.sheets[0].items = vec![view, mark];
    let mut restored: Drawing = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
    assert!(pdf(&[restored.render(&s, 0).unwrap()]).is_ok());

    let id = s
        .pcb
        .pads
        .iter()
        .find(|p| p.id.to_string() == f.key)
        .unwrap()
        .footprint_pad_id;
    let pad = s
        .footprints
        .footprints
        .iter_mut()
        .flat_map(|fp| &mut fp.pads)
        .find(|p| p.id == id)
        .unwrap();
    pad.drill = 0;
    pad.layer_mask = 1;
    pad.shape = eda_model::schematic::PadShape::Rectangle;
    restored.refresh(&s);
    let changed = features(&s).into_iter().find(|t| t.key == f.key).unwrap();
    assert!(!changed.reference_choice(Kind::Center));
    assert!(
        changed
            .target(&restored.sheets[0].items[0], Kind::Center)
            .is_none()
    );
    let page = restored.render(&s, 0).unwrap();
    assert!(page.warnings.iter().any(|w| w.contains("Center")));
    assert!(pdf(&[page]).is_err());
}

#[test]
fn direct_print_checks_even_fully_excluded_series_and_empty_tails() {
    let s = routed();
    let mut d = Drawing::new(&s, "Coverage");
    let profile = DrawingOutput::default();
    let first = |d: &Drawing| profile.print_pages(d, &s, Some((1, 1)));
    assert!(profile.print_pages(&d, &s, Some((0, 1))).is_err());
    assert!(profile.print_pages(&d, &s, Some((1, 2))).is_err());
    let mut a = Object::new(Kind::Custom, [14., 25.]);
    a.text = "Pin\nIn\nOut".into();
    a.table_id = 7;
    a.rows = 1;
    let mut sh = DrawingSheet::blank("Pins");
    sh.items.push(a);
    d.sheets.push(sh);
    assert!(first(&d).is_err_and(|err| err.to_string().contains("Pins")));
    let mut b = Object::new(Kind::Custom, [14., 90.]);
    b.text = d.sheets[1].items[0].text.clone();
    b.table_id = 7;
    b.start = 1;
    d.sheets[1].items.push(b);
    assert_eq!(first(&d).unwrap().len(), 1);
    d.sheets[1].items[0].rows = 2;
    d.sheets[1].items[1].start = 2;
    assert!(first(&d).is_err());
    d.sheets[1].items[1].start = 0;
    d.sheets[1].items[1].text = "Other\nA\nB".into();
    assert!(first(&d).is_err());
    assert!(pdf(&[d.render(&s, 1).unwrap()]).is_err());
    d.sheets[1].items[1].table_id = 8;
    assert!(pdf(&[d.render(&s, 1).unwrap()]).is_ok());
}

#[test]
fn reflow_leaves_legacy_ranges_alone_and_fails_atomically_on_short_frames() {
    let s = routed();
    for kind in [Kind::Bom, Kind::Stack, Kind::DrillTable] {
        let mut d = Drawing::new(&s, "Standalone and continued");
        let mut a = Object::new(kind, [10., 20.]);
        a.rows = 1;
        let mut b = Object::new(kind, [10., 70.]);
        b.start = 1;
        let mut standalone = Object::new(kind, [10., 125.]);
        standalone.size = [240., 3.];
        d.sheets[0].items = vec![a, b, standalone];
        let before = d.clone();
        assert!(
            d.reflow(&s, 0, 2)
                .unwrap_err()
                .to_string()
                .contains("height")
        );
        assert_eq!(before, d);
        d.sheets[0].items[2].size[1] = 9.;
        d.reflow(&s, 0, 2).unwrap();
        assert_eq!(d.sheets[0].items[..2], before.sheets[0].items[..2]);
        assert_eq!(d.sheets[0].items[2].table_id, 1);
        d.sheets[0].items[2].subset = true;
        assert!(d.reflow(&s, 0, 2).is_err());
    }
}

#[test]
fn manual_fields_and_picked_endpoints_require_repair_after_template_reuse() {
    let s = routed();
    let mut d = Drawing::standard(&s);
    let end = features(&s)
        .into_iter()
        .find(|f| f.key.starts_with("end:"))
        .unwrap();
    d.sheets[0].items[1].anchors[0] = end.key.clone();
    let mut table = Object::new(Kind::Custom, [12., 25.]);
    table.text = "Document | Change\n{Title} | {Revision}".into();
    let mut sh = DrawingSheet::blank("Manual");
    sh.items.push(table);
    d.sheets.push(sh);
    let bytes = d.template().unwrap();
    assert!(!std::str::from_utf8(&bytes).unwrap().contains(&end.key));
    let mut copy = Drawing::from_template(&s, &bytes).unwrap();
    assert_eq!(copy.sheets[0].items[1].anchors, ["", "BR"]);
    assert!(pdf(&[copy.render(&s, 0).unwrap()]).is_err());
    let i = copy.sheets.len() - 1;
    assert_eq!(copy.sheets[i].items[0].text, d.sheets[i].items[0].text);
    assert!(pdf(&[copy.render(&s, i).unwrap()]).is_err());
    copy.revision = "R2".into();
    assert!(pdf(&[copy.render(&s, i).unwrap()]).is_ok());
    copy.sheets[i]
        .items
        .push(Object::new(Kind::Revisions, [12., 90.]));
    assert!(pdf(&[copy.render(&s, i).unwrap()]).is_err());
    copy.author = "Author".into();
    assert!(pdf(&[copy.render(&s, i).unwrap()]).is_ok());
}

#[test]
fn reflow_keeps_wrapped_bom_rows_together_at_a_frame_boundary() {
    let mut s = routed();
    for part in &mut s.schematic.components {
        part.value.push_str(&"x".repeat(53));
    }
    let mut d = Drawing::new(&s, "Wrapped");
    d.variant = None;
    d.refresh(&s);
    let mut table = Object::new(Kind::Bom, [14., 25.]);
    table.size = [268., 7.];
    d.sheets[0].items.push(table);
    let before = d.clone();
    assert!(d.reflow(&s, 0, 0).is_err());
    assert_eq!(before, d);
    d.sheets[0].items[0].size[1] = 22.5;
    d.reflow(&s, 0, 0).unwrap();
    assert_eq!(d.sheets[0].items[0].rows, 2);
    assert_eq!(d.sheets[1].items[0].start, 2);
    let continuation = d.sheets[1].items[0].id;
    d.sheets[0].items[0].size[1] = 22.4;
    d.reflow(&s, 0, 0).unwrap();
    assert_eq!(d.sheets[0].items[0].rows, 1);
    assert_eq!(d.sheets[1].items[0].start, 1);
    assert_eq!(d.sheets[1].items[0].id, continuation);
}

#[test]
fn field_values_are_literal_and_cannot_create_schedule_rows_or_columns() {
    let s = routed();
    let mut d = Drawing::new(&s, "Plan {Revision}");
    d.revision.clear();
    d.fields.insert("foo".into(), "{notdefined}".into());
    d.fields.insert("notdefined".into(), "unexpected".into());
    let mut note = Object::new(Kind::Note, [12., 125.]);
    note.text = "{Title} {foo}".into();
    d.sheets[0].items.push(note);
    for (start, rows, y) in [(0, 1, 25.), (1, 0, 75.)] {
        let mut t = Object::new(Kind::Custom, [12., y]);
        t.text = "What|Ref\nA|{foo}\nB|{Title}".into();
        t.table_id = 1;
        t.start = start;
        t.rows = rows;
        d.sheets[0].items.push(t);
    }
    let p = d.render(&s, 0).unwrap();
    assert!(p.svg.contains("Plan {Revision} {notdefined}"));
    assert!(p.svg.contains(">{notdefined}<") && p.svg.contains(">Plan {Revision}<"));
    assert!(!p.svg.contains("unexpected"));
    pdf(&[p]).unwrap();
    d.sheets[0].items.remove(0);
    for unsafe_value in ["one\nInjected|two", "one|two", "one\rtwo"] {
        d.fields.insert("foo".into(), unsafe_value.into());
        let p = d.render(&s, 0).unwrap();
        assert!(
            p.warnings
                .iter()
                .any(|w| w.contains("pipes and line breaks"))
        );
        assert!(!p.svg.contains("Injected"));
        assert!(pdf(&[p]).is_err());
    }
    d.fields.insert("foo".into(), "White".into());
    pdf(&[d.render(&s, 0).unwrap()]).unwrap();
}

#[test]
fn all_nine_label_anchors_use_local_axes_at_the_electrical_origin() {
    let state = fixture::power_io();
    let mut l = state.schematic.labels[0].clone();
    l.power = None;
    l.name = "WIDE_NET123".into();
    for rotation in [0, 90, 180, 270] {
        for col in 0..3 {
            for row in 0..3 {
                l.style.rotation = rotation;
                l.style.justify(Some([col, row]));
                for reflect in [None, Some(true), Some(false)] {
                    if let Some(horizontal) = reflect {
                        l.style.reflect(horizontal);
                    }
                    let p = LabelLayout::preview(&state, &l);
                    let [a, b] = p.origin;
                    let mid = [a + p.width / 2., b + p.height / 2.];
                    let world = |[u, v]: [f64; 2]| match rotation {
                        90 => [-v, u],
                        180 => [-u, -v],
                        270 => [v, -u],
                        _ => [u, v],
                    };
                    let mut expected = world([
                        (1. - f64::from(col)) * p.width / 2.,
                        (1. - f64::from(row)) * p.height / 2.,
                    ]);
                    if let Some(horizontal) = reflect {
                        expected[usize::from(!horizontal)] *= -1.;
                        l.style.reflect(horizontal);
                    }
                    assert_eq!(world(mid), expected);
                }
            }
        }
    }
}

#[test]
fn shared_label_stack_matches_preview_and_ignores_other_sheets() {
    let mut state = fixture::power_io();
    state.schematic.components.clear();
    state.schematic.wires.clear();
    let mut l = state.schematic.labels[0].clone();
    l.power = None;
    l.style = Default::default();
    l.style.below = true;
    l.style.overline = true;
    l.name = "SENSE99".into();
    state.schematic.labels = (0..5)
        .map(|_| eda_model::NetLabel {
            id: Id::new_v4(),
            ..l.clone()
        })
        .collect();
    let mut layout = LabelLayout::default();
    let mut placed: Vec<[f64; 2]> = vec![];
    for l in &state.schematic.labels {
        let p = layout.place(&state, l, &l.name);
        assert_eq!(p.origin, LabelLayout::preview(&state, l).origin);
        let [x, y] = p.origin;
        for &[u, v] in &placed {
            assert!((x - u).abs() >= p.width + 0.1 || (y - v).abs() >= p.height + 0.1);
        }
        placed.push(p.origin);
    }
    assert_eq!(placed[0], [0., 0.]);
    l.sheet_id = Id::new_v4();
    assert_eq!(layout.place(&state, &l, &l.name).origin, placed[0]);
}

#[test]
fn overlined_alias_stays_clear_of_bus_and_legacy_manual_edges_remain_fixed() {
    let mut s = fixture::power_io();
    s.schematic.components.clear();
    s.schematic.wires.clear();
    let mut l = s.schematic.labels[0].clone();
    l.power = None;
    l.sheet_id = s.schematic.sheets[0].id;
    l.position = Point::new(0, 0);
    l.name = "DATA[7..0]".into();
    l.style = Default::default();
    l.style.overline = true;
    l.style.below = true;
    s.schematic.labels.clear();
    s.schematic.sheets[0].buses = vec![eda_model::schematic::Bus {
        id: Id::new_v4(),
        sheet_id: l.sheet_id,
        entry: false,
        width_um: 2000,
        color: None,
        vertices: vec![l.position, Point::new(25000000, 0)],
    }];
    let auto = LabelLayout::preview(&s, &l);
    assert!(auto.origin[1] > 1.1);
    l.style.right = Some(true);
    let old = LabelLayout::preview(&s, &l);
    assert_eq!(old.anchor, [2, 0]);
    assert_eq!(old.origin[0], -old.width);
    assert!(old.origin[1] >= 1.);
}

#[test]
fn center_mark_strokes_match_editor_output_history_and_native_reopen() {
    let s = routed();
    let mut drawing = Drawing::new(&s, "Center Mark");
    let view = Object::new(Kind::Assembly, [25., 25.]);
    let drill = features(&s).into_iter().find(|f| f.name == "U1.1").unwrap();
    let center = drill.target(&view, Kind::Center).unwrap();
    let mut mark = Object::new(Kind::Center, center);
    mark.view = Some(view.id);
    mark.anchors.push(drill.key);
    let id = mark.id;
    let legacy = serde_json::json!(mark);
    assert!(legacy.get("center_style").is_none());
    drawing.sheets[0].items = vec![view, serde_json::from_value(legacy).unwrap()];
    let old = drawing.render(&s, 0).unwrap();
    let [x, y] = center;
    assert_eq!(
        old.annotations[&id].lines,
        vec![[[x - 2., y], [x + 2., y]], [[x, y - 2.], [x, y + 2.]]]
    );
    let mut book = Book {
        documents: vec![drawing],
        ..Default::default()
    };
    let mut engine = Engine::new(s);
    let set = |e: &mut Engine, book: &Book| {
        e.execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(book),
            },
        )
        .unwrap()
        .transaction_id
        .unwrap()
    };
    set(&mut engine, &book);
    let before = book.clone();
    let mark = &mut book.documents[0].sheets[0].items[1];
    mark.center_style = CenterStyle {
        pattern: CenterPattern::Center,
        color: [171, 23, 94],
        rotation: 30.,
    };
    mark.dimension.width = 0.35;
    let tx = set(&mut engine, &book);
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(Book::read(engine.snapshot()).unwrap(), before);
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("center.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let restored = load_project(&path).unwrap();
    let reopened = Book::read(&restored).unwrap();
    assert_eq!(reopened, book);
    let d = &reopened.documents[0];
    let paper = d.render(&restored, 0).unwrap();
    let (editor, _) = d.editor_layers(&restored, 0).unwrap();
    let geom = &paper.annotations[&id];
    assert_eq!(geom.lines, editor.annotations[&id].lines);
    assert_eq!(geom.lines.len(), 6);
    assert!((geom.lines[0][0][1] - y - 1.).abs() < 1e-6);
    for (axis, coordinate) in center.into_iter().enumerate() {
        assert!(((geom.bounds[0][axis] + geom.bounds[1][axis]) * 0.5 - coordinate).abs() < 0.001);
    }
    for page in [&paper, &editor] {
        assert_eq!(
            page.svg
                .matches(r##"stroke="#ab175e" stroke-width="0.35""##)
                .count(),
            6
        );
        assert!(preview(page, 900).is_ok());
    }
    assert!(pdf(&[paper]).is_ok());
    book.documents[0].sheets[0].items[1].center_style.rotation = 361.;
    assert!(book.check().is_err());
}

#[test]
fn revision_lost_ends_survive_reopen_and_block_a_different_page_range() {
    let mut s = routed();
    let p = s.pcb.board.outline[0];
    let holes = [1000000, 3000000].map(|dx| MountingHole {
        id: Id::new_v4(),
        position: Point::new(p.x + dx, p.y + 1000000),
        diameter: 1000000,
        mask_open: [false; 2],
    });
    s.pcb.board.mounting_holes = holes.to_vec();
    let mut d = Drawing::new(&s, "Two endpoints");
    let view = Object::new(Kind::Drill, [15., 22.]);
    let mut line = Object::new(Kind::Horizontal, [60., 145.]);
    line.view = Some(view.id);
    line.anchors = holes.each_ref().map(|h| h.id.to_string()).into();
    line.dimension.precision = Some(2);
    let id = line.id;
    let mut second = DrawingSheet::blank("Hidden");
    second.items = vec![view, line];
    d.sheets.push(second);
    d.refresh(&s);
    let initial = d.render(&s, 1).unwrap();
    assert_eq!(initial.annotations[&id].value, "5.08");
    let output = DrawingOutput::default();
    assert_eq!(output.print_pages(&d, &s, Some((1, 1))).unwrap().len(), 1);
    for h in &mut s.pcb.board.mounting_holes {
        h.id = Id::new_v4();
    }
    assert!(d.stale(&s));
    d.refresh(&s);
    let mut d: Drawing = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
    let ghost = d.render(&s, 1).unwrap();
    assert!(ghost.annotations[&id].unresolved && !ghost.annotations[&id].lines.is_empty());
    assert!(ghost.annotations[&id].value.is_empty());
    for (i, pt) in ghost.annotations[&id].handles.iter().enumerate() {
        for j in 0..2 {
            assert!(
                (pt.unwrap()[j] - initial.annotations[&id].handles[i].unwrap()[j]).abs() < 1e-6
            );
        }
    }
    let fs = features(&s);
    for i in 0..2 {
        let message = output
            .print_pages(&d, &s, Some((1, 1)))
            .err()
            .unwrap()
            .to_string();
        assert!(
            message.contains("Hidden") && message.contains(&format!("End {}", i + 1)),
            "{message}"
        );
        let sh = &mut d.sheets[1];
        sh.items[1].anchors[i] = s.pcb.board.mounting_holes[i].id.to_string();
        sh.items[1].validate_pick(&s, None, sh, &fs, i).unwrap();
        d.remember_references(&s);
        assert_eq!(d.render(&s, 1).unwrap().annotations[&id].unresolved, i == 0);
    }
    assert_eq!(d.render(&s, 1).unwrap().annotations[&id].value, "5.08");
    let mut conflict = fs.clone();
    conflict.push(
        fs.iter()
            .find(|f| f.key == d.sheets[1].items[1].anchors[0])
            .unwrap()
            .clone(),
    );
    for _ in 0..2 {
        conflict.reverse();
        assert!(measure(&d.sheets[1], &d.sheets[1].items[1], &conflict).is_err());
    }
    let duplicate = s.pcb.board.mounting_holes[0].clone();
    s.pcb.board.mounting_holes.push(duplicate);
    d.refresh(&s);
    assert!(output.print_pages(&d, &s, None).is_err());
}

#[test]
fn revision_callout_tracks_occurrences_and_excludes_unfitted_rows() {
    use eda_model::project::{AssemblyVariant, PartVariation};
    let mut s = routed();
    let mut d = Drawing::new(&s, "Callout");
    let view = Object::new(Kind::Assembly, [10., 22.]);
    let mut o = Object::new(Kind::Balloon, [160., 32.]);
    o.view = Some(view.id);
    let [a, b] = ["J1", "J2"].map(|name| {
        let part = s
            .pcb
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap();
        o.anchors.push(part.id.to_string());
        part.source_component_id
    });
    let first = s
        .schematic
        .components
        .iter()
        .find(|c| c.id == a)
        .unwrap()
        .clone();
    let other = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == b)
        .unwrap();
    other.symbol_id = first.symbol_id;
    other.value = first.value;
    other.footprint_id = first.footprint_id;
    other.part_options = first.part_options;
    let variant = Id::new_v4();
    s.manifest.variants.insert(
        variant,
        AssemblyVariant {
            name: "Minimal".into(),
            description: String::new(),
            vary_paste: false,
            parts: Default::default(),
        },
    );
    d.variant = Some(variant);
    d.sheets[0].items = vec![view, o];
    d.refresh(&s);
    let branch = |d: &Drawing, s: &ProjectState| {
        let sh = &d.sheets[0];
        sh.items[1].endpoints(s, d.variant, &sh.items[0], &features(s))
    };
    let ends = branch(&d, &s);
    assert!(ends[0].row.is_some() && ends[0].row == ends[1].row);
    s.manifest.variants.get_mut(&variant).unwrap().parts.insert(
        b,
        PartVariation {
            comment: Some("Different".into()),
            ..Default::default()
        },
    );
    d.refresh(&s);
    let ends = branch(&d, &s);
    assert_ne!(ends[0].row, ends[1].row);
    assert!(ends.iter().all(|e| e.error.is_some()));
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    s.manifest.variants.get_mut(&variant).unwrap().parts.insert(
        b,
        PartVariation {
            not_fitted: true,
            ..Default::default()
        },
    );
    d.refresh(&s);
    let ends = branch(&d, &s);
    assert!(ends[0].error.is_none() && ends[1].row.is_none());
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
    d.sheets[0].items[1].remove_source(1);
    d.sheets[0].items[0].captions.bom = true;
    let page = d.render(&s, 0).unwrap();
    let rows = eda_engine::assembly::bom_for(&s, s.manifest.variants.get(&variant), false);
    assert!(
        !page
            .captions
            .iter()
            .find(|c| c.name == "J2")
            .unwrap()
            .visible
    );
    for caption in page.captions.iter().filter(|c| c.visible) {
        let component = s
            .pcb
            .components
            .iter()
            .find(|c| c.id == caption.component)
            .unwrap();
        let item = rows
            .iter()
            .position(|r| r.occurrences.contains(&component.source_component_id))
            .unwrap()
            + 1;
        let [x, y] = caption.at;
        let text = page
            .svg
            .split_once(&format!("translate({x} {y})"))
            .unwrap()
            .1
            .split_once("</text>")
            .unwrap()
            .0;
        assert!(text.ends_with(&format!(">{item}")), "{text}");
    }
    assert!(pdf(&[page]).is_ok());
    s.pcb
        .components
        .iter_mut()
        .find(|c| c.source_component_id == a)
        .unwrap()
        .id = Id::new_v4();
    d.refresh(&s);
    assert!(branch(&d, &s)[0].error.is_some());
    assert!(pdf(&[d.render(&s, 0).unwrap()]).is_err());
}

#[test]
fn revision_copper_layer_and_bore_are_distinct_and_guarded() {
    let s = routed();
    let fs = features(&s);
    let mut d = Drawing::new(&s, "Copper");
    let view = Object::new(Kind::Fabrication, [10., 20.]);
    let (rim, bore) = fs
        .iter()
        .find_map(|rim| {
            let id = rim.key.strip_prefix("rim:")?;
            let bore = fs.iter().find(|f| f.key == id)?;
            (rim.target(&view, Kind::Diameter).is_some()
                && bore.target(&view, Kind::Diameter).is_some())
            .then_some((rim, bore))
        })
        .unwrap();
    let mut o = Object::new(Kind::Diameter, [160., 120.]);
    o.view = Some(view.id);
    o.anchors = vec![rim.key.clone()];
    d.sheets[0].items = vec![view, o];
    d.refresh(&s);
    let sh = &mut d.sheets[0];
    let copper = measure(sh, &sh.items[1], &fs).unwrap().value;
    sh.items[0].bottom = true;
    assert!(measure(sh, &sh.items[1], &fs).is_err());
    sh.items[1].anchors[0] = bore.key.clone();
    assert_ne!(measure(sh, &sh.items[1], &fs).unwrap().value, copper);
}

#[test]
fn revision_selective_job_rejects_stale_sibling_only_when_included() {
    let s = routed();
    let a = Drawing::new(&s, "Current");
    let mut b = Drawing::new(&s, "Stale");
    b.source.clear();
    let mut book = Book {
        drawing_pdf: true,
        drawing_output: DrawingOutput {
            selected: vec![a.id],
            ..Default::default()
        },
        documents: vec![a, b],
        ..Default::default()
    };
    let mut e = Engine::new(s);
    let set = |e: &mut Engine, book: &Book| {
        e.execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(book),
            },
        )
        .unwrap()
    };
    set(&mut e, &book);
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("selected");
    export::generate(e.snapshot(), e.revision(), &output).unwrap();
    let path = output.join("Drawings.pdf");
    let original = std::fs::read(&path).unwrap();
    book.drawing_output.selected.clear();
    set(&mut e, &book);
    let all = dir.path().join("all");
    assert!(export::generate(e.snapshot(), e.revision(), &all).is_err());
    assert!(!all.exists());
    assert!(export::generate(e.snapshot(), e.revision(), &output).is_err());
    assert_eq!(std::fs::read(path).unwrap(), original);
}

#[test]
fn revision_legacy_sibling_keeps_omitted_fields_and_native_revision() {
    let s = routed();
    let a = Drawing::new(&s, "Current");
    let b = Drawing::new(&s, "Other");
    let sibling = b.id;
    let book = Book {
        documents: vec![a, b],
        ..Default::default()
    };
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::SetDocumentation {
            book: serde_json::json!(book),
        },
    )
    .unwrap();
    let mut s = e.snapshot().clone();
    let raw = &mut s.drawings.get_mut(&sibling).unwrap().content;
    raw.as_object_mut().unwrap().remove("grid");
    raw["sheets"][0].as_object_mut().unwrap().remove("id");
    let mut edited = Book::read(&s).unwrap();
    edited.documents[0].title = "Changed".into();
    let previous = s.drawings[&sibling].clone();
    let mut e = Engine::new(s);
    let result = e
        .execute(
            e.revision(),
            Command::SetDocumentation {
                book: serde_json::json!(edited),
            },
        )
        .unwrap();
    assert_eq!(result.changed_document_ids, vec![edited.documents[0].id]);
    assert_eq!(e.snapshot().drawings[&sibling], previous);
}

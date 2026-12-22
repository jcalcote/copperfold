use eda_engine::{
    Command, Coordinate, Engine,
    connectivity::{compile, connected_drawing, schematic_junctions},
    fixture, wire_edit,
};
use eda_model::{
    Id, Point, Unit, Wire,
    schematic::{LabelStyle, PowerStyle},
};
fn at(x: i64, y: i64) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Native,
    }
}
fn wire(sheet_id: Id, points: &[(i64, i64)]) -> Wire {
    Wire {
        id: Id::new_v4(),
        sheet_id,
        vertices: points.iter().map(|&(x, y)| Point::new(x, y)).collect(),
        width_um: Some(300),
        color: None,
    }
}

#[test]
fn inline_handle_is_not_a_junction_and_attachment_is_atomic() {
    let mut s = fixture::empty_project("Cross");
    let sheet_id = s.schematic.sheets[0].id;
    s.schematic.wires = vec![
        wire(sheet_id, &[(0, 10), (10, 10), (20, 10)]),
        wire(sheet_id, &[(10, 0), (10, 20)]),
    ];
    assert_eq!(compile(&s).len(), 2);
    assert!(schematic_junctions(&s).is_empty());
    let mut old = s.clone();
    old.manifest.extensions.clear();
    assert_eq!(compile(&old).len(), 1);
    let mut e = Engine::new(s);
    let attach = Command::PlaceNetLabel {
        sheet_id,
        position: at(10, 10),
        name: "Alias".into(),
    };
    assert!(e.execute(e.revision(), attach.clone()).is_err());
    assert!(e.undo_tip().is_none());
    let tx = e
        .execute(
            e.revision(),
            Command::PlaceJunction {
                sheet_id,
                position: at(10, 10),
            },
        )
        .unwrap();
    assert_eq!(compile(e.snapshot()).len(), 1);
    let delete = Command::DeleteJunction {
        junction_id: tx.changed_object_ids[0],
    };
    let undo = e
        .execute(e.revision(), delete.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    assert_eq!(compile(e.snapshot()).len(), 2);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: undo,
        },
    )
    .unwrap();
    e.execute(e.revision(), attach).unwrap();
    assert!(e.execute(e.revision(), delete).is_err());
}
#[test]
fn scoped_aliases_and_styles_survive_native_roundtrip() {
    for modern in [false, true] {
        let mut s = fixture::empty_project("Scope");
        if !modern {
            s.manifest.extensions.clear()
        }
        let page = &mut s.schematic.sheets[0];
        let sheet_id = page.id;
        page.page.appearance.paper = Some([219, 244, 245]);
        page.page.appearance.font_percent = Some(115);
        s.schematic.wires = (1..=3)
            .map(|i| wire(sheet_id, &[(10, i * 10), (20, i * 10)]))
            .collect();
        let mut e = Engine::new(s);
        for (y, name) in [(10, "AGND"), (20, "agnd")] {
            e.execute(
                e.revision(),
                Command::PlaceStyledLabel {
                    sheet_id,
                    position: at(10, y),
                    name: name.into(),
                    style: LabelStyle {
                        rotation: 270,
                        overline: true,
                        ..Default::default()
                    },
                },
            )
            .unwrap();
        }
        e.execute(
            e.revision(),
            Command::PlacePowerPort {
                mirrored: false,
                hide_name: false,
                sheet_id,
                position: at(10, 30),
                style: PowerStyle::AnalogGround,
                rotation: 0,
                name: Some("AGND".into()),
            },
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Scope.edaproj");
        eda_format::project_io::save_all(&file, e.snapshot()).unwrap();
        let s = eda_format::project_io::load_project(&file).unwrap();
        assert_eq!(s.schematic, e.snapshot().schematic);
        let wires = &s.schematic.wires;
        let net = compile(&s)
            .into_iter()
            .find(|n| n.drawing_ids.contains(&wires[0].id))
            .unwrap();
        assert_eq!(net.names.len(), 1);
        assert_eq!(net.drawing_ids.contains(&wires[1].id), modern);
        assert_eq!(net.drawing_ids.contains(&wires[2].id), !modern);
        assert_eq!(connected_drawing(&s, wires[0].id).len(), 2);
    }
}
#[test]
fn branch_handles_and_clipped_cuts_keep_wire_identity() {
    let mut s = fixture::empty_project("Cut");
    let sheet_id = s.schematic.sheets[0].id;
    let trunk = wire(sheet_id, &[(0, 0), (100, 100)]);
    let id = trunk.id;
    s.schematic.wires.push(trunk);
    let mut e = Engine::new(s);
    let stale = e.revision();
    e.execute(
        stale,
        Command::PlaceBranchedWire {
            sheet_id,
            vertices: vec![at(50, 50), at(50, 90)],
        },
    )
    .unwrap();
    let s = e.snapshot();
    assert_eq!(s.schematic.wires[0].vertices.len(), 3);
    let span = wire_edit::segments(s, &s.schematic.wires[0])[0];
    let center = Point::new(25, 25);
    let cut = |length| Command::CutWire {
        span,
        center,
        length: Some(length),
    };
    assert!(e.execute(stale, cut(20)).is_err());
    let tx = e
        .execute(e.revision(), cut(20))
        .unwrap()
        .transaction_id
        .unwrap();
    let wires = &e.snapshot().schematic.wires;
    assert_eq!(wires.len(), 3);
    assert_eq!(wires[0].id, id);
    assert_eq!(wires[2].width_um, Some(300));
    assert_eq!(
        wire_edit::gap(span, center, Some(20)),
        Some((wires[0].vertices[1], wires[2].vertices[0]))
    );
    assert_eq!(compile(e.snapshot()).len(), 2);
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    e.execute(e.revision(), cut(200)).unwrap();
    assert_eq!(
        e.snapshot().schematic.wires[0].vertices,
        vec![Point::new(50, 50), Point::new(100, 100)]
    );
    assert_eq!(compile(e.snapshot()).len(), 1);
}

#[test]
fn angled_gap_keeps_exact_line_and_distant_label() {
    let mut s = fixture::empty_project("Slope");
    let sheet_id = s.schematic.sheets[0].id;
    let w = wire(sheet_id, &[(0, 0), (30_000_000, 10_000_000)]);
    let id = w.id;
    s.schematic.wires.push(w);
    let mut e = Engine::new(s);
    let label = e
        .execute(
            e.revision(),
            Command::PlaceNetLabel {
                sheet_id,
                name: "KEEP".into(),
                position: at(3_000_000, 1_000_000),
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let s = e.snapshot();
    let span = wire_edit::segments(s, &s.schematic.wires[0])[0];
    let center = Point::new(15_000_000, 5_000_000);
    let length = Some(393700);
    let (a, b) = wire_edit::preview_gap(s, span, center, length).unwrap();
    assert_eq!(a.x, 3 * a.y);
    assert_eq!(b.x, 3 * b.y);
    let sparse = wire_edit::Span {
        b: Point::new(30_000_001, 10_000_000),
        ..span
    };
    assert!(wire_edit::gap(sparse, center, length).is_none());
    e.execute(
        e.revision(),
        Command::CutWire {
            span,
            center,
            length,
        },
    )
    .unwrap();
    let s = e.snapshot();
    assert!(connected_drawing(s, id).contains(&label));
    assert_eq!(s.schematic.wires[0].vertices, [span.a, a]);
    assert_eq!(s.schematic.wires[1].vertices, [b, span.b]);
}

fn crossing(handle: bool) -> Engine {
    let mut s = fixture::empty_project("X");
    let sheet = s.schematic.sheets[0].id;
    let mut horizontal = wire(sheet, &[(0, 0), (30_000_000, 0)]);
    if handle {
        horizontal.vertices.insert(1, Point::new(15_000_000, 0));
    }
    s.schematic.wires = vec![
        horizontal,
        wire(
            sheet,
            &[(15_000_000, -10_000_000), (15_000_000, 10_000_000)],
        ),
    ];
    Engine::new(s)
}

#[test]
fn cut_and_delete_cannot_end_on_bare_crossings() {
    for handle in [false, true] {
        let mut e = crossing(handle);
        let s = e.snapshot();
        let wire = &s.schematic.wires[0];
        let span = wire_edit::segments(s, wire)[0];
        let center = Point::new(15_500_000, 0);
        let length = (!handle).then_some(1_000_000);
        assert!(wire_edit::preview_gap(s, span, center, length).is_err());
        let alternative = if handle {
            Command::DeleteWireSegments {
                segments: vec![span],
            }
        } else {
            Command::BreakWire {
                wire_id: wire.id,
                segment_index: 0,
                position: at(center.x, center.y),
                half_gap_native: 500_000,
            }
        };
        let rev = e.revision();
        for cmd in [
            alternative,
            Command::CutWire {
                span,
                center,
                length,
            },
        ] {
            assert!(
                e.execute(rev, cmd)
                    .unwrap_err()
                    .to_string()
                    .contains("crossing")
            );
            assert_eq!(e.revision(), rev);
            assert!(e.undo_tip().is_none());
            assert_eq!(compile(e.snapshot()).len(), 2);
        }
    }
}

#[test]
fn indexed_label_or_port_cannot_grant_scalar_contact_at_crossing() {
    for port in [false, true] {
        let mut e = crossing(false);
        let sheet_id = e.snapshot().schematic.sheets[0].id;
        let position = at(15_000_000, 0);
        let name = "D[0..3]".to_owned();
        let cmd = if port {
            Command::PlaceSheetTerminal {
                owner: sheet_id,
                position: position.clone(),
                name,
                io: eda_model::schematic::PortDirection::Input,
                facing: None,
            }
        } else {
            Command::PlaceNetLabel {
                sheet_id,
                position: position.clone(),
                name,
            }
        };
        let id = e.execute(e.revision(), cmd).unwrap().changed_object_ids[0];
        let rev = e.revision();
        assert_eq!(compile(e.snapshot()).len(), 2);
        let cmd = if port {
            Command::PlaceNetLabel {
                sheet_id,
                position,
                name: "NEW".into(),
            }
        } else {
            Command::SetNetLabel {
                label_id: id,
                name: Some("KEEP".into()),
                position: None,
            }
        };
        let error = e.execute(rev, cmd).unwrap_err();
        assert_eq!(error.code(), "WireEdit");
        assert!(error.to_string().starts_with("Ambiguous crossing"));
        assert_eq!(e.revision(), rev);
        assert_eq!(compile(e.snapshot()).len(), 2);
    }
}

#[test]
fn native_pin_name_counts_distinct_visible_package_contacts() {
    let mut s = fixture::empty_project("Contact");
    let mut a = fixture::power_io().schematic.components[0].clone();
    let symbol = &mut s.symbols.symbols[0];
    symbol.pins.truncate(1);
    let pin = &mut symbol.pins[0];
    pin.hidden = false;
    pin.hidden_net = None;
    pin.number = "1".into();
    a.symbol_id = symbol.id;
    a.sheet_id = s.schematic.sheets[0].id;
    a.designator = "P1".into();
    a.package_id = Some(Id::new_v4());
    let mut b = a.clone();
    b.id = Id::new_v4();
    b.designator = "P2".into();
    s.schematic.components = vec![a, b];
    let names = |s: &eda_model::ProjectState| {
        let mut nets = compile(s);
        assert_eq!(nets.len(), 1);
        nets.pop().unwrap().names
    };
    assert!(names(&s).is_empty());
    s.schematic.components[1].package_id = None;
    assert_eq!(names(&s), ["NetP1_1"]);
    s.schematic.components[0].designator = "P3".into();
    assert_eq!(names(&s), ["NetP2_1"]);
}

#[path = "support/bus.rs"]
mod fixture;
use eda_engine::{
    Command, Engine, bus, checks, connectivity, eco,
    planning::batch,
    schematic_selection::{Block, Transform, reposition},
};
use eda_model::{stack::native_um as u, *};
use fixture::build;
fn reopen(s: &ProjectState) -> ProjectState {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Signals.edaproj");
    eda_format::project_io::save_all(&path, s).unwrap();
    let r = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(s.pcb, r.pcb);
    assert_eq!(s.schematic, r.schematic);
    r
}
#[test]
fn hierarchy_routes_only_individual_members() {
    let s = reopen(&build());
    let nets = connectivity::compile(&s);
    assert_eq!(nets.len(), 4, "{nets:?}");
    for i in 0..4 {
        let net = nets.iter().find(|n| n.names == [format!("D{i}")]).unwrap();
        assert_eq!(net.pins.len(), 2);
    }
    let findings = checks::erc(&s);
    assert!(findings.is_empty(), "{findings:?}");
    let mut e = Engine::new(s);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let req = batch::Request {
        layers: vec![Layer::TopCopper],
        max_vias: 0,
        ..Default::default()
    };
    let report = batch::review(e.snapshot(), &req, || true, |_| {}).unwrap();
    assert_eq!(report.completed, 4);
    e.execute(e.revision(), report.command()).unwrap();
    assert!(checks::drc(&reopen(e.snapshot())).is_empty());
}
#[test]
fn bus_diagnostics() {
    let prefixed = bus::parse("D2[0..7]").unwrap();
    for i in 20..=27 {
        assert!(prefixed.contains(&format!("D{i}")))
    }
    assert!(!prefixed.contains("D2"));
    assert!(bus::parse("D[7..0]").unwrap().contains("D4"));
    for name in ["[0..2]", "D[2..]", "D[2..-1]", "D[0..65536]"] {
        assert!(bus::parse(name).is_none())
    }
    let mut s = build();
    assert!(!checks::erc(&s).iter().any(|f| f.rule_id == "ERC_BUS"));
    s.schematic.labels[0].name = "D4".into();
    let mut l = s.schematic.labels[4].clone();
    l.id = Id::new_v4();
    l.name = "D[3..0]".into();
    s.schematic.labels.push(l);
    let f = checks::erc(&s);
    assert!(
        f.iter()
            .any(|v| v.rule_id == "ERC_BUS" && v.explanation.contains("D4"))
    );
    assert!(f.iter().any(|v| v.rule_id == "ERC_BUS_ORDER"));
    let mut s = build();
    s.schematic.sheets[1].ports[0].name = "D[3..0]".into();
    assert_eq!(connectivity::compile(&s).len(), 8);
    assert!(checks::erc(&s).iter().any(|v| v.rule_id == "ERC_BUS"));
}
#[test]
fn move_copy_delete() {
    let mut s = build();
    let page = &s.schematic.sheets[0];
    let sheet = page.id;
    let id = page.buses[0].id;
    let t = Transform {
        anchor: Point::default(),
        destination: Point::new(u(2000), 0),
        rotation: 0,
    };
    reposition(&mut s, &[id], t, true).unwrap();
    assert_eq!(s.schematic.labels[4].position.x, u(127000));
    assert_eq!(connectivity::compile(&s).len(), 4);
    assert!(checks::erc(&s).is_empty());
    assert_eq!(s.schematic.sheets[0].buses.len(), 5);
    let ids = Block::capture(&s, &[id])
        .unwrap()
        .paste(&mut s, sheet, t, false)
        .unwrap();
    assert_ne!(ids[0], id);
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::DeleteSchematicSelection { object_ids: ids },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.sheets[0].buses.len(), 5);
}

#[test]
fn two_entries_can_share_a_bus_tip_without_shorting_their_wires() {
    let mut s = build();
    let page = &mut s.schematic.sheets[0];
    let common = page.buses[1].vertices[0];
    page.buses[2].vertices[0] = common;
    assert!(page.buses[2].valid());
    assert_eq!(connectivity::compile(&s).len(), 4);
    assert!(checks::erc(&s).is_empty());
    // Replace entries by bare wires ending at that same tip. This IS a short.
    s.schematic.sheets[0].buses.drain(1..=2);
    for w in &mut s.schematic.wires[..2] {
        w.vertices.push(common)
    }
    assert_eq!(connectivity::compile(&s).len(), 5); // Short stays local. The child has two open nets.
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_MULTIPLE_NET_NAMES")
    );
}

#[test]
fn bus_crossings_tees_and_scalar_crossings() {
    let mut s = build();
    let page = &mut s.schematic.sheets[0];
    let mut other = page.buses[0].clone();
    other.id = Id::new_v4();
    let p = |x| Point::new(u(x), u(95000));
    other.vertices = vec![p(110000), p(135000)];
    page.buses.push(other);
    let mut l = s.schematic.labels[4].clone();
    l.id = Id::new_v4();
    l.name = "Q[2..1]".into();
    l.position = p(110000);
    s.schematic.labels.push(l);
    assert!(checks::erc(&s).is_empty());
    s.schematic.sheets[0].buses.last_mut().unwrap().vertices[1] = p(125000);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.explanation.contains("Conflicting bus ranges"))
    );
    let mut s = build();
    s.schematic.sheets[0].buses[1].vertices[0].x += u(1000);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.explanation.contains("Connect the entry"))
    );
    assert_eq!(connectivity::compile(&s).len(), 5);
}

#[test]
fn global_range_connects_across_pages_only_when_both_sides_opt_in() {
    let mut s = build();
    s.schematic.sheets[0].symbols[0].entries.clear();
    s.schematic.sheets[1].ports.clear();
    s.schematic.labels[4].global = true;
    assert_eq!(connectivity::compile(&s).len(), 8);
    s.schematic.labels[5].global = true;
    assert_eq!(connectivity::compile(&s).len(), 4);
}

#[test]
fn direct_taps_follow_the_trunk_and_never_connect_a_crossing() {
    let mut s = build();
    let page = &s.schematic.sheets[1];
    let id = page.buses[0].id;
    let port = page.ports[0].id;
    let t = Transform {
        anchor: Point::default(),
        destination: Point::new(-u(4000), 0),
        rotation: 0,
    };
    reposition(&mut s, &[id], t, true).unwrap();
    assert!(checks::erc(&s).is_empty());
    reposition(&mut s, &[port], t, true).unwrap();
    assert!(checks::erc(&s).is_empty());
    let p = s.schematic.sheets[1].buses[0].vertices[0];
    let wire = &mut s.schematic.wires[4];
    wire.vertices[0].x = p.x - u(10000);
    assert_eq!(connectivity::compile(&s).len(), 5);
}

#[test]
fn fresh_board_eco_creates_only_scalar_nets() {
    let mut s = build();
    s.pcb.components.clear();
    s.pcb.pads.clear();
    s.pcb.nets.clear();
    let mut e = Engine::new(s);
    let proposal = eco::propose(e.snapshot(), e.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    let s = reopen(e.snapshot());
    assert_eq!(s.pcb.components.len(), 2);
    assert_eq!(s.pcb.nets.len(), 4);
    for i in 0..4 {
        assert!(s.pcb.nets.iter().any(|n| n.name == format!("D{i}")))
    }
    assert!(eco::propose(&s, e.revision()).rows.is_empty());
}

#[test]
fn local_demo_connects_visible_numbered_pins_and_survives_drag() {
    let mut s = reopen(&fixture::local());
    assert_eq!(s.schematic.sheets.len(), 1);
    for c in &s.schematic.components {
        let symbol = s
            .symbols
            .symbols
            .iter()
            .find(|sym| sym.id == c.symbol_id)
            .unwrap();
        for pin in &symbol.pins {
            assert!(!pin.hidden);
            assert!(symbol.artwork.iter().any(|g| !g.filled
                && g.vertices == [pin.position, Point::new(2_000_000, pin.position.y)]));
        }
    }
    for id in [
        s.schematic.components[0].id,
        s.schematic.components[1].id,
        s.schematic.sheets[0].buses[0].id,
    ] {
        for dx in [1_000_000, -1_000_000] {
            reposition(
                &mut s,
                &[id],
                Transform {
                    anchor: Point::default(),
                    destination: Point::new(dx, dx),
                    rotation: 0,
                },
                true,
            )
            .unwrap();
            assert!(checks::erc(&s).is_empty());
            assert_eq!(connectivity::compile(&s).len(), 4);
        }
        assert!(s.schematic.wires.iter().all(|w| w.vertices.len() == 2));
    }
    let e = Engine::new(reopen(&s));
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn repeated_receiver_drags_refit_only_the_free_bus_lead() {
    let mut s = build();
    let receiver = &s.schematic.sheets[0].symbols[0];
    let (id, start) = (receiver.id, receiver.position);
    let original = s.schematic.sheets[0].buses.clone();
    assert!(start.x > original[1].vertices[0].x);
    let wires = s.schematic.wires.clone();
    for (x, y) in [(12, 6), (-7, -5), (4, 12), (-5, 1), (0, 0)] {
        let dest = Point::new(start.x + x * u(1000), start.y + y * u(1000));
        eda_engine::hierarchy::set_geometry(&mut s, id, dest, None).unwrap();
        let page = &s.schematic.sheets[0];
        assert_eq!(page.buses[1..], original[1..]);
        assert_eq!(page.buses[0].id, original[0].id);
        assert!(
            page.buses[0].vertices.len() <= 5,
            "{:?}",
            page.buses[0].vertices
        );
        assert_eq!(
            page.buses[0].vertices[0],
            page.symbols[0].entries[0].position
        );
        assert_eq!(s.schematic.wires, wires);
        assert!(checks::erc(&s).is_empty());
        s = reopen(&s);
    }
    assert_eq!(s.schematic.sheets[0].buses, original);
}

#[test]
fn drag_consumes_old_extensions_but_stops_at_a_tee() {
    let mut s = build();
    let receiver = &s.schematic.sheets[0].symbols[0];
    let (id, start) = (receiver.id, receiver.position);
    let page = &mut s.schematic.sheets[0];
    let base = page.buses[0].clone();
    let tee = Point::new(u(135000), u(78000));
    let branch = eda_model::schematic::Bus {
        id: Id::new_v4(),
        vertices: vec![tee, Point::new(tee.x, u(70000))],
        ..base.clone()
    };
    page.buses.push(branch.clone());
    for x in [3, 7, 12] {
        eda_engine::hierarchy::set_geometry_with_options(
            &mut s,
            id,
            Point::new(start.x + x * u(1000), start.y),
            None,
            false,
        )
        .unwrap();
    }
    assert_eq!(s.schematic.sheets[0].buses.len(), 9);
    eda_engine::hierarchy::set_geometry(&mut s, id, Point::new(start.x, start.y - u(8000)), None)
        .unwrap();
    let page = &s.schematic.sheets[0];
    assert_eq!(page.buses.len(), 6);
    assert_eq!(page.buses[5], branch);
    assert!(bus::hit(&page.buses[0], tee));
    assert!(
        page.buses[0].vertices.ends_with(&base.vertices[1..]),
        "{:?}",
        page.buses[0].vertices
    );
    assert_eq!(page.buses[0].id, base.id);
    assert!(checks::erc(&s).is_empty());
}

#[test]
fn original_demo_vertical_trunk_returns_to_one_segment() {
    let mut s = build();
    let page = &mut s.schematic.sheets[0];
    page.buses[0].vertices.remove(0);
    let receiver = &mut page.symbols[0];
    receiver.position.x = u(125000);
    receiver.entries[0].position.x = u(125000);
    let (id, start) = (receiver.id, receiver.position);
    let original = page.buses.clone();
    for (dx, dy) in [(20, 0), (27, 9), (12, -9), (14, 4), (0, 0)] {
        eda_engine::hierarchy::set_geometry(
            &mut s,
            id,
            Point::new(start.x + dx * u(1000), start.y + dy * u(1000)),
            None,
        )
        .unwrap();
        assert_eq!(s.schematic.sheets[0].buses.len(), 5);
        assert!(checks::erc(&s).is_empty());
    }
    assert_eq!(s.schematic.sheets[0].buses, original);
}

#[test]
fn connector_bends_stagger_and_reverse_as_a_group() {
    for side in [0, 1] {
        let mut s = fixture::local();
        for wire in s.schematic.wires.iter_mut().step_by(2) {
            wire.vertices.reverse();
        }
        let part = s.schematic.components[side].clone();
        let original = s.schematic.clone();
        for dy in [
            1, 196_850, 1_200_000, 1_999_999, 2_000_000, 2_400_000, 6_200_000, -2_400_000,
            -1_200_000, 0,
        ] {
            eda_engine::commands::move_schematic_component_with_grid(
                &mut s,
                part.id,
                Point::new(part.position.x, part.position.y + dy),
                0,
                196850,
            )
            .unwrap();
            s = reopen(&s);
            assert_eq!(s.schematic.wires.len(), 8);
            assert_eq!(
                s.schematic.wires[4 * (1 - side)..4 * (1 - side) + 4],
                original.wires[4 * (1 - side)..4 * (1 - side) + 4]
            );
            let mut bends = Vec::new();
            for w in &s.schematic.wires[4 * side..4 * side + 4] {
                if dy == 0 {
                    assert_eq!(w.vertices.len(), 2);
                    continue;
                }
                assert_eq!(w.vertices.len(), 4);
                assert_eq!(w.vertices[1].x, w.vertices[2].x);
                bends.push(w.vertices[1].x);
            }
            if dy != 0 {
                let gap = bends[1] - bends[0];
                assert!(
                    bends.windows(2).all(|p| p[1] - p[0] == gap),
                    "{side} {dy} {bends:?}"
                );
                assert!(gap.abs() >= 196_850);
                assert_eq!(
                    gap.signum(),
                    if side == 0 { dy.signum() } else { -dy.signum() },
                    "{bends:?}"
                );
            }
            assert_eq!(s.schematic.labels, original.labels);
            assert_eq!(s.schematic.sheets[0].buses, original.sheets[0].buses);
            assert!(checks::erc(&s).is_empty());
        }
        assert_eq!(s.schematic.wires, original.wires);
    }
}

#[test]
fn moving_connector_then_bus_carries_member_labels_to_straight_wires() {
    for side in [0, 1] {
        let mut s = fixture::local();
        let part = s.schematic.components[side].clone();
        let original = s.schematic.clone();
        let delta = Point::new(0, -8 * 196850);
        eda_engine::commands::move_schematic_component_with_grid(
            &mut s,
            part.id,
            Point::new(part.position.x, part.position.y + delta.y),
            0,
            196850,
        )
        .unwrap();
        s = reopen(&s);
        let trunk = s.schematic.sheets[0].buses[0].id;
        reposition(
            &mut s,
            &[trunk],
            Transform {
                anchor: Point::default(),
                destination: delta,
                rotation: 0,
            },
            true,
        )
        .unwrap();
        for i in 4 * side..4 * side + 4 {
            let mut expected = original.wires[i].clone();
            for point in &mut expected.vertices {
                point.y += delta.y;
            }
            assert_eq!(s.schematic.wires[i], expected);
            let mut label = original.labels[if i < 4 { i } else { i + 1 }].clone();
            label.position.y += delta.y;
            assert!(s.schematic.labels.contains(&label));
        }
        let e = Engine::new(reopen(&s));
        assert!(checks::erc(e.snapshot()).is_empty());
        assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    }
}

#[test]
fn moving_the_trunk_through_alignment_never_routes_via_old_labels() {
    let mut s = fixture::local();
    let part = s.schematic.components[0].clone();
    let trunk = s.schematic.sheets[0].buses[0].id;
    let step = 196850;
    eda_engine::commands::move_schematic_component_with_grid(
        &mut s,
        part.id,
        Point::new(part.position.x, part.position.y + 8 * step),
        0,
        step,
    )
    .unwrap();
    let mut prior = 0;
    for offset in [2, 4, 7, 8, 9, 14, 10, 8, 3, -2, 0] {
        reposition(
            &mut s,
            &[trunk],
            Transform {
                anchor: Point::default(),
                destination: Point::new(0, (offset - prior) * step),
                rotation: 0,
            },
            true,
        )
        .unwrap();
        prior = offset;
        for (i, w) in s.schematic.wires.iter().enumerate() {
            let label = &s.schematic.labels[if i < 4 { i } else { i + 1 }];
            let v = &w.vertices;
            assert_eq!(
                v.len(),
                if v[0].y == v.last().unwrap().y { 2 } else { 4 },
                "{offset} {i} {v:?}"
            );
            assert!(v.windows(2).any(|e| e[0].y == label.position.y
                && e[1].y == label.position.y
                && (e[0].x.min(e[1].x)..=e[0].x.max(e[1].x)).contains(&label.position.x)));
        }
        assert!(checks::erc(&s).is_empty());
    }
}

#[test]
fn dragging_whole_member_keeps_entry_connected_through_extensions() {
    for bent in [false, true] {
        let mut s = fixture::local();
        let w = &mut s.schematic.wires[0];
        if bent {
            let [a, b] = [w.vertices[0], w.vertices[1]];
            let x = a.x + 1_000_000;
            w.vertices = vec![
                a,
                Point::new(x, a.y),
                Point::new(x, a.y - 500_000),
                Point::new(x + 1_000_000, a.y - 500_000),
                Point::new(x + 1_000_000, a.y),
                b,
            ];
        }
        let orig = w.clone();
        let old = s.schematic.labels[0].position;
        let pin_ids = |state: &ProjectState| {
            let mut nets = connectivity::compile(state)
                .into_iter()
                .map(|n| {
                    let mut pins: Vec<_> = n
                        .pins
                        .iter()
                        .map(|p| (p.component_id, p.symbol_pin_id))
                        .collect();
                    pins.sort();
                    (n.names, pins)
                })
                .collect::<Vec<_>>();
            nets.sort();
            nets
        };
        let members = pin_ids(&s);
        let t = Transform {
            anchor: Point::default(),
            destination: Point::new(0, -984250),
            rotation: 0,
        };
        reposition(&mut s, &[orig.id], t, true).unwrap();
        let s = reopen(&s);
        assert_eq!(pin_ids(&s), members);
        assert_eq!(s.schematic.wires.len(), 10);
        let island = connectivity::connected_drawing(&s, orig.id);
        assert!(island.contains(&s.schematic.labels[0].id));
        assert!(
            s.schematic.wires[8..]
                .iter()
                .all(|w| island.contains(&w.id))
        );
        assert!(
            s.schematic.wires[8..]
                .iter()
                .any(|w| w.vertices.contains(orig.vertices.last().unwrap()))
        );
        assert_eq!(
            s.schematic.wires[0].vertices,
            orig.vertices
                .iter()
                .map(|p| Point::new(p.x, p.y - 984250))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            s.schematic.labels[0].position,
            Point::new(old.x, old.y - 984250)
        );
        assert_eq!(connectivity::compile(&s).len(), 4);
        assert!(checks::erc(&s).is_empty());
        let e = Engine::new(s);
        assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    }
}

#[test]
fn whole_wire_drag_allows_sliding_past_its_entry_but_rejects_shorting_members() {
    let mut s = fixture::local();
    let id = s.schematic.wires[0].id;

    let shift = |x, y| Transform {
        anchor: Point::default(),
        destination: Point::new(x, y),
        rotation: 0,
    };
    let pitch = s.schematic.wires[1].vertices[0].y - s.schematic.wires[0].vertices[0].y;
    let command = |x, y| Command::RepositionSchematicSelection {
        object_ids: vec![id],
        transform: shift(x, y),
        keep_connections: true,
    };
    let mut trial = s.clone();
    reposition(&mut trial, &[id], shift(196850, 0), true).unwrap();
    assert_eq!(trial.schematic.wires.len(), 9);
    let original = s.schematic.wires[0].vertices.clone();
    let mut e = Engine::new(s.clone());
    let transaction_id = e
        .execute(e.revision(), command(196850, 0))
        .unwrap()
        .transaction_id
        .unwrap();
    let mut moved = e.snapshot().schematic.clone();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    let revision = e.revision();
    let before = e.snapshot().clone();
    assert_eq!(
        e.execute(revision, command(0, pitch)),
        Err(eda_engine::EngineError::ConnectivityChanged)
    );
    assert_eq!(e.revision(), revision);
    assert_eq!(e.snapshot(), &before);
    e.execute(revision, Command::Redo { transaction_id })
        .unwrap();
    s = reopen(e.snapshot());
    moved.revision = s.schematic.revision;
    assert_eq!(s.schematic, moved);
    // Command cleanup coalesces the inline extension with its parent.
    assert_eq!(s.schematic.wires.len(), 8);
    let lead = s.schematic.wires.iter().find(|w| w.id == id).unwrap();
    let mut end = original[1];
    end.x += 196850;
    assert_eq!(lead.vertices, [original[0], end]);
    assert!(checks::erc(&s).is_empty());
    assert!(eco::propose(&s, e.revision()).rows.is_empty());
    assert_eq!(connectivity::compile(&s).len(), 4);
}

#[test]
fn scalar_terminal_and_child_reference_faults_are_independent() {
    let mut s = build();
    let has = |s: &ProjectState, key: &str| checks::erc(s).iter().any(|f| f.rule_id == key);
    let original = s.schematic.sheets[1].ports[0].name.clone();
    s.schematic.sheets[1].ports[0].name = "D0".into();
    assert!(has(&s, "ERC_BUS_SCALAR"));
    s.schematic.sheets[1].ports[0].name = original;
    assert!(!has(&s, "ERC_BUS_SCALAR"));
    let root = s.schematic.sheets[0].id;
    let child = s.schematic.sheets[0].symbols[0].child;
    for target in [root, Id::new_v4()] {
        s.schematic.sheets[0].symbols[0].child = target;
        assert!(has(&s, "ERC_SHEET_REFERENCE"));
    }
    s.schematic.sheets[0].symbols[0].child = child;
    assert!(checks::erc(&s).is_empty());
}

fn spi() -> ProjectState {
    let mut s = build();
    let declaration = "@SPI1:SPI{MOSI,MISO,SCLK,CS}";
    let map = |name: &str| match name {
        "D[0..3]" => declaration.to_owned(),
        "D0" => "MOSI".into(),
        "D1" => "MISO".into(),
        "D2" => "SCLK".into(),
        "D3" => "CS".into(),
        _ => name.into(),
    };
    for label in &mut s.schematic.labels {
        label.name = map(&label.name);
    }
    for page in &mut s.schematic.sheets {
        for t in page
            .ports
            .iter_mut()
            .chain(page.symbols.iter_mut().flat_map(|p| &mut p.entries))
        {
            t.name = map(&t.name);
        }
    }
    for n in &mut s.pcb.nets {
        n.name = map(&n.name);
    }
    s
}

#[test]
fn typed_harness_links_only_declared_members_across_pages() {
    let declaration = "@SPI1:SPI{MOSI,MISO,SCLK,CS}";
    let mut s = reopen(&spi());
    assert_eq!(checks::erc(&s), []);
    let nets = connectivity::compile(&s);
    assert_eq!(nets.len(), 4);
    for name in ["MOSI", "MISO", "SCLK", "CS"] {
        assert!(nets.iter().any(|n| n.names == [name] && n.pins.len() == 2));
    }
    let e = Engine::new(s.clone());
    assert!(eco::propose(&s, e.revision()).rows.is_empty());
    assert!(bus::parse("@SPI1:SPI{A,a}").is_none());
    s.schematic
        .labels
        .iter_mut()
        .find(|l| l.name == declaration)
        .unwrap()
        .name = "@SPI1:SPI{MOSI,MISO,SCLK,RESET}".into();
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_BUS" && f.explanation.contains("Inconsistent harness"))
    );
    assert!(connectivity::compile(&s).iter().all(|n| n.pins.len() <= 1));
}

#[test]
fn scalar_slide_preserves_entry_on_wire_interior() {
    let mut s = build();
    let wire = &mut s.schematic.wires[0];
    wire.vertices[1].x += 500_000;
    let end = wire.vertices[1];
    let cmd = Command::MoveSchematicWireSegment {
        wire_id: wire.id,
        segment_index: 0,
        target: eda_engine::Coordinate {
            x: end.x.to_string(),
            y: (end.y + 200_000).to_string(),
            unit: Unit::Native,
        },
    };
    let mut e = Engine::new(s.clone());
    let revision = e.revision();
    assert!(e.execute(revision, cmd).is_err());
    assert_eq!(e.revision(), revision);
    assert_eq!(e.snapshot(), &s);
}

#[test]
fn scalar_cuts_cannot_expose_new_direct_bus_taps() {
    let mut s = build();
    let x = s.schematic.sheets[0].buses[0].vertices[1].x;
    s.schematic.sheets[0].buses.remove(1);
    let w = &mut s.schematic.wires[0];
    let wire_id = w.id;
    let y = w.vertices[0].y;
    w.vertices[1].x = x + 500_000;
    let center = Point::new(x + 100_000, y);
    let span = eda_engine::wire_edit::segments(&s, &s.schematic.wires[0])[0];
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    for cmd in [
        Command::CutWire {
            span,
            center,
            length: Some(200_000),
        },
        Command::BreakWire {
            wire_id,
            segment_index: 0,
            position: eda_engine::Coordinate {
                x: center.x.to_string(),
                y: y.to_string(),
                unit: Unit::Native,
            },
            half_gap_native: 100_000,
        },
    ] {
        assert!(e.execute(rev, cmd).is_err());
        assert_eq!(e.revision(), rev);
        assert_eq!(e.snapshot(), &s);
    }
    e.execute(
        rev,
        Command::CutWire {
            span,
            center,
            length: Some(100_000),
        },
    )
    .unwrap();
    s.schematic.wires[0].vertices.insert(1, Point::new(x, y));
    let spans = eda_engine::wire_edit::segments(&s, &s.schematic.wires[0]);
    let mut e = Engine::new(s.clone());
    assert!(
        e.execute(
            e.revision(),
            Command::DeleteWireSegments {
                segments: vec![spans[1]]
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &s);
    e.execute(
        e.revision(),
        Command::DeleteWireSegments { segments: spans },
    )
    .unwrap();
}

#[test]
fn connected_drag_cannot_add_a_new_direct_bus_member() {
    let mut s = fixture::local();
    let mut w = s.schematic.wires[0].clone();
    w.id = Id::new_v4();
    w.vertices = vec![
        Point::new(u(131000), u(110000)),
        Point::new(u(131000), u(115000)),
    ];
    let mut l = s.schematic.labels[0].clone();
    l.id = Id::new_v4();
    l.position = Point::new(u(131000), u(112000));
    let id = w.id;
    let dy = s.schematic.sheets[0].buses[0].vertices[2].y - w.vertices[0].y;
    s.schematic.wires.push(w);
    s.schematic.labels.push(l);
    for named in [true, false] {
        if !named {
            s.schematic.labels.pop();
        }
        let before = s.clone();
        assert_eq!(
            reposition(
                &mut s,
                &[id],
                Transform {
                    anchor: Point::default(),
                    destination: Point::new(0, dy),
                    rotation: 0
                },
                true
            ),
            Err(eda_engine::EngineError::ConnectivityChanged)
        );
        assert_eq!(s, before);
    }
}

#[test]
fn a_direct_tap_must_not_duplicate_an_existing_diagonal_entry() {
    let s = fixture::local();
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert_eq!(
        e.execute(
            rev,
            Command::RepositionSchematicSelection {
                object_ids: vec![s.schematic.wires[1].id],
                transform: Transform {
                    anchor: Point::default(),
                    destination: Point::new(1_000_000, 0),
                    rotation: 0
                },
                keep_connections: true,
            }
        ),
        Err(eda_engine::EngineError::ConnectivityChanged)
    );
    assert_eq!(e.revision(), rev);
    assert_eq!(e.snapshot(), &s);
}

#[test]
fn color_linked_buses_and_override_one_member() {
    use eda_engine::appearance::{Edit, resolved};
    let s = build();
    let trunk = s.schematic.sheets[0].buses[0].id;
    let label = s.schematic.labels[4].id;
    let wires: Vec<_> = s.schematic.wires.iter().map(|w| w.id).collect();
    let mut e = Engine::new(s);
    let paint = |wire_id, color| Command::SetSchematicAppearance {
        edits: vec![Edit::Net { wire_id, color }],
    };
    e.execute(e.revision(), paint(wires[0], Some([1; 3])))
        .unwrap();
    e.execute(e.revision(), paint(label, Some([2; 3]))).unwrap();
    e.execute(e.revision(), paint(wires[1], Some([3; 3])))
        .unwrap();
    let restored = reopen(e.snapshot());
    let colors = resolved(&restored);
    for page in &restored.schematic.sheets {
        for b in &page.buses {
            assert_eq!(colors[&b.id], [2; 3])
        }
        for t in page
            .ports
            .iter()
            .chain(page.symbols.iter().flat_map(|sym| &sym.entries))
        {
            assert_eq!(colors[&t.id], [2; 3])
        }
    }
    for (i, id) in wires.iter().enumerate() {
        assert_eq!(colors[id], [if i % 4 == 1 { 3 } else { 2 }; 3])
    }
    e.execute(e.revision(), paint(trunk, None)).unwrap();
    assert!(resolved(e.snapshot()).is_empty());
}
#[test]
fn branch_cut_and_recover() {
    use eda_engine::{Coordinate, wire_edit};
    let coord = |p: Point| Coordinate {
        x: p.x.to_string(),
        y: p.y.to_string(),
        unit: Unit::Native,
    };
    for split in [false, true] {
        let s = build();
        let b = s.schematic.sheets[0].buses[0].clone();
        let mid = Point::new(u(139000), u(78000));
        let end = Point::new(mid.x, u(68000));
        let place = |path: Vec<Point>| Command::SetSchematicBus {
            sheet_id: b.sheet_id,
            bus_id: None,
            entry: false,
            width_um: b.width_um,
            color: b.color,
            vertices: path.into_iter().map(coord).collect(),
            split,
        };
        let mut e = Engine::new(s);
        let transaction_id = e
            .execute(e.revision(), place(vec![mid, end]))
            .unwrap()
            .transaction_id
            .unwrap();
        let s = reopen(e.snapshot());
        assert_eq!(
            s.schematic.sheets[0].buses[0].vertices.contains(&mid),
            split
        );
        assert!(checks::erc(&s).is_empty());
        e.execute(e.revision(), Command::Undo { transaction_id })
            .unwrap();
        let rev = e.revision();
        assert!(e.execute(rev, place(vec![mid, end, mid])).is_err());
        e.execute(rev, Command::Redo { transaction_id }).unwrap();
        let span = wire_edit::segments(&s, &bus::as_wire(&s.schematic.sheets[0].buses[0]))[0];
        assert_eq!(span.b, mid);
        e.execute(
            e.revision(),
            Command::CutWire {
                span,
                center: Point::new(u(145000), mid.y),
                length: Some(u(1000)),
            },
        )
        .unwrap();
        let cut = reopen(e.snapshot());
        assert_eq!(cut.schematic.wires, s.schematic.wires);
        assert_eq!(cut.schematic.sheets[0].buses.len(), 7);
        assert!(checks::erc(&cut).iter().any(|f| f.rule_id == "ERC_BUS"));
    }
}
#[test]
fn entry_slides_on_trunk_and_refuses_disconnection() {
    let mut s = build();
    let entry = s.schematic.sheets[0].buses[1].id;
    let mov = |x, y| Transform {
        anchor: Point::default(),
        destination: Point::new(x, y),
        rotation: 0,
    };
    reposition(&mut s, &[entry], mov(0, u(500)), true).unwrap();
    assert!(checks::erc(&s).is_empty());
    assert_eq!(connectivity::compile(&s).len(), 4);
    let old = s.clone();
    assert!(reposition(&mut s, &[entry], mov(u(1000), 0), true).is_err());
    assert_eq!(old, s);
}

#[test]
fn overlap_cleanup_respects_preferences_and_width() {
    for (optimize, width, added) in [(true, 500, 0), (false, 500, 1), (true, 300, 1)] {
        let s = build();
        let b = &s.schematic.sheets[0].buses[0];
        let cmd = Command::SetSchematicBus {
            sheet_id: b.sheet_id,
            bus_id: None,
            entry: false,
            width_um: width,
            color: b.color,
            vertices: ["125", "135"]
                .into_iter()
                .map(|x| eda_engine::Coordinate {
                    x: x.into(),
                    y: "78".into(),
                    unit: Unit::Millimeter,
                })
                .collect(),
            split: false,
        };
        let mut e = Engine::new(s);
        e.execute_with_options(e.revision(), cmd, Default::default(), optimize)
            .unwrap();
        assert_eq!(e.snapshot().schematic.sheets[0].buses.len(), 5 + added);
        assert!(checks::erc(e.snapshot()).is_empty());
    }
}

#[test]
fn explicit_inline_bus_dot_stops_span_edits_and_auto_wire_detours() {
    use eda_engine::wire_edit::segments;
    let mut s = build();
    let page = &mut s.schematic.sheets[0];
    let p = |x: u32, y: u32| Point::new(u(x * 1000), u(y * 1000));
    let mut b = page.buses[0].clone();
    b.id = Id::new_v4();
    b.vertices = vec![p(25, 25), p(40, 25)];
    page.buses.push(b.clone());
    let middle = p(30, 25);
    let c = eda_model::schematic::Bus {
        id: Id::new_v4(),
        vertices: vec![p(30, 20), middle, p(30, 30)],
        ..b.clone()
    };
    page.buses.push(c.clone());
    let spans = segments(&s, &bus::as_wire(&b));
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].b, middle);
    for cmd in [
        Command::DeleteWireSegments {
            segments: vec![spans[0]],
        },
        Command::CutWire {
            span: spans[0],
            center: p(27, 25),
            length: None,
        },
    ] {
        let mut e = Engine::new(s.clone());
        e.execute(e.revision(), cmd).unwrap();
        assert_eq!(
            bus::find(e.snapshot(), b.id).unwrap().vertices,
            [middle, p(40, 25)]
        );
        assert_eq!(bus::find(e.snapshot(), c.id), Some(&c));
    }
    s.schematic.sheets[0].buses.pop();
    for avoid in [false, true] {
        let mut vertices = eda_engine::schematic_selection::auto_wire(
            &s,
            b.sheet_id,
            &[p(20, 25)],
            p(50, 25),
            avoid,
        )
        .unwrap();
        vertices.insert(0, p(20, 25));
        assert_eq!(vertices.last(), Some(&p(50, 25)));
        assert!(!bus::touches(
            &b,
            &eda_model::schematic::Bus {
                vertices,
                ..b.clone()
            }
        ));
    }
}

#[test]
fn power_symbols_keep_their_own_ink() {
    use eda_engine::appearance::{Edit, resolved};
    use schematic::PowerStyle::*;
    for style in [
        Ground,
        AnalogGround,
        Chassis,
        Earth,
        Positive,
        Negative,
        Bar,
        Flag,
    ] {
        let mut s = build();
        let label = &mut s.schematic.labels[0];
        label.power = Some(schematic::PowerPort {
            custom: None,
            style,
            rotation: 0,
            mirrored: false,
            hide_name: false,
            caption_offset: None,
            caption_rotation: None,
        });
        label.global = style != Flag;
        label.name = style.default_name().into();
        label.color = Some([1; 3]);
        let id = label.id;
        let wire_id = s.schematic.wires[0].id;
        let mut e = Engine::new(s);
        e.execute(
            e.revision(),
            Command::SetSchematicAppearance {
                edits: vec![Edit::Net {
                    wire_id,
                    color: Some([5; 3]),
                }],
            },
        )
        .unwrap();
        let tint = resolved(e.snapshot());
        assert!(!tint.contains_key(&id));
        assert_eq!(tint[&wire_id], [5; 3]);
        assert_eq!(e.snapshot().schematic.labels[0].color, Some([1; 3]));
    }
}

#[test]
fn crossing_wire_is_not_a_scalar_interface_tap() {
    let mut s = build();
    let page = &mut s.schematic.sheets[1];
    let terminal = &mut page.ports[0];
    terminal.name = "D0".into();
    let point = terminal.position;
    let id = terminal.id;
    let mut wire = s.schematic.wires[0].clone();
    wire.id = Id::new_v4();
    wire.sheet_id = page.id;
    wire.vertices = vec![
        Point::new(point.x - 100_000, point.y),
        Point::new(point.x + 100_000, point.y),
    ];
    s.schematic.wires.push(wire);
    let faults = |s: &ProjectState| {
        checks::erc(s)
            .into_iter()
            .filter(|f| f.rule_id == "ERC_BUS_SCALAR")
            .collect::<Vec<_>>()
    };
    let f = faults(&s);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].targets[0].object_id, id);
    assert_eq!(f[0].targets[0].position, point);
    assert_eq!(f[0].document_id, s.schematic.sheets[1].file.unwrap().0);
    let mut label = s.schematic.labels[0].clone();
    label.id = Id::new_v4();
    let w = s.schematic.wires.last_mut().unwrap();
    w.vertices[0] = point;
    label.sheet_id = w.sheet_id;
    label.position = w.vertices[1];
    label.name = "D5".into();
    s.schematic.labels.push(label);
    assert_eq!(faults(&s).len(), 1);
    s.schematic.labels.last_mut().unwrap().name = "D0".into();
    assert!(faults(&s).is_empty());
    s.schematic.wires.pop();
    s.schematic.labels.pop();
    s.schematic.sheets[1].ports[0].name = "D[0..3]".into();
    assert!(checks::erc(&reopen(&s)).is_empty());
}

#[test]
fn recursive_channel_reports_each_referencing_symbol_before_expansion() {
    let mut s = build();
    let mut back = s.schematic.sheets[0].symbols[0].clone();
    back.child = s.schematic.sheets[0].id;
    back.channel = Some("Loop".into());
    back.id = Id::new_v4();
    back.entries.clear();
    s.schematic.sheets[1].symbols.push(back);
    let report = checks::erc(&s);
    let faults: Vec<_> = report
        .iter()
        .filter(|f| f.rule_id == "ERC_SHEET_REFERENCE")
        .collect();
    assert_eq!(faults.len(), 2);
    for page in &s.schematic.sheets {
        assert!(
            faults.iter().any(|f| f.targets[0].sheet_id == page.id
                && f.targets[0].object_id == page.symbols[0].id)
        );
    }
    s.schematic.sheets[1].symbols.clear();
    assert!(checks::erc(&s).is_empty());
}

#[test]
fn duplicate_pinless_net_targets_are_stable_with_two_and_three_sheets() {
    let mut s = build();
    let mut third = s.schematic.sheets[1].clone();
    third.file = Some((Id::new_v4(), third.file.unwrap().1));
    third.id = Id::new_v4();
    third.name = "Third".into();
    third.ports.clear();
    third.buses.clear();
    s.schematic.sheets.push(third);
    let mut ids = vec![];
    for page in &s.schematic.sheets {
        let mut label = s.schematic.labels[0].clone();
        label.id = Id::new_v4();
        label.sheet_id = page.id;
        label.position = Point::new(120000, 700000);
        label.name = "LOCAL".into();
        ids.push(label.id);
        s.schematic.labels.push(label);
        if ids.len() < 2 {
            continue;
        }
        let duplicates = || {
            checks::erc(&s)
                .into_iter()
                .filter(|f| f.rule_id == "ERC_DUPLICATE_NET")
                .collect::<Vec<_>>()
        };
        let expected = duplicates();
        assert_eq!(expected.len(), ids.len() - 1);
        let targets: std::collections::HashSet<_> = expected
            .iter()
            .flat_map(|f| {
                assert_eq!(f.targets.len(), 2);
                assert_eq!(f.document_id, f.targets[0].document_id);
                assert_ne!(f.document_id, f.targets[1].document_id);
                f.targets.iter().map(|t| t.object_id)
            })
            .collect();
        assert_eq!(targets, ids.iter().copied().collect());
        for _ in 0..32 {
            assert_eq!(duplicates(), expected);
        }
    }
}

#[test]
fn harness_unordered_interfaces_transfer_the_exact_pad_pairs() {
    let mut s = spi();
    s.schematic.sheets[1].ports[0].name = "@spi1:spi{CS,sclk,MISO,mosi}".into();
    let mut s = reopen(&s);
    assert_eq!(checks::erc(&s), []);
    assert_eq!(connectivity::compile(&s).len(), 4);
    assert!(
        eco::propose(&s, Engine::new(s.clone()).revision())
            .rows
            .is_empty()
    );
    s.pcb.components.clear();
    s.pcb.nets.clear();
    s.pcb.pads.clear();
    let mut e = Engine::new(s);
    let proposal = eco::propose(e.snapshot(), e.revision());
    assert!(proposal.rows.iter().all(|row| row.valid));
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    e.execute(
        e.revision(),
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    )
    .unwrap();
    let s = reopen(e.snapshot());
    assert_eq!(s.pcb.components.len(), 2);
    assert_eq!(s.pcb.nets.len(), 4);
    assert_eq!(s.pcb.pads.len(), 8);
    for (name, number) in [("MOSI", "A1"), ("MISO", "B1"), ("SCLK", "C1"), ("CS", "D1")] {
        let net = s.pcb.nets.iter().find(|n| n.name == name).unwrap();
        assert_eq!(net.member_pad_ids.len(), 2);
        for reference in ["J1", "J2"] {
            let part = s
                .pcb
                .components
                .iter()
                .find(|c| c.designator == reference)
                .unwrap();
            let pad = s
                .pcb
                .pads
                .iter()
                .find(|p| p.component_id == part.id && p.number == number)
                .unwrap();
            assert_eq!(pad.net_id, Some(net.id));
            assert!(net.member_pad_ids.contains(&pad.id));
        }
    }
    assert!(eco::propose(&s, e.revision()).rows.is_empty());
}

#[test]
fn harness_conflicts_fail_closed_across_links_and_recover() {
    let mut s = spi();
    let mut third = s
        .schematic
        .labels
        .iter()
        .find(|l| l.name.starts_with('@'))
        .unwrap()
        .clone();
    let mut extra = s.schematic.sheets[0].buses[0].clone();
    extra.id = Id::new_v4();
    extra.vertices = vec![Point::new(0, 0), Point::new(0, 1_000_000)];
    third.sheet_id = extra.sheet_id;
    third.id = Id::new_v4();
    third.position = extra.vertices[0];
    third.name = "@SPI2:spi{mosi,miso,sclk,cs}".into();
    let label_id = third.id;
    s.schematic.sheets[0].buses.push(extra);
    s.schematic.labels.insert(5, third);
    assert_eq!(checks::erc(&s), []);
    let mut e = Engine::new(s);
    let edit = |name: &str| Command::SetNetLabel {
        label_id,
        name: Some(name.into()),
        position: None,
    };
    let original = e.revision();
    for name in ["@SPI2:sp.i{A}", "@SPI2:SPI{A,a}"] {
        assert!(e.execute(original, edit(name)).is_err());
        assert_eq!(original, e.revision());
    }
    let tx = e
        .execute(original, edit("@SPI2:SPI{MOSI,MISO,SCLK,RESET}"))
        .unwrap()
        .transaction_id
        .unwrap();
    let broken = |state: &ProjectState| {
        assert!(checks::erc(state).iter().any(|f| f.rule_id == "ERC_BUS"));
        assert!(
            connectivity::compile(state)
                .iter()
                .all(|n| n.pins.len() <= 1)
        );
    };
    broken(e.snapshot());
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(checks::erc(e.snapshot()), []);
    e.execute(e.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    broken(e.snapshot());
    e.execute(e.revision(), edit("@SPI2:SPI{MOSI,MISO,SCLK,CS}"))
        .unwrap();
    assert_eq!(checks::erc(e.snapshot()), []);
    let mut legacy = e.snapshot().clone();
    legacy.schematic.labels[5].name = "@SPI2:SP.I{MOSI,MISO,SCLK,CS}".into();
    assert!(
        checks::erc(&reopen(&legacy))
            .iter()
            .any(|f| f.rule_id == "ERC_BUS")
    );
}

#[test]
fn harness_sync_is_local_and_keeps_contact() {
    let mut s = spi();
    let entry = s.schematic.sheets[0].symbols[0].entries[0].clone();
    let child = s.schematic.sheets[1].id;
    let new = "@SPI_B:SPI{MOSI,MISO,CS,SCLK}";
    s.schematic.sheets[1].ports[0].name = new.into();
    let port = s.schematic.sheets[1].ports[0].clone();
    let mut e = Engine::new(s.clone());
    for (source, target) in [(port.id, entry.id), (entry.id, port.id)] {
        let tx = e
            .execute(
                e.revision(),
                Command::SynchronizeSheetTerminals { source, target },
            )
            .unwrap()
            .transaction_id
            .unwrap();
        let sch = &e.snapshot().schematic;
        let a = &sch.sheets[0].symbols[0].entries[0];
        let b = &sch.sheets[1].ports[0];
        assert_eq!(a.name, b.name);
        assert_eq!(a.position, entry.position);
        assert_eq!(b.position, port.position);
        assert_eq!(sch.labels, s.schematic.labels);
        assert_eq!(
            bus::harness_at(sch, child, b.position).unwrap().1.link,
            "SPI1"
        );
        if source == port.id {
            assert!(
                checks::erc(e.snapshot())
                    .iter()
                    .any(|f| f.rule_id == "ERC_BUS")
            );
            assert!(
                connectivity::compile(e.snapshot())
                    .iter()
                    .all(|n| n.pins.len() <= 1)
            );
        } else {
            assert_eq!(checks::erc(e.snapshot()), []);
        }
        e.execute(e.revision(), Command::Undo { transaction_id: tx })
            .unwrap();
        assert_eq!(
            e.snapshot().schematic.sheets[0].symbols[0].entries[0],
            entry
        );
        assert_eq!(e.snapshot().schematic.sheets[1].ports[0], port);
    }
}

#[test]
fn harness_target_rejects_bare_bus_blank_and_ambiguous_crossings() {
    let mut s = spi();
    let page = &mut s.schematic.sheets[0];
    let sheet = page.id;
    let at = Point::new(u(125000), u(90000));
    let mut crossing = page.buses[0].clone();
    crossing.id = Id::new_v4();
    crossing.vertices = vec![
        Point::new(at.x - 1000000, at.y),
        Point::new(at.x + 1000000, at.y),
    ];
    let bare = crossing.vertices[0];
    page.buses.push(crossing);
    let sch = &s.schematic;
    for p in [at, bare, Point::default()] {
        assert!(bus::harness_at(sch, sheet, p).is_none());
    }
    let valid = Point::new(at.x, at.y + 1000000);
    assert_eq!(bus::harness_at(sch, sheet, valid).unwrap().1.link, "SPI1");
    let mut override_label = sch.labels[0].clone();
    override_label.id = Id::new_v4();
    override_label.name = "HARD".into();
    override_label.position = valid;
    s.schematic.labels.push(override_label);
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_BUS" && f.explanation.contains("overrides"))
    );
}

#[test]
fn harness_placement_rejects_invalid_or_stale_edits_atomically() {
    let s = spi();
    let child = s.schematic.sheets[1].id;
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let place = |kind: &str| Command::PlaceSignalHarness {
        sheet_id: child,
        vertices: ["12", "20"]
            .map(|x| eda_engine::Coordinate {
                x: x.into(),
                y: "25".into(),
                unit: Unit::Millimeter,
            })
            .to_vec(),
        harness: bus::Harness {
            link: "SPI2".into(),
            kind: kind.into(),
            members: ["MOSI", "MISO", "CS", "SCLK"].map(String::from).to_vec(),
        },
        width_um: 750,
        color: None,
    };
    for kind in ["", "SP.I", "SP:I", "SP[I]", "SP{I}"] {
        assert!(e.execute(rev, place(kind)).is_err());
        assert_eq!(rev, e.revision());
        assert_eq!(e.snapshot().schematic, s.schematic);
    }
    let tx = e
        .execute(rev, place("SPI"))
        .unwrap()
        .transaction_id
        .unwrap();
    let after = e.revision();
    assert!(e.execute(rev, place("SPI")).is_err());
    assert_eq!(after, e.revision());
    assert_eq!(e.snapshot().schematic.sheets[1].buses.len(), 2);
    assert_eq!(
        e.snapshot().schematic.labels.len(),
        s.schematic.labels.len() + 1
    );
    e.execute(after, Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(
        e.snapshot().schematic.sheets[1].buses,
        s.schematic.sheets[1].buses
    );
    assert_eq!(e.snapshot().schematic.labels, s.schematic.labels);
}

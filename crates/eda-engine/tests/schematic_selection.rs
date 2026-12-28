use eda_engine::{
    Command, Coordinate, Engine,
    commands::SchematicWiring,
    connectivity,
    schematic_selection::{Block, Transform},
};
use eda_model::{Id, Point, ProjectState, Unit};
use std::path::Path;

fn project() -> ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
fn branch(s: &ProjectState) -> Vec<Id> {
    let led = connectivity::compile(s)
        .into_iter()
        .find(|net| net.names == ["LED_A"])
        .unwrap();
    led.drawing_ids
        .into_iter()
        .chain(led.pins.iter().map(|p| p.component_id))
        .collect()
}
fn at(p: Point) -> Coordinate {
    Coordinate {
        x: p.x.to_string(),
        y: p.y.to_string(),
        unit: Unit::Native,
    }
}

#[test]
fn mirrored_symbol_maps_the_same_numbered_pins_through_save_and_undo() {
    let s = project();
    let c = s
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "U2")
        .unwrap();
    let origin = Point::new(5_000_000, 6_000_000);
    let symbol = s
        .symbols
        .symbols
        .iter()
        .find(|sym| sym.id == c.symbol_id)
        .unwrap();
    let mut engine = Engine::new(s.clone());
    for rotation in [0, 90, 180, 270] {
        let result = engine
            .execute(
                engine.revision(),
                Command::TransformSchematicComponent {
                    component_id: c.id,
                    position: at(origin),
                    rotation,
                    mirrored: true,
                    wiring: SchematicWiring::Move,
                    snap_grid_native: 196850,
                },
            )
            .unwrap();
        let changed = engine.snapshot();
        assert_eq!(s.schematic.bindings, changed.schematic.bindings);
        assert_eq!(s.schematic.wires, changed.schematic.wires);
        let doc = eda_format::model_codec::encode_schematic(&changed.schematic).unwrap();
        let read = eda_format::model_codec::decode_schematic(&doc).unwrap();
        assert_eq!(read, changed.schematic);
        let pins: Vec<_> = connectivity::compile(changed)
            .into_iter()
            .flat_map(|net| net.pins)
            .filter(|p| p.component_id == c.id)
            .collect();
        for pin in &symbol.pins {
            let (x, y) = (-pin.position.x, pin.position.y);
            let (dx, dy) = match rotation {
                0 => (x, y),
                90 => (-y, x),
                180 => (-x, -y),
                _ => (y, -x),
            };
            let actual = pins.iter().find(|p| p.symbol_pin_id == pin.id).unwrap();
            assert_eq!(actual.position, Point::new(origin.x + dx, origin.y + dy));
            assert_eq!(actual.number, pin.number);
        }
        engine
            .execute(
                engine.revision(),
                Command::Undo {
                    transaction_id: result.transaction_id.unwrap(),
                },
            )
            .unwrap();
        assert_eq!(
            s.schematic.components,
            engine.snapshot().schematic.components
        );
    }
}

#[test]
fn drag_moves_a_whole_wired_branch_and_rejects_a_short_atomically() {
    let s = project();
    let ids = branch(&s);
    assert_eq!(ids.len(), 4);
    let t = Transform {
        anchor: Point::default(),
        destination: Point::new(3_149_600, 0),
        rotation: 0,
    };
    let mut engine = Engine::new(s.clone());
    let cmd = |transform| Command::RepositionSchematicSelection {
        object_ids: ids.clone(),
        transform,
        keep_connections: true,
    };
    let result = engine.execute(engine.revision(), cmd(t)).unwrap();
    assert_eq!(branch(engine.snapshot()), ids);
    assert_eq!(
        s.schematic.wires.len(),
        engine.snapshot().schematic.wires.len()
    );
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(s.schematic.wires, engine.snapshot().schematic.wires);
    let led = s
        .schematic
        .labels
        .iter()
        .find(|x| x.name == "LED_A")
        .unwrap();
    let other = s.schematic.labels.iter().find(|x| x.name == "GND").unwrap();
    let revision = engine.revision();
    assert!(
        engine
            .execute(
                revision,
                cmd(Transform {
                    anchor: led.position,
                    destination: other.position,
                    rotation: 0
                })
            )
            .is_err()
    );
    assert_eq!(engine.revision(), revision);
    assert_eq!(
        s.schematic.components,
        engine.snapshot().schematic.components
    );
    assert_eq!(s.schematic.wires, engine.snapshot().schematic.wires);
}

#[test]
fn pasted_branch_rekeys_parts_and_bindings_but_preserves_named_net_and_clipboard_values() {
    let mut s = project();
    let ids = branch(&s);
    let block = Block::capture(&s, &ids).unwrap();
    let anchor = block.anchor().unwrap();
    let original = block.components[0].clone();
    s.schematic
        .components
        .iter_mut()
        .find(|c| c.id == original.id)
        .unwrap()
        .value = "changed after copy".into();
    let mut engine = Engine::new(s.clone());
    let sheet = s.schematic.sheets[0].id;
    let result = engine
        .execute(
            engine.revision(),
            Command::PasteSchematicSelection {
                sheet_id: sheet,
                block: Box::new(block.clone()),
                transform: Transform {
                    anchor,
                    destination: Point::new(2_000_000, 4_000_000),
                    rotation: 90,
                },
                reset_designators: true,
            },
        )
        .unwrap();
    let after = engine.snapshot();
    let copies = &after.schematic.components[s.schematic.components.len()..];
    assert_eq!(copies.len(), 2);
    assert_eq!(copies[0].value, original.value);
    for (src, dst) in block.components.iter().zip(copies) {
        assert_ne!(src.id, dst.id);
        assert!(dst.designator.ends_with('?'));
        assert_eq!(dst.footprint_id, src.footprint_id);
        let bindings = |id| {
            after
                .schematic
                .bindings
                .iter()
                .filter(|b| b.component_id == id)
                .map(|b| (b.symbol_pin_id, b.footprint_pad_id))
                .collect::<Vec<_>>()
        };
        assert_eq!(bindings(src.id), bindings(dst.id));
    }
    let net = connectivity::compile(after)
        .into_iter()
        .find(|n| n.names == ["LED_A"])
        .unwrap();
    assert_eq!(net.pins.len(), 4);
    let copied = after.schematic.clone();
    let tx = result.transaction_id.unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(
        engine.snapshot().schematic.components,
        s.schematic.components
    );
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().schematic.bindings, copied.bindings);
    assert_eq!(engine.snapshot().schematic.components, copied.components);
}

#[test]
fn wired_sheet_interfaces_follow_the_selected_sheet_only() {
    use eda_model::schematic::PortDirection;
    let mut engine = Engine::new(eda_engine::fixture::empty_project("Hierarchy"));
    let parent = engine.snapshot().schematic.sheets[0].id;
    let mut add = |cmd| {
        engine
            .execute(engine.revision(), cmd)
            .unwrap()
            .changed_object_ids[0]
    };
    let origin = Point::new(2_000_000, 2_000_000);
    let child = add(Command::AddChildSheet {
        parent,
        name: "Driver".into(),
        position: at(origin),
    });
    let entry_pos = Point::new(origin.x, origin.y + 2_000_000);
    let symbol = engine.snapshot().schematic.sheets[0].symbols[0].id;
    let mut add = |cmd| {
        engine
            .execute(engine.revision(), cmd)
            .unwrap()
            .changed_object_ids[0]
    };
    let terminal = |owner, position| Command::PlaceSheetTerminal {
        facing: None,
        owner,
        position: at(position),
        name: "ENABLE".into(),
        io: PortDirection::Input,
    };
    let entry = add(terminal(symbol, entry_pos));
    let port = add(terminal(child, origin));
    let wire = add(Command::PlaceWire {
        sheet_id: child,
        vertices: vec![at(origin), at(Point::new(6_000_000, origin.y))],
    });
    let before = engine.snapshot().clone();
    let mut engine = Engine::new(before.clone());
    let transform = Transform {
        anchor: origin,
        destination: Point::new(5_000_000, 6_000_000),
        rotation: 0,
    };
    let cmd = |object_ids| Command::RepositionSchematicSelection {
        object_ids,
        transform,
        keep_connections: true,
    };
    assert!(
        engine
            .execute(engine.revision(), cmd(vec![port, symbol]))
            .is_err()
    );
    assert!(Block::capture(engine.snapshot(), &[wire, port]).is_err());
    let moved = engine
        .execute(engine.revision(), cmd(vec![wire, port]))
        .unwrap();
    let s = engine.snapshot();
    let page = &s.schematic.sheets[1];
    assert_eq!(page.ports[0].position, transform.destination);
    assert_eq!(s.schematic.wires[0].vertices[0], transform.destination);
    assert_eq!(s.schematic.sheets[0], before.schematic.sheets[0]);
    assert_eq!(
        engine.dirty_documents().iter().copied().collect::<Vec<_>>(),
        [page.file.unwrap().0]
    );
    let joined = |state: &ProjectState| {
        connectivity::compile(state).iter().any(|n| {
            [wire, port, entry]
                .iter()
                .all(|id| n.drawing_ids.contains(id))
        })
    };
    assert!(joined(s));
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: moved.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().schematic.wires, before.schematic.wires);
    assert_eq!(
        engine.snapshot().schematic.sheets[1].ports,
        before.schematic.sheets[1].ports
    );
    engine
        .execute(engine.revision(), cmd(vec![symbol]))
        .unwrap();
    let sym = &engine.snapshot().schematic.sheets[0].symbols[0];
    assert_eq!(sym.position, transform.destination);
    assert_eq!(sym.entries[0].position, Point::new(5_000_000, 8_000_000));
    assert!(joined(engine.snapshot()));
}
#[test]
fn locked_cut_is_atomic_and_caption_settings_survive_native_save() {
    let s = project();
    let ids = branch(&s);
    let block = Block::capture(&s, &ids).unwrap();
    assert_eq!(
        (
            block.components.len(),
            block.labels.len(),
            block.wires.len(),
            block.bindings.len()
        ),
        (2, 1, 1, 4)
    );
    let c = &block.components[0];
    let mut options = c.part_options.clone();
    options.locked = true;
    options.hide_value = true;
    options.comment = Some("review".into());
    options.hide_comment = true;
    options.lock_designator = true;
    let mut e = Engine::new(s);
    let tx = e
        .execute(
            e.revision(),
            Command::SetPartOptions {
                component_id: c.id,
                options: options.clone(),
            },
        )
        .unwrap();
    let old = e.snapshot().clone();
    let doc = eda_format::model_codec::encode_schematic(&old.schematic).unwrap();
    let read = eda_format::model_codec::decode_schematic(&doc).unwrap();
    assert_eq!(
        read.components
            .iter()
            .find(|p| p.id == c.id)
            .unwrap()
            .part_options,
        options
    );
    let mut reopened = read
        .components
        .iter()
        .find(|p| p.id == c.id)
        .unwrap()
        .part_options
        .clone();
    assert_eq!(reopened.visible_comment(), None);
    reopened.hide_comment = false;
    assert_eq!(reopened.visible_comment(), Some("review"));
    assert!(
        e.execute(
            e.revision(),
            Command::DeleteSchematicSelection {
                object_ids: ids.clone()
            }
        )
        .is_err()
    );
    assert_eq!(e.snapshot(), &old);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )
    .unwrap();
    let tx = e
        .execute(
            e.revision(),
            Command::DeleteSchematicSelection {
                object_ids: ids.clone(),
            },
        )
        .unwrap();
    assert!(Block::capture(e.snapshot(), &ids).is_err());
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(Block::capture(e.snapshot(), &ids).unwrap(), block);
}
#[test]
fn align_does_not_drag_wire_endpoints() {
    use eda_engine::alignment::{Arrangement, Axis};
    let s = project();
    let parts = Block::capture(&s, &branch(&s)).unwrap().components;
    let arrangement = Arrangement {
        document_id: s.schematic.id,
        component_ids: parts.iter().map(|c| c.id).collect(),
        reference: Some(parts[0].id),
        horizontal: Axis::Minimum,
        vertical: Axis::Minimum,
        grid: 100,
        drag_copper: false,
    };
    let mut e = Engine::new(s.clone());
    e.execute(e.revision(), Command::ArrangeComponents { arrangement })
        .unwrap();
    assert_ne!(e.snapshot().schematic.components, s.schematic.components);
    assert_eq!(e.snapshot().schematic.wires, s.schematic.wires);
}

#[test]
fn review_changes_reference_order_and_rejects_duplicate_and_stale_lists() {
    use eda_engine::annotation::{Numbering, Review};
    let mut s = project();
    let mut caps = s
        .schematic
        .components
        .iter_mut()
        .filter(|p| p.designator.starts_with('C'));
    let first = caps.next().unwrap();
    let second = caps.next().unwrap();
    let third = caps.next().unwrap();
    first.designator = "C1".into();
    second.designator = "C1".into();
    third.designator = "C?".into();
    first.position = Point::new(1_000_000, 0);
    second.position = Point::new(2_000_000, 1_000_000);
    third.position = Point::new(3_000_000, 2_000_000);
    first.mirrored = true;
    first.rotation = 0;
    first.part_options.designator_offset = Some(Point::new(-10_000_000, 10_000_000));
    let id = first.id;
    let mut r = Review {
        starts: [(first.sheet_id, 1)].into(),
        ..Default::default()
    };
    assert!(r.validate(&s).is_err());
    r.duplicates = true;
    r.validate(&s).unwrap();
    let mut preview = r
        .preview(&s)
        .unwrap()
        .schematic
        .components
        .into_iter()
        .filter(|p| p.designator.starts_with('C'))
        .map(|p| p.designator)
        .collect::<Vec<_>>();
    preview.sort();
    assert_eq!(preview, ["C1", "C2", "C3"]);
    r.numbering = Numbering {
        renumber: true,
        ..Default::default()
    };
    r.designator = true;
    let get = |r: &Review| {
        r.preview(&s)
            .unwrap()
            .schematic
            .components
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .designator
    };
    assert_eq!(get(&r), "C3");
    r.upward = true;
    assert_eq!(get(&r), "C1");
    r.numbering.columns_first = true;
    assert_eq!(get(&r), "C3");
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let command = Command::ReviewAnnotation {
        review: Box::new(r),
    };
    let tx = e.execute(rev, command.clone()).unwrap();
    assert!(e.execute(rev, command).is_err());
    assert_eq!(e.snapshot().pcb, s.pcb);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.components, s.schematic.components);
}

#[test]
fn only_portable_wire_copies_can_cross_projects() {
    let s = project();
    let ids = [s.schematic.wires[0].id];
    let mut other = s.clone();
    other.manifest.id = Id::new_v4();
    let before = other.clone();
    let sheet = other.schematic.sheets[0].id;
    let b = Block::capture(&s, &ids).unwrap();
    let t = Transform {
        anchor: b.anchor().unwrap(),
        destination: Point::new(200000, 200000),
        rotation: 0,
    };
    assert!(b.paste(&mut other, sheet, t, true).is_err());
    assert_eq!(other, before);
    Block::snippet(&s, &ids)
        .unwrap()
        .paste(&mut other, sheet, t, true)
        .unwrap();
    assert_eq!(
        other.schematic.wires.len(),
        before.schematic.wires.len() + 1
    );
}

#[test]
fn mirror_drag_reflects_wired_branch_and_undo_restores_every_member() {
    use eda_engine::schematic_selection::OrientedTransform;
    let s = project();
    let ids = branch(&s);
    let b = Block::capture(&s, &ids).unwrap();
    let anchor = b.anchor().unwrap();
    let t = Transform {
        anchor,
        destination: Point::new(anchor.x + 3_149_600, anchor.y),
        rotation: 0,
    };
    let mut engine = Engine::new(s.clone());
    let result = engine
        .execute(
            engine.revision(),
            Command::OrientSchematicSelection {
                object_ids: ids.clone(),
                transform: OrientedTransform {
                    transform: t,
                    mirrored: true,
                    alternate_bend: true,
                },
                keep_connections: true,
            },
        )
        .unwrap();
    let after = Block::capture(engine.snapshot(), &ids).unwrap();
    for (old, new) in b.components.iter().zip(&after.components) {
        assert_ne!(new.mirrored, old.mirrored);
        assert_eq!(new.position.x, t.destination.x + anchor.x - old.position.x);
    }
    assert_eq!(branch(engine.snapshot()), ids);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    let mut restored = engine.snapshot().schematic.clone();
    restored.revision = s.schematic.revision;
    assert_eq!(s.schematic, restored);
}

#[test]
fn annotation_duplicate_reset_and_quiet_repair_restore_clean_erc() {
    use eda_engine::annotation::Review;
    let source = project();
    let mut state = source.clone();
    for c in &mut state.schematic.components {
        if c.designator == "C2" {
            c.designator = "C1".into();
        }
        if c.designator == "C3" {
            c.designator = "C?".into();
        }
    }
    let mut engine = Engine::new(state);
    let mut r = Review {
        starts: [(source.schematic.sheets[0].id, 1)].into(),
        duplicates: true,
        reset_only: true,
        ..Default::default()
    };
    let mut txs = vec![];
    for expected in [["C1", "C?", "C?"], ["C1", "C2", "C3"]] {
        let tx = engine
            .execute(
                engine.revision(),
                Command::ReviewAnnotation {
                    review: Box::new(r.clone()),
                },
            )
            .unwrap();
        txs.push(tx.transaction_id.unwrap());
        let s = engine.snapshot();
        assert_eq!(
            s.schematic
                .components
                .iter()
                .map(|c| c.designator.as_str())
                .filter(|name| name.starts_with('C'))
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(s.schematic.wires, source.schematic.wires);
        assert_eq!(s.pcb, source.pcb);
        r.duplicates = false;
        r.reset_only = false;
    }
    assert!(eda_engine::checks::erc(engine.snapshot()).is_empty());
    for transaction_id in txs.into_iter().rev() {
        engine
            .execute(engine.revision(), Command::Undo { transaction_id })
            .unwrap();
    }
    assert_eq!(
        engine
            .snapshot()
            .schematic
            .components
            .iter()
            .filter(|c| c.designator == "C1")
            .count(),
        2
    );
}

#[test]
fn paste_checks_existing_and_new_interfaces_on_both_ends_of_a_wire() {
    use eda_engine::schematic_selection::PasteSet;
    use eda_model::schematic::{SheetTerminal, Wire};
    let mut engine = Engine::new(eda_engine::fixture::empty_project("contacts"));
    let sheet = engine.snapshot().schematic.sheets[0].id;
    engine
        .execute(
            engine.revision(),
            Command::AddChildSheet {
                parent: sheet,
                name: "Child".into(),
                position: at(Point::new(10_000_000, 0)),
            },
        )
        .unwrap();
    let parent = engine.snapshot().schematic.sheets[0].symbols[0].id;
    let p = Point::new(10_000_000, 1_000_000);
    let t = Transform {
        anchor: Point::default(),
        destination: Point::default(),
        rotation: 0,
    };
    for entry in [true, false] {
        for lead in [true, false] {
            let q = if lead { Point::new(1_000_000, p.y) } else { p };
            let mut base = engine.snapshot().clone();
            if lead {
                base.schematic.wires.push(Wire {
                    id: Id::new_v4(),
                    sheet_id: sheet,
                    vertices: vec![p, q],
                    width_um: None,
                    color: None,
                });
            }
            let interface = PasteSet {
                project: base.manifest.id,
                parent: entry.then_some(parent),
                blocks: vec![],
                terminals: vec![SheetTerminal {
                    off_sheet: false,
                    hidden_reference: false,
                    id: Id::new_v4(),
                    position: p,
                    name: "TEST_PORT".into(),
                    length: None,
                    io: Default::default(),
                    facing: Default::default(),
                }],
            };
            let mut b = Block::blank(base.manifest.id);
            b.labels.push(eda_model::NetLabel {
                id: Id::new_v4(),
                sheet_id: sheet,
                name: "VIN_FUSED".into(),
                position: q,
                global: false,
                power: None,
                style: Default::default(),
                color: None,
            });
            let smart = PasteSet {
                project: base.manifest.id,
                parent: None,
                blocks: vec![b.clone()],
                terminals: vec![],
            };
            for label_first in [false, true] {
                let (first, second) = if label_first {
                    (&smart, &interface)
                } else {
                    (&interface, &smart)
                };
                let mut s = base.clone();
                first.clone().paste(&mut s, sheet, t).unwrap();
                let before = s.schematic.clone();
                let err = second.clone().paste(&mut s, sheet, t).unwrap_err();
                assert!(err.to_string().contains("short"), "{err}");
                assert_eq!(s.schematic, before);
                if !label_first {
                    assert!(b.clone().paste(&mut s, sheet, t, false).is_err());
                    assert_eq!(s.schematic, before);
                    let mut matching = b.clone();
                    matching.labels[0].name = "TEST_PORT".into();
                    matching.paste(&mut s, sheet, t, false).unwrap();
                }
            }
        }
    }
}

#[test]
fn ordinary_paste_rejects_a_conflicting_signal_and_keeps_history_clean() {
    let s = project();
    let label = |name: &str| s.schematic.labels.iter().find(|l| l.name == name).unwrap();
    let src = label("VIN_FUSED");
    let dest = label("+5V");
    let mut engine = Engine::new(s.clone());
    let before = engine.revision();
    let result = engine.execute(
        before,
        Command::PasteSchematicSelection {
            block: Box::new(Block::capture(&s, &[src.id]).unwrap()),
            sheet_id: src.sheet_id,
            transform: Transform {
                anchor: src.position,
                destination: dest.position,
                rotation: 0,
            },
            reset_designators: false,
        },
    );
    assert!(result.unwrap_err().to_string().contains("short"));
    assert_eq!(engine.revision(), before);
    assert_eq!(engine.snapshot().schematic, s.schematic);
}

use eda_engine::{
    Command, Engine,
    appearance::{self, Edit},
    eco, fixture,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::schematic::LocalColors;
fn apply(e: &mut Engine, edits: Vec<Edit>) {
    e.execute(e.revision(), Command::SetSchematicAppearance { edits })
        .unwrap();
}
#[test]
fn drawing_overrides_roundtrip_without_electrical_effects() {
    let state = fixture::power_io();
    let mut engine = Engine::new(state.clone());
    let colors = LocalColors {
        fill: [255, 255, 175],
        lines: [128, 0, 0],
        pins: [0, 0, 0],
    };
    let wire = state.schematic.wires[0].id;
    let edits = vec![
        Edit::Component {
            id: state.schematic.components[0].id,
            colors: Some(colors),
        },
        Edit::Primitive {
            id: wire,
            color: Some([1, 2, 3]),
        },
        Edit::Primitive {
            id: state.schematic.labels[0].id,
            color: Some([3, 4, 5]),
        },
        Edit::Net {
            wire_id: wire,
            color: Some([6, 7, 8]),
        },
    ];
    apply(&mut engine, edits);
    let moved = engine.snapshot();
    assert_eq!(appearance::resolved(moved)[&wire], [6, 7, 8]);
    assert_eq!(moved.pcb, state.pcb);
    assert_eq!(moved.schematic.bindings, state.schematic.bindings);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("colors.edaproj");
    save_all(&path, moved).unwrap();
    assert_eq!(load_project(&path).unwrap().schematic, moved.schematic);
    let txn = engine.undo_tip().unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: txn,
            },
        )
        .unwrap();
    assert!(appearance::resolved(engine.snapshot()).is_empty());
    engine
        .execute(
            engine.revision(),
            Command::Redo {
                transaction_id: txn,
            },
        )
        .unwrap();
    apply(&mut engine, vec![Edit::ClearNets]);
    assert!(appearance::resolved(engine.snapshot()).is_empty());
    assert_eq!(engine.snapshot().schematic.wires[0].color, Some([1, 2, 3]));
}

#[test]
#[ignore = "requires disposable native project and KiCad source copies"]
fn restore_library_from_original() {
    let path = std::path::PathBuf::from(std::env::var("CF_TEST_PROJECT").unwrap());
    let source = std::env::var("CF_TEST_SOURCE").unwrap();
    let state = load_project(&path).unwrap();
    let mut engine = Engine::new(state.clone());
    let edits = appearance::recover(&state, &source).unwrap();
    println!(
        "Recovered {} areas in {} symbols on {} sheets",
        edits.len(),
        state.symbols.symbols.len(),
        state.schematic.sheets.len()
    );
    assert!(!edits.is_empty());
    apply(&mut engine, edits);
    let result = engine.snapshot();
    assert_eq!(result.schematic, state.schematic);
    assert_eq!(result.pcb, state.pcb);
    assert!(appearance::recover(result, &source).unwrap().is_empty());
    assert_eq!(
        eco::propose(result, engine.revision()).rows.len(),
        eco::propose(&state, engine.revision()).rows.len()
    );
    let target = tempfile::tempdir().unwrap();
    let saved = target.path().join(path.file_name().unwrap());
    save_all(&saved, result).unwrap();
    let reopened = load_project(&saved).unwrap();
    assert!(reopened.symbols == result.symbols);
}

#[test]
fn only_net_color_crosses_eco_and_clear_round_trips() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&root).unwrap();
    let mut engine = Engine::new(state.clone());
    let supply = eda_engine::connectivity::compile(&state)
        .into_iter()
        .find(|n| n.names == ["+5V"])
        .unwrap();
    let wires: Vec<_> = state
        .schematic
        .wires
        .iter()
        .filter(|w| supply.drawing_ids.contains(&w.id))
        .collect();
    assert!(wires.len() > 1);
    let wire = wires[0].id;
    let id = state.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
    for color in [Some([201, 22, 5]), None] {
        apply(
            &mut engine,
            vec![Edit::Net {
                wire_id: wire,
                color,
            }],
        );
        let tint = appearance::resolved(engine.snapshot());
        for w in &wires {
            assert_eq!(tint.get(&w.id).copied(), color);
        }
        let proposal = eco::propose(engine.snapshot(), engine.revision());
        assert_eq!(proposal.rows.len(), 1);
        let mut copy = engine.snapshot().clone();
        eco::execute(&mut copy, &proposal, &[proposal.rows[0].id]);
        let mut expected = state.pcb.clone();
        expected.nets.iter_mut().find(|n| n.id == id).unwrap().color = color;
        assert_eq!(copy.pcb, expected);
        let target = tempfile::tempdir().unwrap();
        let path = target.path().join("power_io.edaproj");
        save_all(&path, &copy).unwrap();
        let reopened = load_project(&path).unwrap();
        assert_eq!(reopened.pcb, expected);
        engine = Engine::new(reopened);
        assert!(
            eco::propose(engine.snapshot(), engine.revision())
                .rows
                .is_empty()
        );
    }
}

#[test]
fn legacy_fill_recovery_requires_source_and_geometry_match() {
    use std::fs;
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/libraries/copperfold-kicad-sample");
    let dir = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let f = entry.unwrap();
        if f.path().is_file() {
            fs::copy(f.path(), dir.path().join(f.file_name())).unwrap();
        }
    }
    let file = dir.path().join("CF-D2.kicad_sym");
    let read = fs::read_to_string(&file)
        .unwrap()
        .replace("(type none)", "(type background)");
    fs::write(&file, &read).unwrap();
    let locator = dir.path().to_str().unwrap();
    let source = eda_engine::library::open_source("kicad", locator)
        .unwrap()
        .resolve("CF-D2")
        .unwrap();
    let mut engine = Engine::new(fixture::empty_project("test"));
    engine
        .execute(
            engine.revision(),
            Command::ImportLibraryPart {
                part: Box::new(source),
            },
        )
        .unwrap();
    let mut state = engine.snapshot().clone();
    let g = &mut state.symbols.symbols.last_mut().unwrap().artwork[0];
    assert!(g.ink.background && g.filled);
    g.ink = Default::default();
    g.filled = false;
    let mut duplicate = state.clone();
    let artwork = &mut duplicate.symbols.symbols.last_mut().unwrap().artwork;
    artwork.push(artwork[0].clone());
    let review = appearance::recovery_review(&duplicate, locator).unwrap();
    assert!(review.edits.is_empty() && review.skipped.iter().any(|s| s.contains("ambiguous")));
    let mut closed = state.clone();
    let g = &mut closed.symbols.symbols.last_mut().unwrap().artwork[0];
    if g.vertices.first() == g.vertices.last() {
        g.vertices.pop();
    } else {
        g.vertices.push(g.vertices[0]);
    }
    assert_eq!(appearance::recover(&closed, locator).unwrap().len(), 1);
    closed.symbols.symbols.last_mut().unwrap().artwork[0].width += 1;
    assert!(appearance::recover(&closed, locator).unwrap().is_empty());
    let mut legacy = Engine::new(state.clone());
    let edits = appearance::recover(&state, locator).unwrap();
    assert_eq!(edits.len(), 1);
    apply(&mut legacy, edits);
    assert!(
        appearance::recover(legacy.snapshot(), locator)
            .unwrap()
            .is_empty()
    );
    let saved = dir.path().join("native/test.edaproj");
    save_all(&saved, legacy.snapshot()).unwrap();
    assert_eq!(
        load_project(&saved).unwrap().symbols,
        legacy.snapshot().symbols
    );
    fs::write(&file, format!("{read}\n")).unwrap();
    assert!(appearance::recover(&state, locator).unwrap().is_empty());
    fs::write(&file, read).unwrap();
    state.symbols.symbols.last_mut().unwrap().artwork[0].vertices[0].x += 1;
    assert!(appearance::recover(&state, locator).unwrap().is_empty());
}

#[test]
fn same_child_wire_can_be_colored_in_just_one_channel() {
    use eda_engine::{Coordinate, channels::scoped, connectivity::compile};
    let mut state = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_hierarchical/power_io.edaproj"),
    )
    .unwrap();
    let parent = state
        .schematic
        .sheets
        .iter()
        .find(|p| p.file.is_none())
        .unwrap();
    let child = parent.symbols[0].child;
    let command = Command::PlaceSheetInstance {
        parent: parent.id,
        child,
        name: "Zone1".into(),
        position: Coordinate {
            x: "36".into(),
            y: "205".into(),
            unit: eda_model::Unit::Millimeter,
        },
    };
    let mut engine = Engine::new(state.clone());
    engine.execute(engine.revision(), command).unwrap();
    state = engine.snapshot().clone();
    let channel = state
        .schematic
        .instances(child)
        .find(|i| i.channel.is_some())
        .unwrap()
        .id;
    let nets = compile(&state);
    let input = nets.iter().find(|n| n.names == ["IO_IN_Zone1"]).unwrap();
    let wire = state
        .schematic
        .wires
        .iter()
        .find(|w| input.drawing_ids.contains(&scoped(channel, w.id)))
        .unwrap();
    let physical = scoped(channel, wire.id);
    let shade = [172, 34, 88];
    apply(
        &mut engine,
        vec![Edit::Net {
            wire_id: physical,
            color: Some(shade),
        }],
    );
    let overrides = appearance::resolved(engine.snapshot());
    assert_eq!(overrides[&physical], shade);
    assert!(!overrides.contains_key(&wire.id));
    assert!(overrides.keys().all(|id| input.drawing_ids.contains(id)));
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert!(proposal.rows.iter().any(|r|matches!(&r.operation,eco::EcoOperation::UpsertNet{net} if net.name=="IO_IN_Zone1"&&net.color==Some(shade))));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("power_io.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    assert_eq!(appearance::resolved(&reopened), overrides);
    assert_eq!(compile(&reopened), nets);
}
#[test]
fn pasted_drawing_preserves_component_and_wire_ink() {
    use eda_engine::schematic_selection::{Block, Transform};
    let state = fixture::power_io();
    let mut engine = Engine::new(state.clone());
    let component = &state.schematic.components[0];
    let wire = &state.schematic.wires[0];
    let palette = LocalColors {
        fill: [243, 240, 174],
        lines: [150, 0, 0],
        pins: [0, 0, 0],
    };
    apply(
        &mut engine,
        vec![
            Edit::Component {
                id: component.id,
                colors: Some(palette),
            },
            Edit::Primitive {
                id: wire.id,
                color: Some([23, 44, 200]),
            },
        ],
    );
    let block = Block::capture(engine.snapshot(), &[component.id, wire.id]).unwrap();
    let mut target = engine.snapshot().clone();
    let t = Transform {
        anchor: component.position,
        destination: eda_model::Point::new(100_000_000, 100_000_000),
        rotation: 90,
    };
    block
        .paste(&mut target, component.sheet_id, t, true)
        .unwrap();
    assert_eq!(
        target
            .schematic
            .components
            .last()
            .unwrap()
            .part_options
            .local_colors,
        Some(palette)
    );
    assert_eq!(
        target.schematic.wires.last().unwrap().color,
        Some([23, 44, 200])
    );
}

fn sample_part(provider: &str, folder: &str, key: &str) -> eda_engine::library::LibraryPart {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/libraries")
        .join(folder);
    eda_engine::library::open_source(provider, path.to_str().unwrap())
        .unwrap()
        .resolve(key)
        .unwrap()
}
fn set_body(g: &eda_model::schematic::SymbolStroke, filled: bool) -> Edit {
    Edit::Graphic {
        id: g.id,
        filled,
        ink: eda_model::schematic::SymbolInk {
            background: filled,
            ..Default::default()
        },
    }
}

#[test]
fn only_one_enclosing_unstyled_body_is_suggested() {
    use appearance::body_candidate;
    let mut native = eda_engine::library::authoring::blank().symbol;
    assert!(body_candidate(&native).is_err());
    native.artwork[0].filled = false;
    native.artwork[0].ink = Default::default();
    assert!(!body_candidate(&native).unwrap().review_only);
    let mut detail = native.artwork[0].clone();
    detail.id = eda_model::Id::new_v4();
    detail.vertices.truncate(2);
    native.artwork.insert(0, detail);
    assert_eq!(body_candidate(&native).unwrap().index, 1);
    native.artwork.push(native.artwork[1].clone());
    assert!(body_candidate(&native).is_err());
    native.artwork.pop();
    native.artwork[1].vertices.pop();
    assert!(body_candidate(&native).is_err());
    let part = sample_part("kicad", "copperfold-kicad-sample", "CF-D2");
    assert!(body_candidate(&part.symbol).unwrap().review_only);
    let transistor = sample_part("librepcb", "", "a30db46d-fbc1-410c-950a-d1354cef9aa1");
    assert!(body_candidate(&transistor.symbol).is_err());
}

#[test]
fn project_choices_survive_reopen_reimport_and_conflicting_updates() {
    let mut part = sample_part("kicad", "copperfold-kicad-sample", "CF-D2");
    let import = |part: &eda_engine::library::LibraryPart| Command::ImportLibraryPart {
        part: Box::new(part.clone()),
    };
    let mut e = Engine::new(fixture::empty_project("styles"));
    e.execute(e.revision(), import(&part)).unwrap();
    let g = &part.symbol.artwork[0];
    apply(&mut e, vec![set_body(g, true)]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("styles.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    let original = part.clone();
    part.symbol.import.as_mut().unwrap().revision = "updated".into();
    e.execute(e.revision(), import(&part)).unwrap();
    let stored = e.snapshot().symbols.symbols.last().unwrap();
    let body = &stored.artwork[0];
    assert!(body.filled && body.ink.local && body.ink.background);
    assert_eq!(stored.import.as_ref().unwrap().revision, "updated");
    apply(&mut e, vec![set_body(&original.symbol.artwork[0], false)]);
    e.execute(e.revision(), import(&part)).unwrap();
    let state = e.snapshot().clone();
    let sym = state.symbols.symbols.last().unwrap();
    assert!(!sym.artwork[0].filled && sym.artwork[0].ink.local);
    assert!(appearance::body_candidate(sym).is_err());
    part.symbol.artwork[0].vertices[1].x += 100;
    let error = e.execute(e.revision(), import(&part)).unwrap_err();
    assert!(
        error.to_string().contains("styled outline changed"),
        "{error}"
    );
    assert_eq!(e.snapshot(), &state);
    let mut different = original;
    different.symbol.pins[0].name = "modified".into();
    assert!(e.execute(e.revision(), import(&different)).is_err());
    assert_eq!(e.snapshot(), &state);
}

#[test]
fn mixed_batch_is_atomic_and_does_not_touch_placed_circuits() {
    use eda_engine::{assembly::bom_csv, connectivity::compile};
    let mut state = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let mut edits = Vec::new();
    for symbol in state.symbols.symbols.iter_mut().take(2) {
        let mut g = eda_engine::library::authoring::blank()
            .symbol
            .artwork
            .remove(0);
        g.filled = false;
        g.ink = Default::default();
        edits.push(set_body(&g, true));
        symbol.artwork.push(g);
    }
    assert_eq!(edits.len(), 2);
    let mut engine = Engine::new(state.clone());
    let rev = engine.revision();
    let mut bad = edits.clone();
    bad.push(Edit::Graphic {
        id: eda_model::Id::new_v4(),
        ink: Default::default(),
        filled: true,
    });
    assert!(
        engine
            .execute(rev, Command::SetSchematicAppearance { edits: bad })
            .is_err()
    );
    assert_eq!(engine.snapshot(), &state);
    apply(&mut engine, edits.clone());
    assert!(
        engine
            .execute(rev, Command::SetSchematicAppearance { edits })
            .is_err()
    );
    let updated = engine.snapshot();
    assert_eq!(updated.schematic, state.schematic);
    assert_eq!(updated.pcb, state.pcb);
    assert_eq!(bom_csv(updated), bom_csv(&state));
    assert_eq!(
        eda_engine::checks::erc(updated),
        eda_engine::checks::erc(&state)
    );
    assert_eq!(compile(updated), compile(&state));
    assert_eq!(
        eco::propose(updated, rev).rows,
        eco::propose(&state, rev).rows
    );
    let tx = engine.undo_tip().unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().symbols.symbols, state.symbols.symbols);
}

#[test]
fn edit_one_gate_without_styling_the_rest_of_its_package() {
    let part = sample_part("kicad", "kicad-74hc02", "74HC02");
    let mut e = Engine::new(fixture::empty_project("gate"));
    e.execute(
        e.revision(),
        Command::ImportLibraryPart {
            part: Box::new(part.clone()),
        },
    )
    .unwrap();
    let target = &part.other_units[0];
    let g = &target.artwork[0];
    let mut ink = g.ink;
    ink.line = Some([40, 60, 80]);
    apply(
        &mut e,
        vec![Edit::Graphic {
            id: g.id,
            filled: g.filled,
            ink,
        }],
    );
    for s in std::iter::once(&part.symbol).chain(&part.other_units) {
        let stored = e
            .snapshot()
            .symbols
            .symbols
            .iter()
            .find(|sym| s.id == sym.id)
            .unwrap();
        if s.id == target.id {
            assert_eq!(stored.artwork[0].ink.line, ink.line);
        } else {
            assert_eq!(stored, s);
        }
    }
}

fn split_outline() -> eda_engine::library::LibraryPart {
    use eda_model::{Id, Point, schematic::SymbolStroke};
    let mut part = eda_engine::library::authoring::blank();
    let m = 1_000_000;
    let stroke = |ax: i64, ay: i64, bx: i64, by: i64| SymbolStroke {
        id: Id::new_v4(),
        vertices: vec![Point::new(ax * m, ay * m), Point::new(bx * m, by * m)],
        width: 50000,
        filled: false,
        ink: Default::default(),
    };
    // Unordered, mixed directions, interior stroke touching two edges.
    part.symbol.artwork = vec![
        stroke(-2, 0, -1, 0),
        stroke(1, 1, 1, -1),
        stroke(-1, 0, 1, 0),
        stroke(-1, -1, 1, -1),
        stroke(-1, -1, -1, 1),
        stroke(1, 1, -1, 1),
        stroke(1, 0, 2, 0),
    ];
    part
}

#[test]
fn separate_sides_keep_identity_and_internal_art_on_fill_and_reimport() {
    let part = split_outline();
    let symbol = &part.symbol;
    let candidate = appearance::body_candidate(symbol).unwrap();
    assert!(candidate.frame && !candidate.review_only);
    let frame = appearance::body_frame(symbol).unwrap();
    assert_eq!(frame.sides, [1, 3, 4, 5]);
    let import = Command::ImportLibraryPart {
        part: Box::new(part.clone()),
    };
    let mut engine = Engine::new(fixture::empty_project("frame"));
    engine.execute(engine.revision(), import.clone()).unwrap();
    let change = |filled| Edit::Frame {
        symbol_id: symbol.id,
        filled,
        ink: eda_model::schematic::SymbolInk {
            background: filled,
            ..Default::default()
        },
    };
    apply(&mut engine, vec![change(true)]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frame.edaproj");
    save_all(&path, engine.snapshot()).unwrap();
    let mut loaded = Engine::new(load_project(&path).unwrap());
    loaded.execute(loaded.revision(), import).unwrap();
    let stored = loaded.snapshot().symbols.symbols.last().unwrap();
    let mut expected = symbol.clone();
    for i in frame.sides.iter().copied() {
        let ink = &mut expected.artwork[i].ink;
        ink.frame_fill = true;
        ink.background = true;
        ink.local = true;
    }
    assert_eq!(stored, &expected);
    assert!(
        appearance::body_frame(stored)
            .unwrap()
            .joined(stored)
            .artwork[candidate.index]
            .filled
    );
    assert!(appearance::body_candidate(stored).is_err());
    apply(&mut loaded, vec![change(false)]);
    let cleared = loaded.snapshot().symbols.symbols.last().unwrap();
    assert!(!frame.graphic(cleared).filled);
    assert!(appearance::body_candidate(cleared).is_err());
    let transaction_id = loaded.undo_tip().unwrap();
    loaded
        .execute(loaded.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(loaded.snapshot().symbols.symbols.last().unwrap(), &expected);
}
#[test]
fn joined_shapes_require_closed_unambiguous_geometry_and_pin_contact() {
    use eda_model::Point;
    let symbol = split_outline().symbol;
    let mut hollow = symbol.clone();
    for i in [1, 3, 4, 5] {
        hollow.artwork[i].ink.source_hollow = true;
    }
    assert!(appearance::body_candidate(&hollow).unwrap().review_only);
    let mut open = symbol.clone();
    open.artwork[1].vertices[0].y += 1;
    assert!(appearance::body_candidate(&open).is_err());
    let mut mixed = symbol.clone();
    mixed.artwork[4].width += 1;
    assert!(appearance::body_candidate(&mixed).is_err());
    let mut dangling = symbol.clone();
    dangling.artwork[0].vertices[1].x -= 1;
    assert!(appearance::body_candidate(&dangling).is_err());
    let mut ambiguous = symbol.clone();
    ambiguous.artwork.push(symbol.artwork[1].clone());
    assert!(appearance::body_candidate(&ambiguous).is_err());
    let mut notched = symbol;
    notched.artwork[3]
        .vertices
        .insert(1, Point::new(0, -500_000));
    let candidate = appearance::body_candidate(&notched).unwrap();
    assert!(candidate.frame && candidate.review_only);
    assert_eq!(appearance::body_frame(&notched).unwrap().corners.len(), 5);
}

#[test]
fn normalization_skips_iec_resistors_but_allows_manual_edits() {
    use eda_engine::{appearance::body_candidate, sourcing};
    let mut generated = sourcing::resistor_symbol(eda_model::Id::new_v4());
    generated.import = None;
    assert!(body_candidate(&generated).is_err());
    let mut sample = sample_part("kicad", "copperfold-kicad-sample", "CF-D2");
    assert!(body_candidate(&sample.symbol).unwrap().review_only);
    for prefix in ["R", "r?", "R14"] {
        sample.symbol.import.as_mut().unwrap().prefix = prefix.into();
        assert!(body_candidate(&sample.symbol).is_err());
    }
    let mut split = split_outline().symbol;
    split.import.as_mut().unwrap().prefix = "R".into();
    assert!(body_candidate(&split).is_err());
    split.import.as_mut().unwrap().prefix = "RL".into();
    assert!(body_candidate(&split).is_ok());

    let mut e = Engine::new(fixture::empty_project("manual"));
    let g = &sample.symbol.artwork[0];
    e.execute(
        e.revision(),
        Command::ImportLibraryPart {
            part: Box::new(sample.clone()),
        },
    )
    .unwrap();
    for filled in [true, false] {
        apply(&mut e, vec![set_body(g, filled)]);
        let stored = e.snapshot().symbols.symbols.last().unwrap();
        assert_eq!(stored.artwork[0].filled, filled);
        assert!(body_candidate(stored).is_err());
    }
}

#[test]
fn color_target_must_be_unique_and_deleted_anchors_are_pruned() {
    use eda_engine::connectivity::compile;
    let state = fixture::power_io();
    let wires: Vec<_> = compile(&state)
        .into_iter()
        .filter_map(|n| {
            state
                .schematic
                .wires
                .iter()
                .find(|w| n.drawing_ids.contains(&w.id))
                .map(|w| w.id)
        })
        .collect();
    let id = wires[0];
    assert!(appearance::unique_wire_for_hits(&state, &[id].into(), |_| false).is_some());
    assert!(appearance::unique_wire_for_hits(&state, &[id, wires[1]].into(), |_| false).is_none());
    let mut engine = Engine::new(state);
    apply(
        &mut engine,
        vec![Edit::Net {
            wire_id: id,
            color: Some([5, 4, 3]),
        }],
    );
    engine
        .execute(
            engine.revision(),
            Command::DeleteSchematicWire { wire_id: id },
        )
        .unwrap();
    assert!(
        engine
            .snapshot()
            .schematic
            .sheets
            .iter()
            .all(|s| !s.net_colors.contains_key(&id))
    );
    let transaction_id = engine.undo_tip().unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(appearance::resolved(engine.snapshot())[&id], [5, 4, 3]);
}

#[test]
fn transfer_options_preserve_existing_pcb_color_even_during_a_rename() {
    use appearance::NetColorOptions;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut s = load_project(&root).unwrap();
    let net = &mut s.pcb.nets[0];
    let id = net.id;
    let old = Some([5, 6, 7]);
    net.color = old;
    let mut engine = Engine::new(s);
    for (compare, generate) in [(false, true), (true, false), (true, true)] {
        let options = NetColorOptions { compare, generate };
        engine
            .execute(
                engine.revision(),
                Command::SetProjectOptions {
                    references: None,
                    automatic: None,
                    buses: None,
                    parameters: None,
                    modes: Default::default(),
                    net_colors: Some(options),
                },
            )
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("options.edaproj");
        save_all(&path, engine.snapshot()).unwrap();
        let mut s = load_project(&path).unwrap();
        assert_eq!(NetColorOptions::read(&s.manifest), options);
        assert_eq!(
            eco::propose(&s, engine.revision()).rows.len(),
            usize::from(compare && generate)
        );
        s.pcb.nets[0].name = "Other".into();
        let proposal = eco::propose(&s, engine.revision());
        assert_eq!(proposal.rows.len(), 1);
        eco::execute(&mut s, &proposal, &[proposal.rows[0].id]);
        assert_ne!(s.pcb.nets[0].name, "Other");
        assert_eq!(
            s.pcb.nets.iter().find(|n| n.id == id).unwrap().color,
            if compare && generate { None } else { old }
        );
    }
}

#[test]
fn net_color_and_revision_do_not_rebuild_poured_copper() {
    use eda_engine::pours;
    use eda_model::{
        Layer,
        pcb::{Polygon, Zone},
    };
    use std::rc::Rc;
    let mut s = load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    let mut p = Polygon::new(
        Layer::TopCopper,
        Zone::Pour(s.pcb.nets[0].id),
        s.pcb.board.outline.clone(),
    );
    p.remove_dead = false;
    s.pcb.board.pours.polygons.push(p);
    let filled = pours::fill(&s);
    assert!(!filled.is_empty());
    s.pcb.nets[0].color = Some([10, 20, 30]);
    s.pcb.revision += 1;
    assert!(Rc::ptr_eq(&filled, &pours::fill(&s)));
    s.pcb.tracks[0].width += 1;
    assert!(!Rc::ptr_eq(&filled, &pours::fill(&s)));
}

#[test]
fn print_preserves_joined_background_local_colors_and_internal_detail() {
    let mut s = fixture::power_io();
    let mut sym = split_outline().symbol;
    let frame = appearance::body_frame(&sym).unwrap();
    for i in frame.sides {
        let ink = &mut sym.artwork[i].ink;
        ink.background = true;
        ink.frame_fill = true;
        ink.fill = Some([9, 8, 7]);
    }
    sym.artwork[2].ink.line = Some([4, 5, 6]);
    sym.artwork.swap(0, 2);
    let component = &mut s.schematic.components[0];
    component.symbol_id = sym.id;
    s.symbols.symbols.push(sym);
    let wire = &mut s.schematic.wires[0];
    wire.color = Some([22, 33, 44]);
    s.schematic.sheets[0]
        .net_colors
        .insert(wire.id, [99, 88, 77]);
    let print = |s: &eda_model::ProjectState| {
        eda_engine::publishing::schematics(s, &Default::default())
            .unwrap()
            .remove(0)
            .svg
    };
    let svg = print(&s);
    assert!(svg.find("#090807").unwrap() < svg.find("#040506").unwrap());
    assert!(svg.contains("#16212c") && !svg.contains("#63584d"));
    let symbol = s.symbols.symbols.last_mut().unwrap();
    let frame = appearance::body_frame(symbol).unwrap();
    let mut ink = symbol.artwork[frame.sides[0]].ink;
    ink.background = false;
    frame.set_style(symbol, ink, true);
    let preview = frame.joined_for_display(symbol);
    assert_eq!(preview.artwork[0].ink.fill, Some([9, 8, 7]));
    assert_eq!(preview.artwork[1].ink.line, Some([4, 5, 6]));
    let svg = print(&s);
    assert!(svg.find("#090807").unwrap() < svg.find("#040506").unwrap());
    let symbol = s.symbols.symbols.last_mut().unwrap();
    let detail = &mut symbol.artwork[0];
    detail.vertices = vec![
        eda_model::Point::new(0, 0),
        eda_model::Point::new(500000, 0),
        eda_model::Point::new(0, 500000),
    ];
    detail.filled = true;
    detail.ink.background = true;
    detail.ink.fill = Some([4, 5, 6]);
    let preview = appearance::body_frame(symbol)
        .unwrap()
        .joined_for_display(symbol);
    assert_eq!(
        appearance::paint_order(&preview).next().unwrap().ink.fill,
        Some([9, 8, 7])
    );
    let svg = print(&s);
    assert!(svg.find("#090807").unwrap() < svg.find("#040506").unwrap());
    s.schematic.components[0].part_options.local_colors = Some(LocalColors {
        lines: [11, 12, 13],
        pins: [14, 15, 16],
        fill: [17, 18, 19],
    });
    let svg = print(&s);
    for color in ["#0b0c0d", "#0e0f10", "#111213"] {
        assert!(svg.contains(color));
    }
    assert!(!svg.contains("#090807") && !svg.contains("#040506"));
}

#[test]
fn printed_resistor_keeps_two_pin_leads_distinct_from_body() {
    let mut s = fixture::power_io();
    let c = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    c.part_options.local_colors = Some(LocalColors {
        lines: [101, 102, 103],
        pins: [18, 52, 86],
        fill: [90, 80, 70],
    });
    let svg = eda_engine::publishing::schematics(&s, &Default::default())
        .unwrap()
        .remove(0)
        .svg;
    assert_eq!(svg.matches("stroke=\"#123456\"").count(), 2);
    assert_eq!(svg.matches("stroke=\"#656667\"").count(), 1);
}

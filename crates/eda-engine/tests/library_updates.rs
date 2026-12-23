use eda_engine::{
    Command, CommandResult, Coordinate, Engine,
    component_library::{Entry, capture, updates::*},
    eco, fixture,
    generic::{self, Target},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Unit};

fn mm(x: i32, y: i32) -> Coordinate {
    Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Millimeter,
    }
}
fn run(e: &mut Engine, c: Command) -> CommandResult {
    e.execute(e.revision(), c).unwrap()
}
fn place(e: &mut Engine, sheet_id: Id, name: &str, x: i32, entry: &Entry) -> Id {
    run(
        e,
        Command::UseRevision {
            entry: Box::new(entry.clone()),
            target: Target::Place {
                sheet_id,
                designator: name.into(),
                position: mm(x, 40),
                rotation: 0,
                mirrored: false,
                cut_wire: None,
            },
        },
    )
    .changed_object_ids[0]
}
fn change(component_id: Id) -> Edit {
    Edit {
        component_id,
        action: Action::Update {
            entry: 0,
            keep_value: false,
            keep_ratings: false,
            keep_mode: false,
        },
    }
}
fn command(plan: &Plan) -> Command {
    Command::UpdateFromLibraries {
        plan: Box::new(plan.clone()),
    }
}
#[test]
fn selective_update_compares_source_instances_and_reopens() {
    let mut e = Engine::new(fixture::empty_project("updates"));
    let parent = e.snapshot().schematic.sheets[0].id;
    let child = run(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "Channel".into(),
            position: mm(30, 110),
        },
    )
    .changed_object_ids[0];
    run(
        &mut e,
        Command::PlaceSheetInstance {
            parent,
            child,
            name: "Zone2".into(),
            position: mm(80, 110),
        },
    );
    let mut spec = generic::search("20k 0805").remove(0);
    let first = capture(e.snapshot(), spec.clone(), None, None).unwrap();
    let a = place(&mut e, parent, "R1", 35, &first);
    let b = place(&mut e, child, "R2", 40, &first);
    let skip = place(&mut e, parent, "R3", 65, &first);
    spec.value = "22k".into();
    spec.package = "0603".into();
    let next = capture(e.snapshot(), spec.clone(), Some(a), None).unwrap();
    let mut entries = vec![first.clone(), next.clone()];
    let rows = scan(e.snapshot(), &entries).unwrap();
    assert!(
        rows.iter().all(|r| r.successor == Some(1) && !r.modified),
        "{rows:?}"
    );
    assert_eq!(
        rows.iter()
            .find(|r| r.component_id == b)
            .unwrap()
            .references
            .len(),
        2
    );
    assert!(
        scan(e.snapshot(), &[])
            .unwrap()
            .iter()
            .all(|r| r.status == "Missing revision")
    );
    spec.value = "33k".into();
    entries.push(capture(e.snapshot(), spec, Some(a), None).unwrap());
    assert!(
        scan(e.snapshot(), &entries)
            .unwrap()
            .iter()
            .all(|r| r.status == "Conflicting successors" && r.successor.is_none())
    );
    let mut plan = Plan {
        entries: vec![next],
        edits: vec![change(a), change(b)],
    };
    let Action::Update { keep_value, .. } = &mut plan.edits[1].action else {
        unreachable!()
    };
    *keep_value = true;
    let prior = e.snapshot().clone();
    let start = e.revision();
    let mut bad = plan.clone();
    bad.edits.push(change(b));
    assert!(e.execute(start, command(&bad)).is_err());
    assert_eq!(&prior, e.snapshot());
    let (report, trial) = preview(e.snapshot(), start, &plan).unwrap();
    assert_eq!(&prior, e.snapshot());
    assert_eq!(report.changes.len(), 2);
    let applied = run(&mut e, command(&plan));
    assert!(applied.changed_document_ids.contains(&prior.schematic.id));
    assert!(
        applied
            .changed_document_ids
            .contains(&prior.schematic.sheets[1].file.unwrap().0)
    );
    assert_eq!(
        trial.schematic.components,
        e.snapshot().schematic.components
    );
    assert_eq!(prior.pcb, e.snapshot().pcb);
    assert!(e.execute(start, command(&plan)).is_err());
    assert!(e.execute(e.revision(), command(&plan)).is_err());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("project.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let saved = load_project(&path).unwrap();
    let rows = scan(&saved, &plan.entries).unwrap();
    let row = |id| rows.iter().find(|r| r.component_id == id).unwrap();
    assert_eq!(row(a).status, "Current");
    assert!(row(b).modified);
    assert_eq!(row(skip).revision, Some(1));
    assert_eq!(
        saved
            .schematic
            .components
            .iter()
            .find(|c| c.id == b)
            .unwrap()
            .value,
        "20k"
    );
    run(
        &mut e,
        Command::Undo {
            transaction_id: applied.transaction_id.unwrap(),
        },
    );
    assert_eq!(
        prior.schematic.components,
        e.snapshot().schematic.components
    );
}
#[test]
fn replace_a_routed_device_by_explicit_terminal_mapping() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog_power_io/design.edaproj");
    let mut e = Engine::new(load_project(&root).unwrap());
    let spec = generic::search("20k 0805").remove(0);
    let part = spec.part().unwrap();
    let symbol_id = part.symbol.id;
    let footprint_id = part.footprint.id;
    run(
        &mut e,
        Command::ImportLibraryPart {
            part: Box::new(part),
        },
    );
    let state = e.snapshot().clone();
    let r = state
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let mut plan = Plan {
        entries: vec![],
        edits: vec![Edit {
            component_id: r.id,
            action: Action::Replace {
                symbol_id,
                footprint_id,
                value: "20k".into(),
                pin_map: [("1".into(), "2".into()), ("2".into(), "2".into())].into(),
            },
        }],
    };
    assert!(e.execute(e.revision(), command(&plan)).is_err());
    assert_eq!(e.snapshot(), &state);
    let Action::Replace { pin_map, .. } = &mut plan.edits[0].action else {
        unreachable!()
    };
    pin_map.insert("2".into(), "1".into());
    let (review, _) = preview(e.snapshot(), e.revision(), &plan).unwrap();
    assert!(review.eco_after > 0);
    let applied = run(&mut e, command(&plan));
    assert_eq!(state.pcb, e.snapshot().pcb);
    let edited = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.id == r.id)
        .unwrap();
    assert_eq!(edited.symbol_id, symbol_id);
    assert_eq!(edited.designator, r.designator);
    assert_eq!(edited.value, "20k");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replaced.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let reopened = load_project(&path).unwrap();
    let mapped = |s: &eda_model::ProjectState| {
        eda_engine::connectivity::compile(s)
            .into_iter()
            .filter_map(|n| {
                let pin = n.pins.iter().find(|p| p.component_id == r.id)?;
                Some((pin.number.clone(), (pin.position, n.names, n.drawing_ids)))
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let old = mapped(&state);
    let new = mapped(&reopened);
    assert_eq!(old["1"], new["2"]);
    assert_eq!(old["2"], new["1"]);
    let mut board = Engine::new(reopened);
    let proposal = eco::propose(board.snapshot(), board.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    run(
        &mut board,
        Command::ApplyEco {
            proposal,
            enabled_row_ids,
        },
    );
    assert!(
        eco::propose(board.snapshot(), board.revision())
            .rows
            .is_empty()
    );
    assert_eq!(
        eco::propose(e.snapshot(), e.revision()).rows.len(),
        review.eco_after
    );
    run(
        &mut e,
        Command::Undo {
            transaction_id: applied.transaction_id.unwrap(),
        },
    );
    assert_eq!(
        state.schematic.components,
        e.snapshot().schematic.components
    );
    assert_eq!(state.schematic.bindings, e.snapshot().schematic.bindings);
}

#[test]
fn replace_vertical_capacitor_from_horizontal_library_symbol() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io/power_io.edaproj");
    let mut e = Engine::new(load_project(&root).unwrap());
    let mut spec = generic::family("electro").unwrap().draft();
    spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 20000)));
    let part = spec.part().unwrap();
    let symbol_id = part.symbol.id;
    let footprint_id = part.footprint.id;
    run(
        &mut e,
        Command::ImportLibraryPart {
            part: Box::new(part),
        },
    );
    let component_id = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "C1")
        .unwrap()
        .id;
    let plan = Plan {
        entries: vec![],
        edits: vec![Edit {
            component_id,
            action: Action::Replace {
                symbol_id,
                footprint_id,
                value: "10uF".into(),
                pin_map: [("1".into(), "1".into()), ("2".into(), "2".into())].into(),
            },
        }],
    };
    let (review, _) = preview(e.snapshot(), e.revision(), &plan).unwrap();
    assert_eq!(review.erc_before, 0);
    assert_eq!(review.erc_after, 1);
    assert!(
        review.changes[0]
            .notes
            .iter()
            .any(|line| line.contains("ERC_GENERIC_COMPONENT"))
    );
    run(&mut e, command(&plan));
}

#[test]
fn corrected_relay_pitch_reaches_both_channels_but_skips_parent() {
    let mut e = Engine::new(fixture::empty_project("relays"));
    let parent = e.snapshot().schematic.sheets[0].id;
    let child = run(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "Driver".into(),
            position: mm(20, 100),
        },
    )
    .changed_object_ids[0];
    run(
        &mut e,
        Command::PlaceSheetInstance {
            parent,
            child,
            name: "Second".into(),
            position: mm(90, 100),
        },
    );
    let mut spec = generic::family("relay").unwrap().draft();
    spec.arrays = vec![generic::PadArray {
        columns: 4,
        rows: 1,
        pitch_x_um: 5000,
        ..Default::default()
    }];
    let old = capture(e.snapshot(), spec.clone(), None, None).unwrap();
    let fixed = place(&mut e, parent, "K1", 40, &old);
    let repeated = place(&mut e, child, "K2", 50, &old);
    let synchronize = |e: &mut Engine| {
        let proposal = eco::propose(e.snapshot(), e.revision());
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        run(
            e,
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        );
    };
    synchronize(&mut e);
    let original = e.snapshot().pcb.clone();
    spec.arrays[0].pitch_x_um = 5080;
    let revised = capture(e.snapshot(), spec, Some(repeated), None).unwrap();
    let plan = Plan {
        entries: vec![revised],
        edits: vec![change(repeated)],
    };
    let (report, _) = preview(e.snapshot(), e.revision(), &plan).unwrap();
    assert_eq!(report.eco_before, 0);
    assert_eq!(report.eco_after, 2);
    assert_ne!(
        report.changes[0].before.lands,
        report.changes[0].after.lands
    );
    run(&mut e, command(&plan));
    assert_eq!(&original, &e.snapshot().pcb);
    synchronize(&mut e);
    let reference = e
        .snapshot()
        .schematic
        .components
        .iter()
        .find(|c| c.id == fixed)
        .unwrap();
    assert_eq!(
        reference.part_options.library_revision.as_deref(),
        Some(&old.identity)
    );
    let old_fp = reference.footprint_id.unwrap();
    assert_eq!(
        e.snapshot()
            .pcb
            .components
            .iter()
            .filter(|v| v.footprint_id == old_fp)
            .count(),
        1
    );
    assert_eq!(e.snapshot().pcb.components.len(), 3);
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
}

#[test]
fn revision_comparison_guards_both_models_and_preserves_redo() {
    let mut e = Engine::new(fixture::empty_project("revision"));
    let sheet = e.snapshot().schematic.sheets[0].id;
    let mut spec = generic::family("electro").unwrap().draft();
    spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 12500)));
    spec.ratings.voltage_mv = 25000;
    let first = capture(e.snapshot(), spec.clone(), None, None).unwrap();
    let id = place(&mut e, sheet, "C1", 30, &first);
    place(&mut e, sheet, "C2", 50, &first);
    spec.ratings.voltage_mv = 35000;
    spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 20000)));
    let next = capture(e.snapshot(), spec.clone(), Some(id), None).unwrap();
    let diff = next.compare(e.snapshot(), Some(id)).unwrap().join("\n");
    for field in [
        "25000 -> 35000",
        "12500 -> 20000",
        "ECO",
        &first.identity.digest,
        &next.identity.digest,
    ] {
        assert!(diff.contains(field), "{diff}");
    }
    let mut modified = e.snapshot().clone();
    let fp = first.spec.footprint().unwrap().id;
    modified
        .footprints
        .footprints
        .iter_mut()
        .find(|p| p.id == fp)
        .unwrap()
        .pads[0]
        .width += 1;
    assert!(next.compare(&modified, Some(id)).is_err());
    assert!(capture(&modified, spec.clone(), Some(id), None).is_err());
    let other = generic::family("r").unwrap().draft();
    assert!(capture(e.snapshot(), other, None, Some(&first)).is_err());
    let use_next = |component_id| Command::UseRevision {
        entry: Box::new(next.clone()),
        target: Target::Edit {
            component_id,
            reselected_order: false,
        },
    };
    let before = e.revision();
    let transaction_id = run(&mut e, use_next(id)).transaction_id.unwrap();
    run(&mut e, Command::Undo { transaction_id });
    let rev = e.revision();
    assert!(e.execute(before, use_next(id)).is_err());
    assert!(e.execute(rev, use_next(Id::new_v4())).is_err());
    assert_eq!(e.revision(), rev);
    run(&mut e, Command::Redo { transaction_id });
    let rows = &e.snapshot().schematic.components;
    assert_eq!(
        rows[0].part_options.library_revision.as_deref(),
        Some(&next.identity)
    );
    assert_eq!(
        rows[1].part_options.library_revision.as_deref(),
        Some(&first.identity)
    );
}

#[test]
fn only_explicit_restore_can_reuse_link_and_forks_block_the_whole_snapshot() {
    let mut e = Engine::new(fixture::empty_project("restore"));
    let sheet = e.snapshot().schematic.sheets[0].id;
    let mut spec = generic::search("20k 0805").remove(0);
    let first = capture(e.snapshot(), spec.clone(), None, None).unwrap();
    let a = place(&mut e, sheet, "R1", 30, &first);
    let b = place(&mut e, sheet, "R2", 60, &first);
    spec.value = "22k".into();
    let successor = capture(e.snapshot(), spec.clone(), Some(a), None).unwrap();
    spec.value = "47k".into();
    let fork = capture(e.snapshot(), spec.clone(), Some(a), None).unwrap();
    let gap = capture(e.snapshot(), spec.clone(), None, Some(&successor)).unwrap();
    let other = capture(e.snapshot(), spec, None, None).unwrap();
    let mut plan = Plan {
        entries: vec![successor.clone(), successor.clone()],
        edits: vec![change(a), change(b)],
    };
    preview(e.snapshot(), e.revision(), &plan).unwrap();
    let start = e.revision();
    let before = e.snapshot().clone();
    for entries in [
        vec![successor.clone(), fork],
        vec![gap],
        vec![other],
        vec![first.clone()],
    ] {
        plan.entries = entries;
        assert!(preview(e.snapshot(), start, &plan).is_err());
        assert!(e.execute(start, command(&plan)).is_err());
        assert_eq!(e.revision(), start);
        assert_eq!(e.snapshot(), &before);
    }
    let restore = Action::Restore {
        entry: 0,
        keep_value: false,
        keep_ratings: false,
        keep_mode: false,
    };
    plan.edits = vec![Edit {
        component_id: a,
        action: restore.clone(),
    }];
    assert!(preview(e.snapshot(), start, &plan).is_err());
    run(
        &mut e,
        Command::SetComponent {
            component_id: a,
            designator: None,
            value: Some("33k".into()),
            footprint_id: None,
        },
    );
    let local = e.snapshot().clone();
    assert!(first.compare(&local, Some(a)).is_err());
    let rows = scan(&local, &plan.entries).unwrap();
    assert_eq!(
        rows.iter().find(|r| r.component_id == a).unwrap().restore,
        Some(0)
    );
    assert_eq!(
        rows.iter().find(|r| r.component_id == b).unwrap().restore,
        None
    );
    let mut invalid = plan.clone();
    invalid.entries = vec![successor];
    assert!(preview(&local, e.revision(), &invalid).is_err());
    invalid.entries = vec![first.clone()];
    invalid.edits.push(Edit {
        component_id: b,
        action: restore,
    });
    assert!(e.execute(e.revision(), command(&invalid)).is_err());
    assert_eq!(e.snapshot(), &local);
    let result = run(&mut e, command(&plan));
    assert_eq!(
        e.snapshot().schematic.components,
        before.schematic.components
    );
    let transaction_id = result.transaction_id.unwrap();
    run(&mut e, Command::Undo { transaction_id });
    assert_eq!(
        e.snapshot().schematic.components,
        local.schematic.components
    );
    run(&mut e, Command::Redo { transaction_id });
    assert_eq!(
        e.snapshot().schematic.components,
        before.schematic.components
    );
}

#[test]
fn replacement_respects_locks_and_approval_ownership_across_channels() {
    use eda_engine::{active_bom as bom, assembly};
    let mut e = Engine::new(fixture::empty_project("replacement"));
    let parent = e.snapshot().schematic.sheets[0].id;
    let child = run(
        &mut e,
        Command::AddChildSheet {
            parent,
            name: "Driver".into(),
            position: mm(25, 110),
        },
    )
    .changed_object_ids[0];
    run(
        &mut e,
        Command::PlaceSheetInstance {
            parent,
            child,
            name: "Second".into(),
            position: mm(95, 110),
        },
    );
    let spec = generic::search("20k 0805").remove(0);
    let entry = capture(e.snapshot(), spec, None, None).unwrap();
    let peer = place(&mut e, parent, "R1", 35, &entry);
    let repeated = place(&mut e, child, "R2", 40, &entry);
    let line = assembly::bill_of_materials(e.snapshot()).remove(0);
    let design_id = bom::design_id(&line);
    let mut choice = bom::blank(&line);
    choice.part.manufacturer = "Example".into();
    choice.part.mpn = "Independent".into();
    choice.part.document = "Reference".into();
    choice.part.pin_map_checked = true;
    choice.part.fit_checked = true;
    choice.part.lifecycle = eda_model::sourcing::Lifecycle::Active;
    choice.part.ratings = bom::requirements(&line);
    let action = Action::Replace {
        symbol_id: line.symbol_id,
        footprint_id: line.footprint_id.unwrap(),
        value: line.value.into(),
        pin_map: [("1".into(), "2".into()), ("2".into(), "1".into())].into(),
    };
    for edit in [
        bom::Edit::Save {
            index: None,
            choice: Box::new(choice),
        },
        bom::Edit::Approve { index: 0 },
    ] {
        run(
            &mut e,
            Command::EditSolutions {
                design_id,
                edit: Box::new(edit),
            },
        );
    }
    let mut state = e.snapshot().clone();
    let c = state
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == repeated)
        .unwrap();
    c.part_options.generic.as_mut().unwrap().power_mw = 345;
    c.part_options.no_connect.push("2".into());
    c.mirrored = true;
    c.part_options.value_offset = Some(eda_model::Point::new(1000, 2000));
    let mut plan = Plan {
        entries: vec![],
        edits: vec![
            Edit {
                component_id: repeated,
                action: action.clone(),
            },
            Edit {
                component_id: peer,
                action,
            },
        ],
    };
    for lock_part in [true, false] {
        let mut locked = state.clone();
        let options = &mut locked
            .schematic
            .components
            .iter_mut()
            .find(|c| c.id == peer)
            .unwrap()
            .part_options;
        options.lock_part = lock_part;
        options.locked = !lock_part;
        let mut blocked = Engine::new(locked.clone());
        let rev = blocked.revision();
        assert!(blocked.execute(rev, command(&plan)).is_err());
        assert_eq!(blocked.revision(), rev);
        assert_eq!(blocked.snapshot(), &locked);
    }
    plan.edits.pop();
    let (report, trial) = preview(&state, e.revision(), &plan).unwrap();
    let change = &report.changes[0];
    assert_eq!(change.references.len(), 2);
    assert!(
        change
            .before
            .sourcing
            .iter()
            .all(|r| !r.contains("Independent"))
    );
    assert!(
        change
            .after
            .sourcing
            .iter()
            .any(|r| r.contains("Independent") && r.contains("1 approved"))
    );
    assert_eq!(trial.symbols.solutions, state.symbols.solutions);
    let new = trial
        .schematic
        .components
        .iter()
        .find(|c| c.id == repeated)
        .unwrap();
    assert!(new.mirrored);
    assert_eq!(
        new.part_options.value_offset,
        Some(eda_model::Point::new(1000, 2000))
    );
    assert_eq!(new.part_options.no_connect, ["1"]);
    assert!(new.part_options.library_revision.is_none());
    assert_eq!(new.part_options.generic, Some(Default::default()));
}

#[test]
fn replacement_rejects_a_detached_contact_even_on_an_intact_wire() {
    use eda_model::{Point, Wire, schematic::Junction};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io/power_io.edaproj");
    let mut e = Engine::new(load_project(&root).unwrap());
    let mut spec = generic::family("electro").unwrap().draft();
    spec.physical = Some(Box::new(eda_model::physical::Recipe::radial(10000, 20000)));
    let part = spec.part().unwrap();
    let action = Action::Replace {
        symbol_id: part.symbol.id,
        footprint_id: part.footprint.id,
        value: "10uF".into(),
        pin_map: [("1".into(), "1".into()), ("2".into(), "2".into())].into(),
    };
    run(
        &mut e,
        Command::ImportLibraryPart {
            part: Box::new(part),
        },
    );
    let mut state = e.snapshot().clone();
    let c = state
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "C1")
        .unwrap();
    let component_id = c.id;
    let sheet_id = c.sheet_id;
    let plan = Plan {
        entries: vec![],
        edits: vec![Edit {
            component_id,
            action,
        }],
    };
    let (_, trial) = preview(&state, e.revision(), &plan).unwrap();
    let pin = |s: &eda_model::ProjectState| {
        eda_engine::connectivity::compile(s)
            .into_iter()
            .flat_map(|n| n.pins)
            .find(|p| p.component_id == component_id && p.number == "1")
            .unwrap()
            .position
    };
    let a = pin(&state);
    let b = pin(&trial);
    assert_ne!(a, b);
    state.schematic.wires.clear();
    state.schematic.labels.clear();
    state.schematic.junctions.clear();
    // Put the old contact between the replacement and the fixed end.
    let tail = Point::new(a.x - (b.x - a.x) * 3, a.y - (b.y - a.y) * 3);
    state.schematic.wires.push(Wire {
        id: Id::new_v4(),
        sheet_id,
        vertices: vec![a, tail],
        color: None,
        width_um: None,
    });
    preview(&state, e.revision(), &plan).unwrap();
    state.schematic.junctions.push(Junction {
        id: Id::new_v4(),
        sheet_id,
        position: a,
    });
    let err = preview(&state, e.revision(), &plan).unwrap_err();
    assert!(format!("{err:#}").contains("connectivity"), "{err:#}");
}

#[test]
fn retained_designator_cannot_run_the_wrong_passive_after_replacement() {
    use eda_engine::simulation::{self as sim, Model};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/generic_rc/rc.edaproj");
    let mut e = Engine::new(load_project(&root).unwrap());
    let setup = sim::load(&root.with_extension("edasim")).unwrap();
    let check = |s: &eda_model::ProjectState| {
        let (catalog, targets) = sim::schematic_targets(s);
        let err = targets.prepare(&catalog, &setup).unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains("R1") && message.contains("Capacitor") && message.contains("Resistor"),
            "{message}"
        );
        assert_eq!(targets.passive_model("R1"), Some(&Model::Capacitor));
        let mut revised = setup.clone();
        let r = revised
            .parts
            .iter_mut()
            .find(|b| b.reference == "R1")
            .unwrap();
        r.model = Model::Inductor;
        assert!(targets.check_model(r).is_err());
        r.model = Model::Capacitor;
        targets.check_model(r).unwrap();
        // Two series capacitors leave OUT without a DC path.
        revised.sources.push(sim::Source {
            positive: "OUT".into(),
            ..Default::default()
        });
        assert!(
            targets
                .prepare(&catalog, &revised)
                .unwrap()
                .text
                .contains("1e-3")
        );
    };
    let component = |name: &str| {
        e.snapshot()
            .schematic
            .components
            .iter()
            .find(|c| c.designator == name)
            .unwrap()
    };
    let c = component("C1");
    let plan = Plan {
        entries: vec![],
        edits: vec![Edit {
            component_id: component("R1").id,
            action: Action::Replace {
                symbol_id: c.symbol_id,
                footprint_id: c.footprint_id.unwrap(),
                value: "1m".into(),
                pin_map: [("1".into(), "1".into()), ("2".into(), "2".into())].into(),
            },
        }],
    };
    let transaction_id = run(&mut e, command(&plan)).transaction_id.unwrap();
    check(e.snapshot());
    run(&mut e, Command::Undo { transaction_id });
    let (catalog, targets) = sim::schematic_targets(e.snapshot());
    targets.prepare(&catalog, &setup).unwrap();
    run(&mut e, Command::Redo { transaction_id });
    check(e.snapshot());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rc.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    check(&load_project(&path).unwrap());
}

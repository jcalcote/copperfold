use eda_engine::{
    Command, Coordinate, Engine, eco, fixture,
    library::{LibraryPart, authoring::*},
    simulation,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Unit};

fn custom_part() -> LibraryPart {
    let mut p = blank();
    let o = p.symbol.import.as_mut().unwrap();
    o.bodies.push(body());
    let mut cylinder = body();
    cylinder.cylindrical = true;
    cylinder.width = cylinder.depth;
    cylinder.standoff = mm(1.5);
    o.bodies.push(cylinder);
    o.spice_models.push(
        model(
            ".subckt CUSTOM P N\nR1 P N 1k\n.ends CUSTOM",
            &["2".into(), "1".into()],
        )
        .unwrap(),
    );
    p
}
fn save(part: LibraryPart, previous: Option<String>) -> Command {
    Command::SaveCustomPart {
        part: Box::new(part),
        previous,
    }
}
#[test]
fn create_place_transfer_roundtrip_and_reuse() {
    let mut e = Engine::new(fixture::empty_project("Custom"));
    let mut part = custom_part();
    e.execute(e.revision(), save(part.clone(), None)).unwrap();
    // Edit the library before placement. The generated STEP solid makes the
    // complete linked model round trip independent of any third-party assets.
    let mut solid = fixture::empty_project("Body");
    solid.pcb.board.outline = [(0., 0.), (2., 0.), (2., 1.), (0., 1.)]
        .map(|(x, y)| eda_model::Point::new(mm(x), mm(y)))
        .to_vec();
    let scene = eda_engine::mechanical::Scene::build(&solid, None).unwrap();
    part.footprint.details.step = Some(eda_model::schematic::StepModel {
        bindings: vec![],
        assets: vec![],
        missing: false,
        additional_placements: vec![],
        name: "test.step".into(),
        contents: scene.step(&solid).unwrap().0,
        placement: "(offset (xyz 0 0 1.6))(scale (xyz 1 1 1))(rotate (xyz 0 0 0))".into(),
    });
    let revision = std::mem::replace(
        &mut part.symbol.import.as_mut().unwrap().revision,
        Id::new_v4().to_string(),
    );
    e.execute(e.revision(), save(part.clone(), Some(revision)))
        .unwrap();
    assert_eq!(e.dirty_documents().len(), 2);
    e.execute(
        e.revision(),
        Command::AddComponent {
            catalog_part: None,
            package_id: None,
            mirrored: false,
            cut_wire: None,
            footprint_id: None,
            sheet_id: e.snapshot().schematic.sheets[0].id,
            symbol_id: part.symbol.id,
            position: Coordinate {
                x: "30".into(),
                y: "30".into(),
                unit: Unit::Millimeter,
            },
            rotation: 0,
            designator: "U1".into(),
            value: "test".into(),
        },
    )
    .unwrap();
    assert_eq!(e.snapshot().schematic.bindings.len(), 2);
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
    // Change the symbol authoring environment on a transferred part.
    let before = e.snapshot().clone();
    let rev = part.symbol.import.as_ref().unwrap().revision.clone();
    let mut edit = part.clone();
    edit.symbol.import.as_mut().unwrap().revision = Id::new_v4().to_string();
    edit.symbol.view = Some(eda_model::symbol_view::Options {
        snap_step: 500000,
        hidden: true,
        ..Default::default()
    });
    part.symbol.view = edit.symbol.view;
    let stale = e.revision();
    e.execute(stale, save(edit.clone(), Some(rev.clone())))
        .unwrap();
    assert!(
        e.execute(stale, save(edit.clone(), Some(rev.clone())))
            .is_err()
    );
    edit.symbol.view.as_mut().unwrap().snap_step = 0;
    assert!(e.execute(e.revision(), save(edit, Some(rev))).is_err());
    assert_eq!(before.pcb, e.snapshot().pcb);
    assert_eq!(before.schematic, e.snapshot().schematic);
    assert_eq!(before.footprints, e.snapshot().footprints);
    assert_eq!(
        e.snapshot()
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == part.symbol.id),
        Some(&part.symbol)
    );
    assert!(eco::propose(e.snapshot(), e.revision()).rows.is_empty());
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("custom.edaproj");
    save_all(&path, e.snapshot()).unwrap();
    let s = load_project(&path).unwrap();
    assert_eq!(s.pcb.pads.len(), 2);
    assert_eq!(s.pcb.components[0].footprint_id, part.footprint.id);
    let restored = open(
        &s,
        s.symbols
            .symbols
            .iter()
            .find(|x| x.id == part.symbol.id)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(restored, part);
    let asset = simulation::schematic_targets(&s).1.models["U1"][0].clone();
    let suggested = simulation::spice::Assignment::suggest(
        asset,
        &simulation::Part {
            value: String::new(),
            pins: Default::default(),
        },
    )
    .unwrap();
    assert_eq!(suggested.pins, ["2", "1"]);
    assert!(!suggested.reviewed);
    let mut modified = restored.clone();
    let previous = std::mem::replace(
        &mut modified.symbol.import.as_mut().unwrap().revision,
        Id::new_v4().to_string(),
    );
    modified
        .footprint
        .details
        .view
        .get_or_insert_default()
        .standard[1]
        .visible = false;
    modified.symbol.name = "Renamed".into();
    modified.symbol.pins[0].electrical_type = eda_model::ElectricalType::Input;
    let wiring = e.snapshot().schematic.clone();
    let board = e.snapshot().pcb.clone();
    e.execute(e.revision(), save(modified.clone(), Some(previous)))
        .unwrap();
    assert_eq!(e.snapshot().pcb, board);
    assert_eq!(e.snapshot().schematic, wiring);
    assert_eq!(
        owned(e.snapshot(), modified.symbol.id).unwrap().symbol.pins[0].electrical_type,
        eda_model::ElectricalType::Input
    );
    let mut moved = modified.clone();
    moved.symbol.pins[0].position.x += mm(1.);
    let rev = moved.symbol.import.as_ref().unwrap().revision.clone();
    assert!(e.execute(e.revision(), save(moved, Some(rev))).is_err());
    assert_eq!(
        open(e.snapshot(), &modified.symbol).unwrap().footprint,
        modified.footprint
    );
    let rev = modified.symbol.import.as_ref().unwrap().revision.clone();
    modified.footprint.pads[0].position.x += mm(0.5);
    assert!(
        e.execute(e.revision(), save(modified.clone(), Some(rev)))
            .is_err()
    );
    duplicate(&mut modified);
    modified.symbol.name.push_str(" Copy");
    e.execute(e.revision(), save(modified, None)).unwrap();
    assert_eq!(
        e.snapshot().pcb.components[0].footprint_id,
        part.footprint.id
    );
    let mut other = Engine::new(fixture::empty_project("second"));
    let mut portable: LibraryPart =
        serde_json::from_slice(&serde_json::to_vec(&part).unwrap()).unwrap();
    duplicate(&mut portable);
    assert_ne!(part.symbol.pins[0].id, portable.symbol.pins[0].id);
    other
        .execute(other.revision(), save(portable, None))
        .unwrap();
}
#[test]
fn edit_undo_reject_stale_and_invalid_models() {
    let mut e = Engine::new(fixture::empty_project("test"));
    let mut part = custom_part();
    e.execute(e.revision(), save(part.clone(), None)).unwrap();
    let before = e.snapshot().clone();
    let o = part.symbol.import.as_mut().unwrap();
    let revision = std::mem::replace(&mut o.revision, Id::new_v4().to_string());
    part.footprint.pads[0].drill = mm(0.6);
    e.execute(e.revision(), save(part.clone(), Some(revision.clone())))
        .unwrap();
    assert!(
        e.execute(e.revision(), save(part.clone(), Some(revision)))
            .is_err()
    );
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(
        e.snapshot().footprints.footprints,
        before.footprints.footprints
    );
    assert!(model(".control\nshell bad\n.endc", &[]).is_err());
    let mut invalid = part.clone();
    invalid.symbol.import.as_mut().unwrap().spice_models[0]
        .pin_hints
        .insert("N".into(), "3".into());
    assert!(validate(&invalid).is_err());
    part.footprint.pads[0].number = "3".into();
    assert!(validate(&part).is_err());
}
#[test]
fn bodies_have_closed_meshes_and_positive_volume() {
    let p = custom_part();
    let bodies = &p.symbol.import.as_ref().unwrap().bodies;
    for body in bodies {
        let mut edges = std::collections::HashMap::new();
        let mut volume = 0.;
        for [a, b, c] in mesh(body) {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let key = (x.map(f64::to_bits), y.map(f64::to_bits));
                *edges.entry(key).or_insert(0) += 1;
            }
            volume += a[0] * (b[1] * c[2] - c[1] * b[2])
                + a[1] * (b[2] * c[0] - c[2] * b[0])
                + a[2] * (b[0] * c[1] - c[0] * b[1]);
        }
        assert!(volume > 0.);
        for (&(a, b), n) in &edges {
            assert_eq!(*n, 1);
            assert_eq!(edges[&(b, a)], 1);
        }
    }
    let output = stl(bodies).unwrap();
    assert_eq!(output.matches("facet normal").count(), 208);
    assert!(!output.contains("NaN"));
}

#[test]
fn catch_pad_shorts_and_flag_reversed_library_mappings() {
    let mut part = custom_part();
    let asset = part.simulation_models()[0].clone();
    let def = simulation::spice::definition(&asset).unwrap();
    let assignment = simulation::spice::Assignment {
        asset,
        reviewed: true,
        pins: vec!["1".into(), "2".into()],
    };
    assert_eq!(assignment.mapping_warnings(&def).len(), 2);
    part.footprint.pads[1].position = part.footprint.pads[0].position;
    assert!(validate(&part).unwrap_err().to_string().contains("overlap"));
}

#[test]
fn footprint_view_only_edits_preserve_revision_and_physical_part() {
    use eda_model::footprint_view::Profile;
    let mut e = Engine::new(fixture::empty_project("Views"));
    let mut p = blank();
    p.footprint.details.view = Some(Profile::default());
    e.execute(e.revision(), save(p.clone(), None)).unwrap();
    let before = e.snapshot().clone();
    let rev = std::mem::replace(
        &mut p.symbol.import.as_mut().unwrap().revision,
        Id::new_v4().to_string(),
    );
    p.footprint.details.view.as_mut().unwrap().standard[8].visible = false;
    e.execute(e.revision(), save(p.clone(), Some(rev))).unwrap();
    assert_eq!(before.symbols, e.snapshot().symbols);
    assert_eq!(before.pcb, e.snapshot().pcb);
    let f = e
        .snapshot()
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == p.footprint.id)
        .unwrap();
    assert_eq!(f, &p.footprint);
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: e.undo_tip().unwrap(),
        },
    )
    .unwrap();
    assert_eq!(
        before.footprints.footprints,
        e.snapshot().footprints.footprints
    );
}

#[test]
fn footprint_hidden_layers_do_not_affect_power_io_outputs() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = load_project(&path).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let engine = Engine::new(state.clone()); // Keep the report session ID constant.
    let output = |name: &str, state: &eda_model::ProjectState| {
        eda_engine::export::generate(state, engine.revision(), &tmp.path().join(name))
            .unwrap()
            .files
            .into_iter()
            .map(|f| (f.path, f.sha256))
            .collect::<Vec<_>>()
    };
    let baseline = output("before", &state);
    assert!(baseline.iter().any(|(path, _)| path.ends_with(".drl")));
    for f in &mut state.footprints.footprints {
        let view = f.details.view.get_or_insert_default();
        for s in &mut view.standard {
            s.visible = false;
        }
    }
    let dest = tmp.path().join("native.edaproj");
    save_all(&dest, &state).unwrap();
    let reopened = load_project(&dest).unwrap();
    assert_eq!(state.footprints, reopened.footprints);
    assert_eq!(baseline, output("after", &reopened));
}

#[test]
fn delete_custom_pairs_rechecks_all_links_and_history() {
    let mut e = Engine::new(fixture::empty_project("Pairs"));
    let a = blank();
    let mut b = blank();
    b.symbol.name = "Second".into();
    b.footprint.name = "Second FP".into();
    for part in [&a, &b] {
        e.execute(e.revision(), save(part.clone(), None)).unwrap();
    }
    let before = e.snapshot().clone();
    let delete = |symbols| Command::DeleteCustomParts { symbols };
    let batch = || delete(vec![a.symbol.id, b.symbol.id]);
    let mut shared = before.clone();
    shared
        .symbols
        .symbols
        .iter_mut()
        .find(|x| x.id == b.symbol.id)
        .unwrap()
        .import
        .as_mut()
        .unwrap()
        .alternate_footprint_ids
        .push(a.footprint.id);
    assert!(owned(&shared, a.symbol.id).is_err());
    assert!(
        e.execute(e.revision(), delete(vec![a.symbol.id, Id::new_v4()]))
            .is_err()
    );
    assert_eq!(e.snapshot(), &before);
    let old = e.revision();
    e.execute(old, batch()).unwrap();
    assert!(
        e.snapshot().symbols.symbols.len() + 2 == before.symbols.symbols.len()
            && e.snapshot().footprints.footprints.len() + 2 == before.footprints.footprints.len()
    );
    let transaction_id = e.undo_tip().unwrap();
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert_eq!(e.snapshot().symbols.symbols, before.symbols.symbols);
    assert_eq!(
        e.snapshot().footprints.footprints,
        before.footprints.footprints
    );
    assert!(e.execute(old, batch()).is_err());
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert!(
        e.snapshot().symbols.symbols.len() + 2 == before.symbols.symbols.len()
            && e.snapshot().footprints.footprints.len() + 2 == before.footprints.footprints.len()
    );
}

#[test]
fn library_retry_requires_matching_intent_and_exact_file_contents() {
    use eda_format::project_io::save_documents;
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("pair.edaproj");
    let mut e = Engine::new(fixture::empty_project("Pair"));
    save_all(&manifest, e.snapshot()).unwrap();
    e.execute(e.revision(), save(blank(), None)).unwrap();
    let state = e.snapshot();
    let ids = [state.symbols.id, state.footprints.id];
    // The writer visits manifest order, which can put either library first.
    let pair = state
        .manifest
        .documents
        .iter()
        .filter(|doc| ids.contains(&doc.id))
        .collect::<Vec<_>>();
    assert_eq!(pair.len(), 2);
    let read = |i: usize| std::fs::read(dir.path().join(&pair[i].path)).unwrap();
    let prior = [read(0), read(1)];
    // Force a real partial write so the retry uses the actual bound journal.
    let blocker = dir.path().join(".eda/history").join(pair[1].id.to_string());
    std::fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    std::fs::write(&blocker, b"blocked history directory").unwrap();
    assert!(save_documents(&manifest, state, Some(&ids)).is_err());
    assert_ne!(read(0), prior[0]);
    assert_eq!(read(1), prior[1]);
    std::fs::remove_file(blocker).unwrap();
    let journal = dir.path().join(".eda/save-all.intent");
    let second = dir.path().join(&pair[1].path);
    std::fs::write(&second, b"foreign").unwrap();
    assert!(save_documents(&manifest, state, Some(&ids)).is_err());
    assert_eq!(read(1), b"foreign");
    assert!(journal.exists());
    std::fs::write(&second, &prior[1]).unwrap();
    save_documents(&manifest, state, Some(&ids)).unwrap();
    assert!(!journal.exists());
    let reopened = load_project(&manifest).unwrap();
    assert_eq!(reopened.symbols, state.symbols);
    assert_eq!(reopened.footprints, state.footprints);
}

#[test]
fn lead_from_hotspot_survives_both_formats_and_rejects_malformed_geometry() {
    use eda_model::Point;
    let mut part = blank();
    let mut e = Engine::new(fixture::empty_project("Pins"));
    let terminal = part.symbol.pins[0].position;
    assert_eq!(
        part.symbol.pins[0].shoulder(),
        Some(Point::new(-1_000_000, 0))
    );
    for (x, y) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
        part.symbol.pins[0].lead = Some(Point::new(x * mm(3.), y * mm(3.)));
        let portable: LibraryPart =
            serde_json::from_slice(&serde_json::to_vec(&part).unwrap()).unwrap();
        let previous = e
            .snapshot()
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == part.symbol.id)
            .map(|s| s.import.as_ref().unwrap().revision.clone());
        part = portable;
        part.symbol.import.as_mut().unwrap().revision = Id::new_v4().to_string();
        e.execute(e.revision(), save(part.clone(), previous))
            .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("pin.edaproj");
        save_all(&path, e.snapshot()).unwrap();
        let restored = owned(&load_project(&path).unwrap(), part.symbol.id).unwrap();
        let p = &restored.symbol.pins[0];
        assert_eq!(p.position, terminal);
        assert_eq!(
            p.shoulder(),
            Some(Point::new(terminal.x + x * mm(3.), terminal.y + y * mm(3.)))
        );
    }
    for (x, y) in [(0, 0), (1, 1), (i64::MIN, 0), (0, i64::MAX)] {
        part.symbol.pins[0].lead = Some(Point::new(x, y));
        assert!(validate(&part).is_err());
    }
}

#[test]
fn unchanged_revision_in_edit_cannot_authorize_an_obsolete_draft() {
    let mut e = Engine::new(fixture::empty_project("Revision"));
    let mut part = blank();
    let rev = part.symbol.import.as_ref().unwrap().revision.clone();
    e.execute(e.revision(), save(part.clone(), None)).unwrap();
    let mut stale = part.clone();
    part.symbol.name = "Second".into();
    e.execute(e.revision(), save(part.clone(), Some(rev.clone())))
        .unwrap();
    let current = owned(e.snapshot(), part.symbol.id).unwrap();
    assert_ne!(current.symbol.import.as_ref().unwrap().revision, rev);
    stale.symbol.pins[0].required = false;
    assert!(e.execute(e.revision(), save(stale, Some(rev))).is_err());
    assert_eq!(owned(e.snapshot(), part.symbol.id).unwrap(), current);
}

#[test]
fn portable_validation_rejects_duplicate_pin_ids_before_copy() {
    let mut part = blank();
    part.symbol.pins[0].id = part.symbol.pins[1].id;
    assert!(
        validate(&part)
            .unwrap_err()
            .to_string()
            .contains("Duplicate symbol pin identity")
    );
}

#[test]
fn native_lead_is_optional_and_absence_keeps_legacy_hotspots() {
    use eda_format::model_codec::{decode_symbols, encode_symbols};
    let mut state = fixture::empty_project("Legacy");
    let part = blank();
    state.symbols.symbols = vec![part.symbol.clone()];
    let mut doc = encode_symbols(&state.symbols).unwrap();
    let pins = doc.streams.get_mut("Pins/Data").unwrap();
    assert_eq!(pins.len(), 2);
    for record in pins {
        let lead = record.fields.iter().find(|f| f.id == 13).unwrap();
        assert!(!lead.required);
        record.fields.retain(|f| f.id != 13);
    }
    let legacy = decode_symbols(&doc).unwrap();
    for (new, old) in part.symbol.pins.iter().zip(&legacy.symbols[0].pins) {
        assert_eq!(new.position, old.position);
        assert_eq!(old.lead, None);
    }
}

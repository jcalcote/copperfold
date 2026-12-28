use eda_engine::{Command, Coordinate, Engine, EngineError};
use eda_model::schematic::{FootprintLibrary, SymbolLibrary};
use eda_model::{
    Board, Id, Manifest, OutputJob, Pcb, Point, ProjectState, Schematic, Sheet, Symbol, Unit,
};
use std::collections::BTreeMap;

fn empty_project() -> (ProjectState, Id, Id) {
    let sheet_id = Id::new_v4();
    let symbol_id = Id::new_v4();
    let schematic = Schematic {
        id: Id::new_v4(),
        revision: 0,
        sheets: vec![Sheet {
            graphics: vec![],
            notes: vec![],
            text_variables: Default::default(),
            buses: vec![],
            directives: vec![],
            masks: vec![],
            pairs: vec![],
            net_colors: Default::default(),
            port_label_links: false,
            auto_net_names: false,
            file: None,
            symbols: vec![],
            ports: vec![],
            id: sheet_id,
            name: "Power".into(),
            width: 100,
            height: 100,
            snap_grid_native: eda_model::schematic::default_snap_grid_native(),
            visible_grid: true,
            page: Default::default(),
        }],
        components: vec![],
        wires: vec![],
        junctions: vec![],
        labels: vec![],
        bindings: vec![],
    };
    let board = Board {
        assembly: Default::default(),
        location_marks: None,
        land_policies: Default::default(),
        patterns: vec![],
        allow_soldermask_bridges_in_footprints: false,
        parameters: Default::default(),
        drawings: Default::default(),
        drops: Default::default(),
        primitives: vec![],
        fixed_copper: vec![],
        graphics: vec![],
        via_tenting: [false; 2],
        via_process: Default::default(),
        legend: vec![],
        pours: Default::default(),
        id: Id::new_v4(),
        outline: vec![
            Point::new(0, 0),
            Point::new(10, 0),
            Point::new(10, 10),
            Point::new(0, 10),
        ],
        timing: Default::default(),
        signals: Default::default(),
        placement: Default::default(),
        routing: Default::default(),
        stack: vec![],
        stack_details: Default::default(),
        copper_layers: 2,
        mounting_holes: vec![],
    };
    let pcb = Pcb {
        id: Id::new_v4(),
        revision: 0,
        board,
        components: vec![],
        pads: vec![],
        nets: vec![],
        tracks: vec![],
        vias: vec![],
        applied_constraints: vec![],
    };
    let mut state = ProjectState {
        manifest: Manifest {
            attachments: Default::default(),
            display_order: Default::default(),
            addition_order: Default::default(),
            variant_groups: Default::default(),
            variants: Default::default(),
            id: Id::new_v4(),
            name: "Test".into(),
            format_version: 1,
            revision: 0,
            documents: vec![],
            constraints: vec![],
            extensions: BTreeMap::new(),
        },
        schematic,
        pcb,
        symbols: SymbolLibrary {
            view: None,
            solutions: vec![],
            swap_groups: Default::default(),
            catalog_parts: vec![],
            id: Id::new_v4(),
            revision: 0,
            symbols: vec![Symbol {
                display: Default::default(),
                view: None,
                unit: None,
                pin_name_offset: None,
                annotations: vec![],
                artwork: vec![],
                import: None,
                id: symbol_id,
                name: "R".into(),
                pins: vec![],
            }],
        },
        footprints: FootprintLibrary {
            profile: None,
            id: Id::new_v4(),
            revision: 0,
            footprints: vec![],
        },
        active_bom: None,
        drawings: Default::default(),
        other_jobs: Default::default(),
        unavailable_jobs: Default::default(),
        output_job: OutputJob {
            registration: None,
            layout: None,
            variant_id: None,
            id: Id::new_v4(),
            revision: 0,
            name: "Output".into(),
            gerber_layers: vec![],
            drill_enabled: true,
            drc_enabled: true,
            extensions: BTreeMap::new(),
        },
    };
    use eda_model::DocumentKind as D;
    for (id, kind, path) in [
        (state.schematic.id, D::Schematic, "sheet.edasch"),
        (state.pcb.id, D::Pcb, "board.edapcb"),
        (state.symbols.id, D::SymbolLibrary, "symbols.edaschlib"),
        (
            state.footprints.id,
            D::FootprintLibrary,
            "footprints.edapcblib",
        ),
        (state.output_job.id, D::OutputJob, "output.edaoutjob"),
    ] {
        state.manifest.documents.push(eda_model::DocumentRef {
            id,
            kind,
            path: path.into(),
            format_version: 1,
        });
    }
    (state, sheet_id, symbol_id)
}

#[test]
fn stale_edit_rejected_and_undo_advances_revisions() {
    let (state, sheet_id, symbol_id) = empty_project();
    let mut engine = Engine::new(state);
    let r0 = engine.revision();
    let command = Command::AddComponent {
        catalog_part: None,
        package_id: None,
        mirrored: false,
        cut_wire: None,
        footprint_id: None,
        sheet_id,
        symbol_id,
        position: Coordinate {
            x: "1".into(),
            y: "2".into(),
            unit: Unit::Millimeter,
        },
        rotation: 0,
        designator: "R1".into(),
        value: "1k".into(),
    };
    let result = engine.execute(r0, command.clone()).expect("first edit");
    let schematic_id = engine.snapshot().schematic.id;
    assert_eq!(engine.snapshot().schematic.revision, 1);
    assert_eq!(result.changed_document_ids, vec![schematic_id]);
    assert_eq!(
        engine.execute(r0, command),
        Err(EngineError::StaleRevision {
            actual: result.new_revision
        })
    );
    assert_eq!(engine.snapshot().schematic.components.len(), 1);
    let undo = engine
        .execute(
            result.new_revision,
            Command::Undo {
                transaction_id: result.transaction_id.expect("transaction"),
            },
        )
        .expect("undo");
    assert!(engine.snapshot().schematic.components.is_empty());
    assert_eq!(engine.snapshot().schematic.revision, 2);
    assert_eq!(undo.new_revision.sequence, 2);
}

#[test]
fn set_component_json_distinguishes_omitted_and_cleared_footprint() {
    let id = Id::new_v4();
    let omitted: Command = serde_json::from_value(serde_json::json!({"operation":"set_component","args":{"component_id":id,"designator":null,"value":null}})).expect("omitted");
    let cleared: Command = serde_json::from_value(serde_json::json!({"operation":"set_component","args":{"component_id":id,"designator":null,"value":null,"footprint_id":null}})).expect("cleared");
    assert!(matches!(
        omitted,
        Command::SetComponent {
            footprint_id: None,
            ..
        }
    ));
    assert!(matches!(
        cleared,
        Command::SetComponent {
            footprint_id: Some(None),
            ..
        }
    ));
}

#[test]
fn redo_restores_the_same_wire_and_a_new_edit_closes_the_redo_branch() {
    let (state, sheet_id, _) = empty_project();
    let mut engine = Engine::new(state);
    let wire = Command::PlaceWire {
        sheet_id,
        vertices: [("1", "2"), ("4", "2")]
            .map(|(x, y)| Coordinate {
                x: x.into(),
                y: y.into(),
                unit: Unit::Millimeter,
            })
            .to_vec(),
    };
    let placed = engine.execute(engine.revision(), wire.clone()).unwrap();
    let id = placed.transaction_id.unwrap();
    let wires = engine.snapshot().schematic.wires.clone();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: id })
        .unwrap();
    assert_eq!(engine.redo_tip(), Some(id));
    assert!(matches!(
        engine.execute(placed.new_revision, Command::Redo { transaction_id: id }),
        Err(EngineError::StaleRevision { .. })
    ));
    assert_eq!(
        engine.execute(
            engine.revision(),
            Command::Redo {
                transaction_id: Id::new_v4()
            }
        ),
        Err(EngineError::WrongRedoTip)
    );
    engine
        .execute(engine.revision(), Command::Redo { transaction_id: id })
        .unwrap();
    assert_eq!(engine.snapshot().schematic.wires, wires);
    assert_eq!(engine.undo_tip(), Some(id));
    assert_eq!(engine.snapshot().schematic.revision, 3);
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: id })
        .unwrap();
    engine.execute(engine.revision(), wire).unwrap();
    assert_eq!(engine.redo_tip(), None);
    assert_eq!(
        engine.execute(engine.revision(), Command::Redo { transaction_id: id }),
        Err(EngineError::WrongRedoTip)
    );
}

#[test]
fn automatic_wire_dots_follow_tees_on_the_same_sheet() {
    let sheet = Id::new_v4();
    let wire = |sheet_id, a, b| eda_model::Wire {
        width_um: None,
        color: Default::default(),
        id: Id::new_v4(),
        sheet_id,
        vertices: vec![a, b],
    };
    let tee = Point::new(5, 3);
    let trunk = wire(sheet, Point::new(0, 3), Point::new(10, 3));
    let branch = wire(sheet, tee, Point::new(5, 10));
    let crossing = wire(sheet, Point::new(8, 0), Point::new(8, 5));
    let other_sheet = wire(Id::new_v4(), Point::new(2, 3), Point::new(2, 8));
    assert_eq!(
        eda_engine::connectivity::wire_junctions(&[trunk, branch, crossing, other_sheet]),
        vec![(sheet, tee)]
    );
}

#[test]
fn numbered_board_marks_are_optional_and_share_board_history() {
    use eda_format::model_codec::{decode_pcb, encode_pcb};
    let s = eda_engine::fixture::power_io();
    let board = s.pcb.clone();
    let legacy = encode_pcb(&board).unwrap();
    assert_eq!(decode_pcb(&legacy).unwrap().board.location_marks, None);
    let mut engine = Engine::new(s);
    let (p, q) = (Point::new(-113, 7501), Point::new(84027, -19));
    let mut set = |slot, position| {
        engine.execute(
            engine.revision(),
            Command::SetLocationMark { slot, position },
        )
    };
    set(9, p).unwrap();
    set(0, q).unwrap();
    set(9, q).unwrap();
    assert!(set(10, p).is_err());
    let transaction_id = engine.undo_tip().unwrap();
    engine
        .execute(engine.revision(), Command::Undo { transaction_id })
        .unwrap();
    let edited = &engine.snapshot().pcb;
    assert_eq!(
        engine.dirty_documents().iter().copied().collect::<Vec<_>>(),
        vec![board.id]
    );
    let marks = edited.board.location_marks.unwrap();
    assert_eq!(marks[0], Some(q));
    assert_eq!(marks[9], Some(p));
    let mut reopened = decode_pcb(&encode_pcb(edited).unwrap()).unwrap();
    assert_eq!(reopened.board.location_marks.take(), Some(marks));
    reopened.revision = board.revision;
    assert_eq!(reopened, board);
    engine
        .execute(engine.revision(), Command::Redo { transaction_id })
        .unwrap();
    assert_eq!(
        engine.snapshot().pcb.board.location_marks.unwrap()[9],
        Some(q)
    );
}

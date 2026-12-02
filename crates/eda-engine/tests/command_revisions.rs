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
            id: sheet_id,
            name: "Power".into(),
            width: 100,
            height: 100,
            snap_grid_native: eda_model::schematic::default_snap_grid_native(),
            visible_grid: true,
        }],
        components: vec![],
        wires: vec![],
        junctions: vec![],
        labels: vec![],
        bindings: vec![],
    };
    let board = Board {
        id: Id::new_v4(),
        outline: vec![
            Point::new(0, 0),
            Point::new(10, 0),
            Point::new(10, 10),
            Point::new(0, 10),
        ],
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
    let state = ProjectState {
        manifest: Manifest {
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
            id: Id::new_v4(),
            revision: 0,
            symbols: vec![Symbol {
                artwork: vec![],
                import: None,
                id: symbol_id,
                name: "R".into(),
                pins: vec![],
            }],
        },
        footprints: FootprintLibrary {
            id: Id::new_v4(),
            revision: 0,
            footprints: vec![],
        },
        output_job: OutputJob {
            id: Id::new_v4(),
            revision: 0,
            name: "Output".into(),
            gerber_layers: vec![],
            drill_enabled: true,
            drc_enabled: true,
            extensions: BTreeMap::new(),
        },
    };
    (state, sheet_id, symbol_id)
}

#[test]
fn stale_edit_rejected_and_undo_advances_revisions() {
    let (state, sheet_id, symbol_id) = empty_project();
    let mut engine = Engine::new(state);
    let r0 = engine.revision();
    let command = Command::AddComponent {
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

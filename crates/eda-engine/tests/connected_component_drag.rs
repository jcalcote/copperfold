use eda_engine::{Command, Coordinate, Engine, EngineError, checks};
use eda_model::{Point, ProjectState, Unit};
use std::path::Path;

fn board(name: &str) -> ProjectState {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    eda_format::project_io::load_project(&path).unwrap()
}

fn drag(
    engine: &mut Engine,
    part: &str,
    x: &str,
    y: &str,
) -> Result<eda_engine::CommandResult, EngineError> {
    let id = engine
        .snapshot()
        .pcb
        .components
        .iter()
        .find(|c| c.designator == part)
        .unwrap()
        .id;
    engine.execute(
        engine.revision(),
        Command::DragPcbComponent {
            component_id: id,
            position: Coordinate {
                x: x.into(),
                y: y.into(),
                unit: Unit::Millimeter,
            },
        },
    )
}

#[test]
fn led_drag_preserves_both_physical_contacts_and_undo_is_atomic() {
    let state = board("catalog_power_io/design.edaproj");
    let led = state
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "D1")
        .unwrap()
        .clone();
    let original = state.pcb.clone();
    let mut engine = Engine::new(state);
    let result = drag(&mut engine, "D1", "18", "13.5").unwrap();
    assert_eq!(result.changed_object_ids.len(), 3);
    assert!(result.changed_object_ids.contains(&led.id));
    let moved = engine.snapshot();
    assert!(checks::drc(moved).is_empty());
    let pos = moved
        .pcb
        .components
        .iter()
        .find(|c| c.id == led.id)
        .unwrap()
        .position;
    let delta = Point::new(pos.x - led.position.x, pos.y - led.position.y);
    for (old, new) in original.tracks.iter().zip(&moved.pcb.tracks) {
        let net = original.nets.iter().find(|n| n.id == new.net_id).unwrap();
        let terminals = |points: &[Point]| [points[0], *points.last().unwrap()];
        let mut expected = terminals(&old.vertices);
        let terminal = match net.name.as_str() {
            "GND" => 1,
            "LED_A" => 0,
            _ => {
                assert_eq!(old, new);
                continue;
            }
        };
        expected[terminal].x += delta.x;
        expected[terminal].y += delta.y;
        assert_eq!(terminals(&new.vertices), expected);
        assert_eq!(
            (new.id, new.width, new.layer, new.net_id),
            (old.id, old.width, old.layer, old.net_id)
        );
        assert!(new.vertices.windows(2).all(|p| {
            let dx = p[0].x.abs_diff(p[1].x);
            let dy = p[0].y.abs_diff(p[1].y);
            dx == 0 || dy == 0 || dx == dy
        }));
    }
    let no_op = drag(&mut engine, "D1", "18", "13.5").unwrap();
    assert!(no_op.transaction_id.is_none());
    let revision = engine.revision();
    assert!(matches!(
        drag(&mut engine, "D1", "8", "20.32"),
        Err(EngineError::ComponentDragBlocked(_))
    ));
    assert_eq!(engine.revision(), revision);
    assert_eq!(engine.undo_tip(), result.transaction_id);
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: result.transaction_id.unwrap(),
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.tracks, original.tracks);
    assert_eq!(engine.snapshot().pcb.components, original.components);
}

#[test]
fn smd_capacitor_drag_keeps_the_via_and_its_bottom_layer_route_fixed() {
    let state = board("power_io_routed/power_io.edaproj");
    let original = state.pcb.clone();
    let mut engine = Engine::new(state);
    let result = drag(&mut engine, "C1", "14", "12").unwrap();
    assert!(checks::drc(engine.snapshot()).is_empty());
    assert_eq!(original.vias, engine.snapshot().pcb.vias);
    let mut found = false;
    for (before, after) in original.tracks.iter().zip(&engine.snapshot().pcb.tracks) {
        if !result.changed_object_ids.contains(&before.id) {
            assert_eq!(before, after);
            continue;
        }
        assert_eq!(before.layer, eda_model::Layer::TopCopper);
        for via in &original.vias {
            if before.vertices.first() == Some(&via.position)
                || before.vertices.last() == Some(&via.position)
            {
                assert!(
                    after.vertices.first() == Some(&via.position)
                        || after.vertices.last() == Some(&via.position)
                );
                found = true;
            }
        }
    }
    assert!(found, "the moved terminal reaches an existing via");
}

#[test]
fn drag_cannot_silently_drop_a_mid_trace_pad_connection() {
    let mut state = board("catalog_power_io/design.edaproj");
    let ground = state.pcb.nets.iter().find(|n| n.name == "GND").unwrap().id;
    let track = state
        .pcb
        .tracks
        .iter_mut()
        .find(|t| t.net_id == ground)
        .unwrap();
    let end = *track.vertices.last().unwrap();
    track.vertices.last_mut().unwrap().x = end.x + 400_000;
    let tip = *track.vertices.last().unwrap();
    let findings = checks::drc(&state);
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].rule_id, "DRC_NET_ANTENNAE");
    assert_eq!(findings[0].position, Some(tip));
    let mut engine = Engine::new(state);
    let before = engine.snapshot().clone();
    assert!(matches!(
        drag(&mut engine, "D1", "18", "13.5"),
        Err(EngineError::ComponentDragBlocked(_))
    ));
    assert_eq!(engine.snapshot(), &before);
}

#[test]
fn moving_both_parts_in_either_order_lands_on_the_current_pad_centers() {
    for first in ["D1", "R1"] {
        let mut engine = Engine::new(board("catalog_power_io/design.edaproj"));
        let second = if first == "D1" { "R1" } else { "D1" };
        let move_down = |engine: &mut Engine, name: &str| {
            drag(engine, name, if name == "D1" { "18" } else { "31" }, "16").unwrap()
        };
        move_down(&mut engine, first);
        let intermediate = engine.snapshot().pcb.clone();
        let net = intermediate
            .nets
            .iter()
            .find(|n| n.name == "LED_A")
            .unwrap()
            .id;
        let interim_track = intermediate
            .tracks
            .iter()
            .find(|t| t.net_id == net)
            .unwrap();
        assert_eq!(interim_track.vertices.len(), 4);
        assert_eq!(interim_track.vertices[0].y, interim_track.vertices[1].y);
        assert_eq!(interim_track.vertices[2].y, interim_track.vertices[3].y);

        let result = move_down(&mut engine, second);
        let pcb = &engine.snapshot().pcb;
        let led = pcb
            .components
            .iter()
            .find(|c| c.designator == "D1")
            .unwrap()
            .position;
        let resistor = pcb
            .components
            .iter()
            .find(|c| c.designator == "R1")
            .unwrap()
            .position;
        // D1's 2.54 mm pitch and R1's rotated density-A lands are lib geometry.
        // Neither 1.27 mm nor 0.875 mm is a multiple of the 0.5 mm placement grid.
        let led_anode = Point::new(led.x + 500_000, led.y);
        let resistor_2 = Point::new(resistor.x - 344_488, resistor.y);
        let track = pcb.tracks.iter().find(|t| t.net_id == net).unwrap();
        assert_eq!(track.vertices, [led_anode, resistor_2]);
        let io = pcb.nets.iter().find(|n| n.name == "IO_IN").unwrap().id;
        assert_eq!(
            pcb.tracks.iter().find(|t| t.net_id == io).unwrap().vertices[0],
            Point::new(resistor.x + 344_488, resistor.y)
        );
        assert!(checks::drc(engine.snapshot()).is_empty());
        engine
            .execute(
                engine.revision(),
                Command::Undo {
                    transaction_id: result.transaction_id.unwrap(),
                },
            )
            .unwrap();
        assert_eq!(engine.snapshot().pcb.components, intermediate.components);
        assert_eq!(engine.snapshot().pcb.tracks, intermediate.tracks);
    }
}

#[test]
fn dragging_preserves_a_laterally_offset_pad_entry() {
    let mut state = board("catalog_power_io/design.edaproj");
    let net = state
        .pcb
        .nets
        .iter()
        .find(|n| n.name == "LED_A")
        .unwrap()
        .id;
    let track = state
        .pcb
        .tracks
        .iter_mut()
        .find(|t| t.net_id == net)
        .unwrap();
    // Enter R1 parallel to its horizontal centerline, 0.1 mm to one side.
    for p in &mut track.vertices {
        p.y += 39_370;
    }
    let end = *track.vertices.last().unwrap();
    let original = state
        .pcb
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .position;
    let mut engine = Engine::new(state);
    drag(&mut engine, "R1", "31", "16").unwrap();
    let pcb = &engine.snapshot().pcb;
    let moved = pcb
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap()
        .position;
    let new_end = pcb
        .tracks
        .iter()
        .find(|t| t.net_id == net)
        .unwrap()
        .vertices
        .last()
        .unwrap();
    assert_eq!(
        *new_end,
        Point::new(
            end.x + (moved.x - original.x),
            end.y + (moved.y - original.y)
        )
    );
    assert!(checks::drc(engine.snapshot()).is_empty());
}

#[test]
fn repeated_component_moves_refit_previously_bent_arms() {
    let mut e = Engine::new(board("catalog_power_io/design.edaproj"));
    for y in ["13.5", "12", "14", "13", "12", "15"] {
        drag(&mut e, "D1", "18", y).unwrap();
        assert!(checks::drc(e.snapshot()).is_empty());
        assert!(
            e.snapshot()
                .pcb
                .tracks
                .iter()
                .all(|t| t.vertices.len() <= 4)
        );
    }
}

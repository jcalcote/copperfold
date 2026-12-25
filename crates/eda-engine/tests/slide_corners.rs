use eda_engine::{Command, Coordinate, checks, commands::edit_routed_copper, fixture};
use eda_format::project_io::load_project;
use eda_model::{Id, Layer, Point, Track, Unit};

fn slide(id: Id, index: usize, motion: Point, push: bool, square: bool) -> Command {
    Command::SlideTrackSegment {
        push_first: false,
        hug_at: None,
        track_id: id,
        segment_index: index,
        offset: Coordinate {
            x: motion.x.to_string(),
            y: motion.y.to_string(),
            unit: Unit::Native,
        },
        push_vias: false,
        push_obstacles: push,
        zero_miter: square,
    }
}

#[test]
fn shrinking_corners_are_invariant_under_rotation_reflection_and_terminal_placement() {
    // Local X follows the selected segment. Local Y points toward the common corner.
    let mut state = fixture::empty_project("Slide geometry");
    let mut track = Track {
        width_nm: None,
        locked: false,
        id: Id::new_v4(),
        net_id: Id::new_v4(),
        layer: Layer::TopCopper,
        width: 100_000,
        vertices: Vec::new(),
    };
    for (tx, ty) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ] {
        for side in [-1, 1] {
            let point = |x, y| {
                Point::new(
                    8_000_000 + tx * x - side * ty * y,
                    6_000_000 + ty * x + side * tx * y,
                )
            };
            let motion = Point::new(-side * ty * 900_000, side * tx * 900_000);
            for (incoming, outgoing) in [(true, true), (true, false), (false, true), (false, false)]
            {
                let a = point(0, 0);
                let b = point(400_000, 0);
                let start = if incoming {
                    point(-300_000, -300_000)
                } else {
                    a
                };
                let end = if outgoing {
                    point(700_000, -300_000)
                } else {
                    b
                };
                track.vertices = vec![start, a, b, end];
                track.vertices.dedup();
                for square in [false, true] {
                    let span = if square {
                        0
                    } else if tx == 0 || ty == 0 {
                        70_710
                    } else {
                        50_000
                    };
                    let travel = (400_000 - span) / 2;
                    let mut expected = vec![
                        start,
                        point(travel, travel),
                        point(400_000 - travel, travel),
                        end,
                    ];
                    expected.dedup();
                    for push in [false, true] {
                        state.pcb.tracks = vec![track.clone()];
                        edit_routed_copper(
                            &mut state,
                            &slide(track.id, usize::from(incoming), motion, push, square),
                        )
                        .unwrap();
                        assert_eq!(state.pcb.tracks[0].vertices, expected);
                    }
                }
            }
        }
    }
}

#[test]
fn power_io_j2_and_r1_slides_hold_at_the_same_limit_after_overshoot() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let state = load_project(&manifest).unwrap();
    for (id, index, dx, dy, corner) in [
        (
            "b2a0bbc0-c1be-4f9d-a849-f323035439f3",
            1,
            -1,
            0,
            Point::new(14_350_394, 6_279_527),
        ),
        (
            "f6fd592a-a4c3-48fc-af29-0fcdb0e81d62",
            0,
            -1,
            1,
            Point::new(11_417_323, 5_649_606),
        ),
    ] {
        let id = Id::parse_str(id).unwrap();
        let index_in_board = state.pcb.tracks.iter().position(|t| t.id == id).unwrap();
        let original = &state.pcb.tracks[index_in_board];
        for push in [false, true] {
            for square in [false, true] {
                let mut near_limit = None;
                for travel in [500_000, 1_000_000, 100_000_000] {
                    let mut edited = state.clone();
                    let motion = Point::new(dx * travel, dy * travel);
                    assert_eq!(
                        edit_routed_copper(&mut edited, &slide(id, index, motion, push, square))
                            .unwrap(),
                        vec![id]
                    );
                    let points = &edited.pcb.tracks[index_in_board].vertices;
                    assert_eq!(points.first(), original.vertices.first());
                    assert_eq!(points.last(), original.vertices.last());
                    assert_eq!(points.contains(&corner), square);
                    assert_eq!(points, near_limit.get_or_insert_with(|| points.clone()));
                    assert!(checks::drc(&edited).is_empty());
                }
            }
        }
    }
}

#[test]
fn a_slide_can_pass_an_anchor_before_its_span_starts_shrinking() {
    let mut state = fixture::empty_project("Slide past anchor");
    let p = |x: i64, y: i64| Point::new(6_000_000 + x, 6_000_000 + y);
    // The outgoing diagonal initially shrinks. Once its fixed end is crossed,
    // it reverses, and the horizontal segment then shrinks to the corner.
    let mut track = Track {
        width_nm: None,
        locked: false,
        id: Id::new_v4(),
        net_id: Id::new_v4(),
        layer: Layer::TopCopper,
        width: 100_000,
        vertices: vec![p(0, 0), p(800_000, 0), p(1_000_000, 200_000)],
    };
    for odd in [0, 1] {
        track.vertices[1].x += odd;
        track.vertices[2].x += odd;
        for push in [false, true] {
            state.pcb.tracks = vec![track.clone()];
            edit_routed_copper(
                &mut state,
                &slide(track.id, 0, Point::new(0, 2_000_000), push, true),
            )
            .unwrap();
            let mut expected = vec![
                p(0, 0),
                p(600_000, 600_000),
                p(600_000 + odd, 600_000),
                p(1_000_000 + odd, 200_000),
            ];
            expected.dedup();
            assert_eq!(state.pcb.tracks[0].vertices, expected);
        }
    }
}

#[test]
fn deforming_a_committed_power_io_corner_preserves_connections() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    let mut state = load_project(&manifest).unwrap();
    let id = Id::parse_str("3604b32e-4e7b-468f-a3b3-3d9abbc1bba0").unwrap();
    let at = state.pcb.tracks.iter().position(|t| t.id == id).unwrap();
    edit_routed_copper(
        &mut state,
        &slide(id, 1, Point::new(-1_000_000, -1_000_000), true, true),
    )
    .unwrap();
    let square = state.clone();
    let corner = square.pcb.tracks[at].vertices[1];
    let deform = |index, distance: i64| Command::DeformRouteCorner {
        track_id: id,
        vertex_index: index,
        offset: Coordinate {
            x: distance.to_string(),
            y: distance.to_string(),
            unit: Unit::Native,
        },
    };
    assert!(edit_routed_copper(&mut state, &deform(usize::MAX, 100)).is_err());
    assert!(
        edit_routed_copper(&mut state, &deform(1, -100))
            .unwrap()
            .is_empty()
    );
    assert_eq!(state.pcb, square.pcb);
    assert_eq!(
        edit_routed_copper(&mut state, &deform(1, 100_000)).unwrap(),
        [id]
    );
    let mut expected = square.pcb.tracks[at].clone();
    expected.vertices.splice(
        1..=1,
        [
            Point::new(corner.x, corner.y + 200_000),
            Point::new(corner.x + 200_000, corner.y),
        ],
    );
    assert_eq!(state.pcb.tracks[at], expected);
    assert!(checks::drc(&state).is_empty());
    state.pcb.tracks[at] = square.pcb.tracks[at].clone();
    assert_eq!(state.pcb, square.pcb);
}

#[test]
fn blocked_catalog_rail_reports_the_physical_led_land_without_editing_copper() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/catalog_power_io/design.edaproj");
    let mut s = load_project(&manifest).unwrap();
    let before = s.pcb.clone();
    let net = s.pcb.nets.iter().find(|n| n.name == "+5V").unwrap().id;
    let track = s.pcb.tracks.iter().find(|t| t.net_id == net).unwrap().id;
    let error = edit_routed_copper(
        &mut s,
        &slide(track, 0, Point::new(0, -1_000_000), true, false),
    )
    .unwrap_err();
    assert_eq!(error.code(), "SlideBlocked");
    let eda_engine::EngineError::SlideObstruction {
        object_id,
        position,
        ..
    } = error
    else {
        panic!("{error}")
    };
    let pad = s.pcb.pads.iter().find(|p| p.id == object_id).unwrap();
    let comp = s
        .pcb
        .components
        .iter()
        .find(|c| c.id == pad.component_id)
        .unwrap();
    assert_eq!((comp.designator.as_str(), pad.number.as_str()), ("D1", "C"));
    let site = eda_engine::geometry::lands(&s)
        .into_iter()
        .find(|c| c.object_id == object_id)
        .unwrap();
    assert!(
        eda_engine::geometry::separation(
            site.shape,
            eda_engine::geometry::Shape::Circle(position.into(), 0.)
        ) < 100_000.
    );
    assert_eq!(s.pcb, before);
}

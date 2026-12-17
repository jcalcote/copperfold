//! Width, bearing and layer changes are part of the same routing transaction.
use eda_engine::{
    Command, Coordinate, Engine, RouteLeg, RouteVia,
    checks::{
        self,
        via::{self, SizeMode},
    },
    commands::preview_route_tracks,
};
use eda_model::{Id, Layer, ProjectState, Unit, project::Constraint, units::parse_length};
use std::path::Path;

fn board() -> ProjectState {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    eda_format::project_io::load_project(&path).unwrap()
}

fn rule(s: &mut ProjectState, name: &str, value: &str) {
    s.pcb.applied_constraints.push(Constraint {
        id: Id::new_v4(),
        rule_id: name.into(),
        scope_kind: "project".into(),
        scope_id: s.manifest.id,
        value: value.into(),
        unit: "mm".into(),
    });
}

fn mm(s: &str) -> i64 {
    parse_length(s, Unit::Millimeter).unwrap()
}

#[test]
fn via_size_modes_and_existing_copper_use_the_same_limits() {
    let mut s = board();
    let w = mm("0.25");
    let style = |s: &ProjectState, mode| via::size(&checks::constraints(s), w, mode).unwrap();
    assert_eq!(style(&s, SizeMode::Preferred), (mm("0.6"), mm("0.3")));
    for (k, v) in via::RULES
        .into_iter()
        .zip(["0.6", "0.8", "1.2", "0.3", "0.4", "0.5"])
    {
        rule(&mut s, k, v);
    }
    assert_eq!(style(&s, SizeMode::Minimum), (mm("0.6"), mm("0.3")));
    assert_eq!(style(&s, SizeMode::Preferred), (mm("0.8"), mm("0.4")));
    assert_eq!(style(&s, SizeMode::Maximum), (mm("1.2"), mm("0.5")));
    let hits = |s: &ProjectState| {
        checks::drc(s)
            .into_iter()
            .filter(|f| f.rule_id == "DRC_ROUTING_VIA_STYLE")
            .collect::<Vec<_>>()
    };
    assert!(hits(&s).is_empty());
    let v = &mut s.pcb.vias[0];
    v.diameter = mm("1.2") + 1;
    let id = v.id;
    let f = hits(&s);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].object_ids, [id]);
    assert_eq!(f[0].required, Some(mm("1.2")));
    s.pcb.vias[0].diameter = mm("1.2");
    s.pcb.vias[0].drill = mm("0.3") - 1;
    assert_eq!(hits(&s)[0].required, Some(mm("0.3")));
    rule(&mut s, "DRC_ANNULAR_RING", "0.2");
    assert!(via::validate(&checks::constraints(&s), mm("0.6"), mm("0.3")).is_err());
}

fn route(net_id: Id) -> Command {
    let point = |x: i32, y: i32| Coordinate {
        x: x.to_string(),
        y: y.to_string(),
        unit: Unit::Millimeter,
    };
    let via = |d: &str, h: &str| {
        Some(RouteVia {
            diameter: d.into(),
            drill: h.into(),
            unit: Unit::Millimeter,
        })
    };
    Command::CommitRouteWithVias {
        remove_antennas: false,
        loop_removal: Default::default(),
        walkaround: true,
        push_vias: false,
        push_obstacles: false,
        net_id,
        width: "0.5".into(),
        width_unit: Unit::Millimeter,
        legs: vec![
            RouteLeg {
                width: None,
                layer: Layer::TopCopper,
                vertices: vec![point(10, 2), point(15, 4)],
                via: via("0.7", "0.3"),
            },
            RouteLeg {
                width: None,
                layer: Layer::BottomCopper,
                vertices: vec![point(15, 4), point(20, 4)],
                via: via("1", "0.4"),
            },
            RouteLeg {
                width: None,
                layer: Layer::TopCopper,
                vertices: vec![point(20, 4), point(22, 5)],
                via: None,
            },
        ],
    }
}

#[test]
fn mixed_vias_and_free_bearings_preview_commit_reopen_and_undo() {
    let mut s = board();
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let cmd = route(s.pcb.nets[0].id);
    let mut e = Engine::new(s.clone());
    let (_, preview) = preview_route_tracks(&s, cmd.clone()).unwrap();
    let transaction_id = e
        .execute(e.revision(), cmd.clone())
        .unwrap()
        .transaction_id
        .unwrap();
    let pcb = &e.snapshot().pcb;
    assert_eq!(pcb.tracks.len(), 3);
    for (actual, shown) in pcb.tracks.iter().zip(preview) {
        assert_eq!(actual.vertices, shown.vertices);
        assert_eq!(actual.vertices.len(), 2);
    }
    assert_eq!(
        pcb.vias
            .iter()
            .map(|v| (v.diameter, v.drill))
            .collect::<Vec<_>>(),
        [(mm("0.7"), mm("0.3")), (mm("1"), mm("0.4"))]
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    eda_format::project_io::save_all(&path, e.snapshot()).unwrap();
    let reopened = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(reopened.pcb.vias, pcb.vias);
    assert_eq!(reopened.pcb.tracks, pcb.tracks);
    e.execute(e.revision(), Command::Undo { transaction_id })
        .unwrap();
    assert!(e.snapshot().pcb.vias.is_empty() && e.snapshot().pcb.tracks.is_empty());
    e.execute(e.revision(), Command::Redo { transaction_id })
        .unwrap();
    e.execute(e.revision(), cmd).unwrap();
    assert_eq!(e.snapshot().pcb.vias, reopened.pcb.vias);
}

#[test]
fn invalid_second_transition_is_atomic_and_legacy_legs_still_decode() {
    let mut s = board();
    rule(&mut s, "VIA_DRILL_MAX", "0.35");
    let cmd = route(s.pcb.nets[0].id);
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    assert!(e.execute(rev, cmd).is_err());
    assert_eq!(rev, e.revision());
    assert_eq!(&s, e.snapshot());
    let leg: RouteLeg = serde_json::from_str(r#"{"layer":"top_copper","vertices":[]}"#).unwrap();
    assert_eq!(leg.via, None);
}

#[test]
fn same_layer_neck_downs_keep_widths_without_extra_holes() {
    let mut s = board();
    s.pcb.tracks.clear();
    s.pcb.vias.clear();
    let mut cmd = route(s.pcb.nets[0].id);
    let Command::CommitRouteWithVias { legs, .. } = &mut cmd else {
        unreachable!()
    };
    legs[1].layer = Layer::TopCopper;
    legs[2].layer = Layer::BottomCopper;
    legs[1].width = Some("0.25".into());
    // A via on a same-layer seam must never silently punch a hole.
    assert!(preview_route_tracks(&s, cmd.clone()).is_err());
    let Command::CommitRouteWithVias { legs, .. } = &mut cmd else {
        unreachable!()
    };
    legs[0].via = None;
    let (_, preview) = preview_route_tracks(&s, cmd.clone()).unwrap();
    let mut engine = Engine::new(s);
    engine.execute(engine.revision(), cmd.clone()).unwrap();
    let pcb = &engine.snapshot().pcb;
    assert_eq!(pcb.vias.len(), 1);
    assert_eq!(pcb.vias[0].position, pcb.tracks[2].vertices[0]);
    let widths =
        |tracks: &[eda_model::pcb::Track]| tracks.iter().map(|t| t.width).collect::<Vec<_>>();
    assert_eq!(widths(&pcb.tracks), [mm("0.5"), mm("0.25"), mm("0.5")]);
    assert_eq!(widths(&preview), widths(&pcb.tracks));
    let Command::CommitRouteWithVias { legs, .. } = &mut cmd else {
        unreachable!()
    };
    legs[1].width = Some("-1".into());
    assert!(preview_route_tracks(engine.snapshot(), cmd).is_err());
}

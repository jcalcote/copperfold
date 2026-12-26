//! Editable migrated zones. Use the project-owned Dual routes or a
//! deliberately split loose board. Expected films from 013-m08r.
use eda_engine::{Command, Engine, checks, export, kicad_project::convert_project, pours};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, Point, ProjectState, Unit,
    pcb::{Connect, Zone},
};
use std::fs;

const DUAL: &str = include_str!("../../../fixtures/kicad_rules/Dual.kicad_pcb");
fn convert(input: &str) -> anyhow::Result<ProjectState> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("test.kicad_pcb");
    fs::write(&path, input)?;
    Ok(convert_project(&path)?.0)
}
fn reopen(s: &ProjectState) -> ProjectState {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("test.cfproj");
    save_all(&path, s).unwrap();
    let copy = load_project(&path).unwrap();
    assert_eq!(s.pcb, copy.pcb);
    assert_eq!(s.footprints, copy.footprints);
    copy
}
fn resize(id: Id) -> Command {
    Command::SetTrackWidths {
        track_ids: vec![id],
        width: "0.24".into(),
        unit: Unit::Millimeter,
    }
}
fn add(id: Id, remove: bool) -> Command {
    Command::Teardrops {
        ids: Some(vec![id]),
        settings: Default::default(),
        remove,
    }
}

#[test]
fn locked_generated_site_survives_until_unlocked_and_retires_atomically() {
    let raw = DUAL.replace("(priority 30001)", "(locked yes)(priority 30001)");
    let mut e = Engine::new(reopen(&convert(&raw).unwrap()));
    let owner = e
        .snapshot()
        .pcb
        .board
        .drops
        .owners
        .values()
        .next()
        .unwrap()
        .clone();
    let f = &owner.shape;
    assert!(f.locked);
    let unrelated = e
        .snapshot()
        .pcb
        .tracks
        .iter()
        .find(|t| t.id != owner.track)
        .unwrap()
        .id;
    e.execute(e.revision(), resize(unrelated)).unwrap();
    for id in [owner.track, owner.land] {
        e.execute(e.revision(), add(id, false)).unwrap();
        assert_eq!(
            e.snapshot().pcb.board.fixed_copper.as_slice(),
            std::slice::from_ref(f)
        );
    }
    let previous = e.snapshot().clone();
    let err = e.execute(e.revision(), resize(owner.track)).unwrap_err();
    assert!(err.to_string().contains("unlock"));
    assert_eq!(e.snapshot().pcb, previous.pcb);
    e.execute(
        e.revision(),
        Command::SetFixedCopper {
            object_id: Some(f.id),
            kind: f.kind,
            layer: f.layer,
            vertices: f.vertices.clone(),
            net_id: f.net_id,
            auto_net: false,
            locked: false,
        },
    )
    .unwrap();
    let mut e = Engine::new(reopen(e.snapshot()));
    e.execute(e.revision(), add(owner.land, false)).unwrap();
    assert_eq!(e.snapshot().pcb.board.fixed_copper.len(), 1);
    let tx = e
        .execute(e.revision(), resize(owner.track))
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(e.snapshot().pcb.board.fixed_copper.is_empty());
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(e.snapshot().pcb.board.drops.owners.len(), 1);
    e.execute(e.revision(), Command::Redo { transaction_id: tx })
        .unwrap();
    assert!(reopen(e.snapshot()).pcb.board.drops.owners.is_empty());
}

#[test]
fn two_segment_tip_width_change_and_selected_removal() {
    let raw=DUAL.replace("(end 53 51)","(end 52 51)(layer F.Cu)(width 0.22)(net 1))(segment(start 52 51)(end 53 51)")
        .replace("(size 3 1)","(size 3 1)(teardrops(enabled yes)(curved_edges yes)(max_length 1)(best_width_ratio 0.8)(filter_ratio 0.9)(allow_two_segments yes)(prefer_zone_connections no))");
    let s = reopen(&convert(&raw).unwrap());
    let o = s.pcb.board.drops.owners.values().next().unwrap();
    let next = o.imported.as_ref().unwrap().continuation.unwrap();
    let pad = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .find(|p| p.id == o.pad.as_ref().unwrap().source)
        .unwrap();
    assert_eq!(pad.zone_rules.teardrops["curved_edges"], "yes");
    for cmd in [
        resize(o.track),
        resize(next),
        add(o.land, true),
        add(next, true),
    ] {
        let mut e = Engine::new(s.clone());
        e.execute(e.revision(), cmd).unwrap();
        assert!(e.snapshot().pcb.board.fixed_copper.is_empty());
    }
    let mut stale = s.clone();
    stale
        .pcb
        .tracks
        .iter_mut()
        .find(|t| t.id == next)
        .unwrap()
        .vertices[0]
        .x += 10000;
    assert!(!stale.valid_drop_hosts());
}

#[test]
fn missing_route_is_reported_per_region_and_blocks_films() {
    let raw = DUAL.replace("(start 50 51)", "(start 52.9 51)");
    let s = reopen(&convert(&raw).unwrap());
    let mut restored = s.clone();
    // Remove the orphan and its ownership record on the same board.
    let orphan = *restored.pcb.board.drops.unresolved.keys().next().unwrap();
    let board = &mut restored.pcb.board;
    let before = board.fixed_copper.len();
    board.fixed_copper.retain(|region| region.id != orphan);
    assert_eq!(board.fixed_copper.len() + 1, before);
    board.drops.unresolved.remove(&orphan);
    assert!(
        !checks::drc(&restored)
            .iter()
            .any(|f| f.rule_id == "DRC_TEARDROP_HOST")
    );
    let drops = &s.pcb.board.drops;
    assert!(drops.owners.is_empty());
    assert_eq!(drops.unresolved.len(), 1);
    assert!(
        checks::drc(&s)
            .iter()
            .any(|f| f.rule_id == "DRC_TEARDROP_HOST")
    );
    let tmp = tempfile::tempdir().unwrap();
    let cam = tmp.path().join("out");
    assert!(
        export::generate(&s, Engine::new(s.clone()).revision(), &cam)
            .unwrap_err()
            .to_string()
            .contains("Teardrop")
    );
    assert!(!cam.exists());
}

fn pair() -> String {
    let cut = DUAL.find("(segment").unwrap();
    format!(
        "{}{}",
        &DUAL[..cut],
        r#"
(zone(net 1)(net_name VCC)(name Split)(layer F.Cu)
(connect_pads yes(clearance 0.4))(min_thickness 0.2)
(fill yes(thermal_gap 0.3)(thermal_bridge_width 0.25)(island_removal_mode 0))
(polygon(pts(xy 48 42)(xy 62 42)(xy 62 54)(xy 48 54))))
(zone(net 0)(layer F.Cu)(keepout(copperpour not_allowed))
(polygon(pts(xy 42 46.2)(xy 68 46.2)(xy 68 48)(xy 42 48)))))"#
    )
}
fn covers(s: &ProjectState, x: f64, y: f64) -> bool {
    let mm = |v: f64| (v / 0.00000254).round() as i64;
    pours::fill(s)
        .iter()
        .any(|i| i.contains(Point::new(mm(x - 40.), mm(60. - y))))
}
#[test]
fn mixed_and_wholly_isolated_islands_use_different_removal_tests() {
    let raw = pair();
    let mut s = reopen(&convert(&raw).unwrap());
    assert!(!covers(&s, 55., 45.));
    assert!(covers(&s, 55., 48.1));
    s.pcb.board.pours.polygons[0].remove_dead = false;
    assert!(covers(&s, 55., 46.1));
    assert!(!covers(&s, 55., 46.3));
    let area = pours::report(&s)
        .into_iter()
        .find(|i| !i.pad_connected)
        .unwrap()
        .area_mm2;
    let threshold = (area / 0.00000254_f64.powi(2)).round() as i64;
    for n in [threshold - 1, threshold, threshold + 1] {
        s.pcb.board.pours.polygons[0].min_area = n;
        assert_eq!(covers(&s, 55., 45.), n <= threshold);
        assert!(covers(&s, 55., 49.));
    }
    let bridge = raw.replace(
        "(zone(net 1)",
        "(segment(start 50 51)(end 55 45)(layer F.Cu)(width 0.2)(net 1))(zone(net 1)",
    );
    let mut e = Engine::new(reopen(&convert(&bridge).unwrap()));
    assert!(covers(e.snapshot(), 55., 45.));
    let tx = e
        .execute(
            e.revision(),
            Command::DeleteRoutedCopper {
                object_ids: vec![e.snapshot().pcb.tracks[0].id],
            },
        )
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(!covers(e.snapshot(), 55., 45.));
    e.execute(e.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert!(covers(e.snapshot(), 55., 45.));
    let detached = reopen(&convert(&raw.replace(" 54)", " 48.95)")).unwrap());
    assert!(covers(&detached, 55., 45.) && covers(&detached, 55., 48.5));
    assert!(pours::report(&detached).iter().all(|i| !i.pad_connected));
}
#[test]
fn source_holes_locks_no_net_fill_state_and_negative_controls() {
    let raw = pair()
        .replace("(name Split)", "(name Split)(locked yes)")
        .replace("(fill yes", "(fill")
        .replace(
            "(xy 48 54))))",
            "(xy 48 54)))(polygon(pts(xy 54 43)(xy 56 43)(xy 56 45)(xy 54 45))))",
        );
    let s = reopen(&convert(&raw).unwrap());
    let mut polygons = s.pcb.board.pours.polygons.clone();
    assert!(polygons[0].locked && polygons[0].shelved && polygons[0].voids.len() == 1);
    assert!(pours::fill(&s).is_empty());
    let mut e = Engine::new(s);
    let set = |p: &Vec<eda_model::pcb::Polygon>| Command::SetPolygons {
        polygons: p.clone(),
    };
    polygons[0].shelved = false;
    assert!(e.execute(e.revision(), set(&polygons)).is_err());
    polygons[0].shelved = true;
    polygons[0].locked = false;
    e.execute(e.revision(), set(&polygons)).unwrap();
    polygons[0].shelved = false;
    polygons[0].remove_dead = false;
    e.execute(e.revision(), set(&polygons)).unwrap();
    assert!(!covers(e.snapshot(), 55., 44.));
    assert!(covers(e.snapshot(), 53., 44.));
    let loose = raw
        .replace("(net 1)(net_name VCC)", "(net 0)(net_name \"\")")
        .replace(
            "(net 1 VCC) (footprint",
            "(net 0 \"\")(net 1 VCC) (footprint",
        );
    let s = convert(&loose).unwrap();
    assert_eq!(s.pcb.board.pours.polygons[0].zone, Zone::Pour(Id::nil()));
    assert_eq!(s.pcb.nets.len(), 1);
    for invalid in [
        "(priority 1)(priority 2)",
        "(locked no)",
        "(priority -1)",
        "(min_thickness 1)",
    ] {
        assert!(convert(&raw.replace("(name Split)", invalid)).is_err());
    }
    for v in ["-0.01", "NaN", "0", "1 2"] {
        assert!(convert(&raw.replace("thermal_gap 0.3", &format!("thermal_gap {v}"))).is_err());
    }
}

#[test]
fn connection_precedence_and_local_thermal_dimensions_survive_source_retirement() {
    let raw = pair()
        .replace("(pad K smd", "(zone_connect 3)(pad K smd")
        .replace(
            "(size 3 1)",
            "(size 3 1)(zone_connect 1)(thermal_gap 0.35)(thermal_bridge_width 0.25)",
        );
    let s = reopen(&convert(&raw).unwrap());
    let mut p = s
        .footprints
        .footprints
        .iter()
        .flat_map(|f| &f.pads)
        .find(|p| p.number == "K")
        .unwrap()
        .clone();
    assert_eq!(p.zone_rules.width, Some(eda_model::stack::native_um(250)));
    assert!(covers(&s, 50., 51.7));
    assert!(!covers(&s, 50.4, 51.7));
    let styles = [None, Some(0), Some(1), Some(2), Some(3)];
    for pad in styles {
        for fp in styles {
            p.zone_connect = pad;
            for drill in [0, 1000] {
                p.drill = drill;
                let expected = match pad.or(fp) {
                    Some(0) => Some(Connect::None),
                    Some(1) => Some(Connect::Thermal),
                    Some(3) if drill > 0 => Some(Connect::Thermal),
                    Some(_) => Some(Connect::Direct),
                    None => None,
                };
                assert_eq!(p.zone_style(fp), expected);
            }
        }
    }
}

#[test]
fn hatch_uses_absolute_source_axes_inside_the_border() {
    let raw=pair().replace("(island_removal_mode 0)","(island_removal_mode 1)(mode hatch)(hatch_gap 1.5)(hatch_thickness 0.5)(hatch_orientation 30)");
    let s = reopen(&convert(&raw).unwrap());
    assert!(covers(&s, 48.2, 43.1));
    assert!(!covers(&s, 47.99, 43.1));
    // Evaluate the page axes directly, independently of native translation.
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let mut found = 0;
    for x in (490..610).step_by(3) {
        for y in (430..451).step_by(2) {
            let (x, y) = (f64::from(x) / 10., f64::from(y) / 10.);
            let u = (cos * x - sin * y).rem_euclid(2.);
            let v = (sin * x + cos * y).rem_euclid(2.);
            if [u, v]
                .into_iter()
                .any(|d| (d - 0.1).abs() < 0.01 || (d - 1.6).abs() < 0.01)
            {
                continue;
            }
            let open = |d| (0.1..1.6).contains(&d);
            assert_eq!(covers(&s, x, y), !(open(u) && open(v)), "{x}, {y}");
            found += 1;
        }
    }
    assert!(found > 350);
}
#[test]
fn via_bound_taper_ignores_opposite_branch_and_honors_selected_removal() {
    let raw = DUAL
        .replace("(start 50 51)", "(start 50 53)")
        .replace(
            "(via blind",
            "(segment(start 50 53)(end 46 53)(width 0.2)(layer F.Cu)(net 1))(via blind",
        )
        .replace(
            "(at 58 51)",
            "(at 50 53)(teardrops(enabled yes)(max_width 1))",
        )
        .replace("(end 53 51)", "(end 53 53)")
        .replace("(xy 50 51)", "(xy 50 53)")
        .replace("51 50.", "51 52.")
        .replace("52.5 50.", "52.5 52.")
        .replace("52.5 51.", "52.5 53.")
        .replace("52.49 50.", "52.49 52.")
        .replace("52.49 51.", "52.49 53.")
        .replace("51 51.", "51 53.");
    let s = reopen(&convert(&raw).unwrap());
    let via = s.pcb.vias[0].id;
    assert_eq!(s.pcb.board.drops.via_settings[&via]["max_width"], "1");
    let o = s.pcb.board.drops.owners.values().next().unwrap();
    assert_eq!(o.land, via);
    let side = s
        .pcb
        .tracks
        .iter()
        .find(|t| t.vertices[1].x < eda_model::stack::native_um(7000))
        .unwrap()
        .id;
    let mut e = Engine::new(s);
    e.execute(e.revision(), resize(side)).unwrap();
    assert_eq!(e.snapshot().pcb.board.drops.owners.len(), 1);
    e.execute(e.revision(), add(via, true)).unwrap();
    assert!(e.snapshot().pcb.board.fixed_copper.is_empty());
}
#[test]
fn missing_stale_and_degenerate_teardrop_cache_cannot_substitute_an_outline() {
    for invalid in [
        DUAL.replace("(filled_polygon", "(missing"),
        DUAL.replace("(xy 52.49 50.9)", "(xy 53.1 50.9)"),
        DUAL.replace("(xy 52.49 50.9)", "(xy 52.49 51.1)"),
        DUAL.replace("(filled_polygon(layer F.Cu)", "(filled_polygon(layer B.Cu)"),
    ] {
        assert!(convert(&invalid).is_err());
    }
}

#[test]
fn asymmetric_custom_thermal_centers_on_land_extent() {
    let raw = pair()
        .replace(" 50 90)", " 50)")
        .replace("(pad A smd rect(at 1 0 90)", "(pad A smd rect(at -4 0)")
        .replace("(pad K smd rect(at -1 0)(size 3 1)(net 1 VCC)(layers F.Cu F.Mask F.Paste))",
        "(pad K smd custom(at 3 0)(size 1 1)(layers F.Cu F.Mask)(net 1 VCC)(options(anchor rect)(clearance convexhull))(primitives(gr_poly(pts(xy 1 -2)(xy -2 -2)(xy -0.6 0)(xy -2 2)(xy 1 2))(width 0)(fill yes))))")
        .replace("connect_pads yes", "connect_pads ")
        .replace("island_removal_mode 0", "island_removal_mode 1");
    let s = reopen(&convert(&raw).unwrap());
    assert!(covers(&s, 52.5, 52.15));
    assert!(!covers(&s, 53., 52.15));
    assert!(!covers(&s, 51.5, 50.5));
    let s = reopen(&convert(&raw.replace("convexhull", "outline")).unwrap());
    assert!(covers(&s, 51.5, 50.5));
}

#[test]
fn source_corner_tessellation_controls_island_threshold_across_edits() {
    // KiCad CLI 10.0.6 refill of the 14 × 4.2 mm fragment. At 0.2 mm
    // minimum thickness its 99 µm corner joins turn in 36° increments.
    let raw = pair().replace(
        "(island_removal_mode 0)",
        "(island_removal_mode 2)(island_area_min 58.789)",
    );
    let s = reopen(&convert(&raw).unwrap());
    let floating = pours::report(&s)
        .into_iter()
        .find(|i| !i.pad_connected)
        .unwrap();
    // The two spans each round to native units. Bound their combined area error.
    assert!(
        (floating.area_mm2 - 58.789897).abs() < 0.00009,
        "{}",
        floating.area_mm2
    );
    let mut e = Engine::new(s);
    for mm2 in [58.790, 58.7905, 58.791, 58.789] {
        let mut polygons = e.snapshot().pcb.board.pours.polygons.clone();
        polygons[0].min_area = (mm2 / 0.00000254_f64.powi(2)).round() as i64;
        e.execute(e.revision(), Command::SetPolygons { polygons })
            .unwrap();
        let copy = reopen(e.snapshot());
        assert_eq!(covers(&copy, 55., 45.), mm2 < 58.790);
        assert!(covers(&copy, 55., 49.));
        e = Engine::new(copy);
    }
}

#[test]
fn inactive_hatch_fields_cannot_hide_invalid_geometry() {
    for hatch in [
        "(hatch edge -1)",
        "(hatch full nan)",
        "(hatch nonsense 0.5)",
        "(hatch edge 1 2)",
        "(hatch none 0.5)(hatch edge 0.5)",
    ] {
        assert!(
            convert(&pair().replace("(name Split)", hatch)).is_err(),
            "{hatch}"
        );
    }
    for angle in ["nan", "-inf", "1 2"] {
        assert!(
            convert(&pair().replace(
                "(fill yes",
                &format!("(fill yes(hatch_orientation {angle})")
            ))
            .is_err()
        );
    }
    let valid = pair()
        .replace("(name Split)", "(hatch none 0.5)")
        .replace("(fill yes", "(fill yes(hatch_orientation -30)");
    let s = reopen(&convert(&valid).unwrap());
    let controls = &s.pcb.board.pours.polygons[0]
        .kicad
        .as_ref()
        .unwrap()
        .controls;
    assert_eq!(controls["hatch_orientation"], "-30");
    assert_eq!(controls["outline hatch (display only)"], "none 0.5 mm");
}

#[test]
fn graphic_zone_without_net_and_uuid_priority_survive_reopen() {
    let raw = pair();
    let board = raw
        .split("(zone")
        .next()
        .unwrap()
        .replace("20241229", "20260206")
        .replacen("(net 1 VCC)", "", 1)
        .replace("(net 1 VCC)", r#"(net "VCC")"#);
    let zone = |x: i32, uid: u8, net: &str| {
        format!(
            r#"(zone{net}(uuid "{uid}0000000-aaaa-4bbb-8ccc-111111111111")
       (layer F.Cu)(connect_pads yes(clearance 0.4))(min_thickness 0.2)
       (fill yes(thermal_gap 0.3)(thermal_bridge_width 0.25)(island_removal_mode 1))
       (polygon(pts(xy {x} 43)(xy {} 43)(xy {} 47)(xy {x} 47))))"#,
            x + 12,
            x + 12
        )
    };
    for (left, right) in [(1, 9), (9, 1)] {
        let a = zone(44, left, r#"(net "VCC")"#);
        let b = zone(52, right, "");
        for order in [format!("{a}{b}"), format!("{b}{a}")] {
            let s = reopen(&convert(&format!("{board}{order})")).unwrap());
            assert_eq!(s.pcb.nets.len(), 1);
            let polygons = &s.pcb.board.pours.polygons;
            assert!(polygons.iter().all(|p| p.priority == 0));
            assert!(polygons.iter().any(|p| p.zone == Zone::Pour(Id::nil())));
            assert_eq!(covers(&s, 51.8, 45.), left > right);
            assert_eq!(covers(&s, 56.2, 45.), right > left);
            let mut polygons = polygons.clone();
            polygons
                .iter_mut()
                .find(|p| p.zone != Zone::Pour(Id::nil()))
                .unwrap()
                .priority = 1;
            let mut e = Engine::new(s);
            e.execute(e.revision(), Command::SetPolygons { polygons })
                .unwrap();
            let s = reopen(e.snapshot());
            assert!(covers(&s, 51.8, 45.));
            assert!(!covers(&s, 56.2, 45.));
        }
    }
    for field in ["", "(net 23)"] {
        assert!(convert(&raw.replace("(net 1)(net_name VCC)", field)).is_err());
    }
}

#[test]
fn legacy_unbound_fixed_copper_reopens_but_dangling_host_records_fail() {
    let mut s = convert(DUAL).unwrap();
    let owner = s.pcb.board.drops.owners.values().next().unwrap().clone();
    let mut broken = s.clone();
    broken.pcb.board.fixed_copper.clear();
    let d = tempfile::tempdir().unwrap();
    assert!(save_all(&d.path().join("broken.cfproj"), &broken).is_err());
    // Pre-attachment native imports only had the fixed contour. Reopening
    // one must neither invent a host nor delete it on a nearby track edit.
    s.pcb.board.drops = Default::default();
    let mut engine = Engine::new(reopen(&s));
    engine
        .execute(engine.revision(), resize(owner.track))
        .unwrap();
    let again = reopen(engine.snapshot());
    assert!(again.pcb.board.drops.owners.is_empty());
    assert_eq!(again.pcb.board.fixed_copper, [owner.shape]);
}

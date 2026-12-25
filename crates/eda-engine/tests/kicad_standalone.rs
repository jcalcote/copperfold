//! M3 independent document controls. Only the selected design is valid.
use eda_engine::{
    Command, Coordinate, Engine, checks, eco,
    kicad_project::{convert_project, convert_schematic, inspect},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{DocumentKind, ProjectRevision, ProjectState, Unit};
use std::{fs, path::Path};

const LED: &str = include_str!("../../../fixtures/kicad_rules/Channel.kicad_sch");
const ROOT: &str = include_str!("../../../fixtures/kicad_rules/Dual.kicad_sch");
const BOARD: &str = include_str!("../../../fixtures/kicad_rules/Dual.kicad_pcb");
fn isolated() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for ext in ["kicad_pro", "kicad_sch", "kicad_pcb", "kicad_dru"] {
        fs::write(dir.path().join(format!("Dual.{ext}")), "wrong sibling").unwrap();
    }
    dir
}
fn no_eco(s: &ProjectState, missing: &str) {
    let p = eco::propose(s, ProjectRevision::new_session());
    assert!(p.rows.is_empty());
    assert!(p.pending_count().unwrap_err().to_string().contains(missing));
}
fn offline_edit(s: &ProjectState, cmd: Command, missing: &str) -> ProjectState {
    no_eco(s, missing);
    let dst = tempfile::tempdir().unwrap();
    let path = dst.path().join("Dual.cfproj");
    save_all(&path, s).unwrap();
    let mut engine = Engine::new(load_project(&path).unwrap());
    no_eco(engine.snapshot(), missing);
    assert_eq!(s.pcb, engine.snapshot().pcb);
    assert_eq!(s.schematic, engine.snapshot().schematic);
    engine.execute(engine.revision(), cmd).unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: engine.undo_tip().unwrap(),
            },
        )
        .unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Redo {
                transaction_id: engine.redo_tip().unwrap(),
            },
        )
        .unwrap();
    save_all(&path, engine.snapshot()).unwrap();
    let loaded = load_project(&path).unwrap();
    no_eco(&loaded, missing);
    loaded
}
fn position() -> Coordinate {
    Coordinate {
        x: "15".into(),
        y: "20".into(),
        unit: Unit::Millimeter,
    }
}

#[test]
fn property_only_and_repeated_schematics_preserve_unbound_pins() {
    let src = isolated();
    let root = src.path().join("Dual.kicad_sch");
    let single = format!("{}))", LED.split_once("(instances").unwrap().0);
    fs::write(
        &root,
        single.replace("Library:Unpublished", "Copperfold:CF-AXIAL"),
    )
    .unwrap();
    let (s, r) = convert_schematic(&root).unwrap();
    assert_eq!(r.inputs.len(), 1);
    assert!(!r.comparison_available);
    assert!(!s.manifest.has(DocumentKind::Pcb));
    assert!(!s.manifest.has(DocumentKind::OutputJob));
    assert_eq!(s.symbols.symbols.len(), 1);
    assert!(s.footprints.footprints.is_empty());
    let c = &s.schematic.components[0];
    assert_eq!(c.designator, "D1");
    assert_eq!(c.value, "LED");
    assert_eq!(c.footprint_id, None);
    let pins = &s.symbols.symbols[0].pins;
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0].number, "A");
    assert_eq!(pins[1].number, "K");
    assert!(
        pins.iter()
            .all(|p| p.electrical_type == eda_model::ElectricalType::Passive)
    );
    assert!(r.notices.iter().any(|n| n.contains("Copperfold:CF-AXIAL")));
    assert!(
        checks::erc(&s)
            .iter()
            .any(|f| f.rule_id == "ERC_MISSING_FOOTPRINT")
    );
    fs::write(&root, ROOT).unwrap();
    assert!(convert_project(&root).is_err());
    let child = src.path().join("Channel.kicad_sch");
    fs::write(&child, LED).unwrap();
    let (shared, report) = convert_project(&root).unwrap();
    assert_eq!(
        (report.documents, report.occurrences, report.components),
        (2, 3, 2)
    );
    assert!(
        report
            .nets
            .contains(&vec![("D1".into(), "K".into()), ("D2".into(), "K".into())])
    );
    assert!(!report.notices.iter().any(|n| n.contains("no exact match")));
    no_eco(&shared, "PCB");
    let duplicate = LED.replace(
        "3ff7bc87-1d33-4b72-8b53-2f19f321feb2",
        "8e9bdcce-9f59-4f62-abcf-fb302a6276ac",
    );
    fs::write(child, duplicate).unwrap();
    assert!(convert_project(&root).is_err());
    drop(src);
    let loaded = offline_edit(
        &s,
        Command::TransformSchematicComponent {
            component_id: c.id,
            position: position(),
            rotation: 90,
            snap_grid_native: 196850,
            mirrored: false,
            wiring: eda_engine::commands::SchematicWiring::Move,
        },
        "PCB",
    );
    assert_eq!(loaded.schematic.components[0].rotation, 90);
    assert_eq!(loaded.symbols.symbols[0].pins, *pins);
    assert!(
        loaded.manifest.extensions["extension.kicad_footprint_hints"]
            .values()
            .any(|s| s.contains("Copperfold:CF-AXIAL"))
    );
}

fn pad_net<'a>(s: &'a ProjectState, reference: &str, n: &str) -> Vec<Option<&'a str>> {
    let c = s
        .pcb
        .components
        .iter()
        .find(|c| c.designator == reference)
        .unwrap();
    s.pcb
        .pads
        .iter()
        .filter(|p| p.component_id == c.id && p.number == n)
        .map(|p| {
            p.net_id.map(|id| {
                let net = s.pcb.nets.iter().find(|net| net.id == id).unwrap();
                assert!(net.member_pad_ids.contains(&p.id));
                net.name.as_str()
            })
        })
        .collect()
}
fn loose(path: &Path, text: &str) -> ProjectState {
    fs::write(path, text).unwrap();
    let (s, r) = convert_project(path).unwrap();
    assert!(!r.comparison_available);
    assert_eq!(r.inputs.len(), 1);
    assert_eq!(r.components, 2);
    assert!(s.symbols.symbols.is_empty());
    assert!(!s.manifest.has(DocumentKind::Schematic));
    assert!(s.pcb.board.routing.classes.is_empty());
    assert_eq!(s.footprints.footprints.len(), 2);
    assert_eq!(s.pcb.board.fixed_copper.len(), 1);
    assert_eq!(s.pcb.board.pours.polygons.len(), 2);
    assert_eq!(s.pcb.vias[0].layer_mask, 5);
    assert_eq!(s.pcb.board.layers().len(), 4);
    s
}
#[test]
fn board_only_repeated_pads_and_routing_survive_edits() {
    let src = isolated();
    let path = src.path().join("Dual.kicad_pcb");
    let s = loose(&path, BOARD);
    assert!(convert_schematic(&path).is_err());
    assert_eq!(s.pcb.nets.len(), 1);
    for d in ["D1", "D2"] {
        assert_eq!(pad_net(&s, d, "A"), [None]);
        assert_eq!(pad_net(&s, d, "K"), [Some("VCC")]);
    }
    let dual = BOARD
        .replacen("(net 1 VCC)", "(net 1 VCC)(net 2 RETURN)", 1)
        .replace("(size 2 1)", "(size 2 1)(net 2 RETURN)")
        .replacen(
            "(pad K",
            "(pad K smd rect(at -3 0)(size 1 1)(net 1 VCC)(layers F.Cu F.Mask F.Paste))(pad K",
            1,
        )
        .replacen(
            "(segment",
            "(segment(start 50 49)(end 60 49)(width 0.2)(layer F.Cu)(net 2))(segment",
            1,
        );
    let s = loose(&path, &dual);
    let broken = loose(&path, &dual.replace("(end 60 49)", "(end 52 49)"));
    assert!(
        checks::drc(&broken)
            .iter()
            .any(|f| f.rule_id == "DRC_UNROUTED")
    );
    drop(src);
    let edited = offline_edit(
        &s,
        Command::MovePcbComponent {
            component_id: s.pcb.components[1].id,
            position: position(),
            rotation: 180.into(),
            bottom: true,
        },
        "schematic",
    );
    assert!(edited.pcb.components[1].bottom);
    assert_eq!(edited.pcb.components[1].rotation, 180.into());
    assert_eq!(pad_net(&edited, "D1", "K"), [Some("VCC"); 2]);
    assert_eq!(pad_net(&edited, "D2", "K"), [Some("VCC")]);
    assert_eq!(pad_net(&edited, "D1", "A"), [Some("RETURN")]);
    assert_eq!(pad_net(&edited, "D2", "A"), [Some("RETURN")]);
    assert_ne!(
        edited.footprints.footprints[0].pads[1].position,
        edited.footprints.footprints[0].pads[2].position
    );
    for net in &edited.pcb.nets {
        assert_eq!(
            edited
                .pcb
                .tracks
                .iter()
                .filter(|t| t.net_id == net.id)
                .count(),
            if net.name == "RETURN" { 1 } else { 2 }
        );
    }
}

#[test]
fn board_unassigned_and_singleton_are_distinct() {
    let src = isolated();
    let path = src.path().join("Dual.kicad_pcb");
    let single = BOARD
        .replacen("(net 1 VCC)", "(net 1 VCC)(net 3 ONLY)", 1)
        .replacen("(size 2 1)", "(size 2 1)(net 3 ONLY)", 1)
        .replace("(size 2 1)(layers", "(size 2 1)(net 0 \"\")(layers");
    let s = loose(&path, &single);
    assert_eq!(pad_net(&s, "D1", "A"), [Some("ONLY")]);
    assert_eq!(pad_net(&s, "D2", "A"), [None]);
    assert_eq!(s.pcb.nets.len(), 2);
    assert_eq!(
        inspect(&path).unwrap().board.unwrap().footprints[1].pads[0].net,
        None
    );
    let named = BOARD
        .replacen("(net 1 VCC)", "", 1)
        .replace("(net 1 VCC)", "(net VCC)")
        .replace("(net 1)", "(net VCC)");
    let s = loose(&path, &named);
    assert_eq!(pad_net(&s, "D2", "K"), [Some("VCC")]);
}
#[test]
fn unlinked_bottom_footprint_retains_real_pad_positions() {
    use eda_model::stack::native_um;
    let src = isolated();
    let path = src.path().join("Dual.kicad_pcb");
    let (first, rest) = BOARD.split_once("(path ").unwrap();
    let (_, last) = rest.split_once("(property Reference D1").unwrap();
    let text = format!(
        "{}(property Reference D1{}",
        first.replace("(layer F.Cu)", "(layer B.Cu)"),
        last.replacen("F.Cu F.Mask F.Paste", "B.Cu B.Mask B.Paste", 2)
    );
    let s = loose(&path, &text);
    assert!(s.pcb.components[0].bottom);
    assert_eq!(s.pcb.components[0].rotation, 90.into());
    let lands = eda_engine::geometry::lands(&s);
    for pad in s
        .pcb
        .pads
        .iter()
        .filter(|p| p.component_id == s.pcb.components[0].id)
    {
        let land = lands.iter().find(|l| l.object_id == pad.id).unwrap();
        assert_eq!(land.layers, 2);
        let center = land.shape.center();
        assert!(center.x.abs_diff(native_um(10000)) <= 2);
        let y = if pad.number == "A" { 11000 } else { 9000 };
        assert!(center.y.abs_diff(native_um(y)) <= 2);
    }
}

#[test]
fn numeric_net_names_are_distinct_from_raw_codes() {
    let src = isolated();
    let path = src.path().join("Dual.kicad_pcb");
    let named = BOARD
        .replace("20241229", "20260206")
        .replacen("(net 1 VCC)", "", 1)
        .replace("(net 1 VCC)", r#"(net "0")"#)
        .replace("(net 1)", r#"(net "0")"#)
        .replace("(net_name VCC)", r#"(net_name "0")"#);
    let pair = named.replace("(size 2 1)", r#"(size 2 1)(net "7")"#);
    let s = loose(&path, &pair);
    assert_eq!(s.pcb.nets.len(), 2);
    for d in ["D1", "D2"] {
        assert_eq!(pad_net(&s, d, "A"), [Some("7")]);
        assert_eq!(pad_net(&s, d, "K"), [Some("0")]);
    }
    let id = s.pcb.nets.iter().find(|n| n.name == "0").unwrap().id;
    assert!(s.pcb.tracks.iter().all(|t| t.net_id == id));
    assert_eq!(s.pcb.vias[0].net_id, id);
    assert_eq!(s.pcb.board.fixed_copper[0].net_id, Some(id));
    assert!(
        s.pcb
            .board
            .pours
            .polygons
            .iter()
            .all(|p| p.zone == eda_model::pcb::Zone::Pour(id))
    );
    assert!(checks::drc(&s).iter().any(|f| f.rule_id == "DRC_UNROUTED"));
    let inspected = inspect(&path).unwrap();
    assert_eq!(
        inspected.board.unwrap().footprints[0].pads[1]
            .net
            .as_deref(),
        Some("0")
    );
    let swapped = pair
        .replace(r#""0""#, r#""VCC""#)
        .replace(r#""7""#, r#""0""#);
    let s = loose(&path, &swapped);
    assert_eq!(pad_net(&s, "D1", "A"), [Some("0")]);
    assert!(checks::drc(&s).iter().any(|f| f.rule_id == "DRC_UNROUTED"));
    for broken in [
        pair.replace("20260206", "20241229"),
        pair.replacen(r#"(net "7")"#, "(net 0)", 1),
        pair.replace(r#"(width 0.2)(net "0")"#, "(width 0.2)(net 0)"),
        pair.replace(r#"(width 0.2)(net "0")"#, "(width 0.2)(net 7)"),
        pair.replace(r#"(zone (net "0")"#, "(zone (net 0)"),
    ] {
        fs::write(&path, broken).unwrap();
        assert!(convert_project(&path).is_err());
    }
    // A linked board maps by pad membership. "0" is a valid source name
    // for the copper connected to the schematic's VCC group.
    fs::write(&path, named).unwrap();
    fs::write(src.path().join("Dual.kicad_sch"), ROOT).unwrap();
    fs::write(src.path().join("Channel.kicad_sch"), LED).unwrap();
    let project = path.with_extension("kicad_pro");
    fs::write(
        &project,
        include_str!("../../../fixtures/kicad_rules/Dual.kicad_pro"),
    )
    .unwrap();
    fs::remove_file(path.with_extension("kicad_dru")).unwrap();
    let (linked, r) = convert_project(&project).unwrap();
    assert_eq!(r.matching_groups, 1);
    assert_eq!(pad_net(&linked, "D1", "K"), [Some("VCC")]);
}

#[test]
fn duplicate_or_malformed_symbol_mirror_is_rejected() {
    let src = isolated();
    let path = src.path().join("Dual.kicad_sch");
    let single = format!("{}))", LED.split_once("(instances").unwrap().0);
    for extra in ["(mirror x)(mirror y)", "(mirror x y)"] {
        fs::write(
            &path,
            single.replace("(unit 1)", &format!("(unit 1){extra}")),
        )
        .unwrap();
        assert!(convert_schematic(&path).is_err());
    }
    fs::write(&path, single.replace("(unit 1)", "(unit 1)(mirror x)")).unwrap();
    let (s, _) = convert_schematic(&path).unwrap();
    assert!(s.schematic.components[0].mirrored);
    assert_eq!(s.schematic.components[0].rotation, 180);
}

#[test]
fn copper_fields_are_consumed_in_full() {
    let src = isolated();
    let path = src.path().join("Dual.kicad_pcb");
    let quoted = BOARD
        .replace("VCC", "\"VCC rail\"")
        .replace("(net 0)", "(net 0)(net_name \"\")")
        .replacen("(segment ", "(segment locked ", 1)
        .replacen("(pad A smd", "(pad \"A\" smd", 1);
    let board = loose(&path, &quoted);
    assert!(board.pcb.tracks[0].locked);
    assert_eq!(pad_net(&board, "D1", "K"), [Some("VCC rail")]);
    for (before, after, reason) in [
        ("(size 2 1)", "(size 2 1 5)", "Malformed pad size"),
        ("(path ", "(path \"foo\")(path ", "ambiguous path"),
        ("(xy 50 51)", "(xy 50 51 42)", "Malformed polygon point"),
        (
            "(start 50 51)",
            "(start 50 51) broken",
            "Unexpected segment token",
        ),
        (
            "(net 0)",
            "(net 0)(net_name VCC)",
            "Unexpected net name on keepout",
        ),
        (
            "(net 0)",
            "(net 0)(net_name \"\")(net_name VCC)",
            "ambiguous net_name",
        ),
        ("(arc ", "(arc stray ", "Unexpected arc token"),
        ("(via blind ", "(via blind blind ", "Duplicate via type"),
        ("(xy 52 54)", "(xy 52 54 1)", "Malformed polygon point"),
    ] {
        let text = BOARD.replacen(before, after, 1);
        fs::write(&path, text).unwrap();
        let error = convert_project(&path)
            .err()
            .unwrap_or_else(|| panic!("accepted {after}"));
        assert!(format!("{error:#}").contains(reason), "{error:#}");
        assert!(inspect(&path).is_err());
    }
}

#[test]
fn contradictory_board_and_legacy_inputs_are_rejected() {
    let src = isolated();
    let path = src.path().join("Dual.kicad_pcb");
    for text in [
        ROOT.into(),
        BOARD.replacen("(net 1)", "(net 7)", 1),
        BOARD.replacen("(net 1 VCC)", "(net 1 VCC)(net 2 VCC)", 1),
        BOARD.replacen("(net 1 VCC)", "(net 1 VCC)(net 0 VCC)", 1),
        BOARD.replacen("(net 1 VCC)", "(net 1 OTHER)", 1),
        BOARD.replacen(
            "(pad K",
            "(pad K smd rect(at -3 0)(size 1 1)(layers F.Cu F.Mask F.Paste))(pad K",
            1,
        ),
        BOARD.replacen("(width 0.2)", "(width 0)", 1),
        BOARD.replacen("(width 0.2)", "(width 0.2 0.8)", 1),
        BOARD.replacen("(width 0.2)", "(width 0.2)(width 0.8)", 1),
        BOARD.replacen("(segment ", "(unsupported_track ", 1),
        BOARD.replacen("(drill 0.3)", "(drill 0.8)", 1),
        BOARD.replacen("(size 2 1)", "(size 2 1)(net 0 VCC)", 1),
        BOARD.replacen("(end 53 51)", "(end 50 51)", 1),
    ] {
        fs::write(&path, text).unwrap();
        assert!(convert_project(&path).is_err());
        assert!(inspect(&path).is_err());
    }
    for ext in ["sch", "pro", "lib"] {
        let err = convert_project(&path.with_extension(ext)).err().unwrap();
        assert!(err.to_string().contains("save in modern KiCad"));
    }
}

#[test]
fn subgrid_copper_joins_need_exact_source_and_physical_witnesses() {
    let dir = isolated();
    let path = dir.path().join("join.kicad_pcb");
    let pcb = include_str!("../../../fixtures/mechanical/join.kicad_pcb");
    let import = |text: &str| {
        fs::write(&path, text).unwrap();
        convert_project(&path)
    };
    let (state, report) = import(pcb).unwrap();
    let id = "806c1718-0e49-442b-aabe-c878ec442f2f";
    let note = report.notices.iter().find(|n| n.contains(id)).unwrap();
    assert!(
        note.contains("Normalized sub-grid track")
            && note.contains("51000001")
            && note.contains("51000002")
    );
    let saved = dir.path().join("out/join.cfproj");
    save_all(&saved, &state).unwrap();
    let reopened = load_project(&saved).unwrap();
    assert_eq!(state.pcb, reopened.pcb);
    assert!(reopened.pcb.tracks.is_empty());
    let arcs = reopened
        .pcb
        .board
        .primitives
        .iter()
        .filter(|p| p.routed && p.arc())
        .collect::<Vec<_>>();
    assert_eq!(arcs.len(), 2);
    assert_eq!(arcs[0].points[3], arcs[1].points[2]);
    assert_eq!(arcs[0].path().last(), arcs[1].path().first());
    assert!(checks::drc(&reopened).is_empty());
    let straight = pcb
        .replace("(arc ", "(segment ")
        .replace("(mid 50 49) ", "")
        .replace("(mid 52 51) ", "");
    assert_eq!(import(&straight).unwrap().0.pcb.tracks.len(), 2);
    let extra = |object: &str| format!("{} {object})", pcb.trim_end().strip_suffix(')').unwrap());
    for bad in [
        pcb.replace("51.000002", "51.0000010"),
        pcb.replacen("(width 0.3)", "(width 0.300001)", 1),
        pcb.replacen("(width 0.3) (layer F.Cu)", "(width 0.3) (layer B.Cu)", 1),
        pcb.replacen("(net 1)", "(net 2)", 1),
        pcb.replace("(segment ", "(segment locked "),
        pcb.replace("(segment ", "(segment (locked yes) "),
        pcb.replace("(uuid ", "(unknown 1) (uuid "),
        pcb.replace("(mid 52 51)", "(mid 52 50)"),
        pcb.replace("(arc (start 51.000002", "(arc (start 51.000003"),
        pcb.replace("(arc (start 51.000002", "(arc (start 51.001"),
        pcb.replace("(width 0.3)", "(width 0.000002)"),
        pcb.replace(
            "  (arc (start 51.000002 50) (mid 52 51) (end 53 50) (width 0.3) (layer F.Cu) (net 1))",
            "",
        ),
        extra(&format!(
            "(group A (uuid 5648fae3-bef7-40c2-b705-30dd5122307d) (members {id}))"
        )),
        extra("(segment (start 51 49) (end 51 51) (width 0.3) (layer F.Cu) (net 2))"),
    ] {
        assert!(import(&bad).is_err(), "unexpectedly accepted {bad}");
    }
}

#[test]
fn offline_board_keeps_adjacent_sizes_without_loading_neighbor_rules() {
    let src = isolated();
    let path = src.path().join("Dual.kicad_pcb");
    fs::write(
        path.with_extension("kicad_dru"),
        "invalid neighboring rules",
    )
    .unwrap();
    let board = BOARD
        .replacen("(width 0.2)", "(width 0.200400)", 1)
        .replace("(width 0.2)", "(width 0.200401)")
        .replace("(size 0.7)(drill 0.3)", "(size 0.700401)(drill 0.300399)");
    let s = loose(&path, &board);
    drop(src);
    let edited = offline_edit(
        &s,
        Command::MovePcbComponent {
            component_id: s.pcb.components[1].id,
            position: position(),
            rotation: 180.into(),
            bottom: true,
        },
        "schematic",
    );
    assert_eq!(edited.pcb.tracks[0].width_nm, Some(200400));
    assert_eq!(edited.pcb.tracks[1].width_nm, Some(200401));
    assert_eq!(
        edited
            .pcb
            .board
            .primitives
            .iter()
            .find(|p| p.routed)
            .unwrap()
            .width_nm,
        Some(200401)
    );
    let via = &edited.pcb.vias[0];
    assert_eq!(
        (via.diameter_nm, via.drill_nm),
        (Some(700401), Some(300399))
    );
}

#[test]
fn precise_placement_standalone_preserves_absolute_pad_and_assembly_flags() {
    let tmp = isolated();
    let pcb = tmp.path().join("Solo.kicad_pcb");
    let board = |angle: &str| {
        format!(
            r#"(kicad_pcb(version 20241229)(generator "copperfold")(layers(0 F.Cu signal)(31 B.Cu signal))(setup(tenting front back))
(gr_rect(start 40 40)(end 70 60)(stroke(width 0.05)(type default))(fill no)(layer Edge.Cuts))
(footprint "Test:Standalone"(layer F.Cu)(uuid 304fc99a-e966-424a-aa18-8f4ed2a59e08)(at 50 50 {angle})
(property Reference R1 (layer F.SilkS))
(pad 1 smd rect(at 1 0)(size 2 1)(layers F.Cu F.Mask F.Paste))
(pad 2 smd rect(at -1 0 17)(size 1 1)(layers F.Cu F.Mask F.Paste))))"#
        )
    };
    for bad in ["1e999", "NaN", "inf", "45deg"] {
        fs::write(&pcb, board(bad)).unwrap();
        assert!(convert_project(&pcb).is_err());
    }
    fs::write(&pcb, board("-720.1234567")).unwrap();
    let (mut s, _) = convert_project(&pcb).unwrap();
    fs::remove_file(&pcb).unwrap();
    let c = &s.pcb.components[0];
    assert_eq!(c.rotation.micro(), 359_876_543);
    let fp = &s.footprints.footprints[0];
    assert_eq!(fp.pads[0].frame.angle(c.rotation, false), 0.);
    assert_eq!(fp.pads[1].frame.angle(c.rotation, false), 17.);
    let pick = eda_model::outputs::Generator::PickPlace;
    assert!(eda_engine::assembly::review(&s, pick).is_ok());
    assert!(eda_engine::assembly::pick_place(&s).contains("359.876543"));
    s.pcb.components[0]
        .standalone
        .as_mut()
        .unwrap()
        .exclude_from_pos_files = true;
    assert!(!eda_engine::assembly::pick_place(&s).contains("359.876543"));
    s.pcb.components[0].standalone = None;
    assert!(eda_engine::assembly::review(&s, pick).is_err());
}

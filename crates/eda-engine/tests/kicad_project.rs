use eda_engine::{Command, Engine, fixture, kicad_project, library::open_source};
use eda_model::{Id, Unit, units::parse_length};
use std::fs;

#[test]
fn two_instances_use_their_saved_annotations_and_board_land_patterns() {
    let temp = tempfile::tempdir().unwrap();
    let at = |name| temp.path().join(name);
    let project = at("Dual.kicad_pro");
    fs::write(&project, "{}").unwrap();
    let [root, a, b, symbol, p1, p2, hole] = std::array::from_fn(|_| Id::new_v4());
    let child = |name, id| {
        format!(
            r#"(sheet (uuid {id})(property "Sheetname" "{name}")(property "Sheetfile" "Channel.kicad_sch"))"#
        )
    };
    fs::write(
        at("Dual.kicad_sch"),
        format!(
            "(kicad_sch (uuid {root}) {} {})",
            child("Left", a),
            child("Right", b)
        ),
    )
    .unwrap();
    let library =
        include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-D2.kicad_sym");
    let embedded = library.replacen("kicad_symbol_lib", "lib_symbols", 1);
    fs::write(
        at("Channel.kicad_sch"),
        format!(
            r#"(kicad_sch {embedded}
       (symbol (uuid {symbol})(lib_id Diode:External)(lib_name CF-D2)(on_board yes)
       (property Reference D1)(property Value LED)(property Footprint Library:Unpublished)
       (instances (project Dual (path "/{root}/{a}"(reference D1)(unit 1)))
                  (project "" (path "/{root}/{b}"(reference D2)(unit 1))))))"#
        ),
    )
    .unwrap();
    let placed = |id, channel, reference, net, width| {
        format!(
            r#"(footprint "Board:Edited" (layer F.Cu)(uuid {id})(at 50 50 90)
        (path "/{channel}/{symbol}")(property Reference {reference} (layer F.SilkS))
        (fp_text user "*" (at 0 0 90)(layer F.SilkS)(effects(font(size 1 1)(thickness 0.1))))
        (pad A smd rect(at 1 0 90)(size {width} 1)(layers F.Cu F.Mask F.Paste)(net {net} {reference}))
        (pad K smd rect(at -1 0)(size 3 1)(layers F.Cu F.Mask F.Paste)))"#
        )
    };
    let pcb = format!(
        r#"(kicad_pcb(net 1 D1)(net 2 D2){} {} (footprint Hole (layer F.Cu)(uuid {hole})(property Reference "REF**")))"#,
        placed(p1, a, "D1", 1, 2),
        placed(p2, b, "D2", 2, 4)
    );
    fs::write(at("Dual.kicad_pcb"), &pcb).unwrap();
    let report = kicad_project::inspect(&project).unwrap();
    assert_eq!(report.sheets.len(), 3);
    assert!(report.diagnostics.is_empty());
    assert_eq!(report.part_check.len(), 2);
    let source = open_source("kicad", project.to_str().unwrap()).unwrap();
    let matches = source.search("D2").unwrap();
    let key = p2.to_string();
    assert!(matches.iter().any(|e| e.key == key));
    let part = source.resolve(&key).unwrap();
    assert_eq!(part.symbol.name, "CF-D2");
    let mm = |x| parse_length(x, Unit::Millimeter).unwrap();
    for (n, w, h) in [("A", "4", "1"), ("K", "1", "3")] {
        let p = part.footprint.pads.iter().find(|p| p.number == n).unwrap();
        assert_eq!((p.width, p.height), (mm(w), mm(h)));
    }
    assert!(!part.footprint.legend.is_empty());
    let first = source.resolve(&p1.to_string()).unwrap();
    assert_ne!(part.footprint.id, first.footprint.id);
    let mut engine = Engine::new(fixture::empty_project("Recovered"));
    for def in [first, part.clone()] {
        engine
            .execute(
                engine.revision(),
                Command::ImportLibraryPart {
                    part: Box::new(def),
                },
            )
            .unwrap();
    }
    let native = at("Recovered.edaproj");
    eda_format::project_io::save_all(&native, engine.snapshot()).unwrap();
    let state = eda_format::project_io::load_project(&native).unwrap();
    assert!(state.footprints.footprints.contains(&part.footprint));
    fs::write(
        at("Dual.kicad_pcb"),
        pcb.replace("(net 2 D2))", "(net 2 D1))"),
    )
    .unwrap();
    assert!(kicad_project::inspect(&project).is_err());
    fs::write(at("Dual.kicad_sch"),format!(r#"(kicad_sch(uuid {root})(sheet(uuid {a})(property Sheetname Loop)(property Sheetfile Dual.kicad_sch)))"#)).unwrap();
    assert!(
        kicad_project::inspect(&project)
            .err()
            .unwrap()
            .to_string()
            .contains("recursive")
    );
}

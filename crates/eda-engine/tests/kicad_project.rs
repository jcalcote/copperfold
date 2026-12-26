use eda_engine::{Command, Engine, fixture, kicad_project, library::open_source};
use eda_model::{Id, Unit, units::parse_length};
use std::fs;

#[test]
fn two_instances_use_their_saved_annotations_and_board_land_patterns() {
    let temp = tempfile::tempdir().unwrap();
    let at = |name| temp.path().join(name);
    let project = at("Dual.kicad_pro");
    fs::write(&project, "{}").unwrap();
    let [root, a, b, symbol, p1, p2, hole, child_doc] = std::array::from_fn(|_| Id::new_v4());
    let child = |name, id, x| {
        format!(
            r#"(sheet (at {x} 30)(size 10 20)(uuid {id})(property "Sheetname" "{name}")(property "Sheetfile" "Channel.kicad_sch"))"#
        )
    };
    fs::write(
        at("Dual.kicad_sch"),
        format!(
            "(kicad_sch (paper A3 portrait) (uuid {root}) {} {})",
            child("Right", b, 60),
            child("Left", a, 20)
        ),
    )
    .unwrap();
    let library =
        include_str!("../../../fixtures/libraries/copperfold-kicad-sample/CF-D2.kicad_sym");
    let embedded = library.replacen("kicad_symbol_lib", "lib_symbols", 1);
    fs::write(
        at("Channel.kicad_sch"),
        format!(
            r#"(kicad_sch (uuid {child_doc})(paper "User" 320.5 425) {embedded}
       (text "Channel output" (at 7 12 90)(effects(font(size 1 1))(justify left)))
       (global_label "VCC" (at 3 0 0))
       (label "LOCAL_ALIAS" (at 3 0 0))
       (no_connect (at -3 0))
       (symbol (at 0 0 0)(uuid {symbol})(lib_id Diode:External)(lib_name CF-D2)(on_board yes)
       (property Reference D1)(property Manufacturer "Test Maker")(property Sim.Pins "A=K K=A")(property Datasheet "https://example.org/diode.pdf")(property Value LED)(property Footprint Library:Unpublished)
       (instances (project Dual (path "/{root}/{a}"(reference D1)(unit 1)))
                  (project "" (path "/{root}/{b}"(reference D2)(unit 1))))))"#
        ),
    )
    .unwrap();
    let step = "ISO-10303-21;\r\nEND-ISO-10303-21;\r\n";
    fs::write(at("Diode.step"), step).unwrap();
    let placed = |id, channel, reference, net, width| {
        format!(
            r#"(footprint "Board:Edited" (layer F.Cu)(uuid {id})(at 50 50 90)
        (model "${{KIPRJMOD}}/Diode.step" (offset (xyz 1 2 3)))
        (sheetname "/Pair/")(path "/{channel}/{symbol}")(property Reference {reference} (layer F.SilkS))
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
    let (state, _) = kicad_project::convert_schematic(&project).unwrap();
    let mut edit = Engine::new(state);
    let proposal = eda_engine::eco::propose(edit.snapshot(), edit.revision());
    edit.execute(
        edit.revision(),
        Command::ApplyEco {
            enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
            proposal,
        },
    )
    .unwrap();
    let physical = edit.snapshot();
    assert_eq!(physical.pcb.components.len(), 2);
    for c in &physical.pcb.components {
        let fp = physical
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == c.footprint_id)
            .unwrap();
        assert_eq!(
            fp.pads.iter().find(|p| p.number == "A").unwrap().width,
            parse_length(
                if c.designator == "D1" { "2" } else { "4" },
                Unit::Millimeter
            )
            .unwrap()
        );
    }
    let matching = pcb.replace("(size 4 1)", "(size 2 1)");
    fs::create_dir(at("other")).unwrap();
    fs::write(at("other/Diode.step"), format!("{step} ")).unwrap();
    let model = r#"(model "${KIPRJMOD}/Diode.step" (offset (xyz 1 2 3)))"#;
    for (i, changed) in [
        matching.replacen("xyz 1 2 3", "xyz 4 5 6", 1),
        matching.replacen("/Diode.step", "/other/Diode.step", 1),
        matching.replacen("/Diode.step", "/missing.step", 1),
        matching.replacen(model, "", 1),
        matching
            .replacen(model, "", 2)
            .replacen("(sheetname", &format!("{model} (sheetname"), 1),
        matching.clone(),
    ]
    .into_iter()
    .enumerate()
    {
        fs::write(at("Dual.kicad_pcb"), changed).unwrap();
        let (s, _) = kicad_project::convert_schematic(&project).unwrap();
        let mut editor = Engine::new(s);
        let proposal = eda_engine::eco::propose(editor.snapshot(), editor.revision());
        editor
            .execute(
                editor.revision(),
                Command::ApplyEco {
                    enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
                    proposal,
                },
            )
            .unwrap();
        let installed = |name: &str| {
            editor
                .snapshot()
                .pcb
                .components
                .iter()
                .find(|c| c.designator == name)
                .unwrap()
                .footprint_id
        };
        let (first, second) = (installed("D1"), installed("D2"));
        assert_eq!(first == second, i == 5);
        let get = |id| eda_engine::mechanical::linked(editor.snapshot(), id);
        let (a, b) = (get(first), get(second));
        if i != 4 {
            assert_eq!(b.unwrap().contents, step);
        }
        match i {
            0 => assert!(a.unwrap().placement.contains("4 5 6")),
            1 => assert_eq!(a.unwrap().contents, format!("{step} ")),
            2 => assert!(a.unwrap().missing),
            3 => assert!(a.is_none()),
            4 => {
                assert_eq!(a.unwrap().contents, step);
                assert!(b.is_none());
            }
            _ => assert_eq!(a, b),
        }
    }
    for (changed, field) in [(
        matching.replace(
            "(property Reference D2",
            "(property Vendor Beta (layer F.Fab))(property Reference D2",
        ),
        "Vendor",
    )] {
        fs::write(at("Dual.kicad_pcb"), changed).unwrap();
        let error = kicad_project::convert_schematic(&project).err().unwrap();
        let message = format!("{error:#}");
        for term in ["D1", "D2", field, "import again"] {
            assert!(message.contains(term), "{message}");
        }
    }
    fs::write(
        at("Dual.kicad_pcb"),
        matching.replacen(
            "(property Reference D1",
            "(property Manufacturer Other (layer F.Fab))(property Reference D1",
            1,
        ),
    )
    .unwrap();
    // PCB pads deliberately carry other nets. Connectivity comes from the
    // drawing and must survive the native round trip and physical expansion.
    let (converted, summary) = kicad_project::convert_schematic(&project).unwrap();
    assert_eq!(
        (summary.documents, summary.occurrences, summary.components),
        (2, 3, 2)
    );
    assert_eq!(
        (
            summary.matching_groups,
            summary.schematic_groups,
            summary.pcb_groups
        ),
        (0, 1, 0)
    );
    assert!(
        summary
            .notices
            .iter()
            .any(|n| n.contains("Review connectivity"))
    );
    assert_eq!(converted.schematic.components.len(), 1);
    assert_eq!(
        summary.nets,
        vec![
            vec![("D1".into(), "A".into())],
            vec![("D1".into(), "K".into()), ("D2".into(), "K".into())],
            vec![("D2".into(), "A".into())],
        ]
    );
    let mut paths = converted
        .manifest
        .documents
        .iter()
        .map(|d| d.path.as_str())
        .collect::<Vec<_>>();
    paths.sort();
    assert_eq!(
        paths,
        [
            "Channel.cfsch",
            "Dual.cfsch",
            "PCB1.cfpcb",
            "fabrication.cfoutjob",
            "footprints.cfpcblib",
            "symbols.cfschlib"
        ]
    );
    let path = at("import/Dual.cfproj");
    eda_format::project_io::save_all(&path, &converted).unwrap();
    let sheet = fs::read_to_string(at("Channel.kicad_sch")).unwrap();
    for reference in [
        "docs/missing.html",
        "manual.txt",
        "HTTP://example.org/manual",
        "~",
        "",
    ] {
        fs::write(
            at("Channel.kicad_sch"),
            sheet.replace("https://example.org/diode.pdf", reference),
        )
        .unwrap();
        let (state, report) = kicad_project::convert_schematic(&project).unwrap();
        let origin = state
            .symbols
            .symbols
            .iter()
            .find(|s| s.id == state.schematic.components[0].symbol_id)
            .and_then(|s| s.import.as_ref())
            .unwrap();
        let expected = !matches!(reference, "~" | "");
        assert_eq!(
            origin.parameters.get("Datasheet").map(String::as_str),
            expected.then_some(reference)
        );
        assert!(origin.datasheet_pdf.is_empty());
        for designator in ["D1", "D2"] {
            let notice =
                format!("{designator}: local datasheet unavailable or unsupported: {reference}");
            assert_eq!(
                report.notices.contains(&notice),
                expected && !reference.starts_with("HTTP://")
            );
        }
    }
    fs::write(
        at("Channel.kicad_sch"),
        sheet
            .replace("https://example.org/diode.pdf", "${KIPRJMOD}/diode.pdf")
            .replace(
                "(property Manufacturer",
                r#"(property Sim.Library "diode.lib")(property Manufacturer"#,
            ),
    )
    .unwrap();
    let pdf = b"%PDF-1.7\n%\xff\x80\n%%EOF";
    fs::write(at("diode.pdf"), pdf).unwrap();
    let legacy = b"* \xe9 \x80\r\n.model CF-D2 D(IS=1n N=1.7)\r\n";
    fs::write(at("diode.lib"), legacy).unwrap();
    let reader = || open_source("kicad", project.to_str().unwrap()).unwrap();
    let mut review = eda_engine::simulation::spice::SourceReview::default();
    let unconfirmed = reader()
        .resolve_with_review(&p1.to_string(), &mut review)
        .unwrap();
    assert!(unconfirmed.simulation_models().is_empty());
    assert!(
        unconfirmed
            .notices
            .iter()
            .any(|s| s.contains("Windows-1252"))
    );
    review.confirm();
    let accepted = reader()
        .resolve_with_review(&p1.to_string(), &mut review)
        .unwrap();
    let asset = &accepted.simulation_models()[0];
    assert_eq!(asset.pin_hints["K"], "A");
    assert_eq!(
        eda_engine::simulation::spice::original_bytes(asset).unwrap(),
        legacy
    );
    let utf8 = b"* \xc3\xa9\r\n.model CF-D2 D(IS=1n N=1.7)";
    fs::write(at("diode.lib"), utf8).unwrap();
    let (with_assets, _) = kicad_project::convert_schematic(&project).unwrap();
    let assets_path = at("embedded/Dual.edaproj");
    eda_format::project_io::save_all(&assets_path, &with_assets).unwrap();
    fs::write(at("Channel.kicad_sch"), sheet).unwrap();
    fs::remove_file(at("diode.lib")).unwrap();
    fs::remove_file(at("diode.pdf")).unwrap();
    fs::remove_file(at("Diode.step")).unwrap();
    let copy = eda_format::project_io::load_project(&assets_path).unwrap();
    let asset = copy
        .symbols
        .symbols
        .iter()
        .filter_map(|s| s.import.as_ref())
        .find(|o| !o.datasheet_pdf.is_empty())
        .unwrap();
    assert_eq!(asset.datasheet_pdf, pdf);
    assert_eq!(asset.spice_models[0].source, "diode.lib");
    assert_eq!(
        asset.spice_models[0].contents,
        "* é\r\n.model CF-D2 D(IS=1n N=1.7)"
    );
    assert_eq!(
        eda_engine::simulation::spice::original_bytes(&asset.spice_models[0]).unwrap(),
        utf8
    );
    let restored = eda_format::project_io::load_project(&path).unwrap();
    let note = &restored.schematic.sheets[1].notes[0];
    assert_eq!(note.value, "Channel output");
    assert_eq!(note.rotation, 270);
    assert_eq!(
        note.position.y,
        parse_length("12", Unit::Millimeter).unwrap()
    );
    let origin = restored
        .symbols
        .symbols
        .iter()
        .filter_map(|s| s.import.as_ref())
        .find(|o| o.step_model.is_some())
        .unwrap();
    assert_eq!(origin.parameters["Manufacturer"], "Test Maker");
    assert_eq!(origin.parameters["Sim.Pins"], "A=K K=A");
    assert_eq!(
        origin.source_notice.as_deref(),
        Some("Datasheet: https://example.org/diode.pdf")
    );
    let body = origin.step_model.as_ref().unwrap();
    assert_eq!(body.contents, step);
    assert_eq!(body.name, "Diode.step");
    assert_eq!(body.placement, "(offset (xyz 1 2 3))");
    let mm = |s| parse_length(s, Unit::Millimeter).unwrap();
    for state in [&converted, &restored] {
        let sizes = state
            .schematic
            .sheets
            .iter()
            .map(|sheet| (sheet.width, sheet.height))
            .collect::<Vec<_>>();
        assert_eq!(sizes, [(mm("297"), mm("420")), (mm("320.5"), mm("425"))]);
    }
    assert_eq!(
        restored.schematic.components[0].part_options.no_connect,
        ["A"]
    );
    let mut edit = Engine::new(restored);
    let proposal = eda_engine::eco::propose(edit.snapshot(), edit.revision());
    assert!(proposal.rows.iter().all(|r| r.valid));
    edit.execute(
        edit.revision(),
        Command::ApplyEco {
            enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
            proposal,
        },
    )
    .unwrap();
    assert_eq!(edit.snapshot().pcb.nets.len(), 1);
    assert_eq!(edit.snapshot().pcb.nets[0].name, "VCC");
    let mut designators: Vec<_> = edit
        .snapshot()
        .pcb
        .components
        .iter()
        .map(|c| c.designator.as_str())
        .collect();
    designators.sort();
    assert_eq!(designators, ["D1", "D2"]);
    assert!(
        eda_engine::eco::propose(edit.snapshot(), edit.revision())
            .rows
            .is_empty()
    );
    // A fresh component uses generated names alongside imported overrides.
    let mut more = Engine::new(edit.snapshot().clone());
    let part = &edit.snapshot().schematic.components[0];
    let symbol = edit
        .snapshot()
        .schematic
        .instances(part.sheet_id)
        .find(|s| s.channel.is_some())
        .unwrap();
    let added = more
        .execute(
            more.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: part.footprint_id,
                sheet_id: part.sheet_id,
                symbol_id: part.symbol_id,
                position: eda_engine::Coordinate {
                    x: "75".into(),
                    y: "75".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0,
                designator: "D3".into(),
                value: part.value.clone(),
            },
        )
        .unwrap()
        .changed_object_ids[0];
    let link = eda_engine::channels::scoped(symbol.id, added);
    for rename in [false, true] {
        if rename {
            more.execute(
                more.revision(),
                Command::Hierarchy {
                    edit: Box::new(eda_engine::hierarchy::Edit::Symbol {
                        symbol: symbol.id,
                        designator: "NewChannel".into(),
                        at: symbol.position,
                        size: symbol.dimensions(),
                    }),
                },
            )
            .unwrap();
        }
        let proposal = eda_engine::eco::propose(more.snapshot(), more.revision());
        assert!(proposal.rows.iter().all(|r| r.valid), "{:?}", proposal.rows);
        more.execute(
            more.revision(),
            Command::ApplyEco {
                enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
                proposal,
            },
        )
        .unwrap();
        for old in &edit.snapshot().pcb.components {
            assert!(more.snapshot().pcb.components.contains(old));
        }
        let suffix = if rename {
            "NewChannel"
        } else {
            symbol.channel.as_deref().unwrap()
        };
        assert!(
            more.snapshot()
                .pcb
                .components
                .iter()
                .any(|p| p.source_component_id == link && p.designator == format!("D3_{suffix}"))
        );
    }
    let out = at("repeated/Dual.edaproj");
    eda_format::project_io::save_all(&out, more.snapshot()).unwrap();
    let opened = eda_format::project_io::load_project(&out).unwrap();
    assert_eq!(opened.pcb.components.len(), 4);
    assert!(
        eda_engine::eco::propose(&opened, more.revision())
            .rows
            .is_empty()
    );

    let mut changed = edit.snapshot().clone();
    let sheet_id = changed.schematic.components[0].sheet_id;
    changed.schematic.labels.clear();
    changed.schematic.wires.push(eda_model::Wire {
        width_um: None,
        color: Default::default(),
        id: Id::new_v4(),
        sheet_id,
        vertices: vec![
            eda_model::Point::new(-2_000_000, 0),
            eda_model::Point::new(2_000_000, 0),
        ],
    });
    let mut names: Vec<_> = eda_engine::connectivity::compile(&changed)
        .into_iter()
        .flat_map(|n| n.names)
        .collect();
    names.sort();
    assert_eq!(names, ["NetD1_A", "NetD2_A"]);
    assert_eq!(
        eda_engine::checks::erc(&changed)
            .iter()
            .filter(|f| f.rule_id == "ERC_NO_CONNECT_WIRED")
            .count(),
        2
    );
    let component = &changed.schematic.components[0];
    let mut options = component.part_options.clone();
    options.no_connect.clear();
    let clear = Command::SetPartOptions {
        component_id: component.id,
        options,
    };
    let mut corrected = Engine::new(changed);
    corrected.execute(corrected.revision(), clear).unwrap();
    assert!(
        !eda_engine::checks::erc(corrected.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_NO_CONNECT_WIRED")
    );
    // By-reference acquisition keeps both individually edited land patterns.
    fs::write(at("Dual.kicad_pcb"), &pcb).unwrap();
    let source = open_source("kicad", project.to_str().unwrap()).unwrap();
    for term in ["LED", "CF-D2", "Board:Edited"] {
        assert_eq!(source.search(term).unwrap().len(), 2);
    }
    assert!(source.search("D404").unwrap().is_empty());
    let matches = source.search("D2").unwrap();
    let key = p2.to_string();
    assert!(matches.iter().any(|e| e.key == key));
    let part = source.resolve(&key).unwrap();
    assert_eq!(part.symbol.name, "CF-D2");
    let mm = |x| parse_length(x, Unit::Millimeter).unwrap();
    for (n, w, h) in [("A", "4", "1"), ("K", "3", "1")] {
        let p = part.footprint.pads.iter().find(|p| p.number == n).unwrap();
        assert_eq!((p.width, p.height), (mm(w), mm(h)));
        let (lo, hi) = eda_engine::geometry::placed_land(p, p.position.into(), 0, false).bounds();
        assert_eq!(
            (hi.x - lo.x, hi.y - lo.y),
            if n == "K" {
                (mm("1") as f64, mm("3") as f64)
            } else {
                (mm(w) as f64, mm(h) as f64)
            }
        );
    }
    assert_eq!(part.footprint.details.captions[0].text, "*");
    let first = source.resolve(&p1.to_string()).unwrap();
    assert_ne!(part.footprint.id, first.footprint.id);
    // Two placements can share one definition, but conflicting embedded
    // definitions in the same source sheet cannot be resolved by order.
    let original = fs::read_to_string(at("Channel.kicad_sch")).unwrap();
    let conflict = original.replacen(
        "(lib_symbols",
        r#"(lib_symbols (symbol "CF-D2" (property "Reference" "Other"))"#,
        1,
    );
    fs::write(at("Channel.kicad_sch"), conflict).unwrap();
    let ambiguous = open_source("kicad", project.to_str().unwrap()).unwrap();
    assert!(
        ambiguous
            .resolve(&key)
            .unwrap_err()
            .to_string()
            .contains("Ambiguous embedded symbol")
    );
    fs::write(at("Channel.kicad_sch"), original).unwrap();
    let mut engine = Engine::new(fixture::empty_project("Recovered"));
    for def in [first.clone(), part.clone(), first.clone()] {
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
    assert!(state.footprints.footprints.contains(&first.footprint));

    // Exercise both orientations with a routed, two-instance variant. Pad K
    // is the global supply, A is explicitly no-connect on both occurrences.
    fs::write(&project,r#"{"net_settings":{"classes":[{"name":"Default","clearance":0.2}]},"board":{"design_settings":{"drc_exclusions":[["old_thermal|123","review"]],"rules":{"min_clearance":0,"min_hole_to_hole":0.23,"min_via_annular_width":0.1,"min_hole_clearance":0.24,"min_copper_edge_clearance":0.5,"min_via_diameter":0.3,"min_through_hole_diameter":0.3,"min_track_width":0.1}}}}"#).unwrap();
    fs::write(at("Dual.kicad_dru"),r#"(version 1)(rule tight (constraint clearance (min 0.15mm))(condition "A.memberOfFootprint('D1') && B.memberOfFootprint('D1')"))"#).unwrap();
    for bottom in [false, true] {
        let mut fp = placed(p1, a, "D1", 1, 2)
            .replace("(net 1 D1)", "")
            .replace("(size 3 1)", "(size 3 1)(net 1 VCC)");
        if bottom {
            fp = fp.replace("F.", "B.");
        }
        let other = fp
            .replace(&p1.to_string(), &p2.to_string())
            .replace(&a.to_string(), &b.to_string())
            .replace("D1", "D2")
            .replace("50 50 90", "60 50 90");
        let y = 51;
        let layer = if bottom { "B.Cu" } else { "F.Cu" };
        let lock = if bottom { "locked" } else { "(locked yes)" };
        let room_id = Id::new_v4();
        let group_id = Id::new_v4();
        let via_id = Id::new_v4();
        let text = format!(
            r#"(kicad_pcb(layers (0 F.Cu signal)(31 B.Cu signal))(setup(tenting front back))
          (net 1 VCC) {fp} {other}
          (zone (uuid {room_id})(name "Block")(layer F.Cu)(keepout(tracks allowed))(placement(enabled yes)(sheetname "/Pair/"))(polygon(pts(xy 41 41)(xy 46 41)(xy 46 46)(xy 41 46))))
          (group "Pair"(uuid {group_id})(members {p1} {via_id} {room_id}))
          (gr_rect(start 40 40)(end 70 60)(layer Edge.Cuts))
          (footprint "Test:Badge"(property "Reference" "LOGO")(uuid {hole})(layer B.Cu)(at 45 45 90)
            (fp_poly(pts(xy 0 0)(xy 4 0)(xy 4 4)(xy 0 4)(xy 0 0)
              (xy 1 1)(xy 1 3)(xy 3 3)(xy 3 1)(xy 1 1)(xy 0 0))
              (layer B.SilkS)(stroke(width 0))(fill yes))
            (fp_poly(pts(xy 0 0)(xy 1 0)(xy 0 1))(layer B.Cu)(stroke(width 0))(fill yes))
            (fp_poly(pts(xy 0 0)(xy 1 0)(xy 0 1))(layer B.Mask)(stroke(width 0))(fill yes)))
          (gr_poly(pts(xy 41 41)(xy 42 41)(xy 41 42))(layer F.SilkS)(stroke(width 0))(fill yes))
          (gr_line(start 41 42)(end 42 42)(layer B.SilkS)(stroke(width 0.15)))
          (segment {lock} (start 50 {y})(end 60 {y})(layer {layer})(width 0.2)(net 1))
          (via micro {lock} (uuid {via_id})(at 55 {y})(size 0.4)(drill 0.1)(layers F.Cu B.Cu)(net 1)))"#
        );
        fs::write(at("Dual.kicad_pcb"), &text).unwrap();
        let (s, r) = kicad_project::convert_project(&project).unwrap();
        assert_eq!(r.microvias, 1);
        let plan = &s.pcb.board.placement;
        assert_eq!(plan.rooms[0].members.len(), 2);
        assert!(plan.rooms[0].placement_only);
        assert_eq!(plan.groups[&group_id].rooms, ["Block"]);
        assert!(plan.groups[&group_id].members.contains(&s.pcb.vias[0].id));
        assert!(
            r.notices
                .iter()
                .any(|n| n.contains("internal pad clearance"))
        );
        assert!(
            !r.notices
                .iter()
                .any(|n| n.contains("Review custom rule tight"))
        );
        assert!(
            s.pcb
                .board
                .routing
                .import_notes
                .iter()
                .any(|n| n.contains("old_thermal"))
        );
        let gaps = &s.pcb.board.pours.imported_rules.as_ref().unwrap().internal;
        assert_eq!(gaps.len(), 1);
        assert_eq!(
            gaps[&s
                .pcb
                .components
                .iter()
                .find(|c| c.designator == "D1")
                .unwrap()
                .id],
            mm("0.15")
        );
        let rules = &s.pcb.board.routing.rules;
        assert!(
            rules
                .iter()
                .any(|r| r.diameter == Some([Some(eda_model::Microns::whole(300)), None, None]))
        );
        assert!(
            rules
                .iter()
                .any(|r| r.drill == Some([Some(eda_model::Microns::whole(300)), None, None]))
        );
        let mixed = text.replacen(
            "(via micro",
            "(via (at 56 51)(size 0.6)(drill 0.3)(layers F.Cu B.Cu)(net 1))(via micro",
            1,
        );
        fs::write(at("Dual.kicad_pcb"), mixed).unwrap();
        let (mixed_state, _) = kicad_project::convert_project(&project).unwrap();
        let saved = temp.path().join(format!("mixed-{bottom}/Dual.edaproj"));
        eda_format::project_io::save_all(&saved, &mixed_state).unwrap();
        let loaded = eda_format::project_io::load_project(&saved).unwrap();
        let review =
            eda_engine::checks::lamination::review(&loaded.pcb, &loaded.pcb.board.stack, false);
        assert_eq!(review.micro, ["L1–L2"]);
        assert!(!review.invalid);
        let limits = eda_engine::checks::constraints(&loaded);
        assert_eq!(limits.hole_clearance, Some(mm("0.23")));
        assert_eq!(limits.drill_copper_clearance, mm("0.24"));
        assert_eq!(
            loaded.pcb.board.routing.via_ring_um,
            Some(eda_model::Microns::whole(100))
        );
        let mut undersized = loaded.clone();
        undersized.pcb.vias[1].diameter = mm("0.25");
        assert!(
            eda_engine::checks::drc(&undersized)
                .iter()
                .any(|f| f.rule_id == "DRC_ANNULAR_RING"
                    && f.object_ids.contains(&loaded.pcb.vias[1].id))
        );
        assert_eq!(
            loaded
                .pcb
                .vias
                .iter()
                .map(|v| loaded.pcb.board.laser(v))
                .collect::<Vec<_>>(),
            [false, true]
        );
        assert!(
            !eda_engine::checks::drc(&loaded)
                .iter()
                .any(|f| f.rule_id == "DRC_ROUTING_VIA_STYLE")
        );
        assert!(
            s.pcb
                .components
                .iter()
                .all(|c| c.bottom == bottom && c.rotation == 90.into())
        );
        assert_eq!(s.pcb.tracks[0].net_id, s.pcb.nets[0].id);
        assert!(s.pcb.vias[0].locked && s.pcb.tracks[0].locked);
        assert_eq!(s.pcb.vias[0].tented, [true, true]);
        assert_eq!(s.pcb.board.legend.len(), 1);
        assert_eq!(s.pcb.components.len(), 2);
        let fills = &s.pcb.board.graphics;
        assert_eq!(fills.len(), 4);
        assert_eq!(fills[2].material, eda_model::pcb::GraphicMaterial::Copper);
        assert_eq!(
            fills[3].material,
            eda_model::pcb::GraphicMaterial::SolderMask
        );
        assert!(fills[2].bottom && fills[3].bottom);
        assert_eq!(fills[2].triangles, fills[3].triangles);
        assert!(!fills[0].bottom);
        assert_eq!(fills[0].triangles.len(), 1);
        let badge = &fills[1];
        assert!(badge.bottom);
        let mm = |v| parse_length(v, Unit::Millimeter).unwrap();
        let pts = badge.triangles.iter().flatten();
        assert_eq!(pts.clone().map(|p| p.x).min(), Some(mm("5")));
        assert_eq!(pts.map(|p| p.y).min(), Some(mm("15")));
        // 4 x 4 square with a 2 x 2 cutout, in native units.
        let twice_area: i64 = badge
            .triangles
            .iter()
            .map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs())
            .sum();
        assert_eq!(
            twice_area,
            2 * (mm("4").pow(2) - (mm("3") - mm("1")).pow(2))
        );
        assert!(
            !eda_engine::checks::drc(&s)
                .iter()
                .any(|f| f.rule_id == "DRC_UNROUTED")
        );
        let path = temp.path().join(format!("board-{bottom}/Dual.edaproj"));
        eda_format::project_io::save_all(&path, &s).unwrap();
        assert_eq!(
            eda_format::project_io::load_project(&path).unwrap().pcb,
            s.pcb
        );
        let multi = text
            .replace(
                "(31 B.Cu signal)",
                "(1 In1.Cu signal)(2 In2.Cu signal)(31 B.Cu signal)",
            )
            .replace("(layers F.Cu B.Cu)", "(layers F.Cu In1.Cu)")
            .replace(
                &format!("(layer {layer})(width 0.2)"),
                "(layer In1.Cu)(width 0.2)",
            );
        fs::write(at("Dual.kicad_pcb"), multi).unwrap();
        let (multi, _) = kicad_project::convert_project(&project).unwrap();
        assert_eq!(multi.pcb.tracks[0].layer, eda_model::Layer::Inner(1));
        assert_eq!(multi.pcb.vias[0].layer_mask, 5);
        assert!(multi.pcb.board.via_type(5).unwrap().micro);
        fs::write(
            at("Dual.kicad_pcb"),
            text.replace("(width 0.2)(net 1)", "(width 0.2)(net 99)"),
        )
        .unwrap();
        assert!(kicad_project::convert_project(&project).is_err());
    }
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
            .chain()
            .any(|e| e.to_string().contains("recursive"))
    );
}

#[test]
fn split_package_and_mechanical_hardware_roundtrip() {
    use eda_engine::{assembly, checks, eco};
    let tmp = tempfile::tempdir().unwrap();
    let at = |file: &str| tmp.path().join(file);
    let project = at("Split.kicad_pro");
    fs::write(&project, "{}").unwrap();
    let [root, a, b, u1, u2, m, fp] = std::array::from_fn(|_| Id::new_v4());
    let main = format!(
        r#"(kicad_sch (uuid {root})
    (lib_symbols (symbol Screw (symbol Screw_1_1
        (rectangle (start -1 -1)(end 1 1)(stroke(width 0.1))(fill(type none))))))
    (symbol (lib_id Screw)(at 10 10 0)(uuid {m})(on_board no)(in_bom yes)(exclude_from_sim no)
       (property Reference M1)(property Value Bolt)(property Finish Zinc)(property Footprint "")
       (instances(project Split(path "/{root}" (reference M1)(unit 1)))))
    (sheet (at 20 20)(size 20 20)(uuid {a})(property Sheetname "Z, (one)")(property Sheetfile First.kicad_sch)
       (pin BUS input(at 20 30 180)))
    (sheet (at 60 20)(size 20 20)(uuid {b})(property Sheetname "First")(property Sheetfile Second.kicad_sch)
       (pin BUS input(at 60 30 180)))
    (wire(pts(xy 20 30)(xy 60 30)))
    (polyline(pts(xy 0 10)(xy 2 10))(stroke(width 0)(type dash))))"#
    );
    fs::write(at("Split.kicad_sch"), &main).unwrap();
    let page = |sheet, id, unit, angle, x, y| {
        format!(
            r#"(kicad_sch (uuid {sheet})
    (lib_symbols (symbol Gate (property Reference U)(property Footprint Lib:Gate)
       (symbol Gate_1_1 (pin input line(at -2.54 0 0)(length 1)(name A)(number 1)))
       (symbol Gate_2_2 (pin output line(at -2.54 0 180)(length 1)(name Y)(number 2)))
       (symbol Gate_2_1 (pin output line(at 2.54 0 180)(length 1)(name Y)(number 2)))))
    (hierarchical_label BUS(shape input)(at 30 30 {angle}))
    (label BUS(at {x} {y} 0))
    (symbol(lib_id Gate)(at 12.7 12.7 {angle})(unit {unit})(uuid {id})(on_board yes)(in_bom yes)(dnp yes)
       (property Reference U1)(property Value Pair)(property Footprint Lib:Gate)(property Color Red)
       (instances(project Split(path "/{root}/{sheet}" (reference U1)(unit {unit}))))))"#
        )
    };
    let first = page(a, u1, 1, 0, "10.16", "12.7");
    let second = page(b, u2, 2, 90, "12.7", "10.16");
    fs::write(at("First.kicad_sch"), &first).unwrap();
    fs::write(at("Second.kicad_sch"), &second).unwrap();
    fs::write(at("Split.kicad_pcb"),format!(r#"(kicad_pcb
      (footprint Lib:Gate(layer F.Cu)(uuid {fp})(at 40 40 0)(path "/{a}/{u1}")(property Reference U1(layer F.SilkS))
       (pad 1 smd rect(at -1 0)(size 1 1)(layers F.Cu F.Mask F.Paste)(net BUS))
       (pad 2 smd rect(at 1 0)(size 1 1)(layers F.Cu F.Mask F.Paste)(net BUS))))"#)).unwrap();
    let (state, report) = kicad_project::convert_schematic(&project).unwrap();
    assert_eq!((report.matching_groups, report.components), (1, 2));
    assert_eq!(state.schematic.sheets[0].graphics.len(), 1);
    let first_sheet = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.name == "Z, (one)")
        .unwrap()
        .id;
    let second_sheet = state
        .schematic
        .sheets
        .iter()
        .find(|s| s.name == "First")
        .unwrap()
        .id;
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("Simulation suppressed"))
    );
    let mut engine = Engine::new(state);
    let parts = &engine.snapshot().schematic.components;
    let second_id = parts[1].id;
    assert_eq!(parts[1].rotation, 270);
    assert_eq!(parts[1].physical_id(), parts[2].physical_id());
    let rename = |component_id, name: &str| Command::SetComponent {
        component_id,
        designator: Some(name.into()),
        value: Some("New".into()),
        footprint_id: None,
    };
    engine
        .execute(engine.revision(), rename(parts[0].id, "M3"))
        .unwrap();
    engine
        .execute(engine.revision(), rename(second_id, "U5"))
        .unwrap();
    engine
        .execute(
            engine.revision(),
            Command::Undo {
                transaction_id: engine.undo_tip().unwrap(),
            },
        )
        .unwrap();
    assert!(
        engine.snapshot().schematic.components[1..]
            .iter()
            .all(|c| c.designator == "U1" && c.value == "Pair")
    );
    engine
        .execute(
            engine.revision(),
            Command::Redo {
                transaction_id: engine.redo_tip().unwrap(),
            },
        )
        .unwrap();
    let path = at("out/Split.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let state = eda_format::project_io::load_project(&path).unwrap();
    use eda_model::schematic::PortFacing;
    for (id, expected) in [
        (first_sheet, PortFacing::Left),
        (second_sheet, PortFacing::Down),
    ] {
        let page = state.schematic.sheets.iter().find(|s| s.id == id).unwrap();
        assert_eq!(page.ports[0].facing, expected);
    }
    let hardware = &state.schematic.components[0];
    assert_eq!(
        hardware.part_options.mechanical.as_ref().unwrap()["Finish"],
        "Zinc"
    );
    assert!(hardware.footprint_id.is_none());
    assert!(
        state.schematic.components[1..]
            .iter()
            .all(|c| c.designator == "U5" && c.value == "New")
    );
    assert!(
        !checks::erc(&state)
            .iter()
            .any(|f| f.rule_id == "ERC_MISSING_FOOTPRINT")
    );
    assert!(!assembly::bom_csv(&state).contains("U5"));
    let mut shown = state.clone();
    shown
        .output_job
        .set_assembly_enabled(eda_model::project::AssemblyOutput::BomNotFitted, true);
    let lines = assembly::bill_of_materials(&shown);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].designators, ["M3"]);
    assert_eq!(lines[1].designators, ["U5"]);
    assert!(!lines[1].fitted);
    assert!(
        assembly::bom_csv(&shown)
            .lines()
            .any(|l| l.starts_with("0,U5,") && l.contains("Not Fitted"))
    );
    let mut engine = Engine::new(state);
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert!(proposal.rows.iter().all(|r| r.valid));
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
                proposal,
            },
        )
        .unwrap();
    assert_eq!(engine.snapshot().pcb.components.len(), 1);
    assert_eq!(engine.snapshot().pcb.nets.len(), 1);
    assert!(assembly::placement_table(engine.snapshot()).rows.is_empty());
    assert!(
        eco::propose(engine.snapshot(), engine.revision())
            .rows
            .is_empty()
    );
    // A fitted PCB component need not be listed in the BOM either.
    for (file, page) in [("First.kicad_sch", &first), ("Second.kicad_sch", &second)] {
        fs::write(
            at(file),
            page.replace("in_bom yes", "in_bom no")
                .replace("dnp yes", "dnp no"),
        )
        .unwrap();
    }
    let (fitted, _) = kicad_project::convert_schematic(&project).unwrap();
    assert_eq!(assembly::bill_of_materials(&fitted).len(), 1);
    assert!(!fitted.schematic.components[1].part_options.dnp);
    fs::write(at("First.kicad_sch"), &first).unwrap();
    // Simulation masks belong to units, even when the physical package is edited.
    fs::write(
        at("Second.kicad_sch"),
        second.replace("(dnp yes)", "(dnp yes)(exclude_from_sim yes)"),
    )
    .unwrap();
    let (mixed, _) = kicad_project::convert_schematic(&project).unwrap();
    let mut mixed = Engine::new(mixed);
    let c = &mixed.snapshot().schematic.components[1];
    let mut options = c.part_options.clone();
    options.dnp = false;
    options.schematic_only = true;
    mixed
        .execute(
            mixed.revision(),
            Command::SetPartOptions {
                component_id: c.id,
                options,
            },
        )
        .unwrap();
    let mixed = mixed.snapshot();
    let units = &mixed.schematic.components[1..];
    assert!(
        units
            .iter()
            .all(|c| !c.part_options.dnp && c.part_options.schematic_only)
    );
    assert_ne!(
        units[0].part_options.exclude_from_sim,
        units[1].part_options.exclude_from_sim
    );
    assert!(
        eda_engine::connectivity::compile(mixed)
            .iter()
            .any(|n| n.pins.len() == 2)
    );
    let parts = eda_engine::simulation::catalog(mixed);
    assert_eq!(
        parts["U1"]
            .pins
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["1"]
    );
    let alternate = second
        .replace("(lib_id Gate)", "(lib_id Gate)(convert 2)")
        .replace("(label BUS(at 12.7 10.16", "(label BUS(at 12.7 15.24");
    fs::write(at("Second.kicad_sch"), alternate).unwrap();
    let (converted, report) = kicad_project::convert_schematic(&project).unwrap();
    assert_eq!(report.matching_groups, 1);
    assert!(converted.schematic.components.iter().any(|c| {
        converted
            .symbols
            .symbols
            .iter()
            .any(|s| s.id == c.symbol_id && s.unit.is_some_and(|u| u.number == 2 && u.style == 2))
    }));
    for bad in [
        second.replace("(unit 2)", "(unit 1)"),
        second.replace("(lib_id Gate)", "(lib_id Gate)(convert 3)"),
        second.replace(
            "(lib_id Gate)",
            &format!("(lib_id Gate)(pin 999(uuid {}))", Id::new_v4()),
        ),
        second.replace(&format!("(uuid {b})"), "(uuid bad)"),
        second.replace(&format!("(uuid {b})"), ""),
        second.replace(&format!("(uuid {b})"), &format!("(uuid {a})")),
        second.replace("dnp yes", "dnp no"),
        second.replace("in_bom yes", "in_bom no"),
        second.replace("Lib:Gate", "Lib:Other"),
        second.replace("Color Red", "Color Blue"),
        second.replace("Value Pair", "Value Solo"),
        second.replace("number 2", "number 3"),
    ] {
        fs::write(at("Second.kicad_sch"), bad).unwrap();
        assert!(kicad_project::convert_schematic(&project).is_err());
    }
    fs::write(
        at("Second.kicad_sch"),
        second.replace("(label BUS", "(label bus(at 5 5 0))(label BUS"),
    )
    .unwrap();
    let (isolated, _) = kicad_project::convert_schematic(&project).unwrap();
    assert!(
        eda_engine::connectivity::compile(&isolated)
            .iter()
            .any(|n| n.pins.is_empty() && n.names == ["bus"])
    );
    fs::write(at("Second.kicad_sch"), second).unwrap();
    fs::write(at("Split.kicad_sch"), main.replace("pin BUS", "pin bus")).unwrap();
    let (mismatch, _) = kicad_project::convert_schematic(&project).unwrap();
    assert!(!eda_engine::hierarchy::interface_findings(&mismatch).is_empty());
    assert!(
        !eda_engine::connectivity::compile(&mismatch)
            .iter()
            .any(|n| n.pins.len() > 1)
    );
    for bad in [
        main.replace("Finish Zinc", "Sim.Device R"),
        main.replace("Finish Zinc", "Spice_Model R"),
        main.replace("Z, (one)", "First"),
        main.replace("First.kicad_sch", "../First.kicad_sch"),
        main.replace(&a.to_string(), &b.to_string()),
    ] {
        fs::write(at("Split.kicad_sch"), bad).unwrap();
        assert!(kicad_project::convert_schematic(&project).is_err());
    }
}

#[test]
fn nested_multiunit_packages_follow_parent_paths() -> anyhow::Result<()> {
    use eda_engine::{channels, eco};
    use eda_format::project_io::{load_project, save_all};
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let [root, a, b, branch, leaf, page, x, y] = std::array::from_fn(|_| Id::new_v4());
    let link = |name: &str, id, file: &str, x| {
        format!(
            "(sheet(at {x} 10)(size 10 10)(uuid {id})(property Sheetname {name})(property Sheetfile {file}.kicad_sch))"
        )
    };
    let project = dir.join("Tree.kicad_pro");
    fs::write(&project, "{}")?;
    let main = format!(
        "(kicad_sch(uuid {root}){}{})",
        link("B", b, "Branch", 50),
        link("A", a, "Branch", 10)
    );
    fs::write(dir.join("Tree.kicad_sch"), &main)?;
    let parent = format!(
        "(kicad_sch(uuid {branch}){})",
        link("Stage", leaf, "Gate", 25)
    );
    fs::write(dir.join("Branch.kicad_sch"), &parent)?;
    let unit = |id, n, x| {
        format!(
            r#"(symbol(lib_id Gate)(at {x} 12.7 0)(unit {n})(uuid {id})(on_board yes)
       (property Reference U1)(property Value Pair)(property Footprint Lib:Gate)
       (instances(project Tree(path "/{root}/{b}/{leaf}"(reference U301)(unit {n}))(path "/{root}/{a}/{leaf}"(reference U201)(unit {n})))))"#
        )
    };
    let gates = format!(
        r#"(kicad_sch(uuid {page})
        (lib_symbols(symbol Gate(property Reference U)(property Footprint Lib:Gate)
        (symbol Gate_1_1(pin input line(at -2.54 0 0)(length 1)(name A)(number 1)))
        (symbol Gate_2_1(pin output line(at 2.54 0 180)(length 1)(name Y)(number 2)))))
        (wire(pts(xy 10.16 12.7)(xy 27.94 12.7))){}{})"#,
        unit(y, 2, 25.4),
        unit(x, 1, 12.7)
    );
    fs::write(dir.join("Gate.kicad_sch"), &gates)?;
    let placement = |id, r: &str, n, xpos| {
        format!(
            r#"(footprint Board:Gate(layer F.Cu)(uuid {})(at {xpos} 50 0)(path "/{id}/{leaf}/{x}")(property Reference {r}(layer F.SilkS))
        (pad 1 smd rect(at -1 0)(size 1 1)(layers F.Cu F.Mask F.Paste)(net {n} {r}))
        (pad 2 smd rect(at 1 0)(size 1 1)(layers F.Cu F.Mask F.Paste)(net {n} {r})))"#,
            Id::new_v4()
        )
    };
    fs::write(
        dir.join("Tree.kicad_pcb"),
        format!(
            "(kicad_pcb(net 1 U201)(net 2 U301){}{})",
            placement(b, "U301", 2, 60),
            placement(a, "U201", 1, 50)
        ),
    )?;
    for distinct in [false, true] {
        if distinct {
            fs::create_dir(dir.join("other"))?;
            // A distinct parent with the same filename links the same leaf.
            fs::write(
                dir.join("Tree.kicad_sch"),
                main.replacen("Branch.kicad_sch", "other/Branch.kicad_sch", 1),
            )?;
            fs::write(
                dir.join("other/Branch.kicad_sch"),
                format!(
                    "(kicad_sch(uuid {}){})",
                    Id::new_v4(),
                    link("Stage", leaf, "../Gate", 25)
                ),
            )?;
        }
        let (state, report) = kicad_project::convert_schematic(&project)?;
        assert_eq!(
            (
                report.occurrences,
                report.components,
                report.matching_groups
            ),
            (5, 2, 2)
        );
        assert_eq!(report.documents, if distinct { 4 } else { 3 });
        assert_eq!(state.schematic.components.len(), 2);
        for r in ["U201", "U301"] {
            let packages = channels::occurrences(&state.schematic)
                .filter(|(_, _, name)| name == r)
                .map(|(_, pkg, _)| pkg)
                .collect::<Vec<_>>();
            assert_eq!(packages.len(), 2);
            assert_eq!(packages[0], packages[1]);
        }
        let mut edit = Engine::new(state);
        let proposal = eco::propose(edit.snapshot(), edit.revision());
        edit.execute(
            edit.revision(),
            Command::ApplyEco {
                enabled_row_ids: proposal.rows.iter().map(|r| r.id).collect(),
                proposal,
            },
        )?;
        let out = dir.join(format!("out-{distinct}/Tree.cfproj"));
        save_all(&out, edit.snapshot())?;
        let reopened = load_project(&out)?;
        assert_eq!(reopened.pcb.components.len(), 2);
        assert_eq!(reopened.pcb.pads.len(), 4);
        assert_eq!(reopened.pcb.nets.len(), 2);
        assert!(eco::propose(&reopened, edit.revision()).rows.is_empty());
    }
    Ok(())
}

#[test]
fn competing_prior_projects_must_be_coherent_and_current() -> anyhow::Result<()> {
    use kicad_project::{Prior, PriorProjects, inspect_with_prior};
    let dir = tempfile::tempdir()?;
    let project = dir.path().join("Renamed.kicad_pro");
    fs::write(&project, "{}")?;
    let [root, a, b, c, d] = std::array::from_fn(|_| Id::new_v4());
    let record = |name: &str, r: &str| {
        format!(r#"(project "{name}"(path "/{root}"(reference {r})(unit 1)))"#)
    };
    let symbol = |id, rows: String| {
        format!(
            r#"(symbol(uuid {id})(lib_id R)(property Reference R15)(property Value R)(property Footprint F)(on_board yes)(instances {rows}))"#
        )
    };
    let pcb = |id, r: &str| {
        format!(
            r#"(footprint F(uuid {})(property Reference {r})(path "/{root}/{id}"))"#,
            Id::new_v4()
        )
    };
    fs::write(
        project.with_extension("kicad_pcb"),
        format!("(kicad_pcb{}{})", pcb(a, "R1"), pcb(b, "R2")),
    )?;
    let schematic = project.with_extension("kicad_sch");
    for reverse in [false, true] {
        let pair = |one, two| {
            let (a, b) = (record("Old", one), record("Other", two));
            if reverse { b + &a } else { a + &b }
        };
        let body = format!(
            "(kicad_sch(uuid {root}){}{}{}{})",
            symbol(a, pair("R1", "R8")),
            symbol(b, pair("R9", "R2")),
            symbol(c, record("Third", "R3") + &record("Fourth", "R3")),
            symbol(d, record("Fifth", "R4"))
        );
        fs::write(&schematic, &body)?;
        let err = kicad_project::inspect(&project).err().unwrap();
        let review = err.downcast_ref::<PriorProjects>().unwrap();
        assert_eq!(review.candidates, ["Old", "Other"]);
        assert!(review.details.contains("PCB R2 differs") && !review.details.contains("Suggested"));
        for (name, x, y) in [("Old", "R1", "R9"), ("Other", "R8", "R2")] {
            let result = inspect_with_prior(&project, Prior::Reviewed(review, name))?;
            for (id, r) in [(a, x), (b, y), (c, "R3"), (d, "R4")] {
                assert_eq!(result.symbols[&format!("/{id}")].reference, r);
            }
            assert!(
                result
                    .diagnostics
                    .iter()
                    .any(|s| s.contains("links to schematic"))
            );
            assert!(
                kicad_project::convert_project_with_prior(&project, Prior::Named(name)).is_err()
            );
        }
        assert!(inspect_with_prior(&project, Prior::Named("Unknown")).is_err());
        fs::write(&schematic, body.replace("R15", "R16"))?;
        assert!(inspect_with_prior(&project, Prior::Reviewed(review, "Old")).is_err());
        for invalid in [
            body.replace(&pair("R9", "R2"), &(record("Z", "R9") + &record("Y", "R2"))),
            body.replace("R4", "R3"),
            body.replace(
                &record("Third", "R3"),
                &(record("Third", "R3") + &record("Third", "R5")),
            ),
        ] {
            fs::write(&schematic, invalid)?;
            assert!(inspect_with_prior(&project, Prior::Named("Old")).is_err());
        }
    }
    Ok(())
}

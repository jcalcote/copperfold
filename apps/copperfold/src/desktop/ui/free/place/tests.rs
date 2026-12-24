use super::*;
use eda_engine::connectivity::{compile, pin_position};
use eda_model::{SymbolLibrary, Wire};

fn gates() -> SymbolLibrary {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/libraries/kicad-74hc02");
    let part = eda_engine::library::open_source("kicad", root.to_str().unwrap())
        .unwrap()
        .resolve("74HC02")
        .unwrap();
    SymbolLibrary {
        id: Id::new_v4(),
        symbols: std::iter::once(part.symbol)
            .chain(part.other_units)
            .collect(),
        ..Default::default()
    }
}
fn start(lib: &SymbolLibrary, s: &ProjectState) -> Placement {
    let id = lib
        .symbols
        .iter()
        .find(|x| x.unit.is_none_or(|u| u.number == 2 && u.style == 1))
        .unwrap()
        .id;
    let mut p = Placement::begin(lib, id, "Gates.edaschlib", Source::Test).unwrap();
    p.sheet = s.schematic.sheets[0].id;
    p.designator = "U1".into();
    p
}
fn page() -> Result<Snapshot> {
    blank(
        "Sheet1.edasch".into(),
        sheet_page::PageFormat::default().defaults(),
    )
}

#[test]
fn offline_packages_and_shared_terminals() -> Result<()> {
    for shared in [false, true] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("Standalone.edasch");
        let mut lib = gates();
        if shared {
            let supply = lib
                .symbols
                .iter()
                .find(|x| x.unit.unwrap().number == 5)
                .unwrap()
                .pins
                .clone();
            for s in &mut lib.symbols {
                s.pins.retain(|p| !matches!(p.number.as_str(), "7" | "14"));
                for p in &mut s.pins {
                    if matches!(p.number.as_str(), "5" | "8") {
                        p.hidden = true;
                        p.name = "UNRELATED".into();
                    }
                }
                for mut p in supply.clone() {
                    p.id = Id::new_v4();
                    p.shared = true;
                    if p.number == "14" {
                        p.hidden = true;
                        p.hidden_net = Some("VCC".into())
                    } else {
                        p.position = Point::new(0, 4_000_000);
                    }
                    s.pins.push(p);
                }
            }
        }
        let mut tab = page()?;
        let d = tab.draft.as_mut().unwrap();
        let l = &mut tab.lease;
        let mut p = start(&lib, d.current());
        assert!(d.dirty());
        d.publish(l, Some(&path), false)?;
        assert!(!cfb::read(&path)?.extra_streams.contains_key(STREAM));
        p.place(d, l, Point::new(10_000_000, 10_000_000))?;
        assert!(d.dirty());
        d.publish(l, None, false)?;
        d.travel(false, l)?;
        let mut changed = start(&lib, d.current());
        changed.parts[0].symbol.name.push('x');
        assert!(changed.compatible(d).is_err());
        d.publish(l, None, false)?;
        assert!(!cfb::read(&path)?.extra_streams.contains_key(STREAM));
        d.travel(true, l)?;
        p.place(d, l, Point::new(30_000_000, 10_000_000))?;
        d.travel(false, l)?;
        assert_eq!(d.current().symbols.symbols.len(), 1);
        d.travel(true, l)?;
        d.publish(l, None, false)?;
        assert!(!d.dirty());
        let expected = d.current().schematic.components.clone();
        drop(tab);
        let reopened = Snapshot::read(&path)?;
        let d = reopened.draft.unwrap();
        assert_eq!(d.reason, None);
        let state = d.current();
        assert_eq!(state.schematic.components, expected);
        assert_eq!(expected[0].package_id, expected[1].package_id);
        assert!(
            expected
                .iter()
                .all(|c| c.package_id.is_some() && c.footprint_id.is_none())
        );
        assert_eq!(state.symbols.symbols.len(), 2);
        let nets = compile(state);
        let physical: HashSet<_> = nets
            .iter()
            .flat_map(|n| &n.pins)
            .map(|p| p.number.as_str())
            .collect();
        assert_eq!(physical.len(), if shared { 8 } else { 6 });
        for n in ["4", "5", "6", "8", "9", "10"] {
            assert!(physical.contains(n))
        }
        if shared {
            for n in ["7", "14"] {
                assert_eq!(
                    nets.iter()
                        .filter(|net| net.pins.iter().any(|p| p.number == n))
                        .count(),
                    1
                );
            }
            assert!(
                nets.iter()
                    .any(|n| n.names == ["VCC"] && n.pins.iter().all(|p| p.number == "14"))
            );
            assert!(
                !nets
                    .iter()
                    .any(|n| n.names.iter().any(|x| x == "UNRELATED"))
            );
        }
        let mut corrupt = cfb::read(&path)?;
        for byte in [4, 6] {
            corrupt.extra_streams.get_mut(STREAM).unwrap()[byte] ^= 1;
            cfb::write(&path, &corrupt)?;
            assert!(Snapshot::read(&path)?.draft.unwrap().reason.is_some());
            corrupt.extra_streams.get_mut(STREAM).unwrap()[byte] ^= 1;
        }
    }
    Ok(())
}

#[test]
fn asymmetric_origin_orientations_connect_and_reuse_definition() -> Result<()> {
    let mut lib = gates();
    lib.symbols.truncate(1);
    let sym = &mut lib.symbols[0];
    sym.unit = None;
    sym.pins[0].position = Point::new(200_000, 300_000);
    for (key, x, y) in [
        (Key::Space, 3, -2),
        (Key::R, -3, 2),
        (Key::X, -2, 3),
        (Key::Y, 2, -3),
    ] {
        let mut tab = page()?;
        let d = tab.draft.as_mut().unwrap();
        let l = &mut tab.lease;
        let mut p = start(&lib, d.current());
        p.transform(key);
        let point = Point::new(4_000_000, 3_000_000);
        let end = Point::new(point.x + x * 100_000, point.y + y * 100_000);
        let mut state = d.current().clone();
        state.schematic.wires.push(Wire {
            width_um: None,
            color: None,
            id: Id::new_v4(),
            sheet_id: p.sheet,
            vertices: vec![end, Point::new(end.x + 500_000, end.y)],
        });
        d.commit(state, l)?;
        assert!(d.current().schematic.components.is_empty());
        assert_eq!(
            symbol_world(
                point,
                p.current().symbol.pins[0].position,
                (p.rotation, p.mirrored)
            ),
            end
        );
        p.designator = "Q1".into();
        p.value = "edited".into();
        p.place(d, l, point)?;
        let c = &d.current().schematic.components[0];
        assert_eq!(pin_position(c, p.current().symbol.pins[0].position), end);
        assert!(
            compile(d.current())
                .iter()
                .any(|n| n.wired && n.pins.iter().any(|pin| pin.position == end))
        );
        assert_eq!(p.designator, "Q2");
        assert_eq!(p.value, "edited");
        p.designator = "q1".into();
        assert!(p.place(d, l, Point::default()).is_err());
        p.designator = "Q2".into();
        p.place(d, l, Point::default())?;
        assert_eq!(d.current().symbols.symbols.len(), 1);
        d.travel(false, l)?;
        assert_eq!(d.current().symbols.symbols.len(), 1);
    }
    Ok(())
}
#[test]
fn two_unnamed_documents_are_independent() -> Result<()> {
    let mut files = Files::default();
    files.tabs.push(files.new_sheet()?);
    files.tabs.push(files.new_sheet()?);
    assert_ne!(files.tabs[0].lease.path, files.tabs[1].lease.path);
    let mut nav = Navigation::default();
    let a = files.tabs[0].key;
    let b = files.tabs[1].key;
    files.select(&mut nav, a);
    files.select(&mut nav, b);
    let p = start(&gates(), files.active_draft().unwrap().current());
    let (key, mut p) = files.prepare(&nav, p)?;
    assert_eq!(key, b);
    let tab = &mut files.tabs[1];
    p.place(
        tab.draft.as_mut().unwrap(),
        &mut tab.lease,
        Point::default(),
    )?;
    assert!(
        files.tabs[0]
            .draft
            .as_ref()
            .unwrap()
            .current()
            .schematic
            .components
            .is_empty()
    );
    Ok(())
}

#[test]
fn wire_after_offline_reopen_preserves_optional_context() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("wire.edasch");
    let copy = dir.path().join("second.edasch");
    let mut s = eda_engine::fixture::empty_project("").schematic;
    let id = Id::new_v4();
    s.wires.push(Wire {
        width_um: None,
        id,
        sheet_id: s.sheets[0].id,
        color: None,
        vertices: vec![
            Point::new(1_000_000, 1_000_000),
            Point::new(2_000_000, 1_000_000),
            Point::new(2_000_000, 3_000_000),
            Point::new(3_000_000, 3_000_000),
        ],
    });
    let mut doc = codec::encode_schematic(&s)?;
    doc.extra_streams.insert("Unrelated".into(), vec![5, 6, 7]);
    let opaque = cfb::Record {
        id: Id::new_v4(),
        tag: 12345,
        required: false,
        fields: vec![],
    };
    doc.streams.get_mut("Main").unwrap().push(opaque.clone());
    cfb::write(&path, &doc)?;
    let mut tab = Snapshot::read(&path)?;
    let d = tab.draft.as_mut().unwrap();
    let mut p = start(&gates(), d.current());
    p.place(d, &mut tab.lease, Point::new(25_000_000, 25_000_000))?;
    d.publish(&mut tab.lease, None, false)?;
    drop(tab);
    let original = cfb::read(&path)?;
    let mut tab = Snapshot::read(&path)?;
    let d = tab.draft.as_mut().unwrap();
    let mut state = d.current().clone();
    eda_engine::commands::move_schematic_wire_segment(
        &mut state,
        id,
        1,
        Point::new(2_500_000, 2_000_000),
    )?;
    d.commit(state, &mut tab.lease)?;
    d.travel(false, &mut tab.lease)?;
    d.travel(true, &mut tab.lease)?;
    let d = tab.draft.as_mut().unwrap();
    d.publish(&mut tab.lease, Some(&copy), true)?;
    assert!(d.dirty());
    let actual = cfb::read(&copy)?;
    assert_eq!(actual.extra_streams, original.extra_streams);
    assert!(actual.streams["Main"].contains(&opaque));
    assert_eq!(
        codec::decode_schematic(&actual)?.wires[0].vertices[1].x,
        2_500_000
    );
    assert_eq!(cfb::read(&path)?, original);
    Ok(())
}

#[test]
fn hidden_no_connect_rejects_named_net_before_placement_and_on_reopen() -> Result<()> {
    let mut lib = gates();
    lib.symbols.truncate(1);
    let s = &mut lib.symbols[0];
    s.unit = None;
    let id = s.id;
    let pin = &mut s.pins[0];
    pin.hidden = true;
    pin.electrical_type = eda_model::ElectricalType::NoConnect;
    pin.hidden_net = Some("VCC".into());
    assert!(Placement::begin(&lib, id, "Pins.edaschlib", Source::Test).is_err());
    lib.symbols[0].pins[0].hidden_net = None;
    let mut tab = page()?;
    let d = tab.draft.as_mut().unwrap();
    let mut p = start(&lib, d.current());
    p.place(d, &mut tab.lease, Point::default())?;
    let mut base = eda_engine::fixture::project_only("");
    base.schematic = d.current().schematic.clone();
    let mut doc = codec::encode_schematic(&base.schematic)?;
    d.embed(&mut doc)?;
    assert!(decode(&base, &doc).is_ok());
    let mut invalid = d.sources[&id].clone();
    invalid.symbol.pins[0].hidden_net = Some("VCC".into());
    let json = serde_json::to_vec(&(base.schematic.id, [invalid]))?;
    let bytes = doc.extra_streams.get_mut(STREAM).unwrap();
    bytes.truncate(5);
    bytes.extend(Sha256::digest(&json));
    bytes.extend(json);
    assert!(decode(&base, &doc).is_err());
    Ok(())
}

#[test]
fn import_wizard_from_free_sheet_preserves_unsaved_placement() -> Result<()> {
    let mut files = Files::default();
    let mut nav = Navigation::default();
    let mut tab = page()?;
    let id = tab.key;
    let d = tab.draft.as_mut().unwrap();
    let mut placement = start(&gates(), d.current());
    placement.place(d, &mut tab.lease, Point::new(10_000_000, 10_000_000))?;
    let generation = d.generation();
    files.tabs.push(tab);
    files.select(&mut nav, id);
    let mut wizard = import_wizard::ImportWizard::default();
    let ctx = egui::Context::default();
    let mut draw = |events: Vec<egui::Event>, label: &str| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1100., 820.))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            if wizard.open {
                assert!(wizard.show(ui.ctx()).is_none());
                ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
                ui.disable();
            }
            files.standalone(
                ui,
                &mut nav,
                &Preferences::default(),
                &mut false,
                "",
                &mut wizard,
            );
        });
        output.textures_delta.clear();
        let pos = output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(text) if text.galley.text().ends_with(label) => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        });
        (pos, wizard.open)
    };
    let press = |pos: Pos2, pressed: bool| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]
    };
    for label in ["File", "Import Wizard…"] {
        draw(vec![], "");
        let pos = draw(vec![], label)
            .0
            .unwrap_or_else(|| panic!("missing {label}"));
        draw(press(pos, true), "");
        draw(press(pos, false), "");
    }
    assert!(draw(vec![], "").1);
    let key = |key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    assert!(!draw(vec![key(Key::Escape)], "").1);
    assert_eq!(files.active, Some(id));
    assert!(files.tabs[0].dirty());
    assert_eq!(
        files.tabs[0].draft.as_ref().unwrap().generation(),
        generation
    );
    Ok(())
}

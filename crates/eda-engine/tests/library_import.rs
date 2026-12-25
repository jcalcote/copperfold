use eda_engine::{
    Command, Coordinate, Engine, EngineError, eco, fixture,
    library::{LibraryEntry, LibraryPart, LibrarySource, open_source},
};
use eda_model::{Id, PadShape, Point, Unit, units::parse_length};
use std::{
    fs,
    path::{Path, PathBuf},
};

const TRANSISTOR: &str = "a30db46d-fbc1-410c-950a-d1354cef9aa1";
fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/libraries/LibrePCB_Base.lplib")
}
fn import(part: &LibraryPart) -> Command {
    Command::ImportLibraryPart {
        part: Box::new(part.clone()),
    }
}
fn mm(text: &str) -> i64 {
    parse_length(text, Unit::Millimeter).unwrap()
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("eda2-library-{}", Id::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &dest)
        } else {
            fs::copy(e.path(), dest).unwrap();
        }
    }
}

#[test]
fn real_device_survives_offline_placement_eco_and_reopen() {
    let temp = Temp::new();
    let folder = temp.0.join("source");
    copy_tree(&fixture_path(), &folder);
    let source = open_source("librepcb", folder.to_str().unwrap()).unwrap();
    let entries = source.search("bc817").unwrap();
    assert_eq!(entries.len(), 1);
    let part = source.resolve(&entries[0].key).unwrap();
    // Nexperia BC817 series Rev. 8, pinning table 3.
    for (name, number, x, y) in [
        ("B", "1", "-1.1", "0.95"),
        ("E", "2", "-1.1", "-0.95"),
        ("C", "3", "1.1", "0"),
    ] {
        assert!(
            part.symbol
                .pins
                .iter()
                .any(|p| p.name == name && p.number == number)
        );
        let pad = part
            .footprint
            .pads
            .iter()
            .find(|p| p.number == number)
            .unwrap();
        assert_eq!(
            (pad.position, pad.width, pad.height, pad.shape),
            (
                Point::new(mm(x), mm(y)),
                mm("1.3"),
                mm("0.8"),
                PadShape::RoundedRectangle
            )
        );
    }
    assert!(part.symbol.artwork.iter().any(|s| s.filled));
    let resistor = source
        .resolve(&source.search("1608").unwrap()[0].key)
        .unwrap();
    assert!(resistor.footprint.name.contains("Density Level B"));
    assert_eq!(resistor.symbol.import.as_ref().unwrap().prefix, "R");
    drop(source);
    fs::remove_dir_all(folder).unwrap();

    let mut engine = Engine::new(fixture::empty_project("Offline placement"));
    let applied = engine.execute(engine.revision(), import(&part)).unwrap();
    assert_eq!(applied.changed_document_ids.len(), 2);
    let path = temp.0.join("example.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let mut engine = Engine::new(eda_format::project_io::load_project(&path).unwrap());
    assert!(
        engine
            .execute(engine.revision(), import(&part))
            .unwrap()
            .transaction_id
            .is_none()
    );
    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: None,
                sheet_id: engine.snapshot().schematic.sheets[0].id,
                symbol_id: part.symbol.id,
                position: Coordinate {
                    x: "10".into(),
                    y: "10".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0,
                designator: "Q1".into(),
                value: "BC817".into(),
            },
        )
        .unwrap();
    let state = engine.snapshot();
    assert_eq!(
        state.schematic.components[0].footprint_id,
        Some(part.footprint.id)
    );
    assert_eq!(state.schematic.bindings.len(), 3);
    for binding in &state.schematic.bindings {
        let pin = part
            .symbol
            .pins
            .iter()
            .find(|p| p.id == binding.symbol_pin_id)
            .unwrap();
        let pad = part
            .footprint
            .pads
            .iter()
            .find(|p| p.id == binding.footprint_pad_id)
            .unwrap();
        assert_eq!(pin.number, pad.number);
    }
    let proposal = eco::propose(state, engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let state = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(state.pcb.components[0].designator, "Q1");
    assert_eq!(state.pcb.pads.len(), 3);
    assert!(state.symbols.symbols.contains(&part.symbol));
}

#[test]
fn malformed_mapping_or_unsupported_copper_never_yields_an_import() {
    let temp = Temp::new();
    let folder = temp.0.join("source");
    copy_tree(&fixture_path(), &folder);
    let source = open_source("librepcb", folder.to_str().unwrap()).unwrap();
    assert!(source.resolve("../component").is_err());
    let device = folder.join("dev").join(TRANSISTOR).join("device.lp");
    let original = fs::read_to_string(&device).unwrap();
    fs::write(
        &device,
        original.replace(
            "83170cf1-eb49-485a-b58e-17f7917d9a16",
            "7881de12-686e-49c0-be89-a40121a77f7d",
        ),
    )
    .unwrap();
    assert!(
        source
            .resolve(TRANSISTOR)
            .unwrap_err()
            .to_string()
            .contains("signal has no device pad")
    );
    fs::write(&device, original).unwrap();
    let package = folder.join("pkg/5dee62bd-8765-43c3-bd15-3cdaa2af69f7/package.lp");
    let original = fs::read_to_string(&package).unwrap();
    fs::write(
        &package,
        original.replacen("(radius 0.5)", "(radius 0.75)", 1),
    )
    .unwrap();
    assert!(
        source
            .resolve(TRANSISTOR)
            .unwrap_err()
            .to_string()
            .contains("radius")
    );
}

struct MemorySource(LibraryPart);
impl LibrarySource for MemorySource {
    fn search(&self, _: &str) -> anyhow::Result<Vec<LibraryEntry>> {
        Ok(vec![LibraryEntry {
            key: "catalog:123".into(),
            name: self.0.symbol.name.clone(),
        }])
    }
    fn resolve(&self, key: &str) -> anyhow::Result<LibraryPart> {
        anyhow::ensure!(key == "catalog:123", "unknown key");
        Ok(self.0.clone())
    }
}

#[test]
fn second_provider_uses_same_command_and_conflicts_are_atomic() {
    let mut part = open_source("librepcb", fixture_path().to_str().unwrap())
        .unwrap()
        .resolve(TRANSISTOR)
        .unwrap();
    let origin = part.symbol.import.as_mut().unwrap();
    origin.provider = "memory".into();
    origin.device_key = "catalog:123".into();
    let source: Box<dyn LibrarySource> = Box::new(MemorySource(part));
    let mut part = source.resolve(&source.search("").unwrap()[0].key).unwrap();
    let mut engine = Engine::new(fixture::empty_project("Import undo"));
    let before = engine.snapshot().clone();
    let original_revision = engine.revision();
    let tx = engine
        .execute(original_revision, import(&part))
        .unwrap()
        .transaction_id
        .unwrap();
    assert!(matches!(
        engine.execute(original_revision, import(&part)),
        Err(EngineError::StaleRevision { .. })
    ));
    let state = engine.snapshot().clone();
    part.footprint.id = Id::new_v4();
    part.symbol.import.as_mut().unwrap().footprint_id = part.footprint.id;
    assert!(matches!(
        engine.execute(engine.revision(), import(&part)),
        Err(EngineError::LibraryImport(_))
    ));
    assert_eq!(engine.snapshot(), &state);
    engine
        .execute(engine.revision(), Command::Undo { transaction_id: tx })
        .unwrap();
    assert_eq!(engine.snapshot().symbols.symbols, before.symbols.symbols);
    assert_eq!(
        engine.snapshot().footprints.footprints,
        before.footprints.footprints
    );
    assert_eq!(
        engine.snapshot().symbols.revision,
        before.symbols.revision + 2
    );
    assert_eq!(
        engine.snapshot().footprints.revision,
        before.footprints.revision + 2
    );
}

#[test]
fn dependency_collection_resolves_unique_package_and_rejects_duplicate() {
    let temp = Temp::new();
    let devices = temp.0.join("devices.lplib");
    copy_tree(&fixture_path(), &devices);
    let models = temp.0.join("models.lplib");
    fs::create_dir(&models).unwrap();
    fs::write(models.join(".librepcb-lib"), "2\n").unwrap();
    fs::rename(devices.join("pkg"), models.join("pkg")).unwrap();
    assert!(
        open_source("librepcb", devices.to_str().unwrap())
            .unwrap()
            .resolve(TRANSISTOR)
            .is_err()
    );
    let collection = open_source("librepcb", temp.0.to_str().unwrap()).unwrap();
    assert_eq!(collection.search("bc817").unwrap().len(), 1);
    assert_eq!(
        collection.resolve(TRANSISTOR).unwrap().footprint.pads.len(),
        3
    );
    copy_tree(&models.join("pkg"), &devices.join("pkg"));
    assert!(
        collection
            .resolve(TRANSISTOR)
            .unwrap_err()
            .to_string()
            .contains("ambiguous")
    );
}

#[test]
fn catalog_models_preserve_plated_drills_and_alternatives() {
    let fixtures = fixture_path();
    let source = open_source("librepcb", fixtures.parent().unwrap().to_str().unwrap()).unwrap();
    for (key, drill, alt_count) in [
        ("bc3f8aef-328a-449f-9922-5ede7afb0b65", "0.8", 3),
        ("9ac8e65e-83a7-42c7-9ebe-8017995828f3", "1.0", 0),
    ] {
        let part = source.resolve(key).unwrap();
        assert_eq!(part.alternates.len(), alt_count);
        for footprint in std::iter::once(&part.footprint).chain(&part.alternates) {
            assert_eq!(footprint.pads.len(), 2);
            assert!(
                footprint
                    .pads
                    .iter()
                    .all(|p| p.drill == mm(drill) && p.layer_mask & 3 == 3)
            );
            assert!(!footprint.legend.is_empty());
        }
        let ids = &part.symbol.import.as_ref().unwrap().alternate_footprint_ids;
        assert_eq!(
            ids,
            &part.alternates.iter().map(|f| f.id).collect::<Vec<_>>()
        );
    }
}

#[test]
fn reviewed_land_pattern_change_on_routed_catalog_board_preserves_connectivity() {
    let source = fixture_path()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("catalog_power_io/design.edaproj");
    let state = eda_format::project_io::load_project(&source).unwrap();
    let resistor = state
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    let symbol = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == resistor.symbol_id)
        .unwrap();
    let default_id = symbol.import.as_ref().unwrap().footprint_id;
    assert_ne!(resistor.footprint_id, Some(default_id));
    let edit = Command::SetComponent {
        component_id: resistor.id,
        designator: None,
        value: None,
        footprint_id: Some(Some(default_id)),
    };
    let tracks = state.pcb.tracks.clone();
    let nets = state.pcb.nets.clone();
    assert_eq!(tracks.len(), 4);
    assert_eq!(nets.len(), 4);
    assert!(nets.iter().all(|net| net.member_pad_ids.len() == 2));
    let mut engine = Engine::new(state);
    engine.execute(engine.revision(), edit).unwrap();
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    assert_eq!(proposal.rows.len(), 1);
    assert!(
        matches!(&proposal.rows[0].operation, eco::EcoOperation::UpdateFootprint {affected_pad_ids, affected_route_ids,..} if affected_pad_ids.len()==2 && affected_route_ids.is_empty())
    );
    let enabled_row_ids = vec![proposal.rows[0].id];
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    let temp = Temp::new();
    let path = temp.0.join("design.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let reopened = eda_format::project_io::load_project(&path).unwrap();
    assert_eq!(reopened.pcb.tracks, tracks);
    assert_eq!(reopened.pcb.nets, nets);
    assert!(eda_engine::checks::erc(&reopened).is_empty());
    assert!(eda_engine::checks::drc(&reopened).is_empty());
    assert!(eco::propose(&reopened, engine.revision()).rows.is_empty());
}

#[test]
fn offline_alternate_placement_binds_to_the_selected_model() {
    let temp = Temp::new();
    let source = open_source("librepcb", fixture_path().to_str().unwrap()).unwrap();
    let led = source
        .resolve("bc3f8aef-328a-449f-9922-5ede7afb0b65")
        .unwrap();
    let chosen = &led.alternates[0];
    let mut engine = Engine::new(fixture::empty_project("LED variants"));
    engine.execute(engine.revision(), import(&led)).unwrap();
    let path = temp.0.join("design.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let mut engine = Engine::new(eda_format::project_io::load_project(&path).unwrap());
    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                sheet_id: engine.snapshot().schematic.sheets[0].id,
                symbol_id: led.symbol.id,
                footprint_id: Some(chosen.id),
                position: Coordinate {
                    x: "3".into(),
                    y: "4".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0,
                designator: "D1".into(),
                value: "Red".into(),
            },
        )
        .unwrap();
    let sch = &engine.snapshot().schematic;
    assert_eq!(sch.components[0].footprint_id, Some(chosen.id));
    assert_eq!(sch.bindings.len(), 2);
    for binding in &sch.bindings {
        let pin = led
            .symbol
            .pins
            .iter()
            .find(|p| p.id == binding.symbol_pin_id)
            .unwrap();
        assert!(
            chosen
                .pads
                .iter()
                .any(|p| p.number == pin.number && p.id == binding.footprint_pad_id)
        );
    }
}

#[test]
fn kicad_zip_and_folder_preserve_geometry_and_project_owned_model() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &source,
    );
    let sym = source.join("CF-D2.kicad_sym");
    fs::write(
        &sym,
        fs::read_to_string(&sym).unwrap().replace(
            "(property \"MP\"",
            "(property \"Sim.Pins\" \"A=A K=K\") (property \"MP\"",
        ),
    )
    .unwrap();
    let model = "ISO-10303-21;\nEND-ISO-10303-21;";
    fs::write(source.join("CF-D2.step"), model).unwrap();
    let utf8 = b"* \xc3\xa9\r\n.model CF-D2 D(IS=1n N=1.7)";
    fs::write(source.join("CF-D2.lib"), utf8).unwrap();
    let archive = dir.path().join("renamed.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for entry in fs::read_dir(&source).unwrap() {
        let e = entry.unwrap();
        zip.start_file(
            e.file_name().to_str().unwrap(),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&fs::read(e.path()).unwrap()).unwrap();
    }
    zip.finish().unwrap();
    let reader = |path: &Path| open_source("kicad", path.to_str().unwrap()).unwrap();
    let part = reader(&archive).resolve("CF-D2").unwrap();
    assert_eq!(reader(&source).resolve("CF-D2").unwrap(), part);
    assert_eq!(
        reader(&archive).simulation_models("CF-D2").unwrap(),
        part.simulation_models()
    );
    assert_eq!(part.simulation_models()[0].definition, "CF-D2");
    assert!(part.simulation_models()[0].contents.contains('é'));
    assert_eq!(
        eda_engine::simulation::spice::original_bytes(&part.simulation_models()[0]).unwrap(),
        utf8
    );
    assert_eq!(part.simulation_models()[0].pin_hints["K"], "K");
    fs::write(source.join("CF-D2.lib"), ".include other.lib").unwrap();
    let skipped = reader(&source).resolve("CF-D2").unwrap();
    assert!(skipped.simulation_models().is_empty());
    assert!(
        skipped
            .notices
            .iter()
            .any(|s| s.contains("Simulation model skipped"))
    );
    assert_eq!(part.symbol.import.as_ref().unwrap().provider, "kicad");
    let legacy_source = open_source("snapmagic", archive.to_str().unwrap()).unwrap();
    assert_eq!(legacy_source.resolve("CF-D2").unwrap(), part);
    let cathode = part
        .footprint
        .pads
        .iter()
        .find(|p| p.number == "K")
        .unwrap();
    assert_eq!(cathode.position, Point::new(mm("2"), mm("-1")));
    assert_eq!(cathode.mask_expansion, Some(mm("0.1")));
    let fp = source.join("CF-AXIAL.kicad_mod");
    let original = fs::read_to_string(&fp).unwrap();
    fs::write(&fp, original.replace("thru_hole rect", "thru_hole custom")).unwrap();
    assert!(format!("{:#}", reader(&source).resolve("CF-D2").unwrap_err()).contains("pad K"));
    fs::write(&fp, &original).unwrap();
    fs::copy(&fp, source.join("other.kicad_mod")).unwrap();
    assert!(
        reader(&source)
            .resolve("CF-D2")
            .unwrap_err()
            .to_string()
            .contains("ambiguous")
    );
    fs::remove_file(fp).unwrap();
    fs::remove_file(source.join("other.kicad_mod")).unwrap();
    assert!(
        reader(&source)
            .resolve("CF-D2")
            .unwrap_err()
            .to_string()
            .contains("missing footprint")
    );
    fs::remove_dir_all(source).unwrap();
    fs::remove_file(archive).unwrap();
    let mut engine = Engine::new(fixture::empty_project("Package import"));
    engine.execute(engine.revision(), import(&part)).unwrap();
    assert!(
        engine
            .execute(engine.revision(), import(&part))
            .unwrap()
            .transaction_id
            .is_none()
    );
    let path = dir.path().join("part.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let state = eda_format::project_io::load_project(&path).unwrap();
    let restored = state
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == part.symbol.id)
        .unwrap();
    assert_eq!(
        restored.import.as_ref().unwrap().spice_models,
        part.simulation_models()
    );
    assert_eq!(
        restored
            .import
            .as_ref()
            .unwrap()
            .step_model
            .as_ref()
            .unwrap()
            .contents,
        model
    );
    assert!(state.footprints.footprints.contains(&part.footprint));
    let mut doc = eda_format::model_codec::encode_symbols(&state.symbols).unwrap();
    let field = doc
        .streams
        .get_mut("Symbols/Data")
        .unwrap()
        .iter_mut()
        .find(|row| row.id == part.symbol.id)
        .unwrap()
        .fields
        .iter_mut()
        .find(|field| field.id == 17)
        .unwrap();
    let mut models = part.simulation_models().to_vec();
    models[0].contents.push(' ');
    field.bytes = serde_json::to_vec(&models).unwrap();
    assert!(
        eda_format::model_codec::decode_symbols(&doc)
            .unwrap_err()
            .to_string()
            .contains("digest")
    );
}

#[test]
fn saved_snapmagic_device_can_be_reimported_by_file() {
    let path = fixture_path().with_file_name("copperfold-kicad-sample");
    let part = open_source("kicad", path.to_str().unwrap())
        .unwrap()
        .resolve("CF-D2")
        .unwrap();
    let mut legacy = part.clone();
    legacy.symbol.import.as_mut().unwrap().provider = "snapmagic".into();
    let mut engine = Engine::new(fixture::empty_project("Existing file import"));
    engine.execute(engine.revision(), import(&legacy)).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("before.edaproj");
    eda_format::project_io::save_all(&file, engine.snapshot()).unwrap();
    let mut engine = Engine::new(eda_format::project_io::load_project(&file).unwrap());
    assert!(
        engine
            .execute(engine.revision(), import(&part))
            .unwrap()
            .transaction_id
            .is_none()
    );
    assert!(engine.snapshot().symbols.symbols.contains(&legacy.symbol));

    let mut changed = part;
    changed.symbol.pins[0].name.push('X');
    assert!(engine.execute(engine.revision(), import(&changed)).is_err());
}

#[test]
fn kicad_hidden_footprint_properties_do_not_need_a_graphic_stroke() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &src,
    );
    let fp = src.join("CF-AXIAL.kicad_mod");
    let template = fs::read_to_string(&fp).unwrap();
    let fields = r#"
        (property "Generator" "example" (at 0 0) (layer F.SilkS) (hide yes))
        (embedded_fonts no)
        (duplicate_pad_numbers_are_jumpers no)
        (fp_poly (pts (xy -1 0) (xy 0 1) (xy 1 0))
            (stroke (width 0.12) (type solid)) (fill yes) (layer F.SilkS))"#;
    let resolve = |fields: &str| {
        fs::write(&fp, template.replacen("(pad", &format!("{fields} (pad"), 1)).unwrap();
        open_source("kicad", src.to_str().unwrap())
            .unwrap()
            .resolve("CF-D2")
    };
    let part = resolve(fields).unwrap();
    let mark = &part.footprint.details.top_legend[0];
    assert!(mark.filled);
    assert_eq!(mark.width, mm("0.12"));
    assert_eq!(
        mark.vertices,
        vec![
            Point::new(mm("-1"), 0),
            Point::new(0, mm("-1")),
            Point::new(mm("1"), 0)
        ]
    );
    assert_eq!(part.footprint.legend.len(), 1);
    let visible = resolve(&fields.replace("(hide yes)", "(hide no)")).unwrap();
    for (part, hidden) in [(&part, true), (&visible, false)] {
        let p = part
            .footprint
            .details
            .captions
            .iter()
            .find(|p| p.text == "example")
            .unwrap();
        let c = p.caption.as_ref().unwrap();
        assert_eq!(c.field, "Generator");
        assert_eq!(c.hidden, hidden);
        assert_eq!(p.lettering(), "example");
        assert_eq!(
            (p.height, c.advance, p.width),
            (mm("1"), mm("1"), mm("0.15"))
        );
        assert_eq!(eda_engine::legend::marks(p).is_empty(), hidden);
    }
    assert!(
        resolve(&fields.replace("(stroke (width 0.12) (type solid))", ""))
            .unwrap_err()
            .to_string()
            .contains("fp_poly width")
    );
    let disabled = &part.footprint.details;
    assert_eq!(disabled.duplicate_pad_numbers_are_jumpers, Some(false));
    let enabled = resolve(&fields.replace("jumpers no", "jumpers yes")).unwrap();
    let enabled = &enabled.footprint.details;
    assert_eq!(enabled.duplicate_pad_numbers_are_jumpers, Some(true));
    assert!(resolve(&fields.replace("jumpers no", "jumpers invalid")).is_err());
}

#[test]
fn kicad_silk_arcs_preserve_the_sweep_in_both_footprint_formats() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &src,
    );
    let fp = src.join("CF-AXIAL.kicad_mod");
    let template = fs::read_to_string(&fp).unwrap();
    let line = "(fp_line (start -1 0) (end 1 0) (layer \"F.SilkS\") (width 0.15))";
    assert!(template.contains(line));
    for (degrees, midpoint_y) in [(-180, 3), (180, 1)] {
        let arcs = [
            format!(
                "(fp_arc (start 0 2) (end -1 2) (angle {degrees}) (layer F.SilkS) (width 0.15))"
            ),
            format!(
                "(fp_arc (start -1 2) (mid 0 {midpoint_y}) (end 1 2) (stroke (width 0.15) (type solid)) (layer F.SilkS))"
            ),
        ];
        for arc in arcs {
            fs::write(&fp, template.replace(line, &arc)).unwrap();
            let part = open_source("kicad", src.to_str().unwrap())
                .unwrap()
                .resolve("CF-D2")
                .unwrap();
            let [legend] = part.footprint.legend.as_slice() else {
                panic!("expected one legend arc")
            };
            assert_eq!(legend.width, mm("0.15"));
            assert_eq!(
                legend.vertices.first(),
                Some(&Point::new(mm("-1"), mm("-2")))
            );
            assert_eq!(legend.vertices.last(), Some(&Point::new(mm("1"), mm("-2"))));
            let extremum = legend
                .vertices
                .iter()
                .max_by_key(|p| (p.y - mm("-2")).abs())
                .unwrap();
            assert!((extremum.y + mm(&midpoint_y.to_string())).abs() <= mm("0.005"));
        }
    }
}

#[test]
fn kicad_stacked_supply_connects_both_lands_and_preserves_process_windows() {
    use eda_engine::{checks, connectivity, geometry, solder_mask};
    use eda_model::schematic::{Aperture, PadProcess};
    let dir = tempfile::tempdir().unwrap();
    let sym_path = dir.path().join("test.kicad_sym");
    let fp_path = dir.path().join("test.kicad_mod");
    let symbol = r#"(kicad_symbol_lib (symbol "STACK" (pin_names (offset 0.5))
        (property "Reference" "U") (property "Footprint" "QFN")
        (symbol "STACK_1_1"
          (pin power_in line (at 2 0 180) (length 1) (name "VDD") (number "1"))
          (pin power_in line (at 2 0 180) (length 1) hide (name "VDD") (number "2"))
          (pin open_collector clock (at -2 0 0) (length 1) (name "IO") (number "3"))
          (pin passive line (at 2 0 180) (length 1) (hide yes) (name "VDD") (number "4"))
          (pin no_connect line (at 2 0 180) (length 1) (hide yes) (name "NC") (number "5")))))"#;
    let footprint = r#"(footprint "QFN" (layer F.Cu)
        (pad 1 smd roundrect (at -1 1) (size 0.8 0.4) (roundrect_rratio 0.125) (layers F.Cu F.Mask F.Paste))
        (pad 2 smd rect (at 0 0) (size 0.8 0.8) (layers F.Cu))
        (fp_poly (pts (xy -0.3 -0.2) (xy 0.3 -0.2) (xy 0.3 0.2) (xy -0.3 0.2))
            (layer F.Paste) (width 0.01))
        (pad 3 smd rect (at 1 1) (size 0.8 0.4) (layers F.Cu F.Mask))
        (pad 4 thru_hole circle (at 2 2) (size 1 1) (drill 0.4) (layers *.Cu) (remove_unused_layers no))
        (pad 4 thru_hole circle (at 3 2) (size 1 1) (drill 0.4) (layers *.Cu) (remove_unused_layers no))
        (pad 5 smd rect (at 4 2) (size 1 1) (layers F.Cu))
        (pad "" smd roundrect (at 0.5 2) (size 0.4 0.8) (roundrect_rratio 0.25) (layers F.Paste)))"#;
    fs::write(&fp_path, footprint).unwrap();
    let resolve = || {
        open_source("kicad", dir.path().to_str().unwrap())
            .unwrap()
            .resolve("STACK")
    };
    fs::write(
        &sym_path,
        symbol.replace("hide (name \"VDD\")", "hide (name \"OTHER\")"),
    )
    .unwrap();
    assert!(
        resolve()
            .unwrap_err()
            .to_string()
            .contains("visible power pin")
    );
    fs::write(&sym_path, symbol).unwrap();
    fs::write(&fp_path, footprint.replace("(xy 0.3 0.2)", "(xy 0.1 0.2)")).unwrap();
    assert!(resolve().is_err());
    fs::write(&fp_path, footprint).unwrap();
    let part = resolve().unwrap();
    assert_eq!(part.symbol.pin_name_offset, Some(mm("0.5")));
    let pads = &part.footprint.pads;
    assert_eq!(pads[0].corner_radius, Some(mm("0.05")));
    let Some(PadProcess {
        mask: Aperture::Closed,
        paste:
            Aperture::Window {
                width,
                height,
                radius,
            },
    }) = pads[1].process
    else {
        panic!("missing exposed-pad stencil")
    };
    for (value, expected) in [(width, "0.61"), (height, "0.41"), (radius, "0.005")] {
        assert!((value - mm(expected)).abs() <= 2);
    }
    let sheet = fixture::empty_project("Stacked supply");
    let sheet_id = sheet.schematic.sheets[0].id;
    let mut engine = Engine::new(sheet);
    let at = |x: &str, y: &str| Coordinate {
        x: x.into(),
        y: y.into(),
        unit: Unit::Millimeter,
    };
    engine.execute(engine.revision(), import(&part)).unwrap();
    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                sheet_id,
                symbol_id: part.symbol.id,
                position: at("0", "10"),
                rotation: 0,
                mirrored: false,
                designator: "U1".into(),
                value: "STACK".into(),
                footprint_id: None,
                cut_wire: None,
            },
        )
        .unwrap();
    let visible = part.symbol.pins.iter().find(|p| p.number == "1").unwrap();
    assert!(
        checks::erc(engine.snapshot())
            .iter()
            .any(|f| f.rule_id == "ERC_REQUIRED_PIN_UNCONNECTED"
                && f.object_ids.contains(&visible.id))
    );
    engine
        .execute(
            engine.revision(),
            Command::PlaceWire {
                sheet_id,
                vertices: vec![at("2", "10"), at("5", "10")],
            },
        )
        .unwrap();
    assert!(connectivity::schematic_junctions(engine.snapshot()).is_empty());
    engine
        .execute(
            engine.revision(),
            Command::PlaceNetLabel {
                sheet_id,
                position: at("5", "10"),
                name: "TEST_VDD".into(),
            },
        )
        .unwrap();
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    let path = dir.path().join("board.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let mut state = eda_format::project_io::load_project(&path).unwrap();
    assert!(state.footprints.footprints.contains(&part.footprint));
    assert!(state.symbols.symbols.contains(&part.symbol));
    let pad = |n: &str| state.pcb.pads.iter().find(|p| p.number == n).unwrap();
    assert!(pad("1").net_id.is_some());
    assert_eq!(pad("1").net_id, pad("2").net_id);
    assert!(pad("3").net_id.is_none());
    let stacked: Vec<_> = state.pcb.pads.iter().filter(|p| p.number == "4").collect();
    assert_eq!(stacked.len(), 2);
    assert!(stacked.iter().all(|p| p.net_id == pad("1").net_id));
    assert!(pad("5").net_id.is_none());
    assert_eq!(
        part.symbol
            .pins
            .iter()
            .find(|p| p.number == "3")
            .unwrap()
            .electrical_type,
        eda_model::ElectricalType::OpenCollector
    );
    let exposed = pad("2").id;
    state.pcb.components[0].rotation = 90.into();
    state.pcb.components[0].bottom = true;
    let lands = geometry::copper(&state);
    let mask = solder_mask::openings(&state, &lands, 2, mm("0.1"));
    assert!(mask.iter().all(|p| p.object_id != exposed));
    assert!(solder_mask::paste_openings(&state, &lands, 1, 0).is_empty());
    let paste = solder_mask::paste_openings(&state, &lands, 2, mm("0.1"));
    assert_eq!(paste.len(), 3);
    let component = &state.pcb.components[0];
    let window = paste.iter().find(|w| w.object_id == component.id).unwrap();
    let local = geometry::rotate(part.footprint.process_windows[0].position, 90, true);
    assert_eq!(
        window.shape.center(),
        Point::new(
            component.position.x + local.x,
            component.position.y + local.y
        )
    );
    assert!(
        matches!(window.shape, geometry::Shape::RoundedRect(a,b,r) if b.x-a.x == mm("0.8") as f64 && b.y-a.y == mm("0.4") as f64 && (r-mm("0.1") as f64).abs()<=1.)
    );
    assert!(lands.iter().all(|p| p.object_id != component.id));
    assert!(
        matches!(paste.iter().find(|p| p.object_id==exposed).unwrap().shape, geometry::Shape::RoundedRect(a,b,r)
        if b.x-a.x==height as f64 && b.y-a.y==width as f64 && r==radius as f64)
    );
}

#[test]
fn footprint_rules_and_process_artwork_follow_the_placed_component() {
    use eda_engine::{checks, export, geometry, solder_mask};
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &src,
    );
    let path = src.join("CF-AXIAL.kicad_mod");
    let template = fs::read_to_string(&path).unwrap();
    let fields = r#"
        (clearance 0.75)
        (pad "" np_thru_hole circle (at 3 4) (size 0.95 0.95) (drill 0.95) (layers "F&B.Cu" "*.Mask"))
        (zone (layer "F.Cu") (keepout (tracks allowed) (pads not_allowed) (vias not_allowed) (footprints allowed) (copperpour not_allowed))
           (polygon (pts (xy -10 -10) (xy 10 -10) (xy 10 10) (xy -10 10))))
        (pad "" smd custom (at 0 2) (size 0.3 0.3) (layers F.Paste)
          (options (anchor rect)) (primitives (gr_poly (pts (xy 0 -1) (xy 1 0) (xy 0 1)) (width 0) (fill yes))))
        (fp_circle (center 0 3) (end 0.3 3) (stroke (width 0.1) (type solid)) (fill yes) (layer B.SilkS))"#;
    for invalid in ["(at 3)", "(at 3 4 (bad))", "(at 3 4 0 0)"] {
        let broken = fields.replace("(at 3 4)", invalid);
        fs::write(
            &path,
            template.replacen("(pad", &format!("{broken} (pad"), 1),
        )
        .unwrap();
        assert!(
            open_source("kicad", src.to_str().unwrap())
                .unwrap()
                .resolve("CF-D2")
                .is_err()
        );
    }
    fs::write(
        &path,
        template.replacen("(pad", &format!("{fields} (pad"), 1),
    )
    .unwrap();
    let part = open_source("kicad", src.to_str().unwrap())
        .unwrap()
        .resolve("CF-D2")
        .unwrap();
    let mut engine = Engine::new(fixture::empty_project("Rule area"));
    engine.execute(engine.revision(), import(&part)).unwrap();
    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                sheet_id: engine.snapshot().schematic.sheets[0].id,
                symbol_id: part.symbol.id,
                position: Coordinate {
                    x: "0".into(),
                    y: "0".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0,
                mirrored: false,
                cut_wire: None,
                footprint_id: None,
                package_id: None,
                catalog_part: None,
                designator: "D1".into(),
                value: "D".into(),
            },
        )
        .unwrap();
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    let mut state = engine.snapshot().clone();
    let c = &mut state.pcb.components[0];
    c.position = Point::new(mm("20"), mm("20"));
    c.bottom = true;
    c.rotation = 90.into();
    let project = dir.path().join("board.edaproj");
    eda_format::project_io::save_all(&project, &state).unwrap();
    let state = eda_format::project_io::load_project(&project).unwrap();
    assert!(state.footprints.footprints.contains(&part.footprint));
    let holes = geometry::nonplated_holes(&state);
    assert_eq!(holes.len(), 1);
    assert_eq!(
        (holes[0].position, holes[0].diameter),
        (
            Point::new(mm("20") + mm("4"), mm("20") - mm("3")),
            mm("0.95")
        )
    );
    let copper = geometry::lands(&state);
    assert!(
        copper
            .iter()
            .all(|s| s.clearance == mm("0.75") && s.object_id != holes[0].id)
    );
    let areas = eda_engine::keepout::placed(&state);
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0].layers, 2);
    let mut repaired = state.clone();
    for f in &mut repaired.footprints.footprints {
        for keepout in &mut f.keepouts {
            for point in &mut keepout.polygon {
                point.y -= mm("14");
            }
        }
    }
    assert_eq!(eda_engine::keepout::placed(&repaired).len(), 1);
    assert!(
        !checks::drc(&repaired)
            .iter()
            .any(|f| f.rule_id == "DRC_FOOTPRINT_KEEPOUT")
    );
    assert!(
        checks::drc(&state)
            .iter()
            .any(|f| f.rule_id == "DRC_FOOTPRINT_KEEPOUT")
    );
    assert!(solder_mask::process_artwork(&state, 1, true, None).is_empty());
    assert_eq!(solder_mask::process_artwork(&state, 2, true, None).len(), 2);
    let mut state = state;
    state.output_job.gerber_layers = vec![
        "top_paste".into(),
        "bottom_paste".into(),
        "top_silkscreen".into(),
    ];
    let out = dir.path().join("cam");
    export::generate(&state, engine.revision(), &out).unwrap();
    let read = |file: &str| fs::read_to_string(out.join(file)).unwrap();
    assert!(read("nonplated.drl").contains("C0.950"));
    assert!(!read("plated.drl").contains("C0.950"));
    assert_eq!(read("bottom_paste.gbr").matches("G36*").count(), 2);
    assert!(!read("top_paste.gbr").contains("G36*"));
    assert!(read("top_silkscreen.gbr").contains("C,0.700"));
}

#[test]
fn kicad_symbol_drawing_survives_native_save_and_reopen() {
    use eda_model::schematic::TextAnchor;
    let dir = Temp::new();
    let package = dir.0.join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &package,
    );
    let file = package.join("CF-D2.kicad_sym");
    let template = fs::read_to_string(&file).unwrap();
    let artwork = r#"
        (circle (center 1 2) (radius 0.5) (stroke (width 0.15)) (fill (type none)))
        (circle (center 0 0) (radius 0.3) (stroke (width 0)) (fill (type outline)))
        (polyline (pts (xy 0 0) (xy 2 0) (xy 1 1) (xy 0 0))
            (stroke (width 0)) (fill (type outline)))
        (text "V_{Ω}A^{2} ~{EN}" (at 1 2 900) (effects (font (size 1.27 1.27) (bold yes) (italic yes)) (justify right bottom)))
        (polyline (pts (xy 0 0) (xy 3 0) (xy 3 1) (xy 1 1) (xy 1 3) (xy 0 3))
            (stroke (width 0.1)) (fill (type outline)))
        (polyline (pts (xy 0 4) (xy 0 0) (xy 1 1) (xy 0 2))
            (stroke (width 0.1)) (fill (type outline)))
    "#;
    let resolve = |drawing: &str| {
        fs::write(
            &file,
            template.replacen("(rectangle", &format!("{drawing} (rectangle"), 1),
        )
        .unwrap();
        open_source("kicad", package.to_str().unwrap())
            .unwrap()
            .resolve("CF-D2")
    };
    let part = resolve(artwork).unwrap();
    let circle = &part.symbol.artwork[0];
    assert_eq!(circle.vertices.first(), circle.vertices.last());
    assert_eq!(circle.width, mm("0.15"));
    let radius = mm("0.5");
    for (x, y) in [(radius, 0), (-radius, 0), (0, radius), (0, -radius)] {
        assert!(
            circle
                .vertices
                .contains(&Point::new(mm("1") + x, mm("-2") + y))
        );
    }
    assert!(part.symbol.artwork[1].filled && part.symbol.artwork[2].filled);
    assert_eq!(part.symbol.artwork[2].vertices.len(), 3);
    let [label] = part.symbol.annotations.as_slice() else {
        panic!("expected one label")
    };
    assert!(label.bold && label.italic && label.valid());
    assert_eq!(label.value, "VΩA2 EN");
    let formatted: Vec<_> = label
        .spans
        .iter()
        .map(|s| (&label.value[s.range.clone()], s.script, s.overbar))
        .collect();
    use eda_model::schematic::ScriptPosition::*;
    assert_eq!(
        formatted,
        [
            ("Ω", Subscript, false),
            ("2", Superscript, false),
            ("EN", Baseline, true)
        ]
    );
    let outline = &part.symbol.artwork[3].vertices;
    for vertices in [outline.clone(), outline.iter().rev().copied().collect()] {
        let triangles = eda_engine::library::concave_fill_indices(&vertices).unwrap();
        assert_eq!(triangles.len(), 12);
        for tri in triangles.as_chunks::<3>().0 {
            let center_x = tri.iter().map(|&i| vertices[i].x).sum::<i64>() / 3;
            let center_y = tri.iter().map(|&i| vertices[i].y).sum::<i64>() / 3;
            assert!(
                center_x <= mm("1") || center_y >= -mm("1"),
                "triangle crossed the notch"
            );
        }
    }
    assert!(!part.symbol.artwork[4].filled);
    assert_eq!(part.symbol.artwork[4].vertices.len(), 6);
    assert!(part.symbol.artwork[5].filled);
    assert_eq!(part.symbol.artwork[5].vertices.len(), 3);
    assert!(!part.symbol.artwork[6].filled);
    assert_eq!(part.symbol.artwork[6].vertices.len(), 4);
    assert_eq!(label.rotation, 270);
    assert_eq!(label.position, Point::new(mm("1"), mm("-2")));
    assert_eq!(
        (label.horizontal, label.vertical),
        (TextAnchor::End, TextAnchor::End)
    );
    let mut engine = Engine::new(fixture::empty_project("Drawing"));
    engine.execute(engine.revision(), import(&part)).unwrap();
    let path = dir.0.join("drawing.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    assert!(
        eda_format::project_io::load_project(&path)
            .unwrap()
            .symbols
            .symbols
            .contains(&part.symbol)
    );
    assert!(resolve(&artwork.replace("(radius 0.5)", "(radius 0)")).is_err());
    let crossed =
        resolve(&artwork.replace("(xy 2 0) (xy 1 1)", "(xy 2 2) (xy 0 2) (xy 2 0)")).unwrap();
    assert!(
        crossed.symbol.artwork[2..4]
            .iter()
            .all(|g| g.filled && g.width == 0 && g.vertices.len() == 3)
    );
    assert!(resolve(&artwork.replace("~{EN}", "~{EN")).is_err());
}

#[test]
fn nor_symbol_preserves_curved_body_inversion_and_hotspot() {
    let dir = fixture_path().with_file_name("kicad-74lvc1g02");
    let part = open_source("kicad", dir.to_str().unwrap())
        .unwrap()
        .resolve("74LVC1G02")
        .unwrap();
    let output = part.symbol.pins.iter().find(|p| p.number == "4").unwrap();
    assert_eq!(output.position, Point::new(mm("12.7"), 0));
    let bubble = output.inversion.as_ref().unwrap();
    let shoulder = mm("5.08");
    assert_eq!(bubble.center, Point::new(shoulder + bubble.radius, 0));
    assert_eq!(
        part.symbol
            .pins
            .iter()
            .filter(|p| p.inversion.is_some())
            .count(),
        1
    );
    assert!(
        part.symbol
            .artwork
            .iter()
            .any(|g| g.vertices == [output.position, Point::new(shoulder + 2 * bubble.radius, 0)])
    );
    // The concave input edge runs through the source midpoint on the right of the chord.
    let arc = part
        .symbol
        .artwork
        .iter()
        .find(|g| {
            g.vertices.first() == Some(&Point::new(mm("-7.62"), mm("-5.08")))
                && g.vertices.len() > 2
        })
        .unwrap();
    assert_eq!(
        arc.vertices.last(),
        Some(&Point::new(mm("-7.62"), mm("5.08")))
    );
    assert!((arc.vertices.iter().map(|p| p.x).max().unwrap() - mm("-5.838")).abs() <= mm("0.005"));

    let temp = Temp::new();
    let path = temp.0.join("nor.edaproj");
    let mut engine = Engine::new(fixture::empty_project("NOR"));
    engine.execute(engine.revision(), import(&part)).unwrap();
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    assert!(
        eda_format::project_io::load_project(&path)
            .unwrap()
            .symbols
            .symbols
            .contains(&part.symbol)
    );
}

#[test]
fn inverted_clock_and_footprint_only_lands_survive_import() {
    let temp = Temp::new();
    let source = temp.0.join("pkg");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &source,
    );
    let sym = source.join("CF-D2.kicad_sym");
    let data = fs::read_to_string(&sym).unwrap().replace(
        "pin passive line (at 3 0 180)",
        "pin input inverted_clock (at 3 1.7e-15 180)",
    );
    fs::write(&sym, data).unwrap();
    let fp = source.join("CF-AXIAL.kicad_mod");
    let data = fs::read_to_string(&fp).unwrap().replace(
        "(fp_line",
        "(pad 3 smd rect (at 0 1) (size 1 1) (layers F.Cu F.Mask F.Paste))\n  (fp_line",
    );
    fs::write(&fp, data).unwrap();
    let resolve = || {
        open_source("kicad", source.to_str().unwrap())
            .unwrap()
            .resolve("CF-D2")
    };
    let part = resolve().unwrap();
    let pin = part.symbol.pins.iter().find(|p| p.number == "K").unwrap();
    assert!(pin.inversion.is_some());
    assert_eq!(pin.position.y, 0);
    assert!(
        part.symbol
            .artwork
            .iter()
            .any(|s| s.vertices.len() == 3 && s.vertices[1].x < s.vertices[0].x)
    );
    assert!(
        part.footprint
            .pads
            .iter()
            .any(|p| p.footprint_only && p.number == "3")
    );
    assert!(
        part.notices
            .iter()
            .any(|n| n.contains("pad 3 has no source symbol pin"))
    );
    let mut engine = Engine::new(fixture::empty_project("Unbound land"));
    engine.execute(engine.revision(), import(&part)).unwrap();
    let path = temp.0.join("lands.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    assert!(
        eda_format::project_io::load_project(&path)
            .unwrap()
            .footprints
            .footprints
            .contains(&part.footprint)
    );
    let broken = fs::read_to_string(&fp)
        .unwrap()
        .replace("pad \"K\"", "pad \"X\"");
    fs::write(fp, broken).unwrap();
    assert!(resolve().is_err());
}

#[test]
fn shared_switch_contacts_remain_distinct_and_follow_their_terminal_net() {
    let libraries = fixture_path();
    let source = open_source("librepcb", libraries.parent().unwrap().to_str().unwrap()).unwrap();
    let part = source
        .resolve("0a53dfa6-6acd-446a-a7e5-bddb2946cf30")
        .unwrap();
    assert_eq!(part.symbol.pins.len(), 2);
    assert_eq!(part.footprint.pads.len(), 4);
    let mut bad = part.clone();
    bad.symbol.pins[0].additional_pad_numbers.push("4".into());
    assert!(bad.validate().is_err());
    let state = fixture::empty_project("Shared switch terminals");
    let sheet_id = state.schematic.sheets[0].id;
    let mut engine = Engine::new(state);
    let at = |x: i64| Coordinate {
        x: (x + 8_000_000).to_string(),
        y: "8000000".into(),
        unit: Unit::Native,
    };
    engine.execute(engine.revision(), import(&part)).unwrap();
    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: None,
                sheet_id,
                symbol_id: part.symbol.id,
                position: at(0),
                rotation: 0,
                designator: "S1".into(),
                value: "PTS645".into(),
            },
        )
        .unwrap();
    let sch = &engine.snapshot().schematic;
    assert_eq!(sch.bindings.len(), 4);
    for (pin_name, expected) in [("1", ["1", "2"]), ("2", ["3", "4"])] {
        let pin = part
            .symbol
            .pins
            .iter()
            .find(|p| p.name == pin_name)
            .unwrap();
        assert!(pin.pad_numbers().map(String::as_str).eq(expected));
        let number_for_binding = |b: &eda_model::PinBinding| {
            part.footprint
                .pads
                .iter()
                .find(|p| p.id == b.footprint_pad_id)
                .unwrap()
                .number
                .as_str()
        };
        assert!(
            sch.bindings
                .iter()
                .filter(|b| b.symbol_pin_id == pin.id)
                .map(number_for_binding)
                .eq(expected)
        );
    }
    for (x, wire_end, name) in [
        (-2_000_000, -4_000_000, "INPUT"),
        (2_000_000, 4_000_000, "RETURN"),
    ] {
        engine
            .execute(
                engine.revision(),
                Command::PlaceWire {
                    sheet_id,
                    vertices: vec![at(x), at(wire_end)],
                },
            )
            .unwrap();
        engine
            .execute(
                engine.revision(),
                Command::PlaceNetLabel {
                    sheet_id,
                    position: at(wire_end),
                    name: name.into(),
                },
            )
            .unwrap();
    }
    let findings = eda_engine::checks::erc(engine.snapshot());
    assert_eq!(findings.len(), 2);
    assert!(
        findings.iter().all(
            |f| f.rule_id == "ERC_SINGLE_PIN_NET" && f.severity == eda_model::Severity::Warning
        )
    );
    let apply_eco = |engine: &mut Engine| {
        let proposal = eco::propose(engine.snapshot(), engine.revision());
        assert!(!proposal.rows.is_empty() && proposal.rows.iter().all(|r| r.valid));
        let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
        engine
            .execute(
                engine.revision(),
                Command::ApplyEco {
                    proposal,
                    enabled_row_ids,
                },
            )
            .unwrap();
    };
    apply_eco(&mut engine);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("switch.edaproj");
    eda_format::project_io::save_all(&path, engine.snapshot()).unwrap();
    let saved = eda_format::project_io::load_project(&path).unwrap();
    assert!(saved.symbols.symbols.contains(&part.symbol));
    assert_eq!(saved.pcb.pads, engine.snapshot().pcb.pads);
    let pad_ids: std::collections::HashSet<_> = saved.pcb.pads.iter().map(|p| p.id).collect();
    assert_eq!(pad_ids.len(), 4);
    for p in &saved.pcb.pads {
        let net = saved
            .pcb
            .nets
            .iter()
            .find(|n| Some(n.id) == p.net_id)
            .unwrap();
        assert_eq!(
            net.name,
            match p.number.as_str() {
                "1" | "2" => "INPUT",
                "3" | "4" => "RETURN",
                _ => panic!("unexpected pad"),
            }
        );
    }
    assert!(eco::propose(&saved, engine.revision()).rows.is_empty());
    let mut incomplete = saved.clone();
    incomplete.schematic.bindings.pop();
    assert!(eda_format::project_io::validate_project(&incomplete).is_err());
    let mut changed = Engine::new(saved);
    let label_id = changed
        .snapshot()
        .schematic
        .labels
        .iter()
        .find(|l| l.name == "INPUT")
        .unwrap()
        .id;
    changed
        .execute(
            changed.revision(),
            Command::SetNetLabel {
                label_id,
                name: Some("SENSE".into()),
                position: None,
            },
        )
        .unwrap();
    apply_eco(&mut changed);
    let board = &changed.snapshot().pcb;
    let sense = board.nets.iter().find(|n| n.name == "SENSE").unwrap().id;
    assert_eq!(
        board
            .pads
            .iter()
            .filter(|p| p.net_id == Some(sense))
            .count(),
        2
    );
    assert!(board.pads.iter().all(|p| pad_ids.contains(&p.id)));
}

#[test]
fn placed_custom_copper_slots_and_filled_marks_survive_native_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &src,
    );
    let polygon = "(pts (xy 0 0) (xy 1 0) (xy 1 1) (xy 0 0.5)) (width 0) (fill yes)";
    let data = format!(
        r#"(footprint "CF-AXIAL" (layer F.Cu)
        (pad "K" thru_hole oval (at 2 0 90) (size 2 1) (drill oval 1.6 0.6) (layers "*.Cu" "*.Mask"))
        (pad "A" smd custom (at -2 0 90) (size 0.3 0.3) (layers F.Cu)
            (options (anchor rect)) (primitives (gr_poly {polygon})))
        (fp_poly {polygon} (layer F.Cu))
        (fp_poly {polygon} (layer F.Mask))
        (fp_poly {polygon} (layer F.Paste))
        (fp_poly {polygon} (layer F.SilkS)))"#
    );
    let path = src.join("CF-AXIAL.kicad_mod");
    fs::write(&path, &data).unwrap();
    let part = open_source("kicad", src.to_str().unwrap())
        .unwrap()
        .resolve("CF-D2")
        .unwrap();
    let fp = &part.footprint;
    let slot = &fp.details.slots[0];
    assert_eq!((slot.width, slot.height), (mm("1.6"), mm("0.6")));
    assert_eq!(fp.pads[0].frame.rotation, 90_000_000);
    assert_eq!(slot.pad, fp.pads[0].id);
    assert_eq!(fp.details.copper[0].pad, Some(fp.pads[1].id));
    assert_eq!(
        fp.details.copper[0].outline.vertices[1],
        Point::new(mm("-2"), mm("1"))
    );
    assert_eq!(fp.details.copper[1].pad, None);
    assert_eq!(fp.details.top_legend.len(), 1);
    assert_eq!(fp.mask_artwork.len(), 1);
    assert_eq!(fp.paste_artwork.len(), 1);
    let mut engine = Engine::new(fixture::empty_project("Extended"));
    engine.execute(engine.revision(), import(&part)).unwrap();
    engine
        .execute(
            engine.revision(),
            Command::AddComponent {
                catalog_part: None,
                package_id: None,
                mirrored: false,
                cut_wire: None,
                footprint_id: Some(fp.id),
                sheet_id: engine.snapshot().schematic.sheets[0].id,
                symbol_id: part.symbol.id,
                position: Coordinate {
                    x: "10".into(),
                    y: "10".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0,
                designator: "D1".into(),
                value: "Test".into(),
            },
        )
        .unwrap();
    let proposal = eco::propose(engine.snapshot(), engine.revision());
    let enabled_row_ids = proposal.rows.iter().map(|r| r.id).collect();
    engine
        .execute(
            engine.revision(),
            Command::ApplyEco {
                proposal,
                enabled_row_ids,
            },
        )
        .unwrap();
    // ECO stages components outside the outline. Place one before checking its ink.
    engine
        .execute(
            engine.revision(),
            Command::MovePcbComponent {
                component_id: engine.snapshot().pcb.components[0].id,
                position: Coordinate {
                    x: "10".into(),
                    y: "10".into(),
                    unit: Unit::Millimeter,
                },
                rotation: 0.into(),
                bottom: false,
            },
        )
        .unwrap();
    let manifest = dir.path().join("Extended.edaproj");
    eda_format::project_io::save_all(&manifest, engine.snapshot()).unwrap();
    let saved = eda_format::project_io::load_project(&manifest).unwrap();
    assert!(saved.footprints.footprints.contains(fp));
    let out = dir.path().join("output");
    eda_engine::export::generate(&saved, engine.revision(), &out).unwrap();
    let read = |file: &str| fs::read_to_string(out.join(file)).unwrap();
    assert_eq!(read("plated.drl").matches("G85").count(), 1);
    assert_eq!(read("top_copper.gbr").matches("G36*").count(), 2);
    assert!(read("top_silkscreen.gbr").contains("G36*"));
    for invalid in [
        data.replace("1.6 0.6", "2.1 0.6"),
        data.replace("gr_poly", "gr_arc"),
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(
            open_source("kicad", src.to_str().unwrap())
                .unwrap()
                .resolve("CF-D2")
                .is_err()
        );
    }
}

#[test]
fn library_bores_follow_source_version_and_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &src,
    );
    let path = src.join("CF-AXIAL.kicad_mod");
    let template = fs::read_to_string(&path).unwrap();
    for (i, version) in ["(version 20241229)", "(version 20240108)", ""]
        .iter()
        .enumerate()
    {
        let fields = format!(
            r#"{version}(clearance 1.7)
          (pad "" np_thru_hole circle (at 4 4)(size 1 1)(drill 1)(layers "*.Cu" "*.Mask"))
          (pad "" np_thru_hole circle (at 5 5)(size 1 1)(drill 1)(layers "*.Cu" "*.Mask")(clearance 0))"#
        );
        fs::write(
            &path,
            template
                .replacen("(pad", &format!("{fields}(pad"), 1)
                .replace("(at 2 1)", "(at 2 1)(die_length 0.010)"),
        )
        .unwrap();
        let part = open_source("kicad", src.to_str().unwrap())
            .unwrap()
            .resolve("CF-D2")
            .unwrap();
        assert_eq!(
            part.notices
                .iter()
                .any(|n| n.contains("conservatively inherits")),
            i == 2
        );
        let mut engine = Engine::new(fixture::empty_project("Bores"));
        engine.execute(engine.revision(), import(&part)).unwrap();
        let folder = dir.path().join(format!("native{i}"));
        fs::create_dir(&folder).unwrap();
        let file = folder.join("package.edaproj");
        eda_format::project_io::save_all(&file, engine.snapshot()).unwrap();
        let s = eda_format::project_io::load_project(&file).unwrap();
        let fp = s
            .footprints
            .footprints
            .iter()
            .find(|f| f.id == part.footprint.id)
            .unwrap();
        assert_eq!(fp.holes[0].clearance, Some(mm("1.7")));
        assert_eq!(
            fp.holes[1].clearance,
            Some(if i == 0 { 0 } else { mm("1.7") })
        );
        assert_eq!(
            fp.pads.iter().find(|p| p.number == "K").unwrap().package_um,
            Some(10)
        );
    }
}

#[test]
fn eco_layer_spellings_are_preserved_and_validated_in_library_parts() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &src,
    );
    let fp = src.join("CF-AXIAL.kicad_mod");
    let template = fs::read_to_string(&fp).unwrap();
    let resolve = |fields: &str| {
        fs::write(&fp, template.replacen("(pad", &format!("{fields} (pad"), 1)).unwrap();
        open_source("kicad", src.to_str().unwrap())
            .unwrap()
            .resolve("CF-D2")
    };
    for layer in ["Eco1.User", "Eco2.User", "User.Eco1", "User.Eco2"] {
        let line = format!(
            "(fp_line(start 1 2)(end -3 4)(stroke(width 0.127)(type default))(layer {layer}))"
        );
        let part = resolve(&line).unwrap();
        let path = part
            .footprint
            .details
            .drawings
            .iter()
            .find(|d| d.layer == layer)
            .unwrap();
        assert_eq!(path.width, mm("0.127"));
        assert_eq!(
            path.points,
            [
                Point::new(mm("1"), mm("-2")),
                Point::new(mm("-3"), mm("-4"))
            ]
        );
        let dashed = resolve(&line.replace("default", "dash")).unwrap();
        assert!(
            dashed
                .footprint
                .details
                .drawings
                .iter()
                .any(|d| d.layer == layer && d.ink.pattern == "dash")
        );
        assert!(resolve(&line.replace("(layer", "(layer F.Paste)(layer")).is_err());
        assert!(resolve(&line.replace("0.127", "-1")).is_err());
    }
    assert!(resolve("(fp_line(start 1 2)(end 3 4)(width 0.2)(layer User.Extra))").is_ok());
}

#[test]
fn quad_nor_filled_arcs_close_through_their_centers_without_radial_strokes() {
    let dir = fixture_path().with_file_name("kicad-74hc02");
    let part = open_source("kicad", dir.to_str().unwrap())
        .unwrap()
        .resolve("74HC02")
        .unwrap();
    let artwork = &part.symbol.artwork;
    // Relative to the symbol origin in the independently exported KiCad SVG.
    for (x, y) in [("-1.2072", "-1.3511"), ("-1.1652", "1.3029")] {
        let sector = artwork
            .iter()
            .find(|g| {
                g.filled
                    && g.vertices.last().is_some_and(|p| {
                        (p.x - mm(x)).abs() < mm("0.003") && (p.y - mm(y)).abs() < mm("0.003")
                    })
            })
            .unwrap();
        assert_eq!(sector.width, 0);
        assert!(artwork.iter().any(|g| !g.filled
            && g.width > 0
            && g.vertices == sector.vertices[..sector.vertices.len() - 1]));
    }
    assert!(part.symbol.pins.iter().any(|p| p.inversion.is_some()));
}

#[test]
fn kicad_model_associations_preserve_valid_siblings_and_diagnose_invalid_selection() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("models");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &source,
    );
    let sym = source.join("CF-D2.kicad_sym");
    let template = fs::read_to_string(&sym).unwrap();
    let resolve = |props: &str| {
        fs::write(
            &sym,
            template.replace("(property \"MP\"", &format!("{props} (property \"MP\"")),
        )
        .unwrap();
        open_source("kicad", source.to_str().unwrap())
            .unwrap()
            .resolve("CF-D2")
            .unwrap()
    };
    let missing = resolve(r#"(property "Sim.Name" "missing")"#);
    assert!(missing.notices.iter().any(|n| n.contains("Missing model")));
    let text = "* Complete source\r\n.model ONE D\r\n.model TWO D(IS=1n)\r\n";
    fs::write(source.join("CF-D2.lib"), text).unwrap();
    fs::write(source.join("CF-D2.spi"), [255, 254]).unwrap();
    fs::write(source.join("CF-D2.mod"), ".model GOOD D\n.include bad.lib").unwrap();
    fs::write(source.join("CF-D2.sub"), vec![b'*'; 256 * 1024 + 1]).unwrap();
    let mixed = resolve("");
    assert_eq!(mixed.simulation_models().len(), 2);
    for issue in ["UTF-8", "line 2", "256 KiB"] {
        assert!(
            mixed.notices.iter().any(|n| n.contains(issue)),
            "{:?}",
            mixed.notices
        );
    }
    fs::create_dir(source.join("nested")).unwrap();
    fs::write(source.join("nested/CF-D2.lib"), ".model OTHER D").unwrap();
    for (file, name) in [
        ("Sim.Library", "Sim.Name"),
        ("Spice_Lib_File", "Spice_Model"),
    ] {
        let picked = resolve(&format!(
            r#"(property "{file}" "CF-D2.lib") (property "{name}" "two") (property "Sim.Pins" "K=1 A=K")"#
        ));
        let [model] = picked.simulation_models() else {
            panic!()
        };
        assert_eq!(model.contents, text);
        assert_eq!(model.definition, "TWO");
        assert_eq!(model.pin_hints["A"], "K");
        for bad in [
            "../CF-D2.lib",
            "CF-D2.spi",
            "absent.lib",
            "elsewhere/CF-D2.lib",
        ] {
            assert!(
                resolve(&format!(r#"(property "{file}" "{bad}")"#))
                    .simulation_models()
                    .is_empty()
            );
        }
    }
    for bad in ["A=A K=1", "A=A A=K", "A=Z", "A"] {
        assert!(
            resolve(&format!(
                r#"(property "Sim.Library" "CF-D2.lib") (property "Sim.Pins" "{bad}")"#
            ))
            .simulation_models()
            .is_empty()
        );
    }
}

#[test]
fn kicad_simulation_aliases_respect_lineage_and_numeric_terminal_names() {
    use eda_engine::simulation::{Part, spice};
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("pkg");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &source,
    );
    fs::write(source.join("foo.lib"), ".subckt foo A 1\nR1 A 1 1k\n.ends").unwrap();
    fs::write(source.join("bar.lib"), ".model bar D").unwrap();
    let sym = source.join("CF-D2.kicad_sym");
    let template = fs::read_to_string(&sym).unwrap();
    let resolve = |props: &str, name: &str| {
        fs::write(
            &sym,
            template.replace("(property \"MP\"", &format!("{props} (property \"MP\"")),
        )
        .unwrap();
        open_source("kicad", source.to_str().unwrap())
            .unwrap()
            .resolve(name)
            .unwrap()
    };
    for props in [
        r#"(property "Sim.Library" "foo.lib")(property "Sim.Library" "bar.lib")"#,
        r#"(property "Spice_Lib_File" "foo.lib")(property "Sim.Library" "bar.lib")"#,
        r#"(property "Sim.Library" "foo.lib")(property "Sim.Name" "foo")(property "Spice_Model" "bar")"#,
        r#"(property "Sim.Library" "foo.lib")(property "Sim.Pins" "K=1")(property "Sim.Pins" "A=1")"#,
    ] {
        let cad = resolve(props, "CF-D2");
        assert!(cad.simulation_models().is_empty(), "{props}");
        assert!(
            cad.notices.iter().any(|s| s.contains("Conflicting")),
            "{:?}",
            cad.notices
        );
    }
    fs::write(source.join("child.kicad_sym"), r#"(kicad_symbol_lib (symbol "Child" (extends "CF-D2") (property "Spice_Lib_File" "foo.lib")(property "Spice_Model" "foo")(property "Sim.Pins" "K=1")))"#).unwrap();
    let cad = resolve(
        r#"(property "Sim.Library" "bar.lib")(property "Sim.Name" "bar")(property "Sim.Pins" "A=A K=K")"#,
        "Child",
    );
    let asset = &cad.simulation_models()[0];
    let def = spice::definition(asset).unwrap();
    let mut a = spice::Assignment::suggest(
        asset.clone(),
        &Part {
            value: "x".into(),
            pins: [("A".into(), "a".into()), ("K".into(), "k".into())].into(),
        },
    )
    .unwrap();
    assert_eq!(a.pins, ["A", "K"]);
    assert!(a.mapping_warnings(&def).is_empty());
    a.pins.swap(0, 1);
    let warnings = a.mapping_warnings(&def);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].starts_with("1 maps to pin A"));
}

#[test]
fn vendor_package_requires_per_revision_confirmation() -> anyhow::Result<()> {
    use eda_engine::simulation::spice;
    use std::io::Write;
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("package");
    copy_tree(
        &fixture_path().with_file_name("copperfold-kicad-sample"),
        &source,
    );
    let sym = source.join("CF-D2.kicad_sym");
    fs::write(&sym,fs::read_to_string(&sym)?.replace("(property \"MP\"",r#"(property "Sim.Library" "vendor.lib") (property "Sim.Name" "CHILD") (property "Sim.Pins" "A=A K=K") (property "MP""#))?;
    let raw = b"* caf\xe9 \x80\r\n.model BASE D(IS=1p)\r\n.model CHILD ako:BASE D(N=2)\r\n";
    fs::write(source.join("vendor.lib"), raw)?;
    fs::write(source.join("CF-D2.lib"), ".model CHILD D(N=4)")?;
    let archive = dir.path().join("part.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive)?);
    for entry in fs::read_dir(&source)? {
        let e = entry?;
        zip.start_file(
            e.file_name().to_str().unwrap(),
            zip::write::SimpleFileOptions::default(),
        )?;
        zip.write_all(&fs::read(e.path())?)?;
    }
    zip.finish()?;
    let reader = |path: &Path| open_source("kicad", path.to_str().unwrap());
    for file in [&archive, &source] {
        let mut review = spice::SourceReview::default();
        let skipped = reader(file)?.resolve_with_review("CF-D2", &mut review)?;
        assert!(skipped.simulation_models().is_empty());
        assert!(skipped.notices.iter().any(|n| n.contains("Windows-1252")));
        assert!(review.pending.as_ref().unwrap().contents.contains("café €"));
        review.confirm();
        let part = reader(file)?.resolve_with_review("CF-D2", &mut review)?;
        let [asset] = part.simulation_models() else {
            panic!("{:?}", part.notices)
        };
        assert_eq!(asset.definition, "CHILD");
        assert_eq!(asset.pin_hints["K"], "K");
        assert_eq!(spice::original_bytes(asset)?, raw);
        let mut engine = Engine::new(fixture::empty_project("Vendor import"));
        engine.execute(engine.revision(), import(&part))?;
        let doc = eda_format::model_codec::encode_symbols(&engine.snapshot().symbols)?;
        let restored = eda_format::model_codec::decode_symbols(&doc)?;
        let embedded = &restored
            .symbols
            .iter()
            .find(|s| s.id == part.symbol.id)
            .unwrap()
            .import
            .as_ref()
            .unwrap()
            .spice_models;
        assert_eq!(embedded, part.simulation_models());
        if file == &source {
            fs::write(source.join("vendor.lib"), "* é\n.model CHILD D")?;
            assert!(
                reader(file)?
                    .resolve_with_review("CF-D2", &mut review)?
                    .simulation_models()
                    .is_empty()
            );
            let utf8 = reader(file)?.resolve("CF-D2")?;
            assert_eq!(
                spice::original_bytes(&utf8.simulation_models()[0])?,
                "* é\n.model CHILD D".as_bytes()
            );
        }
    }
    Ok(())
}

//! Reproducible mode, pen and contact controls using project-owned drawings.
use eda_engine::{
    Command, Engine, assembly, checks, connectivity, eco,
    kicad_project::{convert_project, convert_schematic, convert_selection},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Point, ProjectState};
use std::{fs, path::Path};

const DUAL: &str = include_str!("../../../fixtures/kicad_rules/Channel.kicad_sch");
const EXTRA: &str = r#"(body_styles "IEC" "US")
    (symbol "CF-D2_0_0"
        (text "private" (at 0 4 0)(effects(font(size 1 1))))
        (text private "private" (at 0 -4 0)(effects(font(size 1 1))))
        (rectangle private (start -9 -9)(end 9 9)(stroke(width 0.25))(fill(type none))))
    (symbol "CF-D2_1_2"
        (rectangle(start -1 -2)(end 1 2)(stroke(width 0.15))(fill(type none)))
        (pin passive line(at 4 0 180)(length 3)(name "Cathode")(number "K"))
        (pin passive line(at -3 0 0)(length 2)(name "Anode")(number "A")))"#;

fn source() -> String {
    DUAL.replace(
        "(symbol \"CF-D2_1_1\"",
        &format!("{EXTRA} (symbol \"CF-D2_1_1\""),
    )
}
fn project(dir: &Path, body: &str) {
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for ext in ["pro", "sch", "pcb", "dru"] {
        let name = format!("Dual.kicad_{ext}");
        fs::copy(input.join(&name), dir.join(name)).unwrap();
    }
    fs::write(dir.join("Channel.kicad_sch"), body).unwrap();
}
fn mode(id: Id, style: u16) -> Command {
    Command::SetGraphicalMode {
        component_ids: vec![id],
        style,
    }
}
type Group = (Vec<String>, Vec<(Id, String)>);
fn nets(s: &ProjectState) -> Vec<Group> {
    let mut groups: Vec<_> = connectivity::compile(s)
        .into_iter()
        .map(|n| {
            let mut members: Vec<_> = n
                .pins
                .into_iter()
                .map(|p| (p.component_id, p.number))
                .collect();
            members.sort();
            (n.names, members)
        })
        .collect();
    groups.sort();
    groups
}

fn check_visibility(s: &eda_model::Symbol) {
    assert_eq!(eda_engine::library::datasheets::placement_value(s), "LED");
    assert_eq!(s.display.private_artwork.len(), 1);
    assert_eq!(s.annotations.len(), 1);
    assert_eq!(s.annotations[0].value, "private");
    assert_eq!(
        s.annotations[0].position.y,
        -eda_engine::library::authoring::mm(4.)
    );
    assert_eq!(s.display.private_text.len(), 1);
    assert_eq!(s.display.private_text[0].value, "private");
    assert_eq!(
        s.display.private_text[0].position.y,
        eda_engine::library::authoring::mm(4.)
    );
    assert!(s.display.private_source.is_empty());
}

#[test]
fn repeated_pair_keeps_physical_bindings_labels_and_default() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    project(dir.path(), &source());
    let path = dir.path().join("Dual.kicad_pro");
    let (s, _) = convert_project(&path)?;
    let c = &s.schematic.components[0];
    let id = c.id;
    let root = c.symbol_id;
    let alt = s
        .symbols
        .symbols
        .iter()
        .find(|x| x.unit.is_some_and(|u| u.family == root && u.style == 2))
        .unwrap();
    assert_eq!(alt.mode_label(), "US");
    check_visibility(alt);
    let alt_id = alt.id;
    let binding_ids = s
        .schematic
        .bindings
        .iter()
        .map(|b| (b.id, b.footprint_pad_id))
        .collect::<Vec<_>>();
    let labels = s.schematic.labels.clone();
    let expected = nets(&s);
    let findings = checks::erc(&s).len();
    let count = assembly::placements(&s).len();
    let mut e = Engine::new(s);
    e.execute(
        e.revision(),
        Command::SetPlacementMode { symbol_id: alt_id },
    )?;
    assert_eq!(e.snapshot().schematic.components[0].symbol_id, root);
    let old = e.revision();
    e.execute(old, mode(id, 2))?;
    assert!(e.execute(old, mode(id, 1)).is_err());
    let tx = e.undo_tip().unwrap();
    assert_ne!(labels, e.snapshot().schematic.labels);
    assert_eq!(nets(e.snapshot()), expected);
    assert_eq!(checks::erc(e.snapshot()).len(), findings);
    assert_eq!(assembly::placements(e.snapshot()).len(), count);
    assert_eq!(
        e.snapshot()
            .schematic
            .bindings
            .iter()
            .map(|b| (b.id, b.footprint_pad_id))
            .collect::<Vec<_>>(),
        binding_ids
    );
    e.execute(e.revision(), Command::Undo { transaction_id: tx })?;
    assert_eq!(labels, e.snapshot().schematic.labels);
    e.execute(e.revision(), Command::Redo { transaction_id: tx })?;
    let native = tempfile::tempdir()?;
    let file = native.path().join("Native.edaproj");
    save_all(&file, e.snapshot())?;
    drop(dir);
    let mut e = Engine::new(load_project(&file)?);
    assert_eq!(e.snapshot().schematic.components[0].symbol_id, alt_id);
    let normal = e
        .snapshot()
        .symbols
        .symbols
        .iter()
        .find(|s| s.id == root)
        .unwrap();
    assert_eq!(normal.display.placement_style, Some(2));
    check_visibility(normal);
    assert_eq!(normal.mode_label(), "Normal · IEC");
    e.execute(e.revision(), mode(id, 1))?;
    assert_eq!(nets(e.snapshot()), expected);
    assert_eq!(eco::propose(e.snapshot(), e.revision()).pending_count()?, 0);
    Ok(())
}

#[test]
fn selectors_and_unsafe_contact_changes() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Dual.kicad_sch");
    for selector in ["(convert 2)", "(body_style 2)", "(convert 2)(body_style 2)"] {
        project(
            dir.path(),
            &source()
                .replace("(unit 1)(uuid", &format!("{selector}(unit 1)(uuid"))
                .replace("53 50", "54 50"),
        );
        let (s, _) = convert_schematic(&path)?;
        let c = &s.schematic.components[0];
        assert!(
            s.symbols
                .symbols
                .iter()
                .any(|v| v.id == c.symbol_id && v.unit.unwrap().style == 2)
        );
        assert!(
            s.symbols
                .symbols
                .iter()
                .all(|v| v.display.placement_style.is_none())
        );
    }
    for selector in ["(convert 2)(body_style 1)", "(body_style 3)", "(convert 0)"] {
        project(
            dir.path(),
            &source().replace("(unit 1)(uuid", &format!("{selector}(unit 1)(uuid")),
        );
        assert!(convert_schematic(&path).is_err());
    }
    for problem in [
        source().replace("(at 4 0 180)", "(at -3 0 180)"),
        source().replace("(name \"Cathode\")(number", "(name \"Other\")(number"),
    ] {
        project(dir.path(), &problem);
        let (s, _) = convert_schematic(&path)?;
        let id = s.schematic.components[0].id;
        let original = s.schematic.clone();
        let mut e = Engine::new(s);
        assert!(e.execute(e.revision(), mode(id, 2)).is_err());
        assert_eq!(e.snapshot().schematic, original);
    }
    Ok(())
}

#[test]
fn nested_and_crossing_areas_keep_their_pen() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("nested.kicad_sym");
    for (pts, area) in [
        (
            vec![
                (0, 0),
                (4, 0),
                (4, 4),
                (0, 4),
                (0, 0),
                (1, 1),
                (3, 1),
                (3, 3),
                (1, 3),
                (1, 1),
                (0, 0),
            ],
            12.,
        ),
        (vec![(-1, -1), (1, 1), (-1, 1), (1, -1)], 2.),
        (vec![(0, 0), (2, 0), (1, 0)], 0.),
        (vec![(0, 0), (0, 0)], 0.),
        (vec![(0, 0), (1, 0), (1, 1)], 0.5),
    ] {
        let points = pts
            .iter()
            .map(|(x, y)| format!("(xy {x} {y})"))
            .collect::<String>();
        fs::write(
            &path,
            format!(
                r#"(kicad_symbol_lib(version 20250114)(symbol "Body"(property "Reference" "U")
            (symbol "Body_0_0"(polyline(pts {points})(stroke(width 0.254)(color 32 51 63 1))(fill(type outline))))
            (symbol "Body_1_0"(pin passive line(at -2 0 0)(length 1)(name "in")(number "1")))))"#
            ),
        )?;
        let (s, _) = convert_selection(None, false, std::slice::from_ref(&path))?;
        let artwork = &s
            .symbols
            .symbols
            .iter()
            .find(|s| s.name == "Body")
            .unwrap()
            .artwork;
        let pen = artwork.iter().find(|g| g.width == 100_000).unwrap();
        assert_eq!(pen.ink.line, Some([32, 51, 63]));
        let point = |&(x, y): &(i32, i32)| {
            Point::new(
                (x as f64 / 0.00000254).round() as i64,
                (-y as f64 / 0.00000254).round() as i64,
            )
        };
        assert_eq!(pen.vertices, pts.iter().map(point).collect::<Vec<_>>());
        let coverage = artwork
            .iter()
            .filter(|g| g.filled)
            .map(|g| {
                let points = &g.vertices;
                points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(a, b)| a.x * b.y - a.y * b.x)
                    .sum::<i64>()
                    .abs() as f64
                    * 0.00000254f64.powi(2)
                    * 0.5
            })
            .sum::<f64>();
        assert!((coverage - area).abs() < 0.0001, "{coverage} {area}");
    }
    Ok(())
}

#[test]
fn placed_pair_switches_without_replacing_package_or_model() -> anyhow::Result<()> {
    use eda_engine::simulation::{Binding, Model, schematic_targets};
    let dir = tempfile::tempdir()?;
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_names");
    fs::copy(
        fixtures.join("Pair.kicad_pcb"),
        dir.path().join("Pair.kicad_pcb"),
    )?;
    fs::write(
        dir.path().join("Pair.kicad_pro"),
        include_str!("../../../fixtures/kicad_rules/Dual.kicad_pro"),
    )?;
    let mut text = fs::read_to_string(fixtures.join("Pair.kicad_sch"))?;
    let start = text.find("(symbol \"R_1_1\"").unwrap();
    let end = text.find("))(symbol(lib_id").unwrap();
    let alternate = text[start..end]
        .replace("R_1_1", "R_1_2")
        .replace("0.762", "1.524");
    text.insert_str(end, &alternate);
    text = text
        .replacen("(unit 1)", "(unit 1)(body_style 2)", 1)
        .replace(
            "(global_label \"Data\"(at 48.26 50.8 0))(global_label \"DATA\"(at 78.74 50.8 0))",
            "(no_connect(at 48.26 50.8))(no_connect(at 78.74 50.8))",
        );
    fs::write(dir.path().join("Pair.kicad_sch"), text)?;
    let (s, _) = convert_project(&dir.path().join("Pair.kicad_pro"))?;
    let bs = s.schematic.bindings.clone();
    let original = s.schematic.components.clone();
    let first = original.iter().find(|c| c.designator == "R1").unwrap();
    let expected = nets(&s);
    let mut binding = Binding {
        reference: "R1".into(),
        positive: "1".into(),
        negative: "2".into(),
        model: Model::Resistor,
        instance: Default::default(),
    };
    schematic_targets(&s).1.track(&mut binding);
    assert!(binding.instance.link.is_some());
    let mut e = Engine::new(s);
    let (id, active) = (first.id, first.symbol_id);
    for style in [1, 2] {
        e.execute(e.revision(), mode(id, style))?;
        schematic_targets(e.snapshot()).1.check_link(&binding)?;
        assert_eq!(eco::propose(e.snapshot(), e.revision()).pending_count()?, 0);
        assert_eq!(expected, nets(e.snapshot()));
        assert_eq!(
            e.snapshot()
                .schematic
                .components
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .symbol_id
                == active,
            style == 2
        );
    }
    assert_eq!(bs, e.snapshot().schematic.bindings);
    assert_eq!(original, e.snapshot().schematic.components);
    e.execute(
        e.revision(),
        Command::SetGraphicalMode {
            component_ids: original.iter().map(|c| c.id).collect(),
            style: 2,
        },
    )?;
    assert!(e.snapshot().schematic.components.iter().all(|c| {
        e.snapshot()
            .symbols
            .symbols
            .iter()
            .any(|s| s.id == c.symbol_id && s.unit.unwrap().style == 2)
    }));
    let before = e.snapshot().schematic.clone();
    assert!(
        e.execute(
            e.revision(),
            Command::SetGraphicalMode {
                component_ids: vec![id, Id::new_v4()],
                style: 1
            }
        )
        .is_err()
    );
    assert_eq!(before, e.snapshot().schematic);
    Ok(())
}

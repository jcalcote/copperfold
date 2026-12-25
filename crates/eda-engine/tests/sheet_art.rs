use eda_engine::{
    Command, Engine, checks, connectivity,
    kicad_project::{Conversion, SchematicOptions, configure_schematic, convert_project},
    publishing, sheet_art,
};
use eda_format::{
    model_codec::{decode_schematic, encode_schematic},
    project_io::{load_project, save_all},
};
use eda_model::{
    Point, ProjectState,
    schematic::{DrawingKind::*, FillStyle, PenStyle, Sweep},
};
use std::{fs, path::Path};
const LAMP: &str = include_str!("../../../fixtures/kicad_rules/Channel.kicad_sch");
fn loose(art: &str, version: u32) -> anyhow::Result<(ProjectState, Conversion)> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Lamp.kicad_sch");
    let s = LAMP
        .split_once("(instances")
        .unwrap()
        .0
        .replace("20250114", &version.to_string());
    fs::write(&file, format!("{s}){art})"))?;
    convert_project(&file)
}
const CASE: &str = r#"
(rectangle(start 57 43)(end 47 35)(radius 2)(stroke(width 0.2)(type dash_dot_dot)(color 30 20 10 0.6))(fill(type outline)))
(polyline(pts(xy 20 40)(xy 24 45)(xy 24 45)(xy 30 40))(stroke(width 0)(type default))(fill(type color)(color 50 60 70 0.4)))
(circle(center 30 30)(radius 2)(stroke(width 0.2))(fill(type cross_hatch)))
(arc(start 48 57)(mid 47 63)(end 52 57)(stroke(width 0)(type dot)))
(bezier(pts(xy 61 59)(xy 65 53)(xy 69 63)(xy 72 55))(stroke(width 0.2)(type dash_dot)))
(polyline(pts(xy 75 55)(xy 78 59)(xy 80 56)(xy 75 55))(stroke(width -0.0001))(fill(type color)(color 0 0 0 0)))
"#;
#[test]
fn source_order_opacity_and_offline_reconfiguration() -> anyhow::Result<()> {
    let (state, analysis) = loose(CASE, 20211123)?;
    let original = &state.schematic.sheets[0].graphics;
    assert_eq!(
        original.iter().map(|g| g.kind).collect::<Vec<_>>(),
        [RoundRectangle, Line, Circle, Arc, Bezier, Polygon]
    );
    assert_eq!(original[0].corner_radius, Some(787402));
    assert_eq!(original[0].style.pen, PenStyle::DashDotDot);
    assert_eq!(original[0].style.fill.unwrap().color, [30, 20, 10]);
    assert_eq!(original[0].style.fill.unwrap().alpha, 153);
    assert_eq!(original[1].style.pen, PenStyle::Dash);
    assert_eq!(original[1].controls[0], original[1].controls[1]);
    assert!((original[1].width_mm() - 0.1524).abs() < 1e-9);
    assert_eq!(original[2].style.fill.unwrap().style, FillStyle::CrossHatch);
    let arc = &original[3];
    let sweep = Sweep::through(arc.start, arc.controls[0], arc.end).unwrap();
    assert!(sweep.angle < -std::f64::consts::PI);
    assert_eq!(original[4].controls.len(), 2);
    assert!(!original[5].style.border);
    assert_eq!(original[5].style.fill.unwrap().color, [0, 0, 194]);
    assert_eq!(original[5].controls.len(), 1);
    let (modern, _) = loose(CASE, 20211124)?;
    assert_eq!(
        modern.schematic.sheets[0].graphics[1].style.pen,
        PenStyle::Solid
    );
    for use_colors in [true, false, true] {
        let (s, r) = configure_schematic(
            &state,
            &analysis,
            SchematicOptions {
                use_colors,
                ..Default::default()
            },
        )?;
        assert!(
            r.schematic
                .unwrap()
                .effects
                .iter()
                .any(|l| l.contains("6 editable drawings"))
        );
        let items = &s.schematic.sheets[0].graphics;
        assert_eq!(items == original, use_colors);
        assert_eq!(items[0].style.alpha, 153);
        assert_eq!(items[1].style.fill.unwrap().alpha, 102);
        assert_eq!(
            items[2].style.fill.unwrap().color == [0, 0, 194],
            use_colors
        );
        assert!(!items[5].style.border);
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(format!("{}.cfproj", s.manifest.name));
        save_all(&path, &s)?;
        let reopened = load_project(&path)?;
        assert_eq!(&reopened.schematic.sheets[0].graphics, items);
        let pages = publishing::schematics(&reopened, &Default::default())?;
        let svg = &pages[0].svg;
        for mark in [
            "fill-rule=\"evenodd\"",
            "fill-opacity=\"0.4\"",
            "stroke-opacity=\"0.6\"",
            "stroke-dasharray=\"2.2",
        ] {
            assert!(svg.contains(mark), "{mark}");
        }
        publishing::save_pdf(&pages, &dir.path().join("sheet.pdf"))?;
    }
    Ok(())
}
#[test]
fn repeated_project_sheet_defaults_are_resolved_once() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let project = dir.path().join("Dual.kicad_pro");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules");
    for file in fs::read_dir(fixture)? {
        let f = file?;
        fs::copy(f.path(), dir.path().join(f.file_name()))?;
    }
    let mut settings: serde_json::Value = serde_json::from_slice(&fs::read(&project)?)?;
    settings["schematic"]["drawing"] = serde_json::json!({"default_line_thickness":10,"dashed_lines_dash_length_ratio":8,"dashed_lines_gap_length_ratio":2});
    fs::write(&project, serde_json::to_vec(&settings)?)?;
    fs::write(
        dir.path().join("Channel.kicad_sch"),
        format!("{}{CASE})", LAMP.trim().strip_suffix(')').unwrap()),
    )?;
    let (s, report) = convert_project(&project)?;
    assert_eq!(report.matching_groups, 1);
    let child = s
        .schematic
        .sheets
        .iter()
        .find(|p| !p.graphics.is_empty())
        .unwrap();
    assert_eq!(child.graphics.len(), 6);
    assert_eq!(child.graphics[1].width_um, 254);
    assert_eq!(child.graphics[1].style.dash, [7000, 3000]);
    Ok(())
}
#[test]
fn required_art_extension_and_atomic_locked_edits() -> anyhow::Result<()> {
    let (mut s, _) = loose(CASE, 20250114)?;
    let sheet_id = s.schematic.sheets[0].id;
    s.schematic.sheets[0].graphics[0].style.locked = true;
    let mut doc = encode_schematic(&s.schematic)?;
    assert_eq!(decode_schematic(&doc)?, s.schematic);
    let ext = doc
        .streams
        .get_mut("Main")
        .unwrap()
        .iter_mut()
        .find(|r| r.tag == 1)
        .unwrap()
        .fields
        .iter_mut()
        .find(|f| f.id == 29)
        .unwrap();
    assert!(ext.required);
    ext.required = false;
    assert!(decode_schematic(&doc).is_err());
    let mut e = Engine::new(s.clone());
    let rev = e.revision();
    let cmd = |graphics| Command::SetSheetDrawing {
        sheet_id,
        notes: vec![],
        graphics,
    };
    assert!(e.execute(rev, cmd(vec![])).is_err());
    let mut gs = s.schematic.sheets[0].graphics.clone();
    gs[0].style.locked = false;
    e.execute(rev, cmd(gs.clone()))?;
    gs[1].controls[0].x += 10000;
    assert!(e.execute(rev, cmd(gs.clone())).is_err());
    e.execute(e.revision(), cmd(gs))?;
    assert_eq!(
        connectivity::compile(e.snapshot()),
        connectivity::compile(&s)
    );
    assert_eq!(checks::erc(e.snapshot()), checks::erc(&s));
    Ok(())
}
#[test]
fn even_odd_holes_and_reversed_major_arc() {
    let p = [
        [0., 0.],
        [10., 0.],
        [10., 10.],
        [0., 10.],
        [0., 0.],
        [2., 2.],
        [8., 2.],
        [8., 8.],
        [2., 8.],
        [2., 2.],
        [0., 0.],
    ];
    let area = sheet_art::interior(&p)
        .unwrap()
        .iter()
        .map(|&[[x, y], [a, b], [c, d]]| ((a - x) * (d - y) - (b - y) * (c - x)).abs() / 2.)
        .sum::<f64>();
    assert!((area - 64.).abs() < 1e-5);
    let s = Sweep::through(Point::new(52, 57), Point::new(47, 63), Point::new(48, 57)).unwrap();
    assert!(s.angle > std::f64::consts::PI);
    assert_eq!(s.point(1.), Point::new(48, 57));
}
#[test]
fn degeneracies_preserved_malformed_drawings_identified() {
    let (s,_)=loose("(polyline(pts(xy 3 3)(xy 3 3)))(rectangle(start 2 2)(end 2 5))(circle(center 5 5)(radius 0))",20250114).unwrap();
    assert!(s.schematic.sheets[0].graphics.iter().all(|g| g.collapsed));
    let svg = &publishing::schematics(&s, &Default::default()).unwrap()[0].svg;
    assert!(
        svg.contains("r=\"0.0762\" fill=\"#0000c2\""),
        "Collapsed pen mark"
    );
    for item in [
        "polyline(pts(xy 3 3))",
        "polyline(pts(xy 2 2)(xy 3 3))(stroke(type bad))",
        "circle(center 1 2)(radius -1)",
        "arc(start 1 2)(mid 3 2)(end 5 2)",
        "rectangle(start 3 4)(end 1 2)(radius 4)",
        "bezier(pts(xy 3 3)(xy 5 3))",
        "rectangle(start 1 1)(end 3 3)(fill(type color)(color 1 2 3 9))",
    ] {
        let e = loose(&format!("({item})"), 20250114).err().unwrap();
        let why = format!("{e:#}");
        assert!(
            why.contains("Lamp.kicad_sch") && why.contains(item.split('(').next().unwrap()),
            "{why}"
        );
    }
}

#[test]
fn arc_sector_keeps_radial_edges_out_of_stroke_and_hatch_inherits_pen() -> anyhow::Result<()> {
    let (s,_)=loose("(arc(start 81 31)(mid 78 38)(end 86 31)(stroke(width 0.4)(type solid))(fill(type color)(color 255 0 0 1)))
    (rectangle(start 61 31)(end 77 44)(stroke(width 0.4)(type solid)(color 255 0 0 0.5))(fill(type hatch)(color 0 0 255 1)))",20250114)?;
    let graphics = &s.schematic.sheets[0].graphics;
    let arc = &graphics[0];
    let pen = sheet_art::path(arc).to_svg();
    let sector = sheet_art::region(arc).to_svg();
    assert!(sector.contains("L83.5") || sector.contains("L83.49"));
    assert!(sector.ends_with('Z'));
    assert!(!pen.contains('L') && !pen.contains('Z'));
    let hatch = graphics[1].style.fill.unwrap();
    assert_eq!(hatch.color, [255, 0, 0]);
    assert_eq!(hatch.alpha, 128);
    let svg = &publishing::schematics(&s, &Default::default())?[0].svg;
    assert!(svg.contains(&format!("d=\"{sector}\" fill=\"#ff0000\"")));
    assert!(svg.contains(&format!("d=\"{pen}\" fill=\"none\"")));
    assert!(svg.contains("stroke=\"#ff0000\" stroke-width=\"0.2\""));
    Ok(())
}

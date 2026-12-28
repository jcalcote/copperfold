use eda_engine::{
    Command, Engine, channels, connectivity,
    kicad_project::{Conversion, SchematicOptions, configure_schematic, convert_project},
    publishing,
    sheet_text::{
        evaluate,
        layout::{hit_cell, layout},
        variables,
    },
};
use eda_format::{
    model_codec::{decode_schematic, encode_schematic},
    project_io::{load_project, save_all},
};
use eda_model::{Point, ProjectState};
use std::{fs, path::Path};
const LAMP: &str = include_str!("../../../fixtures/kicad_rules/Channel.kicad_sch");
const TABLE: &str = r#"(table(column_count 2)(column_widths 12 8)(row_heights 6 4)(cells
(table_cell "Hi"(at 50 62 0)(size 12 6)(span 1 1))
(table_cell "${CELL(0,0)}"(at 62 62 0)(size 8 6)(span 1 1))
(table_cell "${ADDR}"(at 50 68 0)(size 12 4)(span 1 1))
(table_cell "${ROW}${COL}"(at 62 68 0)(size 8 4)(span 1 1)))
(border(external no)(header yes)(stroke(width 0.25)(type dash_dot)(color 25 40 200 1)))
(separators(rows no)(cols yes)(stroke(width 0.15))))"#;
fn import(art: &str) -> anyhow::Result<(ProjectState, Conversion)> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Lamp.kicad_sch");
    fs::write(
        &path,
        format!("{}){art})", LAMP.split_once("(instances").unwrap().0),
    )?;
    convert_project(&path)
}
#[test]
fn edit_recalculates_both_cell_forms_and_round_trips_offline() -> anyhow::Result<()> {
    let (s, _) = import(TABLE)?;
    let page = &s.schematic.sheets[0];
    let table = &page.notes[0];
    let vars = variables(page);
    assert_eq!(evaluate(table, vars).values, ["Hi", "Hi", "A1", "11"]);
    let mut notes = page.notes.clone();
    let cells = &mut notes[0]
        .sheet
        .as_mut()
        .unwrap()
        .table
        .as_mut()
        .unwrap()
        .cells;
    cells[0].text.value = "@{(1+2)*2/2}".into();
    cells[3].text.value = r#"${CELL("B0")}"#.into();
    let mut e = Engine::new(s.clone());
    let cmd = |notes| Command::SetSheetDrawing {
        sheet_id: page.id,
        notes,
        graphics: vec![],
    };
    let rev = e.revision();
    let tx = e.execute(rev, cmd(notes.clone()))?;
    assert!(e.execute(rev, cmd(page.notes.clone())).is_err());
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Lamp.cfproj");
    save_all(&path, e.snapshot())?;
    let copy = load_project(&path)?;
    assert_eq!(copy.schematic.sheets[0].notes, notes);
    assert_eq!(
        evaluate(&copy.schematic.sheets[0].notes[0], vars).values,
        ["3", "3", "A1", "3"]
    );
    let pages = publishing::schematics(&copy, &Default::default())?;
    assert!(pages[0].svg.matches(">3</text>").count() >= 3);
    assert_eq!(connectivity::compile(&s), connectivity::compile(&copy));
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tx.transaction_id.unwrap(),
        },
    )?;
    assert_eq!(
        evaluate(&e.snapshot().schematic.sheets[0].notes[0], vars).values[0],
        "Hi"
    );
    let mut doc = encode_schematic(&s.schematic)?;
    let ext = doc
        .streams
        .get_mut("Main")
        .unwrap()
        .iter_mut()
        .find(|r| r.tag == 1)
        .unwrap()
        .fields
        .iter_mut()
        .find(|f| f.id == 31)
        .unwrap();
    assert!(ext.required);
    ext.required = false;
    assert!(decode_schematic(&doc).is_err());
    Ok(())
}

#[test]
fn merged_header_and_disabled_rules_are_independent() -> anyhow::Result<()> {
    let merged = TABLE
        .replace("(size 12 6)(span 1 1)", "(size 20 6)(span 2 1)")
        .replace("(size 8 6)(span 1 1)", "(size 8 6)(span 0 0)");
    let (s, _) = import(&merged)?;
    let t = &s.schematic.sheets[0].notes[0];
    let table = t.table().unwrap();
    assert_eq!(table.owners().unwrap(), [0, 0, 2, 3]);
    assert_eq!(hit_cell(t, Point::new(6_000_000, 1_000_000)), Some(0));
    let l = layout(t, &Default::default());
    assert_eq!(l.runs.len(), 3);
    assert_eq!(l.figures.len(), 2);
    assert_eq!(l.figures[0].start.y, l.figures[1].start.y);
    assert_eq!(l.figures[0].color, [25, 40, 200]);
    for invalid in [
        merged.replace("span 0 0", "span 1 1"),
        merged.replace("span 2 1", "span 2 9000000000"),
        TABLE.replace("column_count 2", "column_count 0"),
        TABLE.replace("row_heights 6 4", "row_heights 6 -2"),
        TABLE.replace("column_widths 12 8", "column_widths 12 100000000"),
    ] {
        let error = import(&invalid).err().unwrap();
        assert!(format!("{error:#}").contains("table #1"));
    }
    Ok(())
}

#[test]
fn unsupported_and_recursive_expressions_remain_printable() -> anyhow::Result<()> {
    let (s, report) = import(
        &TABLE
            .replace("Hi", "${CELL(0,1)}")
            .replace("${ADDR}", "@{system(1)}")
            .replace("${ROW}${COL}", "${CELL(0,9)}"),
    )?;
    assert_eq!(
        report
            .notices
            .iter()
            .filter(|s| s.contains("circular reference"))
            .count(),
        2
    );
    let page = &s.schematic.sheets[0];
    let d = evaluate(&page.notes[0], variables(page));
    assert_eq!(d.warnings.len(), 4);
    assert_eq!(d.values[3], "<Unresolved: Cell J0 not found>");
    assert_eq!(d.values[1], "<Circular reference>");
    let dir = tempfile::tempdir()?;
    publishing::save_pdf(
        &publishing::schematics(&s, &Default::default())?,
        &dir.path().join("retained.pdf"),
    )?;
    Ok(())
}

#[test]
fn wrapped_and_clipped_text_keep_raw_directives_and_alpha() -> anyhow::Result<()> {
    let (s, analysis) = import(
        r#"(text_box ".tran 1u 10m\nSecond line"(exclude_from_sim yes)(at 50 35 0)(size 8 3)(margins 2 1 3 0.5)(effects(font(size 1.27 1.27)(color 10 20 30 0.5))(justify left top)))
    (text ".op"(at 35 35 90)(effects(font(face "Missing Face")(size 1 1.5)(color 5 0 0 0))))
    (text "A^{2} ~{CLK} V_{cc}"(at 70 30 0)(effects(font(size 1 1))))"#,
    )?;
    assert_eq!(
        analysis
            .notices
            .iter()
            .filter(|s| s.contains("active source simulation"))
            .count(),
        1
    );
    for use_colors in [false, true] {
        let (s, _) = configure_schematic(
            &s,
            &analysis,
            SchematicOptions {
                use_colors,
                ..Default::default()
            },
        )?;
        let page = &s.schematic.sheets[0];
        let mut t = page.notes[0].clone();
        let d = t.sheet.as_ref().unwrap();
        assert!(d.excluded_from_sim);
        assert_eq!(d.alpha, 128);
        assert_eq!(d.color, use_colors.then_some([10, 20, 30]));
        assert_eq!(page.notes[1].sheet.as_ref().unwrap().alpha, 0);
        assert!(
            layout(&page.notes[2], variables(page))
                .runs
                .iter()
                .any(|r| r.bar && r.text == "CLK")
        );
        let raw = t.value.clone();
        let rendered = |t: &eda_model::schematic::SymbolText| layout(t, variables(page)).runs;
        assert!(rendered(&t).len() > 2);
        for (wrap, clip, clipped) in [
            (true, false, true),
            (false, true, true),
            (false, false, false),
        ] {
            let f = t.sheet.as_mut().unwrap().frame.as_mut().unwrap();
            f.wrap = wrap;
            f.clip = clip;
            f.spill_vertical = false;
            f.margins = [-20000; 4];
            assert_eq!(rendered(&t)[0].clip.is_some(), clipped);
            if !wrap {
                assert_eq!(rendered(&t).len(), 2);
            }
            assert_eq!(t.value, raw);
        }
    }
    Ok(())
}

#[test]
fn compiled_views_use_their_own_variable_context() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    for file in
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"))?
    {
        let f = file?;
        fs::copy(f.path(), dir.path().join(f.file_name()))?;
    }
    let text = r#"(title_block(title "Channel"))(text "${TITLE} ${PROJECTNAME} ${SHEETNAME} ${SHEETPATH} ${#}/${##}"(at 50 40 0))"#;
    fs::write(
        dir.path().join("Channel.kicad_sch"),
        format!("{}{text})", LAMP.trim().strip_suffix(')').unwrap()),
    )?;
    let (s, _) = convert_project(&dir.path().join("Dual.kicad_pro"))?;
    let child = &s.schematic.sheets[1];
    let mut labels = vec![];
    for (id, _) in channels::views(&s.schematic, child.id) {
        let view = channels::display_channel(&s, id).unwrap();
        let page = &view.sheets[0];
        labels.push(evaluate(&page.notes[0], variables(page)).values.remove(0));
    }
    let mut print = publishing::Print {
        physical: Some(Default::default()),
        ..Default::default()
    };
    let logical = publishing::schematics(&s, &Default::default())?;
    assert_eq!(logical.len(), 2);
    let pages = publishing::schematics(&s, &print)?;
    assert_eq!(pages.len(), 3);
    let right = pages
        .iter()
        .position(|p| p.title.ends_with("\\Right"))
        .unwrap();
    assert!(pages[right].svg.contains("/Right/") && pages[right].svg.contains(">D2<"));
    assert!(pages[right].svg.contains("LOCAL_ALIAS"));
    print.physical = Some(publishing::Expansions {
        designator: false,
        labels: true,
        ..Default::default()
    });
    let changed = publishing::schematic_page(&s, &print, right)?;
    assert!(!changed.svg.contains("LOCAL_ALIAS") && changed.svg.contains(">VCC<"));
    assert!(changed.svg.contains("/Right/") && changed.svg.contains(">D1<"));
    labels.sort();
    assert_eq!(
        labels,
        [
            "Channel Dual Left /Left/ 2/3",
            "Channel Dual Right /Right/ 3/3"
        ]
    );
    Ok(())
}

#[test]
fn signed_frame_and_table_dimensions_keep_source_addressing() -> anyhow::Result<()> {
    for (angle, x, y, w, h) in [
        (90, 60, 73, 6, -12),
        (180, 48, 85, -12, -6),
        (270, 60, 97, -6, 12),
    ] {
        let art = format!(
            r#"(table(column_count 2)(column_widths 12 12)(row_heights 6)(cells
            (table_cell "First"(at 60 85 {angle})(size {w} {h})(span 1 1))
            (table_cell "${{ADDR}}"(at {x} {y} {angle})(size {w} {h})(span 1 1))))
            (text_box "Vertical"(at 50 85 90)(size 12 -19))"#
        );
        let (s, _) = import(&art)?;
        let page = &s.schematic.sheets[0];
        let f = page.notes[0].frame().unwrap();
        assert_eq!(f.turn, 360 - angle);
        assert_eq!(
            hit_cell(&page.notes[0], f.map(Point::new(7_000_000, 1000000))),
            Some(1)
        );
        let l = layout(&page.notes[0], variables(page));
        assert!(
            l.runs
                .iter()
                .any(|r| r.text == "B0" && r.angle == 360 - angle)
        );
        let frame = &page.notes[1];
        assert!((frame.position.y as f64 * 0.00000254 - 66.).abs() < 0.00001);
        assert_eq!(frame.rotation, 270);
    }
    Ok(())
}

#[test]
fn ordinary_component_opacity_is_independent_of_rgb_and_reopens() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Lamp.kicad_sch");
    let input=LAMP.split_once("(instances").unwrap().0.replace(r#"(property "Value" "LED")"#,r#"(property "Value" "LED"(at 48 45 0)(effects(font(size 1 1)(color 20 40 100 0))))"#).replace(r#"(property "Reference" "D1")"#,r#"(property "Reference" "D1"(at 48 56 0)(effects(font(size 1 1)(color 15 70 90 0.5))))"#);
    fs::write(&path, format!("{input}))"))?;
    let (s, analysis) = convert_project(&path)?;
    for use_colors in [true, false] {
        let (copy, _) = configure_schematic(
            &s,
            &analysis,
            SchematicOptions {
                use_colors,
                ..Default::default()
            },
        )?;
        let target = tempfile::tempdir()?;
        let native = target.path().join("Lamp.cfproj");
        save_all(&native, &copy)?;
        let copy = load_project(&native)?;
        let fields = &copy.schematic.components[0].part_options.fields;
        for (key, alpha) in [("Reference", 128), ("Value", 0)] {
            let f = fields.iter().find(|f| f.key == key).unwrap();
            assert_eq!(f.font.alpha, Some(alpha));
            assert_eq!(f.font.color.is_some(), use_colors);
        }
        let page = publishing::schematic_page(&copy, &Default::default(), 0)?;
        assert!(page.svg.contains(r#"<g opacity="0" transform="#));
        assert!(page.svg.contains(r#"<g opacity="0.50196"#));
    }
    Ok(())
}

#[test]
fn token_errors_keep_neighboring_values_and_literal_prefixes() -> anyhow::Result<()> {
    let text = r#"(sheet_instances(path "/"(page "37")))(text "${PROJECTNAME} ${UNRESOLVED} ${#}/${##}"(at 35 40 0))"#;
    let table = TABLE
        .replace("Hi", "@{2^3}")
        .replace("${ADDR}", "value=${CELL(0,9)}")
        .replace("${ROW}${COL}", "${CELL(0,${COL})}");
    let (s, report) = import(&format!("{text}{table}"))?;
    let page = &s.schematic.sheets[0];
    assert_eq!(
        evaluate(&page.notes[1], variables(page)).values,
        ["Lamp ${UNRESOLVED} 37/1"]
    );
    assert!(
        report
            .notices
            .iter()
            .any(|n| n.contains("unresolved variable · ${UNRESOLVED}"))
    );
    assert_eq!(
        evaluate(&page.notes[0], variables(page)).values,
        ["8", "8", "value=<Unresolved: Cell J0 not found>", "8"]
    );
    Ok(())
}

#[test]
fn child_number_uses_matching_project_and_parent_path() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    for file in
        fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"))?
    {
        let f = file?;
        fs::copy(f.path(), dir.path().join(f.file_name()))?;
    }
    let root = dir.path().join("Dual.kicad_sch");
    let mut data = fs::read_to_string(&root)?;
    let path = "/90129555-d370-4e4a-ade1-f6f82cd4287b";
    for (name, number) in [("Left", "9A"), ("Right", "7")] {
        let key = format!(r#"(property "Sheetname" "{name}")"#);
        data=data.replace(&key,&format!(r#"{key}(instances(project "Other"(path "{path}"(page "12")))(project "Dual"(path "/wrong"(page "15"))(path "{path}"(page "{number}"))))"#));
    }
    fs::write(root, data)?;
    fs::write(
        dir.path().join("Channel.kicad_sch"),
        format!(
            r#"{}(text "${{SHEETNAME}} ${{#}}/${{##}}"(at 50 40 0)))"#,
            LAMP.trim().strip_suffix(')').unwrap()
        ),
    )?;
    let (s, _) = convert_project(&dir.path().join("Dual.kicad_pro"))?;
    let mut labels = vec![];
    for (id, _) in channels::views(&s.schematic, s.schematic.sheets[1].id) {
        let view = channels::display_channel(&s, id).unwrap();
        let p = &view.sheets[0];
        labels.push(evaluate(&p.notes[0], variables(p)).values.remove(0));
    }
    labels.sort();
    assert_eq!(labels, ["Left 9A/3", "Right 7/3"]);
    Ok(())
}

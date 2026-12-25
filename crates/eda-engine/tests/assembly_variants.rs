use eda_engine::{
    Engine, EngineError,
    assembly::{self, placement_table},
    commands::Command,
    export,
    variants::VariationEdit,
};
use eda_model::{Id, ProjectState, project::AssemblyOutput};
use std::path::Path;

fn board() -> ProjectState {
    eda_format::project_io::load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap()
}
fn create(e: &mut Engine, name: &str, copy_from: Option<Id>) -> Id {
    let result = e
        .execute(
            e.revision(),
            Command::CreateVariant {
                name: name.into(),
                description: "Two versions of the same board".into(),
                copy_from,
            },
        )
        .unwrap();
    result.changed_object_ids[0]
}
fn change(e: &mut Engine, variant_id: Id, parts: &[Id], change: VariationEdit) {
    e.execute(
        e.revision(),
        Command::VaryComponents {
            variant_id,
            component_ids: parts.to_vec(),
            change,
        },
    )
    .unwrap();
}
fn part_id(s: &ProjectState, name: &str) -> Id {
    s.schematic
        .components
        .iter()
        .find(|p| p.designator == name)
        .unwrap()
        .id
}

#[test]
fn variations_are_sparse_independent_and_undoable_across_a_rename() {
    let s = board();
    let r = part_id(&s, "R1");
    let led = part_id(&s, "D2");
    let mut e = Engine::new(s.clone());
    let a = create(&mut e, "economy", None);
    change(&mut e, a, &[r, led], VariationEdit::NotFitted(true));
    change(&mut e, a, &[r], VariationEdit::Comment(Some(String::new())));
    let b = create(&mut e, "dim", Some(a));
    change(&mut e, b, &[r, led], VariationEdit::NotFitted(false));
    change(&mut e, b, &[r], VariationEdit::Comment(Some("4.7k".into())));
    assert!(!e.snapshot().manifest.variants[&b].parts.contains_key(&led));
    assert_eq!(
        e.snapshot().manifest.variants[&a].parts[&r]
            .comment
            .as_deref(),
        Some("")
    );
    e.execute(
        e.revision(),
        Command::SetOutputVariant {
            variant_id: Some(b),
        },
    )
    .unwrap();
    let edit = |n: &str| Command::EditVariant {
        variant_id: b,
        name: n.into(),
        description: "changed".into(),
    };
    let rev = e.revision();
    assert!(e.execute(rev, edit("EcOnOmY")).is_err());
    assert!(e.execute(rev, edit("[No Variations]")).is_err());
    assert!(
        e.execute(rev, Command::DeleteVariant { variant_id: b })
            .is_err()
    );
    assert!(
        e.execute(
            rev,
            Command::VaryComponents {
                variant_id: b,
                component_ids: vec![r, Id::new_v4()],
                change: VariationEdit::Reset
            }
        )
        .is_err()
    );
    assert_eq!(rev, e.revision());
    e.execute(rev, edit("dim green")).unwrap();
    assert_eq!(
        assembly::job_variant(e.snapshot()).unwrap().name,
        "dim green"
    );
    change(&mut e, b, &[r], VariationEdit::Comment(None));
    assert!(e.snapshot().manifest.variants[&b].parts.is_empty());
    let tip = e.undo_tip().unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tip,
        },
    )
    .unwrap();
    assert_eq!(
        e.snapshot().manifest.variants[&b].parts[&r]
            .comment
            .as_deref(),
        Some("4.7k")
    );
    assert_eq!(s.pcb, e.snapshot().pcb);
    assert_eq!(s.schematic, e.snapshot().schematic);
    let text = eda_format::manifest::write_project(&e.snapshot().manifest).unwrap();
    assert!(text.contains(&format!("not_fitted.{led} = 1")));
    assert_eq!(
        eda_format::manifest::parse_project(&text).unwrap(),
        e.snapshot().manifest
    );
    assert!(
        eda_format::manifest::parse_project(&text.replace(
            &format!("not_fitted.{led} = 1"),
            &format!("not_fitted.{led} = 8")
        ))
        .is_err()
    );
    let out = eda_format::manifest::write_output_job(&e.snapshot().output_job).unwrap();
    assert_eq!(
        eda_format::manifest::parse_output_job(&out).unwrap(),
        e.snapshot().output_job
    );
}

#[test]
fn fabrication_is_identical_while_variant_purchase_and_placement_files_change() {
    let s = board();
    let led = part_id(&s, "D2");
    let r = part_id(&s, "R1");
    let mut e = Engine::new(s);
    let v = create(&mut e, "Economy <test>", None);
    change(&mut e, v, &[led], VariationEdit::NotFitted(true));
    change(
        &mut e,
        v,
        &[r],
        VariationEdit::Comment(Some("4,7k & special".into())),
    );
    let mut base = e.snapshot().clone();
    for key in [
        AssemblyOutput::PickPlace,
        AssemblyOutput::BillOfMaterials,
        AssemblyOutput::VariantReport,
        AssemblyOutput::ConsolidatedBom,
        AssemblyOutput::AssemblyDrawings,
    ] {
        base.output_job.set_assembly_enabled(key, true);
    }
    let mut variant = base.clone();
    variant.output_job.variant_id = Some(v);
    let t = tempfile::tempdir().unwrap();
    let first = t.path().join("base");
    let second = t.path().join("var");
    let native = export::generate(&base, e.revision(), &first).unwrap();
    let actual = export::generate(&variant, e.revision(), &second).unwrap();
    assert_eq!(actual.assembly_variant.unwrap().id, v);
    for item in native
        .files
        .iter()
        .filter(|f| f.path.ends_with(".drl") || f.path.ends_with(".gbr"))
    {
        assert_eq!(
            std::fs::read(first.join(&item.path)).unwrap(),
            std::fs::read(second.join(&item.path)).unwrap()
        );
    }
    assert!(assembly::bom_csv(&variant).contains("\"4,7k & special\""));
    assert!(!assembly::bom_csv(&variant).contains(",D2,"));
    assert!(
        !assembly::pick_place(&variant)
            .lines()
            .any(|l| l.starts_with("D2,"))
    );
    variant
        .output_job
        .set_assembly_enabled(AssemblyOutput::BomNotFitted, true);
    assert!(
        assembly::bom_csv(&variant)
            .lines()
            .any(|l| l.contains(",D2,") && l.ends_with("Not Fitted"))
    );
    let report = std::fs::read_to_string(second.join("variant-report.html")).unwrap();
    assert!(report.contains("Economy &lt;test&gt;") && report.contains("4,7k &amp; special"));
    let before = variant.pcb.components.len();
    variant
        .pcb
        .components
        .retain(|p| p.source_component_id != r);
    assert_eq!(variant.pcb.components.len(), before - 1);
    let blocked = t.path().join("blocked");
    assert!(
        export::generate(&variant, e.revision(), &blocked)
            .unwrap_err()
            .to_string()
            .contains("R1")
    );
    assert!(!blocked.exists());
    variant.output_job.variant_id = Some(Id::new_v4());
    assert!(
        export::generate(&variant, e.revision(), &blocked)
            .unwrap_err()
            .to_string()
            .contains("missing")
    );
    assert!(!blocked.exists());
}

#[test]
fn rotated_bottom_placement_uses_outer_pad_centers_and_flips_only_ref_and_pad_y() {
    use eda_model::Point;
    let mut s = board();
    let c = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    c.position = Point::new(100000, 200000);
    c.rotation = 90.into();
    c.bottom = true;
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == c.footprint_id)
        .unwrap();
    // local pad 1 at (+2,+1) mil becomes (-1,-2) after reflection then rotation.
    fp.pads.sort_by(|a, b| a.number.cmp(&b.number));
    fp.pads[0].position = Point::new(20000, 10000);
    fp.pads[1].position = Point::new(-40000, 30000);
    for key in [
        AssemblyOutput::PlacementCenters,
        AssemblyOutput::PlacementPadOne,
        AssemblyOutput::PlacementMils,
        AssemblyOutput::FlipBottomY,
    ] {
        s.output_job.set_assembly_enabled(key, true);
    }
    let table = placement_table(&s);
    let cells = table
        .rows
        .iter()
        .find(|(_, r)| r[0] == "R1")
        .unwrap()
        .1
        .as_slice();
    assert_eq!(
        &cells[3..],
        [
            "10.000000",
            "-20.000000",
            "90",
            "Bottom",
            "8.000000",
            "21.000000",
            "9.000000",
            "-18.000000"
        ]
    );
    let bottom = eda_engine::assembly_drawing::drawing(&s, true);
    assert!(bottom.contains("R1</text>") && bottom.contains("data-pad=\"1\""));
    assert!(!eda_engine::assembly_drawing::drawing(&s, false).contains(">R1</text>"));
    s.output_job
        .set_assembly_enabled(AssemblyOutput::PlacementMils, false);
    let line = assembly::pick_place(&s);
    assert!(
        line.contains("Center X (mm)")
            && line
                .lines()
                .any(|l| l.starts_with("R1,") && l.contains("0.254000,-0.508000"))
    );
    let mut engine = Engine::new(s);
    assert!(matches!(
        engine.execute(
            engine.revision(),
            Command::SetOutputVariant {
                variant_id: Some(Id::new_v4())
            }
        ),
        Err(EngineError::UnknownId)
    ));
}

#[test]
fn a_population_stencil_suppresses_only_unfitted_smd_apertures_on_the_matching_face() {
    use eda_engine::{geometry::copper, solder_mask::variant_paste_openings};
    let mut base = board();
    let led = part_id(&base, "D2");
    let r = part_id(&base, "R1");
    base.pcb
        .components
        .iter_mut()
        .find(|p| p.source_component_id == led)
        .unwrap()
        .bottom = true;
    let mut e = Engine::new(base);
    let v = create(&mut e, "economy", None);
    change(&mut e, v, &[led, r], VariationEdit::NotFitted(true));
    let areas = |s: &ProjectState, variant| {
        let shapes = copper(s);
        [1, 2].map(|face| {
            variant_paste_openings(s, &shapes, face, 0, s.manifest.variants.get(&variant)).len()
        })
    };
    assert_eq!(areas(e.snapshot(), v), [22, 2]);
    e.execute(
        e.revision(),
        Command::SetVariantPaste {
            variant_id: v,
            enabled: true,
        },
    )
    .unwrap();
    assert_eq!(areas(e.snapshot(), v), [20, 0]);
    let copied = create(&mut e, "other", Some(v));
    assert_eq!(areas(e.snapshot(), copied), [20, 0]);
    change(&mut e, copied, &[led], VariationEdit::Reset);
    assert_eq!(areas(e.snapshot(), copied), [20, 2]);
    let text = eda_format::manifest::write_project(&e.snapshot().manifest).unwrap();
    assert_eq!(
        eda_format::manifest::parse_project(&text).unwrap(),
        e.snapshot().manifest
    );
    assert_eq!(areas(e.snapshot(), v), [20, 0]);
}

#[test]
fn an_added_bom_can_be_disconnected_and_reenabled_without_losing_its_job_entry() {
    let mut engine = Engine::new(board());
    let output = AssemblyOutput::BillOfMaterials;
    engine
        .execute(engine.revision(), Command::AddJobOutput { output })
        .unwrap();
    assert!(engine.snapshot().output_job.has_job_output(output));
    assert!(!engine.snapshot().output_job.assembly_enabled(output));
    for enabled in [true, false] {
        engine
            .execute(
                engine.revision(),
                Command::SetAssemblyOutput { output, enabled },
            )
            .unwrap();
        assert_eq!(
            engine.snapshot().output_job.assembly_enabled(output),
            enabled
        );
        assert!(engine.snapshot().output_job.has_job_output(output));
    }
}

#[test]
fn direct_text_filters_signed_units_duplicate_pin_and_no_bom() {
    use eda_model::outputs::{Generator, Report};
    let mut s = board();
    let r = s
        .pcb
        .components
        .iter_mut()
        .find(|c| c.designator == "R1")
        .unwrap();
    r.bottom = true;
    r.position.y = 200000;
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == r.footprint_id)
        .unwrap();
    for pad in &mut fp.pads {
        pad.number = "1".into()
    }
    let c = s
        .schematic
        .components
        .iter_mut()
        .find(|c| c.id == r.source_component_id)
        .unwrap();
    c.part_options.exclude_from_bom = true;
    c.value = "=SUM(1,2)".into();
    let mut settings = export::DirectReport {
        generator: Generator::PickPlace,
        report: Report {
            designators: vec!["R1".into()],
            bottom: Some(true),
            exclude_filter: true,
            show_units: true,
            space: true,
            text: true,
            ..Default::default()
        },
        flags: vec![
            AssemblyOutput::PlacementMils,
            AssemblyOutput::FlipBottomY,
            AssemblyOutput::PlacementPadOne,
        ],
        variant: None,
    };
    assert!(
        placement_table(&settings.snapshot(&s).unwrap())
            .rows
            .is_empty()
    );
    settings.report.no_bom = true;
    let direct = settings.snapshot(&s).unwrap();
    let table = placement_table(&direct);
    assert_eq!(table.rows.len(), 1);
    assert!(!table.columns.iter().any(|x| x == "Side"));
    let cell = |name: &str| &table.rows[0].1[table.columns.iter().position(|x| x == name).unwrap()];
    assert_eq!(cell("Ref Y (mil)"), "-20.000000 mil");
    assert_eq!(cell("Pad X (mil)"), "");
    assert_eq!(cell("Comment"), "'=SUM(1,2)");
    assert!(assembly::placement_text(&direct).contains("\t-20.000000 mil\t"));
    assert!(assembly::pick_place(&direct).contains("\"'=SUM(1,2)\""));
    settings.report.bottom = Some(false);
    assert!(
        placement_table(&settings.snapshot(&s).unwrap())
            .rows
            .is_empty()
    );
}

#[test]
fn placement_requires_complete_unambiguous_pad_links_after_reopen() {
    use eda_model::outputs::Generator as G;
    let s = board();
    let r = s
        .pcb
        .components
        .iter()
        .find(|p| p.designator == "R1")
        .unwrap();
    let fp = s
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == r.footprint_id)
        .unwrap();
    let pad2 = fp.pads.iter().find(|p| p.number == "2").unwrap().id;
    let direct = export::DirectReport {
        generator: G::PickPlace,
        report: Default::default(),
        flags: vec![AssemblyOutput::PlacementPadOne],
        variant: None,
    };
    let tmp = tempfile::tempdir().unwrap();
    let rev = eda_model::ProjectRevision::new_session();
    direct.generate(&s, rev, &tmp.path().join("ok")).unwrap();
    for mode in ["absent", "duplicate", "unknown"] {
        let mut malformed = s.clone();
        if mode == "absent" {
            malformed.pcb.pads.retain(|p| p.component_id != r.id)
        } else {
            for pad in malformed
                .pcb
                .pads
                .iter_mut()
                .filter(|p| p.component_id == r.id)
            {
                pad.footprint_pad_id = if mode == "duplicate" {
                    pad2
                } else {
                    Id::new_v4()
                };
            }
        }
        if mode == "duplicate" {
            let path = tmp.path().join("saved.edaproj");
            eda_format::project_io::save_all(&path, &malformed).unwrap();
            malformed = eda_format::project_io::load_project(&path).unwrap();
        }
        let preview = direct.snapshot(&malformed).unwrap();
        assert!(
            assembly::review(&preview, G::PickPlace)
                .unwrap_err()
                .contains("R1")
        );
        let output = tmp.path().join(mode);
        assert!(
            direct
                .generate(&malformed, rev, &output)
                .unwrap_err()
                .to_string()
                .contains("R1")
        );
        assert!(!output.exists());
    }
}

#[test]
fn dangling_comment_or_fit_requires_explicit_reset_before_dependent_report() {
    use eda_model::outputs::Generator as G;
    let mut e = Engine::new(board());
    let variant = create(&mut e, "economy", None);
    let source = part_id(e.snapshot(), "D2");
    change(&mut e, variant, &[source], VariationEdit::NotFitted(true));
    let mut s = e.snapshot().clone();
    s.output_job.variant_id = Some(variant);
    s.schematic.components.retain(|p| p.id != source);
    assert!(
        assembly::review(&s, G::Bom)
            .unwrap_err()
            .contains("missing source")
    );
    assert!(assembly::review(&s, G::Consolidated).is_err());
    let mut e = Engine::new(s);
    change(&mut e, variant, &[source], VariationEdit::Reset);
    assembly::review(e.snapshot(), G::Bom).unwrap();
    assembly::review(e.snapshot(), G::Consolidated).unwrap();
    assert!(assembly::review(e.snapshot(), G::PickPlace).is_err());
}

#[test]
fn consolidated_quantity_headers_remain_distinct_after_csv_protection() {
    let mut e = Engine::new(board());
    let d2 = part_id(e.snapshot(), "D2");
    for name in [
        "Comment",
        "Variant · Comment",
        "=123",
        "'=123",
        "Variant · =123",
        "Economy",
    ] {
        let id = create(&mut e, name, None);
        if matches!(name, "Comment" | "=123") {
            change(&mut e, id, &[d2], VariationEdit::NotFitted(true));
        }
    }
    let csv = eda_engine::variants::consolidated_bom(e.snapshot());
    let labels: Vec<_> = csv.lines().next().unwrap().split(',').collect();
    assert_eq!(
        labels
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        labels.len()
    );
    let row: Vec<_> = csv
        .lines()
        .find(|line| line.contains(",D2,"))
        .unwrap()
        .split(',')
        .collect();
    let cell = |label: &str| row[labels.iter().position(|v| *v == label).unwrap()];
    assert_eq!(cell("Comment"), "LED");
    for name in ["Variant · Variant · Comment", "Variant · Variant · =123"] {
        assert_eq!(cell(name), "0");
    }
    for name in ["Variant · Comment", "Variant · =123", "'=123", "Economy"] {
        assert_eq!(cell(name), "1");
    }
}

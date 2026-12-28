#[path = "support/controller.rs"]
mod controller;
#[path = "support/variant_channels.rs"]
mod fixture;
use eda_engine::{
    Command, Engine, active_bom as bom, assembly, export,
    variants::{self as v, GroupEdit as G, VariationEdit as V},
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, ProjectState,
    outputs::Generator,
    project::{AssemblyOutput, GroupSource as Source},
};

fn apply(e: &mut Engine, c: Command) -> Id {
    e.execute(e.revision(), c).unwrap().changed_object_ids[0]
}
fn create(e: &mut Engine, name: &str, copy_from: Option<Id>) -> Id {
    apply(
        e,
        Command::CreateVariant {
            name: name.into(),
            description: String::new(),
            copy_from,
        },
    )
}
fn row(s: &ProjectState, designator: &str) -> v::Row {
    v::rows(s)
        .into_iter()
        .find(|r| r.designator == designator)
        .unwrap()
}
fn edit(variant_id: Id, component_ids: Vec<Id>, change: V) -> Command {
    Command::VaryComponents {
        variant_id,
        component_ids,
        change,
    }
}
fn group_edit(edit: G) -> Command {
    Command::EditVariantGroup {
        edit: Box::new(edit),
    }
}
fn parameter(name: &str, value: Option<&str>) -> V {
    V::Parameter {
        name: name.into(),
        value: value.map(Into::into),
    }
}

#[test]
fn original_generated_identity_persistence_and_replacement() -> anyhow::Result<()> {
    let mut e = Engine::new(fixture::build());
    let d2 = row(e.snapshot(), "D2");
    let d1 = row(e.snapshot(), "D1");
    assert_eq!(d2.source_id, d1.id);
    assert_ne!(d2.id, d1.id);
    let a = create(&mut e, "A", None);
    let rev = e.revision();
    for ids in [vec![d1.id, d1.id], vec![d2.id, Id::new_v4()]] {
        assert!(e.execute(rev, edit(a, ids, V::Toggle)).is_err());
    }
    apply(&mut e, edit(a, vec![d2.source_id], V::NotFitted(true)));
    assert!(e.execute(rev, edit(a, vec![d2.id], V::Reset)).is_err());
    assert_eq!(
        e.snapshot().manifest.variants[&a]
            .parts
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [d1.id]
    );
    apply(&mut e, edit(a, vec![d1.id, d2.id], V::Toggle));
    let mut s = e.snapshot().clone();
    s.output_job.variant_id = Some(a);
    let root = &mut s.schematic.sheets[0];
    root.symbols.reverse();
    let right = root
        .symbols
        .iter_mut()
        .find(|p| Some(p.id) == d2.tab)
        .unwrap();
    right.annotations.insert(d1.id, "D99".into());
    assert_eq!(row(&s, "D99").id, d2.id);
    assert!(assembly::review(&s, Generator::Bom).is_ok());
    let right = s.schematic.sheets[0]
        .symbols
        .iter_mut()
        .find(|p| Some(p.id) == d2.tab)
        .unwrap();
    right.id = Id::new_v4();
    right.annotations.insert(d1.id, "D2".into());
    assert_ne!(row(&s, "D2").id, d2.id);
    assert!(
        assembly::review(&s, Generator::Bom)
            .unwrap_err()
            .contains("D2")
    );
    let mut e = Engine::new(s);
    apply(&mut e, edit(a, vec![d2.id], V::Reset));
    assembly::review(e.snapshot(), Generator::Bom).unwrap();
    Ok(())
}

#[test]
fn shared_edits_compose_reject_conflicts_diverge_and_reload() -> anyhow::Result<()> {
    let mut e = Engine::new(fixture::build());
    let d2 = row(e.snapshot(), "D2");
    let r2 = row(e.snapshot(), "R2");
    let right = Source::SheetSymbol(d2.tab.unwrap());
    assert_eq!(v::members(e.snapshot(), &right).len(), 2);
    assert_eq!(
        v::members(e.snapshot(), &Source::Class("Indicators".into())).len(),
        4
    );
    let group = apply(
        &mut e,
        group_edit(G::Add {
            source: Source::Document(d2.document),
            name: "Document".into(),
        }),
    );
    assert_eq!(
        e.snapshot().manifest.variant_groups[&group].members.len(),
        4
    );
    let option = apply(
        &mut e,
        group_edit(G::AddOption {
            group,
            name: "Outdoor".into(),
            copy_from: None,
        }),
    );
    let vary = |option, change| {
        group_edit(G::Vary {
            group,
            option,
            parts: vec![d2.id, r2.id],
            change,
        })
    };
    apply(&mut e, vary(option, parameter("Finish", Some(""))));
    let a = create(&mut e, "Primary", None);
    let subscribe = |variant, option| {
        group_edit(G::Subscribe {
            group,
            variant,
            option,
        })
    };
    apply(&mut e, subscribe(a, Some(option)));
    let b = create(&mut e, "Clone", Some(a));
    apply(
        &mut e,
        edit(a, vec![d2.id], V::Comment(Some("Amber".into()))),
    );
    let rev = e.revision();
    let conflict = e
        .execute(rev, vary(option, V::Comment(Some("cool".into()))))
        .unwrap_err();
    assert!(conflict.to_string().contains("D2") && conflict.to_string().contains("Comment"));
    assert!(
        e.execute(
            rev,
            group_edit(G::Remove {
                group,
                option: Some(option)
            })
        )
        .is_err()
    );
    assert!(
        e.execute(
            rev,
            group_edit(G::AddOption {
                group,
                name: "OUTDOOR".into(),
                copy_from: None
            })
        )
        .is_err()
    );
    for change in [parameter("Finish", None), V::Reset] {
        let msg = e
            .execute(rev, edit(a, vec![r2.id], change))
            .unwrap_err()
            .to_string();
        assert!(
            msg.contains("R2") && msg.contains("Document / Outdoor"),
            "{msg}"
        );
    }
    for name in ["Fitted", "(Fitted)", "(fitted)"] {
        assert!(
            e.execute(
                rev,
                group_edit(G::Rename {
                    group,
                    option: Some(option),
                    name: name.into()
                })
            )
            .is_err()
        );
    }
    let serialized = serde_json::to_string(&e.snapshot().manifest.variant_groups[&group])?;
    let duplicate = serialized.replacen(r#""Finish":"""#, r#""Finish":"one","Finish":"""#, 1);
    assert_ne!(serialized, duplicate);
    assert!(serde_json::from_str::<eda_model::project::VariantGroup>(&duplicate).is_err());
    for key in [
        "finish",
        "Pin Map",
        "Component Designator",
        "PCB Footprint",
        "Device Pin Map",
        "BOM Supplier",
        "BOM MPN",
        "Assembly Quantity",
        "Component Manufacturer Part Number",
        "MPN",
        "Supplier",
        " Designator",
        "Footprint",
        "Revision",
        "Approval",
        "Value",
        "",
    ] {
        assert!(
            e.execute(rev, edit(a, vec![r2.id], parameter(key, Some("x"))))
                .is_err()
        );
    }
    assert_eq!(e.revision(), rev);
    let coating = "A < B & C";
    apply(&mut e, vary(option, parameter("Finish", Some(coating))));
    let tip = e.undo_tip().unwrap();
    e.execute(
        e.revision(),
        Command::Undo {
            transaction_id: tip,
        },
    )?;
    for id in [a, b] {
        assert_eq!(
            e.snapshot().manifest.variants[&id].parts[&d2.id].parameters["Finish"],
            ""
        );
    }
    e.execute(
        e.revision(),
        Command::Redo {
            transaction_id: tip,
        },
    )?;
    for id in [a, b] {
        let s = e.snapshot();
        let v = &s.manifest.variants[&id];
        assert_eq!(v.parts.len(), 2);
        assert!(v::detail_report(s, Some(v)).contains("A &lt; B &amp; C"));
        let report: serde_json::Value = serde_json::from_str(&v::occurrence_report(s, Some(v)))?;
        for item in report.as_array().unwrap() {
            let key = item["designator"].as_str().unwrap();
            if key != "U1" {
                assert_eq!(
                    item["parameters"]["Finish"],
                    if key.ends_with('2') {
                        coating
                    } else {
                        "Standard"
                    }
                )
            }
        }
    }
    let copy = apply(
        &mut e,
        group_edit(G::AddOption {
            group,
            name: "Outdoor Copy".into(),
            copy_from: Some(option),
        }),
    );
    apply(&mut e, subscribe(b, Some(copy)));
    apply(&mut e, vary(copy, parameter("Finish", None)));
    apply(&mut e, vary(option, V::NotFitted(true)));
    let mut s = e.snapshot().clone();
    s.output_job.variant_id = Some(a);
    assert_eq!(assembly::placement_table(&s).rows.len(), 3);
    assert_eq!(
        assembly::bill_of_materials(&s)
            .iter()
            .map(|l| l.designators.len())
            .sum::<usize>(),
        3
    );
    assert!(s.manifest.variants[&b].parts.is_empty());
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Dual.cfproj");
    save_all(&file, &s)?;
    let reopened = load_project(&file)?;
    assert_eq!(reopened.manifest.variants, s.manifest.variants);
    assert_eq!(reopened.manifest.variant_groups, s.manifest.variant_groups);
    let mut e = Engine::new(reopened);
    let other = apply(
        &mut e,
        group_edit(G::Add {
            source: right,
            name: "Channel".into(),
        }),
    );
    let opt = apply(
        &mut e,
        group_edit(G::AddOption {
            group: other,
            name: "One".into(),
            copy_from: None,
        }),
    );
    apply(
        &mut e,
        group_edit(G::Vary {
            group: other,
            option: opt,
            parts: vec![r2.id],
            change: parameter("Finish", Some("Overlapped")),
        }),
    );
    assert!(
        e.execute(
            e.revision(),
            group_edit(G::Subscribe {
                group: other,
                variant: a,
                option: Some(opt)
            })
        )
        .is_err()
    );
    let mut s = e.snapshot().clone();
    s.schematic.sheets[0]
        .symbols
        .retain(|sym| Some(sym.id) != d2.tab);
    assert!(
        assembly::review(&s, Generator::Bom)
            .unwrap_err()
            .contains("Removed")
    );
    let mut e = Engine::new(s);
    apply(&mut e, subscribe(a, None));
    assert_eq!(
        e.snapshot().manifest.variants[&a].parts[&d2.id]
            .comment
            .as_deref(),
        Some("Amber")
    );
    Ok(())
}

#[test]
fn nested_paths_distinguish_subtrees() {
    let s = controller::build();
    let rows = v::rows(&s);
    let generated = rows
        .iter()
        .find(|r| r.path.contains("BankB/Zone2"))
        .unwrap();
    assert!(generated.binding.path.len() >= 2);
    let parent = v::members(&s, &Source::SheetSymbol(generated.binding.path[0]));
    let child = v::members(&s, &Source::SheetSymbol(generated.tab.unwrap()));
    assert!(parent.len() > child.len() && child.contains_key(&generated.id));
    assert!(child.keys().all(|k| parent.contains_key(k)));
}

#[test]
fn effective_offers_physical_outputs_and_suspension() -> anyhow::Result<()> {
    let mut e = Engine::new(fixture::build());
    let d2 = row(e.snapshot(), "D2");
    let base = e.snapshot().pcb.clone();
    let lite = create(&mut e, "Lite", None);
    apply(&mut e, edit(lite, vec![d2.id], V::NotFitted(true)));
    let full = create(&mut e, "Full", Some(lite));
    apply(&mut e, edit(full, vec![d2.id], V::NotFitted(false)));
    let choice = v::alternatives(
        e.snapshot(),
        Some(&e.snapshot().manifest.variants[&full]),
        &d2.component,
    )[1]
    .clone();
    apply(
        &mut e,
        edit(full, vec![d2.id], V::Alternate(Some(choice.clone()))),
    );
    let mut s = e.snapshot().clone();
    assert_eq!(base, s.pcb);
    for key in [
        AssemblyOutput::PickPlace,
        AssemblyOutput::BillOfMaterials,
        AssemblyOutput::VariantReport,
        AssemblyOutput::AssemblyDrawings,
    ] {
        s.output_job.set_assembly_enabled(key, true);
    }
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Dual.cfproj");
    save_all(&file, &s)?;
    let mut s = load_project(&file)?;
    fixture::verify(&s);
    for (variant, n, label) in [
        (None, 5, "base"),
        (Some(lite), 4, "lite"),
        (Some(full), 5, "full"),
    ] {
        s.output_job.variant_id = variant;
        assert_eq!(assembly::placement_table(&s).rows.len(), n);
        let dest = dir.path().join(label);
        let manifest = export::generate(&s, e.revision(), &dest)?;
        let drawing = std::fs::read_to_string(dest.join("assembly-top.svg"))?;
        assert_eq!(
            drawing.contains("D2 · LED · Not Fitted"),
            variant == Some(lite)
        );
        assert!(drawing.contains("D1 · LED · Fitted"));
        for item in manifest
            .files
            .iter()
            .filter(|f| f.path.ends_with(".gbr") || f.path.ends_with(".drl"))
        {
            assert_eq!(
                std::fs::read(dest.join(&item.path))?,
                std::fs::read(dir.path().join("base").join(&item.path))?
            );
        }
        let direct = export::DirectReport {
            generator: Generator::Bom,
            report: Default::default(),
            flags: vec![],
            variant,
        };
        let direct_dir = dir.path().join(format!("direct-{label}"));
        direct.generate(&s, e.revision(), &direct_dir)?;
        let direct_csv = std::fs::read_to_string(direct_dir.join("bill-of-materials.csv"))?;
        assert_eq!(direct_csv.contains("SKU-1"), variant == Some(full));
        assert!(direct_csv.contains("SKU-0"));
        assert!(dest.join("variant-occurrences.json").is_file());
        assert_eq!(
            std::fs::read_to_string(dest.join("bill-of-materials.csv"))?,
            assembly::bom_csv(&s)
        );
        let lines = bom::report(&s, 1);
        let demand = |name: &str| {
            lines
                .iter()
                .find(|l| l.designators.iter().any(|d| d == name))
        };
        assert_eq!(demand("D1").unwrap().order_code, "SKU-0");
        if variant == Some(lite) {
            assert!(demand("D2").is_none_or(|l| l.quantity == 0 && l.order.is_none()))
        }
        if variant == Some(full) {
            let l = demand("D2").unwrap();
            assert_eq!((l.quantity, l.mpn, l.order_code), (1, "LED-Amber", "SKU-1"));
        }
    }
    let mut stencil = s.clone();
    let copper = eda_engine::geometry::copper(&s);
    let apertures = |s: &ProjectState| {
        eda_engine::solder_mask::variant_paste_openings(
            s,
            &copper,
            1,
            0,
            s.manifest.variants.get(&lite),
        )
        .len()
    };
    stencil.manifest.variants.get_mut(&lite).unwrap().vary_paste = true;
    assert_eq!(apertures(&s), apertures(&stencil) + 2);
    let mut invalid = s.clone();
    invalid
        .schematic
        .bindings
        .retain(|b| b.component_id != d2.source_id);
    assert!(assembly::review(&invalid, Generator::Bom).is_err());
    let mut invalid = s.clone();
    let mut pins = invalid
        .schematic
        .bindings
        .iter_mut()
        .filter(|b| b.component_id == d2.source_id);
    std::mem::swap(
        &mut pins.next().unwrap().footprint_pad_id,
        &mut pins.next().unwrap().footprint_pad_id,
    );
    assert!(assembly::review(&invalid, Generator::Bom).is_err());
    let mut better = s.symbols.solutions[0].choices[1].offers[0].clone();
    better.order_code = "Fast".into();
    better.stock = Some(2);
    s.symbols.solutions[0].choices[1].offers.push(better);
    assert!(assembly::bom_csv(&s).contains("Fast"));
    s.symbols.solutions[0].choices[1].offers.clear();
    let lines = bom::report(&s, 1);
    let l = lines.iter().find(|l| l.mpn == "LED-Amber").unwrap();
    assert!(
        l.order_code.is_empty()
            && l.supplier.is_empty()
            && l.warnings.iter().any(|m| m.contains("No supplier"))
    );
    s.symbols.solutions[0].choices[1].approval = None;
    let blocked = dir.path().join("blocked");
    assert!(export::generate(&s, e.revision(), &blocked).is_err());
    assert!(!blocked.exists());
    let mut e = Engine::new(s);
    apply(&mut e, edit(full, vec![d2.id], V::NotFitted(true)));
    assert!(bom::procurement(e.snapshot(), 1).is_ok());
    Ok(())
}

#[test]
fn changed_demand_requires_its_own_approval_and_rechecks_model() -> anyhow::Result<()> {
    let mut e = Engine::new(fixture::build());
    let full = create(&mut e, "Green", None);
    let d2 = row(e.snapshot(), "D2");
    let alt = v::alternatives(e.snapshot(), None, &d2.component)[1].clone();
    apply(
        &mut e,
        edit(full, vec![d2.id], V::Comment(Some("Green LED".into()))),
    );
    apply(
        &mut e,
        Command::SetOutputVariant {
            variant_id: Some(full),
        },
    );
    let change = |a| edit(full, vec![d2.id], V::Alternate(Some(a)));
    assert!(e.execute(e.revision(), change(alt)).is_err());
    let s = e.snapshot();
    let l = assembly::bill_of_materials(s)
        .into_iter()
        .find(|l| l.occurrences == [d2.id])
        .unwrap();
    let design_id = bom::design_id(&l);
    let mut candidate = s.symbols.solutions[0].choices[1].clone();
    candidate.part.value = l.value.into();
    candidate.part.mpn = "LED-Green".into();
    candidate.offers[0].order_code = "Green-2".into();
    let review = |edit| Command::EditSolutions {
        design_id,
        edit: Box::new(edit),
    };
    apply(
        &mut e,
        review(bom::Edit::Save {
            index: None,
            choice: Box::new(candidate),
        }),
    );
    assert!(
        v::alternatives(
            e.snapshot(),
            assembly::job_variant(e.snapshot()),
            &d2.component
        )
        .is_empty()
    );
    apply(&mut e, review(bom::Edit::Approve { index: 0 }));
    let approved = v::alternatives(
        e.snapshot(),
        assembly::job_variant(e.snapshot()),
        &d2.component,
    )[0]
    .clone();
    apply(&mut e, change(approved));
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Dual.cfproj");
    save_all(&path, e.snapshot())?;
    let mut s = load_project(&path)?;
    fixture::verify(&s);
    assert!(
        assembly::bom_csv(&s)
            .lines()
            .any(|l| l.contains("D2,Green LED")
                && l.contains("LED-Green")
                && l.contains("Green-2"))
    );
    assert!(
        assembly::bom_csv(&s)
            .lines()
            .any(|l| l.contains("D1,LED") && l.contains("SKU-0"))
    );
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| Some(f.id) == d2.component.footprint_id)
        .unwrap();
    fp.pads[0].width += 1;
    assert!(
        assembly::review(&s, Generator::Bom)
            .unwrap_err()
            .contains("stale alternate")
    );
    Ok(())
}

#[test]
fn legacy_original_is_bound_before_replacement() -> anyhow::Result<()> {
    let mut e = Engine::new(fixture::build());
    let d = row(e.snapshot(), "D1");
    let variant = create(&mut e, "Legacy", None);
    apply(&mut e, edit(variant, vec![d.id], V::NotFitted(true)));
    let mut s = e.snapshot().clone();
    s.output_job.variant_id = Some(variant);
    s.manifest
        .variants
        .get_mut(&variant)
        .unwrap()
        .parts
        .get_mut(&d.id)
        .unwrap()
        .binding = None;
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("Dual.cfproj");
    save_all(&file, &s)?;
    let mut loaded = load_project(&file)?;
    assert_eq!(
        loaded.manifest.variants[&variant].parts[&d.id]
            .binding
            .as_ref(),
        Some(&d.binding)
    );
    assembly::review(&loaded, Generator::Bom).unwrap();
    loaded.schematic.sheets[0]
        .symbols
        .iter_mut()
        .find(|sym| Some(sym.id) == d.tab)
        .unwrap()
        .id = Id::new_v4();
    loaded.schematic.revision += 1;
    let sheet = loaded.schematic.file_id(&loaded.schematic.sheets[0]);
    let mut reset = Engine::new(loaded.clone());
    apply(&mut reset, edit(variant, vec![d.id], V::Reset));
    assert!(
        reset.snapshot().manifest.variants[&variant]
            .parts
            .is_empty()
    );
    for current in [&loaded, reset.snapshot()] {
        for partial in [
            eda_format::project_io::save_one(&file, current, sheet),
            eda_format::project_io::save_documents(&file, current, Some(&[sheet])),
        ] {
            assert!(
                partial
                    .unwrap_err()
                    .to_string()
                    .contains("original variant path")
            );
            assert_eq!(row(&load_project(&file)?, "D1").binding, d.binding);
        }
    }
    save_all(&file, &loaded)?;
    let changed = load_project(&file)?;
    let error = assembly::review(&changed, Generator::Bom).unwrap_err();
    assert!(
        error.contains("D1") && error.contains("Reset to Base"),
        "{error}"
    );
    Ok(())
}

#[test]
fn source_parameter_case_collision_blocks_until_reset() {
    let mut e = Engine::new(fixture::build());
    let d = row(e.snapshot(), "D1");
    let a = create(&mut e, "Primary", None);
    apply(
        &mut e,
        edit(a, vec![d.id], parameter("Coating", Some("White"))),
    );
    let mut s = e.snapshot().clone();
    s.output_job.variant_id = Some(a);
    s.schematic
        .components
        .iter_mut()
        .find(|p| p.id == d.id)
        .unwrap()
        .part_options
        .source_parameters
        .insert("coating".into(), "raw".into());
    assert!(
        assembly::review(&s, Generator::Variants)
            .unwrap_err()
            .contains("Coating")
    );
    let mut e = Engine::new(s);
    apply(&mut e, edit(a, vec![d.id], parameter("Coating", None)));
    assembly::review(e.snapshot(), Generator::Variants).unwrap();
}

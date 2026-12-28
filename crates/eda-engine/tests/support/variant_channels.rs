//! Project-owned repeated assembly control. Both ordering choices use
//! the same model and the same reviewed A/K terminal mapping.
use eda_engine::{Command, Engine, active_bom as bom, assembly, eco, planning};
use eda_model::{ProjectState, sourcing::*};

pub fn build() -> ProjectState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/variant_channels/Dual.kicad_pro");
    let (mut s, _) = eda_engine::kicad_project::convert_project(&path).unwrap();
    for doc in &mut s.manifest.documents {
        let suffix = eda_format::native::suffix(&doc.path).unwrap();
        doc.path = format!("{}.{}", suffix.stem(&doc.path), suffix.primary());
    }
    for part in &mut s.schematic.components {
        if part.designator != "U1" {
            part.part_options.class_name = "Indicators".into();
            part.part_options
                .source_parameters
                .insert("Finish".into(), "Standard".into());
        }
    }
    let line = assembly::bom_for(&s, None, false)
        .into_iter()
        .find(|l| l.designators == ["D1", "D2"])
        .unwrap();
    let design_id = bom::design_id(&line);
    let mut choice = bom::blank(&line);
    choice.part.ratings = bom::requirements(&line);
    choice.part.manufacturer = "Copperfold".into();
    choice.part.document = "Control drawing A/K".into();
    choice.part.fit_checked = true;
    choice.part.pin_map_checked = true;
    choice.part.lifecycle = Lifecycle::Active;
    let mut e = Engine::new(s);
    for (index, label) in ["Red", "Amber"].into_iter().enumerate() {
        choice.part.mpn = format!("LED-{label}");
        choice.offers = vec![Offer {
            supplier: format!("{label} Supply"),
            order_code: format!("SKU-{index}"),
            ..Default::default()
        }];
        for edit in [
            bom::Edit::Save {
                index: None,
                choice: Box::new(choice.clone()),
            },
            bom::Edit::Approve { index },
        ] {
            e.execute(
                e.revision(),
                Command::EditSolutions {
                    design_id,
                    edit: Box::new(edit),
                },
            )
            .unwrap();
        }
    }
    verify(e.snapshot());
    e.snapshot().clone()
}

pub fn verify(s: &ProjectState) {
    let proposal = eco::propose(s, Engine::new(s.clone()).revision());
    assert!(
        proposal.unavailable.is_none() && proposal.rows.is_empty(),
        "{proposal:?}"
    );
    assert!(planning::ratsnest(s).is_empty());
    assert_eq!(s.pcb.components.len(), 5);
    assert_eq!(s.pcb.tracks.len(), 6);
    let mut nets = s
        .pcb
        .nets
        .iter()
        .map(|n| {
            let mut members = n
                .member_pad_ids
                .iter()
                .map(|id| {
                    let pad = s.pcb.pads.iter().find(|p| p.id == *id).unwrap();
                    let placement = s
                        .pcb
                        .components
                        .iter()
                        .find(|p| p.id == pad.component_id)
                        .unwrap();
                    format!("{}.{}", placement.designator, pad.number)
                })
                .collect::<Vec<_>>();
            members.sort();
            members.join(",")
        })
        .collect::<Vec<_>>();
    nets.sort();
    assert_eq!(
        nets,
        ["D1.A,R1.K", "D1.K,D2.K,U1.K", "D2.A,R2.K", "R1.A,R2.A,U1.A"]
    );
}

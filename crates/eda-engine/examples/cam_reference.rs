//! Read native PCB/library data for the independent CAM verifier. The optional
//! destination creates a separate mechanical-hole test project and reopens it.
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Point, Unit, pcb::MountingHole, units::parse_length};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("expected native project path")?);
    let mut state = load_project(&path)?;
    if let Some(folder) = args.next() {
        let folder = PathBuf::from(folder);
        let assembly = args.next();
        if assembly.as_ref().is_some_and(|s| s != "assembly") || args.next().is_some() {
            return Err("expected at most one new project directory".into());
        }
        fs::create_dir(&folder)?;
        let copy = folder.join(path.file_name().ok_or("expected project filename")?);
        let mm = |s| parse_length(s, Unit::Millimeter);
        state.pcb.board.mounting_holes.push(MountingHole {
            mask_open: [false; 2],
            id: Id::from_u128(0x90ed73e3_78c6_422d_aac0_ce89284229a2),
            position: Point::new(mm("3")?, mm("3")?),
            diameter: mm("3.2")?,
        });
        if assembly.is_some() {
            state.pcb.board.mounting_holes[0].mask_open = [true, false];
            let part = state
                .pcb
                .components
                .iter_mut()
                .find(|c| c.designator == "R1")
                .ok_or("missing R1")?;
            part.bottom = true;
            part.rotation = 90.into();
            let pad = state
                .pcb
                .pads
                .iter_mut()
                .find(|p| p.component_id == part.id)
                .ok_or("missing R1 pad")?;
            pad.mask_expansion = Some(mm("0.12")?);
            pad.paste_expansion = Some(mm("-0.1")?);
            state.pcb.vias[0].tented = [true, false];
            state.pcb.vias[1].tented = [false, true];
            part.legend = Some(eda_model::pcb::DesignatorStyle {
                offset: Point::new(mm("1.5")?, mm("-1")?),
                rotation: 90.into(),
                height: mm("1.5")?,
                stroke: mm("0.2")?,
                visible: true,
            });
            for (key, value) in [
                ("PASTE_EXPANSION_TOP", "-0.05"),
                ("PASTE_EXPANSION_BOTTOM", "0.08"),
            ] {
                state
                    .pcb
                    .applied_constraints
                    .push(eda_model::project::Constraint {
                        id: Id::new_v4(),
                        rule_id: key.into(),
                        value: value.into(),
                        unit: "mm".into(),
                        scope_id: state.manifest.id,
                        scope_kind: "project".into(),
                    });
            }
            state
                .output_job
                .gerber_layers
                .extend(["top_paste", "bottom_paste", "bottom_silkscreen"].map(String::from));
        }
        state.pcb.revision += 1;
        save_all(&copy, &state)?;
        let reopened = load_project(&copy)?;
        assert_eq!(reopened.pcb, state.pcb);
        state = reopened;
    }
    serde_json::to_writer(
        std::io::stdout().lock(),
        &serde_json::json!({
            "variant":eda_engine::assembly::job_variant(&state), "gerber_layers":state.output_job.gerber_layers, "pcb": state.pcb, "footprints": state.footprints.footprints,
        }),
    )?;
    Ok(())
}

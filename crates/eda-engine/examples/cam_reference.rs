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
        if args.next().is_some() {
            return Err("expected at most one new project directory".into());
        }
        fs::create_dir(&folder)?;
        let copy = folder.join(path.file_name().ok_or("expected project filename")?);
        let mm = |s| parse_length(s, Unit::Millimeter);
        state.pcb.board.mounting_holes.push(MountingHole {
            id: Id::from_u128(0x90ed73e3_78c6_422d_aac0_ce89284229a2),
            position: Point::new(mm("3")?, mm("3")?),
            diameter: mm("3.2")?,
        });
        state.pcb.revision += 1;
        save_all(&copy, &state)?;
        let reopened = load_project(&copy)?;
        assert_eq!(reopened.pcb, state.pcb);
        state = reopened;
    }
    serde_json::to_writer(
        std::io::stdout().lock(),
        &serde_json::json!({
            "pcb": state.pcb, "footprints": state.footprints.footprints,
        }),
    )?;
    Ok(())
}

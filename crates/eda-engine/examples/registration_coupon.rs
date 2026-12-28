//! Synthetic manufacturing coupon for scripts/verify_registration.py.
use eda_engine::{Command, Coordinate, Engine, export};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, PadShape, Point, ProjectState, Unit,
    outputs::{Grid, Registration, Zeroes},
    pcb::MountingHole,
    schematic::PlatedSlot,
};
use std::{fs, path::Path};

fn mm(value: f64) -> i64 {
    (value * 10_000_000. / 25.4).round() as i64
}

fn p(x: f64, y: f64) -> Point {
    Point::new(mm(x), mm(y))
}

// Use the project as a native document skeleton. No schematic or netlist qualification.
fn coupon() -> anyhow::Result<ProjectState> {
    let mut s = load_project(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )?;
    let pcb = &mut s.pcb;
    pcb.tracks.clear();
    pcb.nets.clear();
    pcb.applied_constraints.clear();
    pcb.vias.clear();
    pcb.components.truncate(1);
    let c = &mut pcb.components[0];
    c.position = Point::default();
    c.rotation = 0.into();
    c.bottom = false;
    let fp = s
        .footprints
        .footprints
        .iter_mut()
        .find(|f| f.id == c.footprint_id)
        .unwrap();
    fp.details = Default::default();
    let template = fp.pads[0].clone();
    let instance = pcb
        .pads
        .iter()
        .find(|pad| pad.component_id == c.id && pad.footprint_pad_id == template.id)
        .unwrap()
        .clone();
    let previous = std::mem::take(&mut fp.pads);
    pcb.pads.clear();
    for (pos, w, h, drill, layer, mask, paste) in [
        (p(12., 23.), 1.6, 1.6, 0.8, 3, 0.1, None),
        (p(18.5, 31.), 7., 2., 1., 3, 0.1, None),
        (p(33., 34.), 2.4, 1.6, 0., 1, 0.08, Some(-0.07)),
        (p(24., 36.), 1.4, 1.4, 0., 2, 0.06, Some(-0.04)),
    ] {
        let mut land = template.clone();
        land.id = previous
            .get(fp.pads.len())
            .map_or_else(Id::new_v4, |p| p.id);
        land.number = (fp.pads.len() + 1).to_string();
        land.position = pos;
        land.width = mm(w);
        land.height = mm(h);
        land.drill = mm(drill);
        land.layer_mask = layer;
        land.shape = if land.width == land.height {
            PadShape::Circle
        } else {
            PadShape::Rectangle
        };
        let mut pad = instance.clone();
        pad.id = Id::new_v4();
        pad.net_id = None;
        pad.footprint_pad_id = land.id;
        pad.number = land.number.clone();
        pad.mask_expansion = Some(mm(mask));
        pad.paste_expansion = paste.map(mm);
        pcb.pads.push(pad);
        fp.pads.push(land);
    }
    fp.details.slots.push(PlatedSlot {
        pad: fp.pads[1].id,
        width: mm(6.),
        height: mm(1.),
    });
    let board = &mut pcb.board;
    board.outline = vec![
        p(10., 20.),
        p(40., 20.),
        p(40., 40.),
        p(11., 40.),
        p(10., 39.),
    ];
    board.mounting_holes.push(MountingHole {
        id: Id::new_v4(),
        position: p(28., 26.),
        diameter: mm(1.),
        mask_open: [true, true],
    });
    let j = &mut s.output_job;
    j.extensions.clear();
    j.drc_enabled = false;
    j.gerber_layers = [
        "board_outline",
        "top_copper",
        "bottom_copper",
        "top_mask",
        "bottom_mask",
        "top_paste",
        "bottom_paste",
    ]
    .map(String::from)
    .to_vec();
    Ok(s)
}

fn main() -> anyhow::Result<()> {
    let dst = std::env::args_os().nth(1).expect("destination");
    let mut state = coupon()?;
    for x2 in [false, true] {
        for format in [Grid::Mm43, Grid::Inch25] {
            for zeroes in [
                Zeroes::SuppressLeading,
                Zeroes::Keep,
                Zeroes::SuppressTrailing,
            ] {
                let registration = Registration {
                    format,
                    zeroes,
                    x2,
                    absolute: false,
                    origin_nm: [10000000, 20000000],
                };
                let mode = if x2 { "x2" } else { "classic" };
                let root = Path::new(&dst).join(format!("{mode}-{format:?}-{zeroes:?}"));
                fs::create_dir(&root)?;
                let native = root.join("native");
                fs::create_dir(&native)?;
                let manifest = native.join("coupon.edaproj");
                state.output_job.registration = Some(registration);
                save_all(&manifest, &state)?;
                let mut e = Engine::new(load_project(&manifest)?);
                assert_eq!(e.snapshot().output_job.registration, Some(registration));
                export::generate(e.snapshot(), e.revision(), &root.join("job"))?;
                // Deliberately leave different job settings in the direct source.
                let mut direct = e.snapshot().clone();
                direct.output_job.registration = None;
                direct.output_job.gerber_layers = vec!["top_copper".into()];
                for drill in [false, true] {
                    let path = root.join(if drill { "nc" } else { "plot" });
                    export::direct(
                        &direct,
                        e.revision(),
                        &path,
                        registration,
                        e.snapshot().output_job.gerber_layers.clone(),
                        drill,
                    )?;
                }
                if zeroes == Zeroes::SuppressLeading && x2 == (format == Grid::Inch25) {
                    let unit = Unit::Millimeter;
                    e.execute(
                        e.revision(),
                        Command::SetMountingHole {
                            hole_id: Some(e.snapshot().pcb.board.mounting_holes[0].id),
                            position: Coordinate {
                                x: "28".into(),
                                y: "26".into(),
                                unit,
                            },
                            diameter: "1".into(),
                            unit,
                            mask_open: Some([false, true]),
                        },
                    )?;
                    export::generate(e.snapshot(), e.revision(), &root.join("closed"))?;
                    e.execute(
                        e.revision(),
                        Command::Undo {
                            transaction_id: e.undo_tip().unwrap(),
                        },
                    )?;
                    export::generate(e.snapshot(), e.revision(), &root.join("undo"))?;
                }
            }
        }
    }
    Ok(())
}

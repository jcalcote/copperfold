//! Disposable registration fixture for scripts/verify_registration.py.
//! Coordinates in the construction below are multiples of 0.254 mm.
use eda_engine::export;
use eda_model::{
    Id, PadShape, Point, ProjectRevision,
    outputs::{Grid, Registration, Zeroes},
    pcb::MountingHole,
    primitive::{Face, Kind, Primitive},
    project::FabricationOutput as F,
    schematic::PlatedSlot,
    stack::preset,
};
use std::path::Path;
fn p(x: i64, y: i64) -> Point {
    Point::new(x * 100000, y * 100000)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dst = std::env::args_os().nth(1).ok_or("new destination")?;
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/power_io_routed/power_io.edaproj");
    for count in [2, 4] {
        let mut s = eda_format::project_io::load_project(&src)?;
        let pcb = &mut s.pcb;
        pcb.tracks.clear();
        pcb.applied_constraints.clear();
        pcb.components.truncate(1);
        let c = &mut pcb.components[0];
        c.position = p(-17, 19);
        c.rotation = 0.into();
        c.bottom = false;
        let fp = s
            .footprints
            .footprints
            .iter_mut()
            .find(|f| f.id == c.footprint_id)
            .unwrap();
        fp.pads.truncate(1);
        fp.details = Default::default();
        let land = &mut fp.pads[0];
        land.position = Point::default();
        land.width = 900000;
        land.height = 600000;
        land.shape = PadShape::Rectangle;
        land.layer_mask = 3;
        land.drill = 200000;
        fp.details.slots.push(PlatedSlot {
            pad: land.id,
            width: 500000,
            height: 200000,
        });
        pcb.pads
            .retain(|pad| pad.component_id == c.id && pad.footprint_pad_id == land.id);
        assert_eq!(pcb.pads.len(), 1);
        let b = &mut pcb.board;
        b.copper_layers = count;
        b.stack = preset(count);
        if count == 4 {
            b.stack.swap(1, 2)
        }
        b.outline = vec![p(-40, -30), p(61, -30), p(61, 48), p(-40, 48)];
        b.primitives.push(Primitive {
            id: Id::new_v4(),
            kind: Kind::Cutout,
            face: Face::Mechanical,
            points: vec![p(42, 15), p(49, 15), p(49, 21), p(42, 21)],
            width: 40000,
            ..Default::default()
        });
        b.mounting_holes.push(MountingHole {
            id: Id::new_v4(),
            position: p(22, -13),
            diameter: 300000,
            mask_open: [true, false],
        });
        let via = pcb.vias[0].clone();
        pcb.vias.clear();
        for (x, y, mask, micro) in [
            (1, -2, 3, false),
            (1, -2, 3, false),
            (-3, -15, 3, false),
            (-12, 2, 9, true),
            (14, 4, 12, false),
            (35, 9, 6, false),
        ] {
            if count == 4 || mask == 3 {
                let mut v = via.clone();
                v.id = Id::new_v4();
                v.layer_mask = mask;
                v.micro = Some(micro);
                v.position = p(x, y);
                v.diameter = 400000;
                v.drill = 200000;
                v.tented = [false; 2];
                pcb.vias.push(v);
            }
        }
        let j = &mut s.output_job;
        j.extensions.clear();
        j.drc_enabled = false;
        j.gerber_layers = eda_model::OutputJob::GERBER_LAYERS
            .map(String::from)
            .to_vec();
        j.gerber_layers.extend(
            b.layers()
                .iter()
                .skip(1)
                .take(count as usize - 2)
                .map(|l| l.gerber()),
        );
        for k in [F::DrillGuide, F::DrillCoordinates] {
            j.set_fabrication_enabled(k, true)
        }
        for format in Grid::ALL {
            for zeroes in [
                Zeroes::Keep,
                Zeroes::SuppressLeading,
                Zeroes::SuppressTrailing,
            ] {
                s.output_job.registration = Some(Registration {
                    format,
                    zeroes,
                    x2: true,
                    net_attributes: false,
                    absolute: false,
                    origin_nm: [254000, -508000],
                });
                export::generate(
                    &s,
                    ProjectRevision::new_session(),
                    &Path::new(&dst).join(format!("{count}-{format:?}-{zeroes:?}")),
                )?;
            }
        }
    }
    Ok(())
}

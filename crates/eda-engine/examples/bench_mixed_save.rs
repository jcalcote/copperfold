//! bench_mixed_save <primitive-count> <existing-disk-directory> [--cold]
//! Times a changed Save All over an existing native project, including history.
use eda_engine::fixture;
use eda_format::{
    cfb::{self, Field, Record},
    project_io::{load_project, save_all},
};
use eda_model::{BoardComponent, Id, Layer, Net, PcbPad, Point, ProjectState, Track, Via};
use std::{env, fs, path::Path, process::Command, time::Instant};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn line_graphic(x: i64, y: i64) -> Record {
    let field = |id, wire_type, bytes| Field {
        id,
        wire_type,
        required: true,
        bytes,
    };
    Record {
        tag: 46,
        required: false,
        id: Id::new_v4(),
        fields: vec![
            field(1, 6, 3_u16.to_le_bytes().to_vec()),
            field(2, 6, 1_u16.to_le_bytes().to_vec()),
            field(
                3,
                9,
                [10_000, x, y, x + 40_000, y]
                    .into_iter()
                    .flat_map(i64::to_le_bytes)
                    .collect(),
            ),
        ],
    }
}

fn populate(state: &mut ProjectState, count: usize) -> Vec<Record> {
    let source = state
        .schematic
        .components
        .iter()
        .find(|c| c.designator == "J1")
        .unwrap()
        .clone();
    let footprint_id = source.footprint_id.unwrap();
    let pads = &state
        .footprints
        .footprints
        .iter()
        .find(|f| f.id == footprint_id)
        .unwrap()
        .pads;
    assert_eq!(pads.len(), 2);
    let mut graphics = Vec::new();
    for i in 0..count / 10 {
        let position = Point::new((i % 500) as i64 * 2_000_000, (i / 500) as i64 * 2_000_000);
        let component = BoardComponent {
            placement: None,
            standalone: None,
            hardware: None,
            kicad_id: None,
            fab_references: None,
            connections: Default::default(),
            condensed: false,
            swap_enabled: None,
            pending_gate_swap: None,
            legend: None,
            id: Id::new_v4(),
            source_component_id: Id::new_v4(),
            footprint_id,
            position,
            rotation: 0.into(),
            bottom: false,
            designator: format!("B{i}"),
        };
        state.schematic.components.push(eda_model::Component {
            part_options: Default::default(),
            package_id: None,
            mirrored: false,
            id: component.source_component_id,
            designator: component.designator.clone(),
            position,
            ..source.clone()
        });
        let mut net = Net {
            color: Default::default(),
            id: Id::new_v4(),
            name: format!("N{i}"),
            preserve_loops: false,
            member_pad_ids: Vec::new(),
        };
        for pad in pads {
            let id = Id::new_v4();
            net.member_pad_ids.push(id);
            state.pcb.pads.push(PcbPad {
                source_nc: false,
                source_tenting: None,
                faces: None,
                assembly_accessible: false,
                mask_expansion: None,
                testpoints: [false; 4],
                paste_expansion: None,
                id,
                component_id: component.id,
                footprint_pad_id: pad.id,
                number: pad.number.clone(),
                net_id: Some(net.id),
            });
        }
        for j in 0..6 {
            let x = position.x + j * 50_000;
            state.pcb.tracks.push(Track {
                width_nm: None,
                locked: false,
                id: Id::new_v4(),
                net_id: net.id,
                layer: if j < 3 {
                    Layer::TopCopper
                } else {
                    Layer::BottomCopper
                },
                width: 10_000,
                vertices: vec![
                    Point::new(x, position.y),
                    Point::new(x + 50_000, position.y),
                ],
            });
        }
        state.pcb.vias.push(Via {
            protection: Default::default(),
            diameter_nm: None,
            drill_nm: None,
            micro: None,
            locked: false,
            testpoints: [false; 4],
            tented: [false; 2],
            id: Id::new_v4(),
            net_id: net.id,
            position: Point::new(position.x + 150_000, position.y),
            diameter: 50_000,
            drill: 25_000,
            layer_mask: 3,
        });
        graphics.push(line_graphic(position.x, position.y));
        state.pcb.nets.push(net);
        state.pcb.components.push(component);
    }
    graphics
}

fn run(dir: &Path, count: usize, cold: bool) -> Result<()> {
    let path = dir.join("bench.cfproj");
    let pcb_path = dir.join("power_io.cfpcb");
    let mut state = fixture::power_io();
    let graphics = populate(&mut state, count);
    save_all(&path, &state)?;
    {
        // Currently graphical lines are opaque optional records. Include their
        // real encoding and check preservation independently of the typed model.
        let mut pcb = cfb::read(&pcb_path)?;
        pcb.streams.insert("Graphics/Data".into(), graphics.clone());
        cfb::write(&pcb_path, &pcb)?;
    }
    let mut edited = load_project(&path)?;
    drop(state);
    edited.pcb.tracks[0].width += 1;
    edited.pcb.revision += 1;
    edited.schematic.components[0].value.push('X');
    edited.schematic.revision += 1;
    let native_files = std::iter::once(path.clone())
        .chain(
            edited
                .manifest
                .documents
                .iter()
                .map(|doc| dir.join(&doc.path)),
        )
        .collect::<Vec<_>>();
    for file in &native_files {
        fs::OpenOptions::new().write(true).open(file)?.sync_all()?;
        if cold
            && !Command::new("fadvise")
                .arg("--advice")
                .arg("dontneed")
                .arg(file)
                .status()?
                .success()
        {
            return Err("file-scoped cache eviction failed".into());
        }
    }
    if cold {
        let residency = Command::new("fincore")
            .args(["-bnro", "RES"])
            .args(&native_files)
            .output()?;
        if !residency.status.success()
            || std::str::from_utf8(&residency.stdout)?
                .split_whitespace()
                .map(str::parse::<u64>)
                .collect::<std::result::Result<Vec<_>, _>>()?
                != vec![0; native_files.len()]
        {
            return Err("native files still have resident pages".into());
        }
    }
    let start = Instant::now();
    save_all(&path, &edited)?;
    let changed = start.elapsed();
    let start = Instant::now();
    let loaded = load_project(&path)?;
    let reopen = start.elapsed();
    assert_eq!(loaded, edited);
    assert_eq!(cfb::read(&pcb_path)?.streams["Graphics/Data"], graphics);
    let before = fs::read(&pcb_path)?;
    let start = Instant::now();
    save_all(&path, &loaded)?;
    let noedit = start.elapsed();
    assert_eq!(before, fs::read(&pcb_path)?);
    println!(
        "count={count} cold={cold} pcb_bytes={} save_ms={} reopen_ms={} noedit_ms={}",
        before.len(),
        changed.as_millis(),
        reopen.as_millis(),
        noedit.as_millis()
    );
    Ok(())
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if !(args.len() == 2 || (args.len() == 3 && args[2] == "--cold")) {
        return Err("expected <primitive-count> <existing-disk-directory> [--cold]".into());
    }
    let count = args[0].parse::<usize>()?;
    if count == 0 || !count.is_multiple_of(10) {
        return Err("count must be a positive multiple of 10".into());
    }
    let dir = Path::new(&args[1]).join(format!("eda-mixed-{}", Id::new_v4()));
    fs::create_dir(&dir)?;
    let result = run(&dir, count, args.len() == 3);
    fs::remove_dir_all(dir)?;
    result
}

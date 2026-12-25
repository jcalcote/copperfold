use eda_engine::fixture;
use eda_format::project_io::{load_project, save_all};
use eda_model::{Id, Layer, Point, Track};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let count: usize = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "50000".into())
        .parse()?;
    let mut state = fixture::power_io();
    let net_id = Id::new_v4();
    state.pcb.nets.push(eda_model::Net {
        color: Default::default(),
        id: net_id,
        name: "BENCH".into(),
        preserve_loops: false,
        member_pad_ids: vec![],
    });
    let setup = Instant::now();
    for index in 0..count {
        let x = i64::try_from(index % 1000)? * 20_000;
        let y = i64::try_from(index / 1000)? * 20_000;
        state.pcb.tracks.push(Track {
            width_nm: None,
            locked: false,
            id: Id::new_v4(),
            net_id,
            layer: Layer::TopCopper,
            width: 10_000,
            vertices: vec![Point::new(x, y), Point::new(x + 10_000, y)],
        });
    }
    let setup_time = setup.elapsed();
    let folder = std::env::temp_dir().join(format!("eda-bench-{}", Id::new_v4()));
    let path = folder.join("bench.cfproj");
    let save_start = Instant::now();
    save_all(&path, &state)?;
    let save_time = save_start.elapsed();
    let pcb_path = state
        .manifest
        .documents
        .iter()
        .find(|item| item.id == state.pcb.id)
        .expect("PCB document");
    let bytes = std::fs::metadata(folder.join(&pcb_path.path))?.len();
    let load_start = Instant::now();
    let loaded = load_project(&path)?;
    let load_time = load_start.elapsed();
    assert_eq!(loaded.pcb.tracks.len(), count);
    let pcb_file = folder.join(&pcb_path.path);
    let model_equal =
        eda_format::cfb::read(&pcb_file)? == eda_format::model_codec::encode_pcb(&loaded.pcb)?;
    let before_bytes = std::fs::read(&pcb_file)?;
    let no_edit_start = Instant::now();
    save_all(&path, &loaded)?;
    let no_edit_time = no_edit_start.elapsed();
    let bytes_equal = before_bytes == std::fs::read(&pcb_file)?;
    std::fs::remove_dir_all(folder)?;
    println!(
        "tracks={count} setup_ms={} save_ms={} load_ms={} no_edit_save_ms={} pcb_bytes={bytes} model_equal={model_equal} bytes_equal={bytes_equal}",
        setup_time.as_millis(),
        save_time.as_millis(),
        load_time.as_millis(),
        no_edit_time.as_millis()
    );
    Ok(())
}

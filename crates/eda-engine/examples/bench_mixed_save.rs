//! bench_mixed_save <primitive-count> <existing-disk-directory> [--cold]
//! Times a changed Save All over an existing native project, including history.
use anyhow::{Context, Result, ensure};
use eda_engine::fixture;
use eda_format::{
    cfb::{self, Field, Record},
    history,
    project_io::{load_project, save_all, save_documents},
};
use eda_model::{BoardComponent, Id, Layer, Net, PcbPad, Point, ProjectState, Track, Via};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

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

fn dimensions(
    base: &ProjectState,
    state: &ProjectState,
    graphics: &[Record],
    count: usize,
) -> Result<String> {
    let groups = count / 10;
    let pcb = &state.pcb;
    let original = &base.pcb;
    fn additions<'a, T: PartialEq>(before: &[T], after: &'a [T]) -> Result<&'a [T]> {
        after
            .strip_prefix(before)
            .context("base fixture changed during population")
    }
    let tracks = additions(&original.tracks, &pcb.tracks)?;
    let top = tracks
        .iter()
        .filter(|t| t.layer == Layer::TopCopper)
        .count();
    let bottom = tracks
        .iter()
        .filter(|t| t.layer == Layer::BottomCopper)
        .count();
    let pads = additions(&original.pads, &pcb.pads)?.len();
    let vias = additions(&original.vias, &pcb.vias)?.len();
    let components = additions(&original.components, &pcb.components)?.len();
    let nets = additions(&original.nets, &pcb.nets)?.len();
    let instances = additions(&base.schematic.components, &state.schematic.components)?.len();
    let lines = graphics.len();
    ensure!(
        top == 3 * groups
            && bottom == 3 * groups
            && tracks.len() == 6 * groups
            && tracks.iter().all(|t| t.vertices.len() == 2)
            && pads == 2 * groups
            && vias == groups
            && components == groups
            && nets == groups
            && instances == groups
            && lines == groups
            && graphics.iter().all(|r| r.tag == 46 && !r.required)
            && tracks.len() + pads + vias + lines == count,
        "unexpected mixed workload"
    );
    Ok(format!(
        "top_tracks={top} bottom_tracks={bottom} pads={pads} vias={vias} graphics={lines} components={components} nets={nets} schematic_instances={instances}"
    ))
}

fn check_reopen(
    expected: &ProjectState,
    loaded: &ProjectState,
    pcb: &Path,
    graphics: &[Record],
) -> Result<()> {
    ensure!(loaded == expected, "typed project changed on disk");
    ensure!(
        cfb::read(pcb)?
            .streams
            .get("Graphics/Data")
            .map(Vec::as_slice)
            == Some(graphics),
        "opaque graphics changed on disk"
    );
    Ok(())
}

struct Snapshot {
    id: Id,
    path: PathBuf,
    bytes: Vec<u8>,
}

fn snapshot(dir: &Path, path: &Path, state: &ProjectState) -> Result<Vec<Snapshot>> {
    let manifest = &state.manifest;
    std::iter::once((manifest.id, path.to_owned()))
        .chain(
            manifest
                .documents
                .iter()
                .map(|doc| (doc.id, dir.join(&doc.path))),
        )
        .map(|(id, path)| {
            Ok(Snapshot {
                id,
                bytes: fs::read(&path)?,
                path,
            })
        })
        .collect()
}

fn check_bytes(before: &[Snapshot], changed: &[Id]) -> Result<()> {
    for file in before {
        ensure!(
            (fs::read(&file.path)? != file.bytes) == changed.contains(&file.id),
            "unexpected save result for {}",
            file.path.display()
        );
    }
    Ok(())
}

fn check_history(dir: &Path, state: &ProjectState, before: &[Snapshot], ids: &[Id]) -> Result<()> {
    for &id in ids {
        let previous = before
            .iter()
            .find(|file| file.id == id)
            .ok_or_else(|| anyhow::anyhow!("unknown document {id}"))?;
        let archive = history::member_dir(dir, &state.manifest, id)?;
        let mut found = false;
        for version in history::retained_in(&archive)? {
            if fs::read(version)? == previous.bytes {
                found = true;
                break;
            }
        }
        ensure!(
            found,
            "missing prior version of {}",
            previous.path.display()
        );
    }
    Ok(())
}

fn check_residency(output: &[u8], files: usize) -> Result<()> {
    let resident = std::str::from_utf8(output)?
        .split_whitespace()
        .map(str::parse::<u64>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(
        resident == vec![0; files],
        "native files still resident or incomplete fincore results"
    );
    Ok(())
}

fn prepare_cache(files: &[Snapshot], cold: bool) -> Result<()> {
    for file in files {
        fs::OpenOptions::new()
            .write(true)
            .open(&file.path)?
            .sync_all()?;
        if cold {
            ensure!(
                Command::new("fadvise")
                    .args(["--advice", "dontneed"])
                    .arg(&file.path)
                    .status()?
                    .success(),
                "file-scoped cache eviction failed"
            );
        }
    }
    if cold {
        let residency = Command::new("fincore")
            .args(["-bnro", "RES"])
            .args(files.iter().map(|file| &file.path))
            .output()?;
        ensure!(
            residency.status.success() && residency.stderr.is_empty(),
            "fincore failed: {}",
            String::from_utf8_lossy(&residency.stderr)
        );
        check_residency(&residency.stdout, files.len())?;
    }
    Ok(())
}

fn run(dir: &Path, count: usize, cold: bool) -> Result<String> {
    let path = dir.join("bench.cfproj");
    let pcb_path = dir.join("power_io.cfpcb");
    let base = fixture::power_io();
    let mut state = base.clone();
    let graphics = populate(&mut state, count);
    let mix = dimensions(&base, &state, &graphics, count)?;
    let start = Instant::now();
    save_all(&path, &state)?;
    let initial_save = start.elapsed();
    {
        // The optional graphic stream is fixture setup, outside initial Save All.
        let mut pcb = cfb::read(&pcb_path)?;
        pcb.streams.insert("Graphics/Data".into(), graphics.clone());
        cfb::write(&pcb_path, &pcb)?;
    }
    let start = Instant::now();
    let mut edited = load_project(&path)?;
    let initial_load = start.elapsed();
    check_reopen(&state, &edited, &pcb_path, &graphics)?;
    drop(state);
    let initial = snapshot(dir, &path, &edited)?;
    let both = [edited.pcb.id, edited.schematic.id];
    edited.pcb.tracks[0].width += 1;
    edited.pcb.revision += 1;
    edited.schematic.components[0].value.push('X');
    edited.schematic.revision += 1;
    prepare_cache(&initial, cold)?;
    let start = Instant::now();
    save_all(&path, &edited)?;
    let changed = start.elapsed();
    let start = Instant::now();
    let mut loaded = load_project(&path)?;
    let reopen = start.elapsed();
    check_reopen(&edited, &loaded, &pcb_path, &graphics)?;
    drop(edited);
    check_bytes(&initial, &both)?;
    check_history(dir, &loaded, &initial, &both)?;
    let before = snapshot(dir, &path, &loaded)?;
    let pcb_bytes = fs::metadata(&pcb_path)?.len();
    let start = Instant::now();
    save_all(&path, &loaded)?;
    let noedit = start.elapsed();
    check_bytes(&before, &[])?;

    loaded.pcb.tracks[0].width += 1;
    loaded.pcb.revision += 1;
    let pcb_only = [loaded.pcb.id];
    let start = Instant::now();
    save_documents(&path, &loaded, Some(&pcb_only))?;
    let single = start.elapsed();
    let start = Instant::now();
    let final_state = load_project(&path)?;
    let single_reopen = start.elapsed();
    check_reopen(&loaded, &final_state, &pcb_path, &graphics)?;
    check_bytes(&before, &pcb_only)?;
    check_history(dir, &loaded, &before, &pcb_only)?;
    check_history(dir, &loaded, &initial, &both)?;
    Ok(format!(
        "count={count} cold={cold} pcb_bytes={pcb_bytes} save_ms={} reopen_ms={} noedit_ms={} initial_save_ms={} initial_load_ms={} pcb_save_ms={} pcb_reopen_ms={} {mix}",
        changed.as_millis(),
        reopen.as_millis(),
        noedit.as_millis(),
        initial_save.as_millis(),
        initial_load.as_millis(),
        single.as_millis(),
        single_reopen.as_millis()
    ))
}

fn trial(args: &[String]) -> Result<String> {
    ensure!(
        args.len() == 2 || (args.len() == 3 && args[2] == "--cold"),
        "expected <primitive-count> <existing-disk-directory> [--cold]"
    );
    let count = args[0].parse::<usize>()?;
    ensure!(
        count > 0 && count.is_multiple_of(10),
        "count must be a positive multiple of 10"
    );
    let root = fs::canonicalize(&args[1])?;
    let dir = tempfile::Builder::new()
        .prefix("eda-mixed-")
        .tempdir_in(root)?;
    let result = run(dir.path(), count, args.len() == 3);
    dir.close()?;
    result
}

fn main() -> Result<()> {
    println!("{}", trial(&env::args().skip(1).collect::<Vec<_>>())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_trial_protects_existing_files_and_rejects_bad_inputs() -> Result<()> {
        let root = tempfile::tempdir()?;
        let sentinel = root.path().join("bench.cfproj");
        fs::write(&sentinel, b"keep")?;
        let path = root.path().display().to_string();
        let args = ["20".into(), path.clone()];
        let result = trial(&args)?;
        assert!(result.contains("top_tracks=6 bottom_tracks=6 pads=4 vias=2 graphics=2 components=2 nets=2 schematic_instances=2"));
        for count in ["0", "9", "-10", "x"] {
            assert!(trial(&[count.into(), path.clone()]).is_err());
        }
        assert!(trial(&["10".into(), path.clone(), "--bad".into()]).is_err());
        assert!(trial(&["10".into(), format!("{path}/missing")]).is_err());
        assert_eq!(fs::read(&sentinel)?, b"keep");
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        Ok(())
    }

    #[test]
    fn checks_actual_mix() -> Result<()> {
        let base = fixture::power_io();
        let mut state = base.clone();
        let graphics = populate(&mut state, 10);
        dimensions(&base, &state, &graphics, 10)?;
        assert!(dimensions(&base, &state, &[], 10).is_err());
        state.pcb.tracks[0].layer = Layer::BottomCopper;
        assert!(dimensions(&base, &state, &graphics, 10).is_err());
        state.pcb.tracks[0].layer = Layer::TopCopper;
        state.pcb.nets.pop();
        assert!(dimensions(&base, &state, &graphics, 10).is_err());
        Ok(())
    }

    #[test]
    fn detects_changed_state_graphics_neighbors_and_bad_history() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path();
        let path = dir.join("bench.cfproj");
        let pcb = dir.join("power_io.cfpcb");
        let mut state = fixture::power_io();
        let mut graphics = populate(&mut state, 20);
        save_all(&path, &state)?;
        let mut native = cfb::read(&pcb)?;
        native
            .streams
            .insert("Graphics/Data".into(), graphics.clone());
        cfb::write(&pcb, &native)?;
        let loaded = load_project(&path)?;
        check_reopen(&state, &loaded, &pcb, &graphics)?;
        graphics[1].fields[2].bytes[0] ^= 1;
        assert!(check_reopen(&state, &loaded, &pcb, &graphics).is_err());
        graphics[1].fields[2].bytes[0] ^= 1;
        state.schematic.components[0].value.push('X');
        assert!(check_reopen(&state, &loaded, &pcb, &graphics).is_err());
        let before = snapshot(dir, &path, &loaded)?;
        let ids = [loaded.pcb.id];
        assert!(check_history(dir, &loaded, &before, &ids).is_err());
        state.pcb.revision += 1;
        state.pcb.tracks[0].width += 1;
        save_documents(&path, &state, Some(&ids))?;
        check_history(dir, &loaded, &before, &ids)?;
        check_bytes(&before, &ids)?;
        let archive = history::member_dir(dir, &loaded.manifest, ids[0])?;
        fs::write(&history::retained_in(&archive)?[0], b"bad")?;
        assert!(check_history(dir, &loaded, &before, &ids).is_err());
        fs::write(path, b"changed")?;
        assert!(check_bytes(&before, &ids).is_err());
        Ok(())
    }

    #[test]
    fn eviction_requires_all_files_at_zero() {
        assert!(check_residency(b"0\n0\n", 2).is_ok());
        for output in ["0", "0 0 0", "0 4096", "0 ?", ""] {
            assert!(check_residency(output.as_bytes(), 2).is_err());
        }
    }
}

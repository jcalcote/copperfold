//! T5 CLI end-to-end check: `copperfold cam check` loads X2 exports with `%TO.N` lines.
use eda_engine::export;
use eda_model::{
    Id, Layer, Net, Point, ProjectState, Track,
    outputs::{Grid, Registration},
};
use std::{fs, path::Path, process::Command};

fn mm(x: i64, y: i64) -> Point {
    Point::new(x * 393701, y * 393701)
}

fn track_fixture() -> ProjectState {
    let mut s = eda_engine::fixture::empty_project("CamCheckNet");
    s.pcb.board.outline = vec![mm(0, 0), mm(30, 0), mm(30, 20), mm(0, 20)];
    let net_id = Id::new_v4();
    s.pcb.nets = vec![Net {
        id: net_id,
        color: Default::default(),
        member_pad_ids: vec![],
        preserve_loops: false,
        name: "GND".into(),
    }];
    // Top + bottom signal tracks (2 signal foils, no regions/clear so cam check extract succeeds).
    s.pcb.tracks = vec![
        Track {
            width_nm: None,
            id: Id::new_v4(),
            locked: false,
            net_id,
            layer: Layer::TopCopper,
            width: 300000,
            vertices: vec![mm(3, 5), mm(15, 5)],
        },
        Track {
            width_nm: None,
            id: Id::new_v4(),
            locked: false,
            net_id,
            layer: Layer::BottomCopper,
            width: 300000,
            vertices: vec![mm(3, 15), mm(15, 15)],
        },
    ];
    s.pcb.vias = vec![];
    s.pcb.board.pours.polygons = vec![];
    s
}

fn export_pair(s: &ProjectState, dir: &Path) {
    let reg = Registration {
        x2: true,
        net_attributes: true,
        format: Grid::Mm46,
        ..Default::default()
    };
    let rev = eda_engine::Engine::new(s.clone()).revision();
    export::direct(
        s,
        rev,
        dir,
        reg,
        vec!["top_copper".into(), "bottom_copper".into()],
        false,
    )
    .unwrap();
}

fn run_cam_check(folder: &Path) -> (bool, String, serde_json::Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_copperfold"))
        .arg("cam")
        .arg("check")
        .arg(folder)
        .output()
        .unwrap();
    let stdout = String::from_utf8(out.stdout.clone()).unwrap();
    let json = if stdout.trim_start().starts_with('{') {
        serde_json::from_str(&stdout).unwrap_or(serde_json::Value::Null)
    } else {
        serde_json::Value::Null
    };
    (out.status.success(), stdout, json)
}

#[test]
fn cam_check_loads_x2_with_to_n_without_feature_change() {
    let tmp = tempfile::tempdir().unwrap();
    let raw_dir = tmp.path().join("raw_export");
    export_pair(&track_fixture(), &raw_dir);

    // Clean folder with ONLY top_copper.gbr and bottom_copper.gbr (no manifest json).
    let with_n = tmp.path().join("with_n");
    let stripped = tmp.path().join("stripped");
    fs::create_dir_all(&with_n).unwrap();
    fs::create_dir_all(&stripped).unwrap();
    for layer in ["top_copper.gbr", "bottom_copper.gbr"] {
        let bytes = fs::read(raw_dir.join(layer)).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(
            text.contains("%TO.N,GND*%"),
            "export must contain net .N: {text}"
        );
        fs::write(with_n.join(layer), &bytes).unwrap();
        let mut s = String::new();
        for line in text.split_inclusive('\n') {
            if !line.starts_with("%TO.N,") {
                s.push_str(line);
            }
        }
        fs::write(stripped.join(layer), s).unwrap();
    }

    let (ok_n, _, json_n) = run_cam_check(&with_n);
    let (ok_s, _, json_s) = run_cam_check(&stripped);
    assert!(ok_n && ok_s, "cam check failed: {json_n}");
    assert_eq!(
        json_n["error"],
        serde_json::Value::Null,
        "track-only extraction must succeed: {json_n}"
    );
    assert_eq!(json_n["comparison"], json_s["comparison"]);
    assert_eq!(
        json_n["extraction"], json_s["extraction"],
        "TO.N must not alter electrical extraction"
    );

    // Clear/region folder: load must also succeed (exit 0 and JSON emitted) even if
    // electrical extraction reports its pre-existing clear/region limitation.
    let mut pour_s = track_fixture();
    let gnd = pour_s.pcb.nets[0].id;
    let mut poly = eda_model::pcb::Polygon::new(
        Layer::BottomCopper,
        eda_model::pcb::Zone::Pour(gnd),
        vec![mm(1, 1), mm(29, 1), mm(29, 19), mm(1, 19)],
    );
    poly.remove_dead = false;
    pour_s.pcb.board.pours.polygons = vec![poly];
    let raw_pour = tmp.path().join("raw_pour");
    export_pair(&pour_s, &raw_pour);
    let pour_dir = tmp.path().join("pour_cam");
    fs::create_dir_all(&pour_dir).unwrap();
    for layer in ["top_copper.gbr", "bottom_copper.gbr"] {
        fs::copy(raw_pour.join(layer), pour_dir.join(layer)).unwrap();
    }
    let (ok_pour, _, json_pour) = run_cam_check(&pour_dir);
    assert!(
        ok_pour && json_pour.is_object(),
        "region folder cam check load failed: {json_pour}"
    );
}

//! P1-B / X2-NET integration tests: Gerber X2 copper `.N` net attributes.
//! Contract: docs/specs/plot-drill-setup.md#x2-copper-net-attributes (ADR 0195).
use eda_engine::{
    Command, Engine,
    cam::{Input, Snapshot},
    export, fixture,
    outputs::Edit,
};
use eda_format::project_io::{load_project, save_all};
use eda_model::{
    Id, Layer, Net, Point, ProjectState, Track, Via,
    outputs::{Grid, Registration},
    pcb::{Polygon, Zone},
    stack,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

fn fixed_id(n: u128) -> Id {
    Id::from_u128(n)
}

fn mm(x: i64, y: i64) -> Point {
    Point::new(x * 393701, y * 393701)
}

fn rect(a: i64, b: i64, c: i64, d: i64) -> Vec<Point> {
    vec![mm(a, b), mm(c, b), mm(c, d), mm(a, d)]
}

fn add_net(s: &mut ProjectState, id_num: u128, name: &str) -> Id {
    let id = fixed_id(id_num);
    s.pcb.nets.push(Net {
        id,
        color: Default::default(),
        member_pad_ids: vec![],
        preserve_loops: false,
        name: name.into(),
    });
    id
}

fn track(
    id_num: u128,
    net_id: Id,
    layer: Layer,
    from: (i64, i64),
    to: (i64, i64),
    width: i64,
) -> Track {
    Track {
        width_nm: None,
        id: fixed_id(id_num),
        locked: false,
        net_id,
        layer,
        width,
        vertices: vec![mm(from.0, from.1), mm(to.0, to.1)],
    }
}

fn via(id_num: u128, net_id: Id, x: i64, y: i64) -> Via {
    Via {
        protection: Default::default(),
        diameter_nm: None,
        drill_nm: None,
        id: fixed_id(id_num),
        net_id,
        layer_mask: 3,
        position: mm(x, y),
        diameter: 700000,
        drill: 300000,
        tented: [false; 2],
        testpoints: [false; 4],
        locked: false,
        micro: None,
    }
}

fn fixture_a() -> ProjectState {
    let mut s = fixture::empty_project("X2NetA");
    s.manifest.id = fixed_id(1);
    s.pcb.board.id = fixed_id(2);
    s.pcb.board.outline = rect(0, 0, 40, 30);
    s.pcb.board.stack = stack::preset(2);
    s.pcb.board.copper_layers = 2;
    s.pcb.components.clear();
    s.pcb.pads.clear();
    let gnd = add_net(&mut s, 11, "GND");
    let vcc = add_net(&mut s, 12, "VCC");
    s.pcb.tracks = vec![
        track(31, gnd, Layer::BottomCopper, (4, 10), (20, 10), 500000),
        track(32, vcc, Layer::TopCopper, (4, 20), (20, 20), 500000),
        track(
            33,
            Id::nil(),
            Layer::BottomCopper,
            (4, 24),
            (20, 24),
            300000,
        ),
    ];
    s.pcb.vias = vec![via(41, vcc, 30, 20), via(42, Id::nil(), 34, 6)];
    let mut poly = Polygon::new(Layer::BottomCopper, Zone::Pour(gnd), rect(2, 2, 26, 14));
    poly.id = fixed_id(51);
    poly.remove_dead = false;
    poly.voids = vec![rect(14, 4, 20, 8)];
    s.pcb.board.pours.polygons = vec![poly];
    s
}

fn fixture_a_layers() -> Vec<String> {
    [
        "bottom_copper",
        "top_copper",
        "top_mask",
        "top_silkscreen",
        "board_outline",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn fixture_b() -> ProjectState {
    let mut s = fixture::empty_project("X2NetB");
    s.manifest.id = fixed_id(3);
    s.pcb.board.id = fixed_id(4);
    s.pcb.board.outline = rect(0, 0, 40, 30);
    s.pcb.board.stack = stack::preset(4);
    s.pcb.board.copper_layers = 4;
    s.pcb.components.clear();
    s.pcb.pads.clear();
    let gnd = add_net(&mut s, 13, "GND");
    let vcc = add_net(&mut s, 14, "VCC");
    s.pcb.tracks = vec![
        track(61, vcc, Layer::TopCopper, (4, 10), (20, 10), 400000),
        track(62, gnd, Layer::Inner(1), (4, 15), (20, 15), 400000),
        track(63, gnd, Layer::BottomCopper, (4, 20), (20, 20), 400000),
    ];
    s.pcb.vias = vec![];
    s.pcb.board.pours.polygons = vec![];
    s
}

fn fixture_b_layers() -> Vec<String> {
    [
        "top_copper",
        "inner_1_copper",
        "inner_2_copper",
        "bottom_copper",
        "board_outline",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Gerber X2 with opt-in net attributes enabled.
fn x2_reg() -> Registration {
    Registration {
        x2: true,
        net_attributes: true,
        format: Grid::Mm46,
        ..Default::default()
    }
}

/// Default Gerber X2 (net_attributes left at default false / unchecked).
fn x2_default_reg() -> Registration {
    Registration {
        x2: true,
        format: Grid::Mm46,
        ..Default::default()
    }
}

fn rev_of(s: &ProjectState) -> eda_model::ProjectRevision {
    Engine::new(s.clone()).revision()
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn strip_to_n(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for line in String::from_utf8(bytes.to_vec())
        .unwrap()
        .split_inclusive('\n')
    {
        if !line.starts_with("%TO.N,") {
            out.extend_from_slice(line.as_bytes());
        }
    }
    out
}

fn export_gbr_dir(
    s: &ProjectState,
    reg: Registration,
    layers: Vec<String>,
    root: &Path,
    name: &str,
) -> PathBuf {
    let dir = root.join(name);
    export::direct(s, rev_of(s), &dir, reg, layers, false).unwrap();
    dir
}

fn read_gbr(dir: &Path, layer: &str) -> String {
    fs::read_to_string(dir.join(format!("{layer}.gbr"))).unwrap()
}

fn to_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| l.starts_with("%TO.N,"))
        .collect::<Vec<_>>()
}

/// Test-only Ucamco field decoder: splits on unescaped commas and decodes \u / \U escapes.
fn decode_to_fields(value: &str) -> Vec<String> {
    assert!(
        !value.contains('%') && !value.contains('*'),
        "raw delimiter in {value}"
    );
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let kind = chars.next().expect("escape kind");
                let n = match kind {
                    'u' => 4,
                    'U' => 8,
                    other => panic!("bad escape kind {other}"),
                };
                let mut hex = String::new();
                for _ in 0..n {
                    hex.push(chars.next().expect("hex digit"));
                }
                let code = u32::from_str_radix(&hex, 16).unwrap();
                cur.push(char::from_u32(code).expect("valid scalar"));
            }
            ',' => fields.push(std::mem::take(&mut cur)),
            other => {
                assert!((' '..='~').contains(&other), "non-ASCII literal in field");
                cur.push(other);
            }
        }
    }
    fields.push(cur);
    fields
}

fn to_value_of(line: &str) -> &str {
    line.strip_prefix("%TO.N,")
        .and_then(|r| r.strip_suffix("*%"))
        .expect("valid TO.N framing")
}

#[test]
fn t1_classic_has_no_attributes_and_is_repeatable() {
    let s = fixture_a();
    let classic = Registration {
        x2: false,
        format: Grid::Mm43,
        ..Default::default()
    };
    let tmp = tempfile::tempdir().unwrap();
    let d1 = export_gbr_dir(&s, classic, fixture_a_layers(), tmp.path(), "c1");
    let d2 = export_gbr_dir(&s, classic, fixture_a_layers(), tmp.path(), "c2");
    for layer in fixture_a_layers() {
        let t1 = read_gbr(&d1, &layer);
        assert!(!t1.contains("%TO.") && !t1.contains("%TF.") && !t1.contains("%TA."));
        assert_eq!(
            sha256(&fs::read(d1.join(format!("{layer}.gbr"))).unwrap()),
            sha256(&fs::read(d2.join(format!("{layer}.gbr"))).unwrap())
        );
    }
}

#[test]
fn t2_x2_maps_nets_vias_pours_and_clear_without_leak() {
    let s = fixture_a();
    let tmp = tempfile::tempdir().unwrap();
    let dir = export_gbr_dir(&s, x2_reg(), fixture_a_layers(), tmp.path(), "x2");

    let bottom = read_gbr(&dir, "bottom_copper");
    let b_lines: Vec<&str> = bottom.lines().collect();
    let b_to: Vec<&str> = to_lines(&bottom);
    assert!(b_to.contains(&"%TO.N,GND*%"), "{b_to:?}");
    assert!(b_to.contains(&"%TO.N,*%"), "{b_to:?}");
    // VCC via land is on bottom copper too.
    assert!(b_to.contains(&"%TO.N,VCC*%"), "{b_to:?}");

    // Placement + clear-polarity netless check + region boundary check.
    let mut last_to: Option<&str> = None;
    let mut in_region = false;
    let mut lpc_count = 0;
    for (i, l) in b_lines.iter().enumerate() {
        if l.starts_with("%TO.N,") {
            assert!(!in_region, "TO.N inside region");
            assert!(*l != "G37*");
            assert!(
                last_to.is_none() || last_to != Some(l),
                "duplicate consecutive TO.N"
            );
            let prev = b_lines[i - 1];
            assert!(
                prev.starts_with('D') && !prev.starts_with("D02"),
                "prev line {prev}"
            );
            last_to = Some(l);
        }
        if *l == "G36*" {
            in_region = true;
        } else if *l == "G37*" {
            in_region = false;
        } else if *l == "%LPC*%" {
            lpc_count += 1;
            assert_eq!(last_to, Some("%TO.N,*%"), "clear item inherited net");
        } else if l.starts_with('X') && l.ends_with("D03*") {
            // A flash must always follow an explicit .N selection.
            assert!(last_to.is_some(), "flash without TO.N state");
        }
    }
    assert!(
        lpc_count >= 2,
        "fixture must produce clear rings, got {lpc_count}"
    );
    assert!(!in_region);

    let top = read_gbr(&dir, "top_copper");
    assert!(to_lines(&top).contains(&"%TO.N,VCC*%"));
    for layer in ["top_mask", "top_silkscreen", "board_outline"] {
        let t = read_gbr(&dir, layer);
        assert!(
            to_lines(&t).is_empty(),
            "non-copper {layer} must have no TO.N"
        );
    }

    // 4-layer inner copper track net.
    let sb = fixture_b();
    let dir_b = export_gbr_dir(&sb, x2_reg(), fixture_b_layers(), tmp.path(), "x2b");
    assert!(to_lines(&read_gbr(&dir_b, "inner_1_copper")).contains(&"%TO.N,GND*%"));
    assert!(to_lines(&read_gbr(&dir_b, "top_copper")).contains(&"%TO.N,VCC*%"));
    assert!(to_lines(&read_gbr(&dir_b, "bottom_copper")).contains(&"%TO.N,GND*%"));
    assert!(to_lines(&read_gbr(&dir_b, "board_outline")).is_empty());
}

#[test]
fn t3_stripped_x2_and_non_copper_match_baseline_sha256() {
    let tmp = tempfile::tempdir().unwrap();
    let expected_a = [
        (
            "bottom_copper",
            "33979d93ed5e4c1afe341438cc01630d7f0be16501c4afcd85cba17845888606",
        ),
        (
            "top_copper",
            "596c12360f6c0b5a0eee601724725d95f193f4d28b43a0c1d28fde1046778047",
        ),
        (
            "top_mask",
            "c4856fca2ff07687d88c7bbd1e5199457369aeefd5b973670e08897d9dc45e17",
        ),
        (
            "top_silkscreen",
            "8564c9d5e70372e4bcc46e715eb8feb859bfdaaf33f3805d35d60246c98683f4",
        ),
        (
            "board_outline",
            "acbf5929b9d2de1bb8e16b30856b7face0c6a8f1d3822d010200f4da7d3b9937",
        ),
    ];
    let dir_a = export_gbr_dir(&fixture_a(), x2_reg(), fixture_a_layers(), tmp.path(), "a");
    for (layer, expected) in expected_a {
        let raw = fs::read(dir_a.join(format!("{layer}.gbr"))).unwrap();
        let stripped = strip_to_n(&raw);
        assert_eq!(sha256(&stripped), expected, "stripped mismatch {layer}");
        if layer.ends_with("copper") {
            assert!(!to_lines(&String::from_utf8_lossy(&raw)).is_empty());
        } else {
            assert_eq!(sha256(&raw), expected, "non-copper changed {layer}");
        }
    }

    let expected_b = [
        (
            "top_copper",
            "8c0f29551dcf89cbce9681043e64018b012bc80e7612f9b83d16de91a90e0830",
        ),
        (
            "inner_1_copper",
            "8c335b4f9d6ce5067d17489a7715dac969a9362084ddac124abb36859fe47455",
        ),
        (
            "inner_2_copper",
            "4a58a6dc4bb9b0a49031f61a7c6265c456423ec18d29ed591ddf73ecea98ebed",
        ),
        (
            "bottom_copper",
            "31528244bae64365ac2d667e51ba34c81e4b027cf61f57cec5a09dfc92002f0d",
        ),
        (
            "board_outline",
            "acbf5929b9d2de1bb8e16b30856b7face0c6a8f1d3822d010200f4da7d3b9937",
        ),
    ];
    let dir_b = export_gbr_dir(&fixture_b(), x2_reg(), fixture_b_layers(), tmp.path(), "b");
    for (layer, expected) in expected_b {
        let raw = fs::read(dir_b.join(format!("{layer}.gbr"))).unwrap();
        assert_eq!(
            sha256(&strip_to_n(&raw)),
            expected,
            "B stripped mismatch {layer}"
        );
    }
}

#[test]
fn t4_escapes_roundtrip_and_exact_line_boundary() {
    let names = [
        "GND",
        "Net 1",
        "A,B",
        "P%Q",
        "R*S",
        "back\\slash",
        "quote\"here",
        "µV",
        "Ω",
        "地名",
        "🔌",
        "tab\tnewline\n",
    ];
    let mut s = fixture_a();
    s.pcb.board.outline = rect(0, 0, 50, 90);
    s.pcb.board.pours.polygons = vec![];
    s.pcb.vias = vec![];
    let mut nets = Vec::new();
    let mut tracks = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let id = fixed_id(200 + i as u128);
        nets.push(Net {
            id,
            color: Default::default(),
            member_pad_ids: vec![],
            preserve_loops: false,
            name: (*name).to_owned(),
        });
        let y = 3 + (i as i64) * 4;
        tracks.push(track(
            300 + i as u128,
            id,
            Layer::BottomCopper,
            (3, y),
            (25, y),
            200000,
        ));
    }
    s.pcb.nets = nets;
    s.pcb.tracks = tracks;
    let tmp = tempfile::tempdir().unwrap();
    let dir = export_gbr_dir(
        &s,
        x2_reg(),
        vec!["bottom_copper".into()],
        tmp.path(),
        "esc",
    );
    let text = read_gbr(&dir, "bottom_copper");
    let tos = to_lines(&text);
    assert_eq!(
        tos.len(),
        names.len(),
        "expected one TO.N per track: {tos:?}"
    );

    let mut decoded_names = BTreeSet::new();
    for line in &tos {
        assert!(line.len() < 1024);
        assert!(line.is_ascii());
        let value = to_value_of(line);
        let fields = decode_to_fields(value);
        assert_eq!(fields.len(), 1, "one net per track expected: {line}");
        decoded_names.insert(fields[0].clone());
    }
    let expected_set: BTreeSet<String> = names.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(decoded_names, expected_set);

    assert!(text.contains("%TO.N,A\\u002CB*%"));
    assert!(text.contains("%TO.N,P\\u0025Q*%"));
    assert!(text.contains("%TO.N,R\\u002AS*%"));
    assert!(text.contains("%TO.N,back\\u005Cslash*%"));
    assert!(text.contains("%TO.N,\\u00B5V*%"));
    assert!(text.contains("%TO.N,\\U0001F50C*%"));

    // Exact boundary: field 1015 bytes -> line 1023 bytes passes; 1016 -> line 1024 fails.
    let mut ok_s = fixture_a();
    ok_s.pcb.board.pours.polygons = vec![];
    ok_s.pcb.vias = vec![];
    ok_s.pcb.tracks = vec![track(
        901,
        fixed_id(900),
        Layer::BottomCopper,
        (2, 10),
        (20, 10),
        300000,
    )];
    ok_s.pcb.nets = vec![Net {
        id: fixed_id(900),
        color: Default::default(),
        member_pad_ids: vec![],
        preserve_loops: false,
        name: "A".repeat(1015),
    }];
    let dir_ok = export_gbr_dir(
        &ok_s,
        x2_reg(),
        vec!["bottom_copper".into()],
        tmp.path(),
        "ok1015",
    );
    let ok_text = read_gbr(&dir_ok, "bottom_copper");
    let ok_to = to_lines(&ok_text);
    assert_eq!(ok_to.len(), 1);
    assert_eq!(ok_to[0].len(), 1023);
    let ok_gbr = dir_ok.join("bottom_copper.gbr");
    Snapshot::load(&[ok_gbr], Input::Gerber, None).unwrap();

    let mut bad_s = ok_s.clone();
    bad_s.pcb.nets[0].name = "A".repeat(1016);
    let bad_dir = tmp.path().join("bad1016");
    let err = export::direct(
        &bad_s,
        rev_of(&bad_s),
        &bad_dir,
        x2_reg(),
        vec!["bottom_copper".into()],
        false,
    );
    assert!(
        matches!(err, Err(export::ExportError::Input(_))),
        "1016-byte field must fail with ExportError::Input"
    );
    assert!(
        !bad_dir.exists(),
        "failed staged export left destination directory"
    );
    // Non-empty existing prior destination is untouched by failed retry too.
    let prior_before = fs::read(dir_ok.join("bottom_copper.gbr")).unwrap();
    assert!(
        export::direct(
            &bad_s,
            rev_of(&ok_s),
            &dir_ok,
            x2_reg(),
            vec!["bottom_copper".into()],
            false
        )
        .is_err()
    );
    assert_eq!(
        fs::read(dir_ok.join("bottom_copper.gbr")).unwrap(),
        prior_before
    );
}

fn feature_json_by_name(snap: &Snapshot) -> BTreeMap<String, Value> {
    snap.layers
        .iter()
        .map(|l| (l.name.clone(), serde_json::to_value(&l.features).unwrap()))
        .collect()
}

#[test]
fn t5_own_cam_reader_roundtrip_and_malformed_rejection() {
    let s = fixture_a();
    let tmp = tempfile::tempdir().unwrap();
    let dir = export_gbr_dir(&s, x2_reg(), fixture_a_layers(), tmp.path(), "src");

    let n_dir = tmp.path().join("with_n");
    let s_dir = tmp.path().join("stripped");
    fs::create_dir_all(&n_dir).unwrap();
    fs::create_dir_all(&s_dir).unwrap();
    for layer in ["top_copper", "bottom_copper", "board_outline"] {
        let raw = fs::read(dir.join(format!("{layer}.gbr"))).unwrap();
        fs::write(n_dir.join(format!("{layer}.gbr")), &raw).unwrap();
        fs::write(s_dir.join(format!("{layer}.gbr")), strip_to_n(&raw)).unwrap();
    }
    let load_all = |root: &Path| -> Snapshot {
        let paths: Vec<PathBuf> = ["top_copper", "bottom_copper", "board_outline"]
            .iter()
            .map(|l| root.join(format!("{l}.gbr")))
            .collect();
        Snapshot::load(&paths, Input::Gerber, None).unwrap()
    };
    let snap_n = load_all(&n_dir);
    let snap_s = load_all(&s_dir);
    assert_eq!(feature_json_by_name(&snap_n), feature_json_by_name(&snap_s));

    // Multi-net external value with comma is accepted and skipped by decoder.
    let base_top = read_gbr(&dir, "top_copper");
    let with_multi = base_top.replacen("%TO.N,VCC*%", "%TO.N,VCC,GND*%", 1);
    let multi_path = tmp.path().join("multi_top.gbr");
    fs::write(&multi_path, with_multi).unwrap();
    Snapshot::load(&[multi_path], Input::Gerber, None).unwrap();

    // Malformed / placement-invalid TO.N cases must fail.
    let anchor = base_top.find("%TO.N,").unwrap();
    let line_end = base_top[anchor..].find('\n').unwrap() + anchor + 1;
    let line = &base_top[anchor..line_end];
    let bad_lines = [
        "%TO.N,GND\n",    // missing *%
        "%TO.N,GµND*%\n", // non-ASCII literal inside value
        "%TO.N,G%ND*%\n", // raw % inside value
        "%TO.N,G*ND*%\n", // raw * inside value
    ];
    for (i, bad) in bad_lines.iter().enumerate() {
        let mut text = base_top.clone();
        text.replace_range(anchor..line_end, bad);
        let p = tmp.path().join(format!("bad_{i}.gbr"));
        fs::write(&p, text).unwrap();
        assert!(
            Snapshot::load(&[p], Input::Gerber, None).is_err(),
            "case {i} must fail"
        );
    }
    let _ = line;

    let bottom = read_gbr(&dir, "bottom_copper");
    // Inside G36 region:
    let in_region = bottom.replacen("G36*\n", "G36*\n%TO.N,GND*%\n", 1);
    let p_reg = tmp.path().join("in_region.gbr");
    fs::write(&p_reg, in_region).unwrap();
    assert!(Snapshot::load(&[p_reg], Input::Gerber, None).is_err());

    // Between D02 and D01 on a stroke:
    let mut mid_stroke = None;
    for (i, l) in bottom
        .split_inclusive('\n')
        .enumerate()
        .collect::<Vec<_>>()
        .iter()
    {
        let _ = i;
        if l.ends_with("D02*\n") {
            let idx = l.as_ptr() as usize - bottom.as_ptr() as usize;
            mid_stroke = Some(idx + l.len());
            break;
        }
    }
    let pos = mid_stroke.expect("fixture emits D02 stroke start");
    {
        let mut text = bottom.clone();
        text.insert_str(pos, "%TO.N,GND*%\n");
        let p_st = tmp.path().join("mid_stroke.gbr");
        fs::write(&p_st, text).unwrap();
        assert!(Snapshot::load(&[p_st], Input::Gerber, None).is_err());
    }
}

#[test]
fn t6_determinism_job_roundtrip_and_cli_job_generate() {
    let mut s = fixture_a();
    // Native persistence requires track net IDs to reference a board net.
    s.pcb.tracks.retain(|t| t.net_id != Id::nil());
    s.pcb.vias.retain(|v| v.net_id != Id::nil());
    s.manifest.constraints.clear();
    s.pcb.applied_constraints.clear();
    let tmp = tempfile::tempdir().unwrap();
    // Direct repeated export hash determinism.
    let d1 = export_gbr_dir(&s, x2_reg(), fixture_a_layers(), tmp.path(), "d1");
    let d2 = export_gbr_dir(&s, x2_reg(), fixture_a_layers(), tmp.path(), "d2");
    for layer in fixture_a_layers() {
        assert_eq!(
            fs::read(d1.join(format!("{layer}.gbr"))).unwrap(),
            fs::read(d2.join(format!("{layer}.gbr"))).unwrap()
        );
    }

    // Job-level ConfigurePlots round-trip through save/reopen and generate().
    let path = tmp.path().join("JobNet.edaproj");
    save_all(&path, &s).unwrap();
    let mut e = Engine::new(load_project(&path).unwrap());
    e.execute(
        e.revision(),
        Command::EditOutputs {
            edit: Edit::ConfigurePlots {
                registration: x2_reg(),
                layers: fixture_a_layers(),
            },
        },
    )
    .unwrap();
    let reopened_path = tmp.path().join("JobNet-reopen.edaproj");
    save_all(&reopened_path, e.snapshot()).unwrap();
    let reopened = load_project(&reopened_path).unwrap();
    assert_eq!(reopened.output_job.registration, Some(x2_reg()));
    assert!(reopened.output_job.registration.unwrap().net_attributes);
    let out_root = tmp.path().join("job-out");
    export::generate(&reopened, rev_of(&reopened), &out_root).unwrap();
    // Find bottom_copper.gbr (directly in root or subfolder).
    fn find_named(dir: &Path, name: &str) -> Option<PathBuf> {
        for entry in fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                if let Some(found) = find_named(&p, name) {
                    return Some(found);
                }
            } else if p.file_name().is_some_and(|f| f == name) {
                return Some(p);
            }
        }
        None
    }
    let bot_path = find_named(&out_root, "bottom_copper.gbr").expect("job bottom_copper.gbr");
    let txt = fs::read_to_string(bot_path).unwrap();
    assert!(
        txt.contains("%TO.N,GND*%"),
        "job generate bottom missing GND TO.N"
    );
}

#[test]
fn t2b_polygons_only_merge_nested_moat_regions_carry_correct_nets() {
    // Two NetA polygons (Q1 with void moat, Q2 overlapping NetA ring) trigger
    // film()'s PolygonsOnly cross-polygon merge; NetB polygon Q3 sits isolated
    // inside Q1's moat void. Outer plane must stay NetA-only, nested island NetB.
    let mut s = fixture_a();
    s.pcb.board.outline = rect(0, 0, 40, 32);
    s.pcb.board.pours.polygons.clear();
    s.pcb.tracks = vec![];
    s.pcb.vias = vec![];
    s.pcb.nets = vec![
        Net {
            id: fixed_id(101),
            color: Default::default(),
            member_pad_ids: vec![],
            preserve_loops: false,
            name: "NetA".into(),
        },
        Net {
            id: fixed_id(102),
            color: Default::default(),
            member_pad_ids: vec![],
            preserve_loops: false,
            name: "NetB".into(),
        },
    ];
    let mut q1 = Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(fixed_id(101)),
        rect(2, 2, 38, 30),
    );
    q1.id = fixed_id(201);
    q1.remove_dead = false;
    q1.voids = vec![rect(10, 8, 26, 20)];
    let mut q2 = Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(fixed_id(101)),
        rect(4, 3, 34, 5),
    );
    q2.id = fixed_id(202);
    q2.remove_dead = false;
    let mut q3 = Polygon::new(
        Layer::BottomCopper,
        Zone::Pour(fixed_id(102)),
        rect(12, 10, 24, 18),
    );
    q3.id = fixed_id(203);
    q3.remove_dead = false;
    s.pcb.board.pours.polygons = vec![q1, q2, q3];

    let tmp = tempfile::tempdir().unwrap();
    let dir = export_gbr_dir(
        &s,
        x2_reg(),
        vec!["bottom_copper".into()],
        tmp.path(),
        "moat",
    );
    let text = read_gbr(&dir, "bottom_copper");

    let mut last_to: Option<String> = None;
    let mut region_nets = Vec::new();
    for line in text.lines() {
        if line.starts_with("%TO.N,") {
            last_to = Some(to_value_of(line).to_owned());
        } else if line == "G36*" {
            region_nets.push(last_to.clone().unwrap_or_default());
        } else if line == "%LPC*%" {
            assert_eq!(last_to.as_deref(), Some(""), "clear LPC region netless");
        }
    }
    assert!(
        region_nets.iter().any(|v| v == "NetA"),
        "expected pure NetA region in {region_nets:?}"
    );
    assert!(
        region_nets.iter().any(|v| v == "NetB"),
        "expected pure NetB moat island Region in {region_nets:?}"
    );
    assert!(
        !region_nets.iter().any(|v| v.contains(',')),
        "isolated moat topology must not produce multi-net regions: {region_nets:?}"
    );
    Snapshot::load(&[dir.join("bottom_copper.gbr")], Input::Gerber, None).unwrap();
}

#[test]
fn t3b_default_x2_matches_all_baseline_bytes_and_classic_ignores_flag() {
    let tmp = tempfile::tempdir().unwrap();
    let expected_a = [
        (
            "bottom_copper",
            "33979d93ed5e4c1afe341438cc01630d7f0be16501c4afcd85cba17845888606",
        ),
        (
            "top_copper",
            "596c12360f6c0b5a0eee601724725d95f193f4d28b43a0c1d28fde1046778047",
        ),
        (
            "top_mask",
            "c4856fca2ff07687d88c7bbd1e5199457369aeefd5b973670e08897d9dc45e17",
        ),
        (
            "top_silkscreen",
            "8564c9d5e70372e4bcc46e715eb8feb859bfdaaf33f3805d35d60246c98683f4",
        ),
        (
            "board_outline",
            "acbf5929b9d2de1bb8e16b30856b7face0c6a8f1d3822d010200f4da7d3b9937",
        ),
    ];
    assert!(!x2_default_reg().net_attributes);
    let dir_a = export_gbr_dir(
        &fixture_a(),
        x2_default_reg(),
        fixture_a_layers(),
        tmp.path(),
        "x2_def_a",
    );
    for (layer, expected) in expected_a {
        let raw = fs::read(dir_a.join(format!("{layer}.gbr"))).unwrap();
        assert_eq!(
            sha256(&raw),
            expected,
            "default X2 changed bytes on {layer}"
        );
        assert!(to_lines(&String::from_utf8_lossy(&raw)).is_empty());
    }
    let expected_b = [
        (
            "top_copper",
            "8c0f29551dcf89cbce9681043e64018b012bc80e7612f9b83d16de91a90e0830",
        ),
        (
            "inner_1_copper",
            "8c335b4f9d6ce5067d17489a7715dac969a9362084ddac124abb36859fe47455",
        ),
        (
            "inner_2_copper",
            "4a58a6dc4bb9b0a49031f61a7c6265c456423ec18d29ed591ddf73ecea98ebed",
        ),
        (
            "bottom_copper",
            "31528244bae64365ac2d667e51ba34c81e4b027cf61f57cec5a09dfc92002f0d",
        ),
        (
            "board_outline",
            "acbf5929b9d2de1bb8e16b30856b7face0c6a8f1d3822d010200f4da7d3b9937",
        ),
    ];
    let dir_b = export_gbr_dir(
        &fixture_b(),
        x2_default_reg(),
        fixture_b_layers(),
        tmp.path(),
        "x2_def_b",
    );
    for (layer, expected) in expected_b {
        let raw = fs::read(dir_b.join(format!("{layer}.gbr"))).unwrap();
        assert_eq!(
            sha256(&raw),
            expected,
            "default X2 changed bytes on B {layer}"
        );
    }

    let s = fixture_a();
    let classic_off = Registration {
        x2: false,
        net_attributes: false,
        format: Grid::Mm43,
        ..Default::default()
    };
    let classic_on = Registration {
        x2: false,
        net_attributes: true,
        format: Grid::Mm43,
        ..Default::default()
    };
    let c_off = export_gbr_dir(&s, classic_off, fixture_a_layers(), tmp.path(), "c_off");
    let c_on = export_gbr_dir(&s, classic_on, fixture_a_layers(), tmp.path(), "c_on");
    for layer in fixture_a_layers() {
        assert_eq!(
            fs::read(c_off.join(format!("{layer}.gbr"))).unwrap(),
            fs::read(c_on.join(format!("{layer}.gbr"))).unwrap(),
            "Classic output must not depend on net_attributes ({layer})"
        );
    }
}

//! End-to-end unprofiled vs explicit PCB PDF caller tests (Z02-DL4 / S6):
//! exercises the real `copperfold cli` binary and `copperfold mcp` stdio server.
use eda_engine::{
    fixture,
    publishing::{Book, Print, layer_color, pages, pdf},
};
use eda_model::{Id, Layer, Net, Point, Track};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn mm(x: i64, y: i64) -> Point {
    Point::new(x * 393701, y * 393701)
}

/// Bottom track (2,10)-(20,10) and one distant short top track (2,17)-(8,17)
/// so an explicit top-only render is non-blank while bottom tracks are
/// unmistakably from `bottom_copper`.
fn bottom_routed_project() -> (tempfile::TempDir, PathBuf, eda_model::ProjectState) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bottom-routed.edaproj");
    let mut s = fixture::empty_project("BottomRouted");
    s.pcb.board.outline = vec![mm(0, 0), mm(30, 0), mm(30, 20), mm(0, 20)];
    let net_id = Id::new_v4();
    s.pcb.nets = vec![Net {
        id: net_id,
        color: Default::default(),
        member_pad_ids: vec![],
        preserve_loops: false,
        name: "GND".into(),
    }];
    s.pcb.tracks = vec![
        Track {
            width_nm: None,
            id: Id::new_v4(),
            locked: false,
            net_id,
            layer: Layer::BottomCopper,
            width: 393701,
            vertices: vec![mm(2, 10), mm(20, 10)],
        },
        Track {
            width_nm: None,
            id: Id::new_v4(),
            locked: false,
            net_id,
            layer: Layer::TopCopper,
            width: 393701,
            vertices: vec![mm(2, 17), mm(8, 17)],
        },
    ];
    eda_format::project_io::save_all(&path, &s).unwrap();
    (dir, path, s)
}

fn expected_pdfs(s: &eda_model::ProjectState) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let book = Book::read(s).unwrap();
    let unprofiled_profile = book.effective_board_print(s);
    assert!(
        unprofiled_profile
            .layers
            .contains(&"bottom_copper".to_owned())
    );
    let unprofiled_pages = pages(s, "pcb", &unprofiled_profile).unwrap();
    let bottom_hex = format!(
        "#{:02x}{:02x}{:02x}",
        layer_color("bottom_copper")[0],
        layer_color("bottom_copper")[1],
        layer_color("bottom_copper")[2]
    );
    assert!(unprofiled_pages[0].svg.contains(&bottom_hex));
    let unprofiled = pdf(&unprofiled_pages).unwrap();

    let legacy_profile: Print = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy_profile.layers, Print::default().layers);
    let legacy_pages = pages(s, "pcb", &legacy_profile).unwrap();
    assert!(!legacy_pages[0].svg.contains(&bottom_hex));
    let legacy = pdf(&legacy_pages).unwrap();

    let bottom_profile: Print = serde_json::from_str(r#"{"layers":["bottom_copper"]}"#).unwrap();
    let bottom = pdf(&pages(s, "pcb", &bottom_profile).unwrap()).unwrap();
    assert_ne!(unprofiled, legacy, "fixture must distinguish defaults");
    (unprofiled, legacy, bottom)
}

fn run_cli_pdf(project: &Path, out: &Path, profile: Option<&str>) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_copperfold"));
    cmd.arg("cli").arg(project).arg("pdf").arg("pcb").arg(out);
    if let Some(json) = profile {
        cmd.arg(json);
    }
    cmd.output().unwrap()
}

#[test]
fn cli_pdf_pcb_default_derives_stack_copper_and_explicit_profiles_stay_verbatim() {
    let (dir, project, s) = bottom_routed_project();
    let (unprofiled, legacy, bottom) = expected_pdfs(&s);

    // Omitted JSON profile -> stack-aware composite with bottom copper.
    let out_default = dir.path().join("default.pdf");
    let r = run_cli_pdf(&project, &out_default, None);
    assert!(r.status.success(), "{r:?}");
    let bytes_default = fs::read(&out_default).unwrap();
    assert_eq!(bytes_default, unprofiled);
    assert_ne!(bytes_default, legacy);

    // Explicit '{}' still resolves to Print::default() top-only layers verbatim.
    let out_empty_json = dir.path().join("empty-json.pdf");
    let r = run_cli_pdf(&project, &out_empty_json, Some("{}"));
    assert!(r.status.success(), "{r:?}");
    assert_eq!(fs::read(&out_empty_json).unwrap(), legacy);

    // Explicit bottom-only profile unchanged.
    let out_bottom = dir.path().join("bottom.pdf");
    let r = run_cli_pdf(
        &project,
        &out_bottom,
        Some(r#"{"layers":["bottom_copper"]}"#),
    );
    assert!(r.status.success(), "{r:?}");
    assert_eq!(fs::read(&out_bottom).unwrap(), bottom);

    // Explicit empty layers fails and writes no PDF.
    let out_bad = dir.path().join("bad.pdf");
    let r = run_cli_pdf(&project, &out_bad, Some(r#"{"layers":[]}"#));
    assert!(
        !r.status.success(),
        "explicit empty layers must fail: {r:?}"
    );
    assert!(!out_bad.exists());
}

type StdoutLines = std::io::Lines<BufReader<std::process::ChildStdout>>;

fn read_response(lines: &mut StdoutLines, id: u64) -> anyhow::Result<Value> {
    loop {
        let line = lines
            .next()
            .ok_or_else(|| anyhow::anyhow!("MCP server closed stdout"))??;
        let msg: Value = serde_json::from_str(&line)?;
        if msg["id"] == json!(id) {
            return Ok(msg);
        }
    }
}

#[test]
fn mcp_documentation_pdf_profile_omission_matches_job_rule_and_keeps_explicit_cases()
-> anyhow::Result<()> {
    let (dir, project, s) = bottom_routed_project();
    let (unprofiled, legacy, bottom) = expected_pdfs(&s);

    let mut child = Command::new(env!("CARGO_BIN_EXE_copperfold"))
        .arg("mcp")
        .arg(&project)
        .env_remove("RUST_MIN_STACK")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut next_id = 1u64;

    let init_id = next_id;
    next_id += 1;
    let init = json!({"jsonrpc":"2.0","id":init_id,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"pdf-test","version":"1"}
    }});
    writeln!(input, "{init}")?;
    let ready = read_response(&mut lines, init_id)?;
    assert!(ready["result"].is_object(), "{ready}");
    let initialized = json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}});
    writeln!(input, "{initialized}")?;

    let get_id = next_id;
    next_id += 1;
    let get_req = json!({"jsonrpc":"2.0","id":get_id,"method":"tools/call","params":{"name":"eda.documentation_get","arguments":{}}});
    writeln!(input, "{get_req}")?;
    let get_msg = read_response(&mut lines, get_id)?;
    assert_eq!(get_msg["result"]["isError"], false, "{get_msg}");
    let rev: Value = get_msg["result"]["structuredContent"]["project_revision"].clone();
    assert!(!rev.is_null(), "{get_msg}");

    let mut pdf_call = |dest: &Path, profile: Option<Value>| -> anyhow::Result<(bool, Value)> {
        let id = next_id;
        next_id += 1;
        let mut args = json!({
            "expected_revision": rev.clone(),
            "source": "pcb",
            "destination": dest.to_string_lossy(),
        });
        if let Some(p) = profile {
            args["profile"] = p;
        }
        let req = json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"eda.documentation_pdf","arguments":args}});
        writeln!(input, "{req}")?;
        loop {
            let line = lines
                .next()
                .ok_or_else(|| anyhow::anyhow!("MCP closed stdout"))??;
            let msg: Value = serde_json::from_str(&line)?;
            if msg["id"] == json!(id) {
                if msg.get("error").is_some_and(|e| !e.is_null()) {
                    return Ok((true, msg));
                }
                let result = msg["result"].clone();
                let is_err = result["isError"].as_bool().unwrap_or(false);
                return Ok((is_err, result));
            }
        }
    };

    // 1. Omitted profile -> stack-aware default with bottom copper.
    let dest_omitted = dir.path().join("mcp-omitted.pdf");
    let (err1, r1) = pdf_call(&dest_omitted, None)?;
    assert!(!err1, "{r1}");
    assert_eq!(fs::read(&dest_omitted).unwrap(), unprofiled);

    // 2. Explicit {} profile -> legacy Print::default() top-only verbatim.
    let dest_empty = dir.path().join("mcp-empty-obj.pdf");
    let (err2, r2) = pdf_call(&dest_empty, Some(json!({})))?;
    assert!(!err2, "{r2}");
    assert_eq!(fs::read(&dest_empty).unwrap(), legacy);

    // 3. Explicit bottom_copper profile unchanged.
    let dest_bottom = dir.path().join("mcp-bottom.pdf");
    let (err3, r3) = pdf_call(&dest_bottom, Some(json!({"layers":["bottom_copper"]})))?;
    assert!(!err3, "{r3}");
    assert_eq!(fs::read(&dest_bottom).unwrap(), bottom);

    // 4. Explicit empty layers -> tool error, no output file.
    let dest_bad = dir.path().join("mcp-bad.pdf");
    let (err4, _) = pdf_call(&dest_bad, Some(json!({"layers":[]})))?;
    assert!(err4, "explicit empty layers must return error");
    assert!(!dest_bad.exists());

    // 5. Explicit profile: null -> type error (must NOT be treated as omitted).
    let dest_null = dir.path().join("mcp-null.pdf");
    let (err5, _) = pdf_call(&dest_null, Some(Value::Null))?;
    assert!(err5, "explicit null profile must return error");
    assert!(!dest_null.exists());

    drop(input);
    assert!(child.wait()?.success());
    Ok(())
}

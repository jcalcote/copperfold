use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

// Exercise the real Tokio stack, including first-use tool schema construction.
#[test]
fn first_tool_call_reads_pcb_on_default_worker_stack() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("power_io.cfproj");
    let fixture = eda_engine::fixture::power_io();
    eda_format::project_io::save_all(&path, &fixture)?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_copperfold"))
        .arg("mcp")
        .arg(&path)
        .env_remove("RUST_MIN_STACK")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}
    }});
    writeln!(input, "{init}")?;
    let ready: Value = serde_json::from_str(&output.next().expect("MCP closed on initialize")?)?;
    assert!(ready["result"].is_object(), "{ready}");
    let initialized = json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}});
    let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
        "name":"eda.document_get","arguments":{"document_id":fixture.pcb.id}
    }});
    writeln!(input, "{initialized}\n{call}")?;
    let response = output.next().transpose()?;
    drop(input);
    assert!(child.wait()?.success());
    let answer: Value = serde_json::from_str(&response.expect("MCP closed before document_get"))?;
    assert_eq!(
        answer["result"]["structuredContent"]["result"]["id"],
        json!(fixture.pcb.id)
    );
    Ok(())
}

#[test]
fn migration_stdio_limits_paths_and_consumes_cli_review() -> anyhow::Result<()> {
    use std::fs;
    let temp = tempfile::tempdir()?;
    for entry in fs::read_dir(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kicad_rules"),
    )? {
        let entry = entry?;
        fs::copy(entry.path(), temp.path().join(entry.file_name()))?;
    }
    let job = temp.path().join("job.json");
    fs::write(
        &job,
        json!({"version":1,"items":[{"source":"Dual.kicad_pro","destination":"New Project"}]})
            .to_string(),
    )?;
    let copperfold = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_copperfold"));
        command.arg("migrate").arg(&job);
        command
    };
    let cli = copperfold().arg("analyze").output()?;
    let review: Value = serde_json::from_slice(&cli.stdout)?;
    assert_eq!(review["ok"], true);
    let mut child = copperfold()
        .arg("mcp")
        .env_remove("RUST_MIN_STACK")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut read = || -> anyhow::Result<Value> {
        Ok(serde_json::from_str(
            &output.next().expect("migration server closed")?,
        )?)
    };
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}})
    )?;
    assert!(read()?["result"].is_object());
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}})
    )?;
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}})
    )?;
    assert_eq!(read()?["result"]["tools"].as_array().unwrap().len(), 2);
    let mut call = |id, name: &str, args: Value| -> anyhow::Result<Value> {
        writeln!(
            input,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}})
        )?;
        Ok(read()?["result"].clone())
    };
    let analysis = call(3, "eda.migration_analyze", json!({}))?;
    assert_eq!(
        analysis["structuredContent"]["fingerprint"],
        review["fingerprint"]
    );
    let invalid = call(
        4,
        "eda.migration_publish",
        json!({"fingerprint":review["fingerprint"],"destination":"Other"}),
    )?;
    assert_eq!(invalid["isError"], true);
    assert!(!temp.path().join("New Project").exists() && !temp.path().join("Other").exists());
    let success = call(
        5,
        "eda.migration_publish",
        json!({"fingerprint":review["fingerprint"]}),
    )?;
    assert_eq!(
        success["structuredContent"]["items"][0]["status"],
        "completed"
    );
    drop(input);
    assert!(child.wait()?.success());
    eda_format::project_io::load_project(&temp.path().join("New Project/Dual.cfproj"))?;
    Ok(())
}

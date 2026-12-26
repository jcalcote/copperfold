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

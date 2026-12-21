use serde_json::{Value, json};
use std::process::Command;

#[test]
fn local_release_reports_occupied_target_in_json_and_exit_status() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("power_io.edaproj");
    eda_format::project_io::save_all(&path, &eda_engine::fixture::power_io()).unwrap();
    let config = json!({"destination":dir.path().join("delivery"),"zip":false,"sources":"Sources","sets":[]});
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_copperfold"))
            .arg("cli")
            .arg(&path)
            .arg("local-release")
            .arg(config.to_string())
            .output()
            .unwrap();
        let response: Value =
            serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"));
        (output.status.success(), response["error_code"].clone())
    };
    assert_eq!(run(), (true, Value::Null));
    assert_eq!(run(), (false, json!("ReleaseFailed")));
}

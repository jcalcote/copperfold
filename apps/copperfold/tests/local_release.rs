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
        (output.status.success(), response)
    };
    let (ok, first) = run();
    assert!(ok && first["error_code"].is_null(), "{first}");
    let (ok, second) = run();
    assert!(!ok && second["error_code"] == "ReleaseFailed", "{second}");
    assert!(
        second["error_message"]
            .as_str()
            .unwrap()
            .contains("already exists"),
        "{second}"
    );
}

#[cfg(unix)]
#[test]
fn staging_through_system_temp_alias_keeps_user_path_checks() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let alias = root.join("alias");
    std::os::unix::fs::symlink(&root, &alias).unwrap();
    let path = root.join("power_io.edaproj");
    let s = eda_format::project_io::load_project(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/power_io_routed/power_io.edaproj"),
    )
    .unwrap();
    eda_format::project_io::save_all(&path, &s).unwrap();
    for parent in [&alias, &root] {
        let config = json!({"destination":parent.join("delivery"),"zip":false,"sources":"Sources",
            "sets":[{"kind":"fabrication","child":"Fab","jobs":[s.output_job.id]}]});
        let output = Command::new(env!("CARGO_BIN_EXE_copperfold"))
            .env("TMPDIR", &alias)
            .arg("cli")
            .arg(&path)
            .arg("local-release")
            .arg(config.to_string())
            .output()
            .unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), parent == &root, "{response}");
        if parent == &alias {
            assert!(
                response["error_message"]
                    .as_str()
                    .unwrap()
                    .contains("symbolic"),
                "{response}"
            );
            assert!(!root.join("delivery").exists());
        }
    }
    assert!(root.join("delivery/Fab/top_copper.gbr").is_file());
}

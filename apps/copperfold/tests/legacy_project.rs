#![cfg(target_os = "linux")]

use eda_format::{
    cfb::{self, Field},
    history,
    project_io::{load_project, save_one},
};
use std::{fs, path::Path, process::Command};

// Keep the refusal and one-document save checks on the ordinary test path,
// even when the earlier Linux release archives are unavailable.
#[test]
fn unsupported_required_field_blocks_legacy_save_and_export() -> anyhow::Result<()> {
    // Run save_one in its own profile so HistoryIndex never reaches the developer's settings.
    if std::env::var_os("COPPERFOLD_TEST_LEGACY_CHILD").is_none() {
        let home = tempfile::tempdir()?;
        let result = Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "unsupported_required_field_blocks_legacy_save_and_export",
            ])
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path().join("config"))
            .env("COPPERFOLD_TEST_LEGACY_CHILD", "1")
            .output()?;
        assert!(result.status.success(), "{result:?}");
        return Ok(());
    }

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/power_io_routed");
    for name in [
        "power_io.edaproj",
        "power_io.edasch",
        "power_io.edapcb",
        "symbols.edaschlib",
        "footprints.edapcblib",
        "fabrication.edaoutjob",
    ] {
        fs::copy(source.join(name), root.join(name))?;
    }
    let manifest = root.join("power_io.edaproj");
    let sheet = root.join("power_io.edasch");
    let board = root.join("power_io.edapcb");
    let original = fs::read(&board)?;
    let before = fs::read(&sheet)?;
    let mut future = cfb::read_bytes(&original)?;
    future.streams.get_mut("Components/Data").unwrap()[0]
        .fields
        .push(Field {
            id: u16::MAX,
            wire_type: 1,
            required: true,
            bytes: vec![1],
        });
    cfb::write(&board, &future)?;
    let damaged = fs::read(&board)?;
    let output = root.join("outputs");
    for action in ["save", "export"] {
        let mut cli = Command::new(env!("CARGO_BIN_EXE_copperfold"));
        cli.arg("cli").arg(&manifest).arg(action);
        if action == "export" {
            cli.arg(&output);
        }
        let result = cli.output()?;
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains("unsupported required field 65535"),
            "{error}"
        );
        assert!(!output.exists());
        assert_eq!(fs::read(&board)?, damaged);
        assert_eq!(fs::read(&sheet)?, before);
    }

    fs::write(&board, &original)?;
    let mut project = load_project(&manifest)?;
    let document = project.schematic.id;
    project.schematic.components[0].value = "Revised".into();
    project.schematic.revision += 1;
    save_one(&manifest, &project, document)?;
    let versions = history::retained_versions(&sheet, document)?;
    assert_eq!(versions.len(), 1);
    assert_eq!(fs::read(&versions[0])?, before);
    assert_eq!(fs::read(&board)?, original);
    assert_eq!(load_project(&manifest)?, project);
    Ok(())
}

use eda_session::{host::Host, owner::SessionMode};
use serde_json::Value;
use std::process::Command;
#[test]
fn active_bom_requires_the_reviewed_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Board.edaproj");
    let s = eda_engine::fixture::project_only("Board");
    eda_format::project_io::save_all(&path, &s).unwrap();
    eda_engine::Engine::new(s)
        .add_bom(&path, "Order", Default::default())
        .unwrap();
    for attached in [false, true] {
        let _owner = attached.then(|| Host::start(&path, SessionMode::Visible).unwrap());
        let cli = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_copperfold"))
                .arg("cli")
                .arg(&path)
                .args(args)
                .output()
                .unwrap()
        };
        let read = || serde_json::from_slice::<Value>(&cli(&["active-bom"]).stdout).unwrap();
        let data = read();
        let revision = data["expected_revision"].to_string();
        let mut settings = data["result"]["active_bom"]["settings"].clone();
        let quantity = if attached { 33 } else { 25 };
        settings["quantity"] = quantity.into();
        let result = cli(&["set-active-bom", &revision, &settings.to_string()]);
        assert!(result.status.success(), "{result:?}");
        settings["quantity"] = 12.into();
        assert!(
            !cli(&["set-active-bom", &revision, &settings.to_string()])
                .status
                .success()
        );
        assert!(
            !cli(&["set-active-bom", &settings.to_string()])
                .status
                .success()
        );
        assert_eq!(
            read()["result"]["active_bom"]["settings"]["quantity"],
            quantity
        );
    }
}

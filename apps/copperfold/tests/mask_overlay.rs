use eda_format::project_io::{load_project, save_all};
use eda_model::Point;
use std::{fs, process::Command};

#[test]
fn overlay_requires_source_and_publishes_only_after_success() {
    let temp = tempfile::tempdir().unwrap();
    let native = temp.path().join("Board.edaproj");
    let source = temp.path().join("source.kicad_pro");
    let folder = temp.path().join("result");
    let mut s = eda_engine::fixture::empty_project("Board");
    s.pcb.board.outline = [(0, 0), (1, 0), (1, 1), (0, 1)]
        .map(|(x, y)| Point::new(x * 4_000_000, y * 4_000_000))
        .to_vec();
    save_all(&native, &s).unwrap();
    fs::write(source.with_extension("kicad_pcb"),"(kicad_pcb (setup (tenting back)) (gr_rect (start 0 0)(end 10.16 10.16)(layer Edge.Cuts)))").unwrap();
    let run = |mut command: Command| {
        command
            .args(["project", "import-kicad-masks"])
            .current_dir(temp.path())
            .args(["Board.edaproj", "source.kicad_pro", "result"])
            .output()
            .unwrap()
    };
    let bin = env!("CARGO_BIN_EXE_copperfold");
    let missing = run(Command::new(bin));
    assert!(!missing.status.success() && missing.stdout.is_empty() && !folder.exists());
    fs::write(&source, "{}").unwrap();
    #[cfg(target_os = "linux")]
    {
        // Force EFBIG during serialization without changing the test runner.
        let mut limited = Command::new("sh");
        limited.args(["-c", r#"trap '' XFSZ; ulimit -f 1; exec "$@""#, "sh", bin]);
        let failed = run(limited);
        assert!(
            !failed.status.success() && failed.stdout.is_empty() && !folder.exists(),
            "{failed:?}"
        );
    }
    fs::create_dir(&folder).unwrap();
    let exists = run(Command::new(bin));
    assert!(!exists.status.success() && exists.stdout.is_empty());
    fs::remove_dir(&folder).unwrap();
    let ok = run(Command::new(bin));
    assert!(ok.status.success(), "{ok:?}");
    let saved = load_project(&folder.join("Board.edaproj")).unwrap();
    assert_eq!(saved.pcb.board.via_tenting, [false, true]);
    assert_eq!(load_project(&native).unwrap().pcb, s.pcb);
}

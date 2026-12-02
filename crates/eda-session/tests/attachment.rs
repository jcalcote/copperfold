use eda_engine::{Command, Coordinate, fixture};
use eda_format::project_io::save_all;
use eda_model::{Id, Unit};
use eda_session::host::Host;
use eda_session::ipc::{Client, Operation};
use eda_session::owner::{OwnerError, SessionMode};

#[test]
fn one_owner_and_stale_client_edit() {
    let folder = std::env::temp_dir().join(format!("eda-session-{}", Id::new_v4()));
    let manifest = folder.join("power_io.edaproj");
    let state = fixture::power_io();
    save_all(&manifest, &state).expect("fixture save");
    let host = Host::start(&manifest, SessionMode::Background).expect("start host");
    assert!(matches!(
        Host::start(&manifest, SessionMode::Visible),
        Err(eda_session::host::HostError::Owner(
            OwnerError::AlreadyOwned
        ))
    ));
    let client = Client::attach(&manifest).expect("attach");
    let first = client.request(Operation::ProjectGet).expect("project get");
    assert_eq!(first.project_revision.session_id, host.record.session_id);
    let expected = first.project_revision;
    let result = client
        .execute(
            expected,
            Command::PlaceNetLabel {
                sheet_id: state.schematic.sheets[0].id,
                position: Coordinate {
                    x: "1".into(),
                    y: "1".into(),
                    unit: Unit::Millimeter,
                },
                name: "TEST".into(),
            },
        )
        .expect("first edit");
    assert!(result.error_code.is_none());
    let stale = client
        .execute(
            expected,
            Command::PlaceNetLabel {
                sheet_id: state.schematic.sheets[0].id,
                position: Coordinate {
                    x: "2".into(),
                    y: "1".into(),
                    unit: Unit::Millimeter,
                },
                name: "STALE".into(),
            },
        )
        .expect("stale response");
    assert!(stale.error_code.is_some());
    assert_eq!(
        client.snapshot().expect("snapshot").schematic.labels.len(),
        state.schematic.labels.len() + 1
    );
    client.request(Operation::SaveAll).expect("save");
    drop(host);
    std::fs::remove_dir_all(folder).expect("cleanup");
}

mod library;
mod palette;
mod surface;
mod symbol_art;
use anyhow::Result;
use eda_session::host::{Host, HostError};
use eda_session::ipc::{Client, Operation};
use eda_session::owner::{OwnerError, SessionMode};
use std::path::Path;

fn open_visible(
    source: &Path,
    confirm: impl FnOnce(ui::salvage::Report, &Path) -> Option<String>,
) -> Result<Option<(Client, Option<Host>)>> {
    let mut path = source.canonicalize()?;
    let origin = eda_engine::undo::Origin::Desktop;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let host = loop {
        match if ui::manage_missing() {
            Host::prepare_repairable(&path)
        } else {
            Host::prepare_visible(&path)
        } {
            Ok(host) => break host,
            Err(HostError::Owner(OwnerError::AlreadyOwned)) => {
                // An exiting owner can still hold the file lock after dropping its listener.
                let attached = Client::attach_as(&path, origin).and_then(|client| {
                    if let Some(message) = client.request(Operation::ProjectGet)?.error_message {
                        return Err(eda_session::ipc::ClientError::Rejected(message));
                    }
                    Ok(client)
                });
                match attached {
                    Ok(client) if client.record.mode == SessionMode::Visible => {
                        anyhow::ensure!(
                            client.record.manifest_path == path,
                            "Selected project changed. Select it again."
                        );
                        return Ok(Some((client, None)));
                    }
                    Ok(_) => anyhow::bail!("Project is owned by a background session"),
                    Err(error) if std::time::Instant::now() >= deadline => return Err(error.into()),
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                }
            }
            Err(error @ HostError::Owner(OwnerError::Format(_))) => {
                let recovery = ui::salvage::Recovery::new(&path)?;
                let mut report = recovery.report();
                if report.candidates.is_empty() {
                    anyhow::bail!(
                        "{error}. No usable recovery candidate. {}",
                        report.diagnostics.join("\n")
                    )
                }
                report.diagnostics.insert(0, error.to_string());
                let parent = path
                    .parent()
                    .and_then(Path::parent)
                    .ok_or_else(|| anyhow::anyhow!("Missing parent folder"))?;
                let folder = parent.join(format!("recovered-{}", eda_model::Id::new_v4().simple()));
                let anchor = same_file::Handle::from_path(parent)?;
                let Some(token) = confirm(report, &folder.join(path.file_name().unwrap())) else {
                    return Ok(None);
                };
                anyhow::ensure!(
                    same_file::Handle::from_path(parent)? == anchor,
                    "Destination parent changed. Review again."
                );
                path = recovery.extract(&folder, Some(&token))?;
                break Host::prepare_visible(&path).map_err(|e| {
                    anyhow::anyhow!("Recovered {}. Could not open: {e}", path.display())
                })?;
            }
            Err(error) => return Err(error.into()),
        }
    };
    let client = Client::attach_as(&path, origin)?;
    anyhow::ensure!(
        client.record.manifest_path == path && host.record.session_id == client.record.session_id,
        "Selected project changed. Select it again."
    );
    Ok(Some((client, Some(host))))
}

// Only lend the parent handles to synchronous pickers during this frame.
// No handles survive a window close or an editor/session replacement.
scoped_tls::scoped_thread_local!(static PICKER: rfd::FileDialog);
fn file_dialog() -> rfd::FileDialog {
    if PICKER.is_set() {
        PICKER.with(Clone::clone)
    } else {
        rfd::FileDialog::new()
    }
}

pub(super) fn pick_project(directory: Option<&Path>) -> Option<std::path::PathBuf> {
    let mut dialog = file_dialog()
        .set_title("Open Copperfold Project")
        .add_filter("Copperfold project", &eda_format::native::PROJECT.0);
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    dialog.pick_file()
}

pub fn choose_and_open() -> Result<()> {
    run_window(Box::new(ui::startup::Startup::default()))
}

pub fn run(path: &Path) -> Result<()> {
    let path = if path.is_relative()
        && path
            .extension()
            .is_some_and(|ext| eda_format::native::PROJECT.matches(ext))
    {
        eda_format::history::publication_path(path)?
    } else {
        path.to_owned()
    };
    run_window(Box::new(ui::startup::Startup::opening(path)))
}

pub fn run_bound(client: Client, host: Option<Host>) -> Result<()> {
    run_window(Box::new(ui::startup::Startup::bound(client, host)))
}

fn run_window(app: Box<dyn eframe::App>) -> Result<()> {
    ui::manage_missing();
    let options = eframe::NativeOptions {
        viewport: surface::native_window()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Copperfold",
        options,
        Box::new(move |context| {
            surface::install(&context.egui_ctx);
            Ok(app)
        }),
    )
    .map_err(|error| anyhow::anyhow!(error.to_string()))
}

pub(crate) mod ui;

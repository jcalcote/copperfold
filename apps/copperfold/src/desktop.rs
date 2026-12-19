mod library;
mod palette;
mod surface;
mod symbol_art;
use anyhow::Result;
use eda_session::host::{Host, HostError};
use eda_session::ipc::{Client, Operation};
use eda_session::owner::{OwnerError, SessionMode};
use std::path::Path;

fn open_visible(source: &Path) -> Result<Option<(Client, Option<Host>)>> {
    let mut path = source.canonicalize()?;
    let origin = eda_engine::undo::Origin::Desktop;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let host = loop {
        match Host::start(&path, SessionMode::Visible) {
            Ok(host) => break host,
            Err(HostError::Owner(OwnerError::AlreadyOwned)) => {
                // An exiting owner can still hold the file lock after dropping its listener.
                let attached = Client::attach_as(&path, origin).and_then(|client| {
                    client.request(Operation::ProjectGet)?;
                    Ok(client)
                });
                match attached {
                    Ok(client) if client.record.mode == SessionMode::Visible => {
                        return Ok(Some((client, None)));
                    }
                    Ok(_) => anyhow::bail!("Project is owned by a background session"),
                    Err(error) if std::time::Instant::now() >= deadline => return Err(error.into()),
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                }
            }
            Err(HostError::Owner(OwnerError::Format(
                eda_format::FormatError::InterruptedSave(_),
            ))) => {
                let _lock = eda_session::owner::lock_project(&path)?;
                let items =
                    eda_format::project_io::inspect_save_intent(&path)?.ok_or_else(|| {
                        anyhow::anyhow!("Recovery state changed. Reopen the project.")
                    })?;
                let rows = items
                    .iter()
                    .map(|i| {
                        format!(
                            "{}  ({}; intended revision {})",
                            i.path, i.state, i.target_revision
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let project_dir = path.parent().expect("canonical project directory");
                let parent = project_dir.parent().unwrap_or(project_dir);
                let folder = parent.join(format!(
                    "{}-recovered-{}",
                    path.file_stem().unwrap().to_string_lossy(),
                    eda_model::Id::new_v4().simple()
                ));
                let answer = rfd::MessageDialog::new()
                    .set_title("Interrupted Save All")
                    .set_description(format!(
                        "{rows}\n\nOpen a copy of the project as it was before Save All?\n\n{}",
                        folder.display()
                    ))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show();
                if answer != rfd::MessageDialogResult::Yes {
                    return Ok(None);
                }
                eda_format::project_io::recover_prior_copy(&path, &folder)?;
                path = folder.join(path.file_name().expect("project filename"));
                break Host::start(&path, SessionMode::Visible)?;
            }
            Err(error) => return Err(error.into()),
        }
    };
    let client = Client::attach_as(&path, origin)?;
    Ok(Some((client, Some(host))))
}

pub(super) fn pick_project(directory: Option<&Path>) -> Option<std::path::PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title("Open Copperfold Project")
        .add_filter("Copperfold project", &["edaproj"]);
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    dialog.pick_file()
}

pub fn choose_and_open() -> Result<()> {
    run_window(Box::new(ui::startup::Startup::default()))
}

pub fn run(path: &Path) -> Result<()> {
    let Some((client, host)) = open_visible(path)? else {
        return Ok(());
    };
    run_window(Box::new(ui::startup::Startup::with_editor(
        ui::DesktopApp::new(client, host),
    )))
}

fn run_window(app: Box<dyn eframe::App>) -> Result<()> {
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/copperfold-256.png"))?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("Copperfold") // Matches the Linux Copperfold.desktop entry.
            .with_icon(icon)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native("Copperfold", options, Box::new(move |_context| Ok(app)))
        .map_err(|error| anyhow::anyhow!(error.to_string()))
}

mod ui;

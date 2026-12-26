//! Keep one checked request in flight and suppress editor gestures and
//! synchronous revision polls until the owner replies.
use super::*;
use eda_session::ipc::{ClientError, Response};

type Reply = Result<Response, ClientError>;
type Complete = Box<dyn FnOnce(&mut DesktopApp, Reply) + Send>;

pub(super) struct Pending {
    start: Instant,
    name: &'static str,
    worker: std::thread::JoinHandle<Reply>,
    complete: Complete,
}
impl DesktopApp {
    pub(super) fn production(
        &mut self,
        name: &'static str,
        operation: Operation,
        complete: impl FnOnce(&mut Self, Reply) + Send + 'static,
    ) {
        if self.production.is_some() {
            return;
        }
        let client = self.client.clone();
        self.production = Some(Pending {
            start: Instant::now(),
            name,
            worker: std::thread::spawn(move || client.request(operation)),
            complete: Box::new(complete),
        });
    }

    pub(super) fn production_dialog(&mut self, ctx: &egui::Context) -> bool {
        let Some(pending) = &self.production else {
            return false;
        };
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if pending.worker.is_finished() {
            let pending = self.production.take().unwrap();
            let reply = pending.worker.join().unwrap_or_else(|_| {
                Err(ClientError::Rejected(
                    "Outcome unknown. Inspect operation status and output before retrying.".into(),
                ))
            });
            (pending.complete)(self, reply);
            ctx.request_repaint();
            return true;
        }
        surface::dialog(ctx, "production-progress").show(ctx, |ui| {
            ui.heading(pending.name);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!(
                    "Waiting for owner · {} s",
                    pending.start.elapsed().as_secs()
                ));
            });
            if let Some(revision) = self.revision {
                ui.label(format!(
                    "{} · revision {}",
                    self.client.record.manifest_path.display(),
                    revision.sequence
                ));
            }
        });
        ctx.request_repaint_after(Duration::from_millis(100));
        true
    }
}

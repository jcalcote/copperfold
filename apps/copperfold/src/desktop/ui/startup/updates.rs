//! One shared surface for the empty desktop, loose documents and projects.
use super::*;
use crate::update::{self, Info, Progress, Ready, TARGET, VERSION, feed::Offer};
use std::{
    sync::{Arc, atomic::Ordering},
    thread::JoinHandle,
    time::Duration,
};

#[derive(Clone, Copy, Default)]
enum Request {
    #[default]
    Check,
    Install,
    Manage,
}
fn key() -> egui::Id {
    egui::Id::unique("installation action")
}
fn request(ui: &mut egui::Ui, r: Request) {
    ui.data_mut(|d| d.insert_temp(key(), r));
    ui.ctx().request_repaint();
}
pub(super) fn install(ui: &mut egui::Ui) {
    request(ui, Request::Install)
}
pub(in crate::desktop::ui) fn help(ui: &mut egui::Ui) {
    ui.menu_button("Help", items);
}
pub(in crate::desktop::ui) fn items(ui: &mut egui::Ui) {
    for (label, r) in [
        ("Check for Updates…", Request::Check),
        ("Install Copperfold…", Request::Install),
        ("Installation & Recovery…", Request::Manage),
    ] {
        if ui.button((surface::gutter(""), label)).clicked() {
            request(ui, r);
            ui.close();
        }
    }
    ui.weak(format!("Copperfold {VERSION}"));
}
enum Page {
    Available(Offer),
    Install,
    Ready(Box<Ready>),
    Manage(Box<Info>),
    Remove,
    Checked,
    Installed,
    Removed,
    Switched(Box<Info>, Option<String>),
    Error(String),
    LocalError(&'static str, String),
}
impl Page {
    fn local_error(heading: &'static str, error: anyhow::Error) -> Self {
        Self::LocalError(heading, format!("{error:#}"))
    }
    fn dismiss_label(&self) -> &'static str {
        use Page::*;
        match self {
            Available(_) | Install | Ready(_) | Remove => "Cancel",
            Installed | Removed | Switched(..) | Checked => "Done",
            Manage(_) | LocalError(..) | Error(_) => "Close",
        }
    }
    fn action(&self) -> &'static str {
        use Page::*;
        match self {
            Available(_) => "Update now",
            Install => "Install for me",
            Ready(r) if r.version() == VERSION => "Finish installation",
            Ready(_) => "Restart now",
            Manage(state) | Switched(state, _) if state.rolled_back.is_some() => "Restore…",
            Manage(_) | Switched(..) => "Roll back…",
            Remove => "Remove previous version",
            Error(_) => "Retry",
            Checked => "Check again",
            Installed | Removed | LocalError(..) => "Back to Installation & Recovery",
        }
    }
}
struct Job {
    work: Option<JoinHandle<Result<Option<Page>>>>,
    progress: Arc<Progress>,
    silent: bool,
    size: Option<u64>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Ordering::Relaxed)
    }
}

#[derive(Default)]
pub(super) struct Controller {
    started: bool,
    pub(super) portable: bool,
    job: Option<Box<Job>>,
    page: Option<Page>,
    focus: bool,
    showing: bool,
}
fn destination() -> String {
    update::stable_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|e| e.to_string())
}
fn manage() -> Page {
    match update::info() {
        Ok(state) => Page::Manage(Box::new(state)),
        Err(error) => Page::local_error("Cannot read installation", error),
    }
}
impl Controller {
    fn show(&mut self, page: Option<Page>) {
        self.page = page;
        self.focus = true;
        self.showing = false;
    }
    fn start(
        &mut self,
        silent: bool,
        size: Option<u64>,
        task: impl FnOnce(&Progress) -> Result<Option<Page>> + Send + 'static,
    ) {
        let progress = Arc::new(Progress::default());
        let job = progress.clone();
        self.show(None);
        self.job = Some(Box::new(Job {
            progress,
            work: Some(std::thread::spawn(move || task(&job))),
            silent,
            size,
        }));
    }
    fn check(&mut self, silent: bool) {
        if let Some(job) = &mut self.job {
            job.silent &= silent;
            return;
        }
        self.start(silent, None, |p| {
            let result = update::feed::check(p)?;
            if !p.cancel.load(Ordering::Relaxed) {
                update::checked()
            }
            Ok(Some(match result {
                Some(offer) => Page::Available(offer),
                None => Page::Checked,
            }))
        });
    }
    // The compositor may deliver either a viewport close or the key itself.
    // Consume both before polling the worker or dispatching editor shortcuts.
    // Still render the desktop, including any independent save or edit modal.
    fn dismiss_on_close(&mut self, ui: &egui::Ui) -> bool {
        let alt_f4 = free::exact_key(ui, egui::Key::F4, |m| m.alt && !m.ctrl && !m.shift);
        let close = ui.input_mut(|i| {
            let raw = &mut i.raw;
            let viewport = raw.viewports.get_mut(&raw.viewport_id).unwrap();
            let close = viewport.close_requested();
            viewport
                .events
                .retain(|event| *event != egui::ViewportEvent::Close);
            close
        });
        if close {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose)
        }
        if alt_f4 || close {
            self.job = None;
            self.show(None);
            ui.ctx().request_repaint();
            return true;
        }
        false
    }
    fn poll(&mut self, ui: &mut egui::Ui, available: bool) {
        if self.job.as_ref().is_some_and(|j| !j.silent) && self.dismiss_on_close(ui) {
            return;
        }
        if let Some(r) = ui.data_mut(|d| d.remove_temp::<Request>(key())) {
            if !matches!(r, Request::Check) && self.job.as_ref().is_some_and(|j| j.silent) {
                self.job = None;
            }
            if let Some(job) = &mut self.job {
                job.silent = false
            } else {
                match r {
                    Request::Check => self.check(false),
                    Request::Install => {
                        let page = if self.portable {
                            Page::Install
                        } else {
                            Page::LocalError("Cannot install this copy","Use a complete extracted release to install. If already installed, open Installation & Recovery.".into())
                        };
                        self.show(Some(page));
                    }
                    Request::Manage => self.show(Some(manage())),
                }
            }
        }
        if self
            .job
            .as_ref()
            .is_some_and(|j| j.work.as_ref().unwrap().is_finished())
        {
            let mut j = self.job.take().unwrap();
            let result = j
                .work
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Update worker stopped")));
            let page = result.unwrap_or_else(|e| Some(Page::Error(format!("{e:#}"))));
            if !j.silent
                || matches!(&page, Some(Page::Available(o)) if !update::info().is_ok_and(|i| i.rolled_back.as_ref()==Some(&o.version)))
            {
                self.show(page);
                ui.ctx().request_repaint();
            }
        }
        let Some(job) = &self.job else { return };
        ui.ctx().request_repaint_after(Duration::from_millis(100));
        if job.silent {
            return;
        }
        let mut cancel = available && free::exact_key(ui, egui::Key::Escape, |_| true);
        egui::Panel::top("download update").show(ui, |ui| {
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.strong("Installation & Updates");
                match job.size {
                    Some(n) if n > 0 => {
                        let done = job.progress.bytes.load(Ordering::Relaxed);
                        ui.label(if done == 0 {
                            "Preparing installation…"
                        } else if done < n {
                            "Downloading Copperfold…"
                        } else {
                            "Verifying package…"
                        });
                        ui.add(
                            egui::ProgressBar::new(done as f32 / n as f32)
                                .desired_width(200.)
                                .show_percentage(),
                        );
                        ui.label(format!(
                            "{:.1} / {:.1} MiB",
                            done as f64 / 1048576.,
                            n as f64 / 1048576.
                        ));
                    }
                    Some(_) => {
                        ui.label("Checking installation files…");
                    }
                    None => {
                        ui.label("Checking GitHub for updates…");
                    }
                }
                let safe = ui.button("Cancel");
                if self.focus && available {
                    safe.request_focus();
                    self.focus = false;
                }
                cancel |= safe.clicked();
            });
            ui.add_space(4.);
        });
        if cancel {
            self.job = None;
            ui.ctx().request_repaint();
        }
    }
    fn details(page: &Page, ui: &mut egui::Ui, portable: bool) -> (bool, bool) {
        use Page::*;
        let mut enabled = true;
        let mut previous = false;
        egui::Grid::new("versions")
            .min_col_width(118.)
            .show(ui, |ui| {
                ui.label("Installed version");
                ui.strong(VERSION);
                ui.end_row();
                if let Available(offer) = page {
                    ui.label("Available version");
                    ui.strong(format!(
                        "{}   ·   {:.1} MiB",
                        offer.version,
                        offer.size as f64 / 1048576.
                    ));
                    ui.end_row();
                }
                if let Ready(r) = page {
                    ui.label("Ready to launch");
                    ui.strong(r.version());
                    ui.end_row();
                }
                ui.label("Platform");
                ui.label(TARGET);
                ui.end_row();
            });
        ui.add_space(6.);
        ui.label(format!("Installation   ·   {}", destination()));
        ui.separator();
        match page {
            Available(offer) => {
                ui.strong("Release notes");
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("release notes")
                        .max_height(115.)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(if offer.notes.is_empty() {
                                    "No release notes provided."
                                } else {
                                    &offer.notes
                                })
                                .wrap(),
                            );
                        });
                });
                enabled = update::packaged();
                if !enabled {
                    ui.label("Development build. Install a complete release manually.");
                }
            }
            Install => {
                ui.label("Register a complete copy for your user account. Your current session stays open.");
            }
            Ready(r) => {
                ui.strong(if r.version() == VERSION {
                    "Ready to install"
                } else {
                    "Verified and ready to restart"
                });
            }
            Manage(state) | Switched(state, _) => {
                if !state.recovery.is_empty() {
                    ui.strong(&state.recovery);
                } else if let Switched(_, warning) = page {
                    ui.strong("Version switch complete");
                    if let Some(warning) = warning {
                        ui.label(warning);
                    }
                }
                for (label, copy) in [
                    ("Active", state.current.as_ref()),
                    ("Previous", state.previous.as_ref()),
                ] {
                    if let Some(c) = copy {
                        ui.strong(format!("{label}   ·   {}", c.version));
                        if let Ok(p) = c.exe() {
                            ui.label(p.display().to_string());
                        }
                    }
                }
                enabled = state.running() && state.previous.is_some();
                previous = enabled;
                if enabled && state.rolled_back.is_some() {
                    ui.label("Restore the retained newer application. Projects and settings stay unchanged.");
                } else if enabled {
                    ui.label("Rollback keeps projects and settings unchanged. Older versions may require compatible file formats.");
                } else if state.current.is_none() {
                    ui.label("No managed installation. Use Help > Install Copperfold…");
                } else if !state.running() {
                    ui.label("Start the active installation to manage retained versions.");
                } else {
                    ui.label("No previous version retained.");
                }
            }
            Remove => {
                ui.label("Remove the previous managed copy? Any additional or changed files will prevent removal. Settings and portable copies stay in place.");
            }
            LocalError(heading, message) => {
                ui.strong(*heading);
                ui.label(message);
            }
            Error(s) => {
                ui.strong("Update unavailable");
                ui.label(s);
            }
            Checked => {
                ui.label("No newer stable version is available.");
            }
            Installed => {
                ui.strong("Installation complete");
                ui.label("Launch the registered application for future updates.");
            }
            Removed => {
                ui.strong("Previous version removed");
                ui.label("The active version and settings are unchanged.");
            }
        }
        if matches!(page, Available(_) | Install) && portable {
            ui.label(
                "Installs for this user. Portable files and shortcuts still run the original copy.",
            );
        }
        if matches!(page, Available(_)) || matches!(page,Ready(r) if r.version()!=VERSION) {
            ui.label("The previous version stays available for rollback.");
            ui.label("Confirm restart to review unsaved changes and reopen your workspace.");
        }
        (enabled, previous)
    }
    fn dialog(&mut self, ui: &mut egui::Ui) -> Option<update::Restart> {
        use Page::*;
        let page = self.page.as_ref().unwrap();
        let ctx = ui.ctx();
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let (mut primary, mut refresh, mut remove) = (false, false, false);
        let action = page.action();
        let dialog = match page {
            Available(_) => "Update available",
            Ready(_) => "Installation ready",
            Manage(_) => "Manage installation",
            Switched(..) => "Version switch complete",
            Installed => "Installation complete",
            Removed => "Previous version removed",
            Remove => "Confirm removal",
            _ => "Copperfold installation",
        };
        let modal = surface::dialog(ctx, dialog).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 60.).clamp(280., 570.));
            ui.horizontal(|ui| {
                ui.heading("Copperfold");
                ui.label("Installation & Updates");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancel |= ui.button("×").on_hover_text("Close").clicked();
                    if matches!(page, Available(_) | Manage(_) | Switched(..)) {
                        refresh = ui.button("Refresh").clicked();
                    }
                });
            });
            ui.separator();
            let mut enabled = true;
            let mut previous = false;
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 155.).max(120.))
                .show(ui, |ui| {
                    (enabled, previous) = Self::details(page, ui, self.portable);
                    if !matches!(page, LocalError(..) | Installed | Removed) {
                        ui.add_space(5.);
                        ui.label("To check later, choose Help > Check for Updates…");
                        ui.hyperlink_to(
                            "Manual downloads on GitHub",
                            "https://github.com/jcalcote/copperfold/releases/latest",
                        );
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let safe = ui.button(page.dismiss_label());
                    if self.focus {
                        safe.request_focus()
                    }
                    cancel |= safe.clicked();
                    if enabled {
                        primary = ui.button(action).clicked();
                    }
                    if previous {
                        remove = ui.button("Remove…").clicked();
                    }
                })
            });
        });
        self.focus = false;
        self.showing = true;
        if cancel || modal.should_close() {
            self.show(None);
        } else if refresh {
            self.check(false)
        } else if remove {
            self.show(Some(Remove))
        } else if primary {
            let page = self.page.take().unwrap();
            self.show(None);
            match page {
                Available(offer) => self.start(false, Some(offer.size), move |p| {
                    Ok(Some(Ready(Box::new(update::prepare(Some(offer), p)?))))
                }),
                Install => self.start(false, Some(0), |p| {
                    Ok(Some(match update::prepare(None, p) {
                        Ok(ready) => Ready(Box::new(ready)),
                        Err(e) => Page::local_error("Cannot prepare installation", e),
                    }))
                }),
                Ready(r) if r.version() == VERSION => {
                    let result = match r.install_only() {
                        Ok(()) => {
                            self.portable = false;
                            Installed
                        }
                        Err(e) => Page::local_error("Installation failed", e),
                    };
                    self.show(Some(result));
                }
                Ready(r) => match r.reserve() {
                    Ok(restart) => return Some(restart),
                    Err(e) => self.show(Some(Page::local_error("Cannot restart", e))),
                },
                Manage(_) | Switched(..) => self.start(false, Some(0), |_| {
                    Ok(Some(match update::rollback() {
                        Ok(ready) => Ready(Box::new(ready)),
                        Err(e) => Page::local_error("Cannot switch versions", e),
                    }))
                }),
                Remove => self.show(Some(removal_result(update::remove()))),
                Installed | Removed | LocalError(..) => self.show(Some(manage())),
                Checked | Error(_) => self.check(false),
            }
        }
        None
    }
}
fn removal_result(result: Result<()>) -> Page {
    match result {
        Ok(()) => Page::Removed,
        Err(e) => Page::local_error("Cannot remove previous version", e),
    }
}
impl Startup {
    fn show_activation(&mut self, active: Info, reopened: Result<()>) {
        let warning = reopened
            .err()
            .map(|e| format!("Copperfold started. Could not reopen the entire workspace: {e:#}"));
        if let Some(message) = &warning {
            self.feedback(message.clone());
        }
        self.updates
            .show(Some(Page::Switched(Box::new(active), warning)));
    }
    pub(super) fn update_frame(&mut self, ui: &mut egui::Ui) -> bool {
        let ctx = ui.ctx().clone();
        if !self.updates.started && self.opening.is_none() {
            self.updates.started = true;
            let packaged = update::packaged();
            let state = update::info().unwrap_or_default();
            self.updates.portable = packaged && state.current.is_none();
            if let Some(id) = update::take_attempt() {
                self.initialized = true;
                let Ok(active) = Preferences::load().and_then(|_| update::acknowledge(id)) else {
                    self.exited = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return true;
                };
                let reopened = self.reopen_after_update();
                self.show_activation(active, reopened);
            } else if packaged
                && !self.bound
                && self.editor.as_ref().is_none_or(|app| app._host.is_some())
            {
                if !state.recovery.is_empty() {
                    let _ = update::dismiss_recovery();
                    self.updates.show(Some(Page::Manage(Box::new(state))))
                } else if Preferences::load().is_ok_and(|p| p.updates.scheduled()) {
                    self.updates.check(true)
                }
            }
        }
        let available = self.opening.is_none()
            && self.batch.is_none()
            && self.picker.is_none()
            && !self.creating
            && self.preferences.is_none()
            && !self.import_wizard.open
            && !ctx.text_edit_focused()
            && !ctx.input(|i| i.pointer.any_down())
            && ctx.memory(|m| m.top_modal_layer().is_none())
            && !egui::Popup::is_any_open(&ctx)
            && self.editor.as_ref().map_or_else(
                || {
                    !self.files.gesture()
                        && self.files.review.is_none()
                        && !self.files.workspace.recent
                },
                |a| {
                    a.can_open_files(ui)
                        && a.group.review.is_none()
                        && !a.free.workspace.recent
                        && a.editors().all(|editor| {
                            editor.finished_edits().is_ok()
                                && !editor
                                    .label_draft
                                    .as_ref()
                                    .is_some_and(|d| d.pending_edit())
                        })
                        && !a.list_pending()
                },
            );
        self.updates.poll(ui, available);
        if self.updates.page.is_none() {
            return false;
        }
        if (available || self.updates.showing || matches!(self.updates.page, Some(Page::Ready(_))))
            && self.updates.dismiss_on_close(ui)
        {
            return false;
        }
        if !available && !self.updates.showing {
            if matches!(self.updates.page, Some(Page::Ready(_)))
                && !ctx.input(|i| i.pointer.any_down())
            {
                egui::Panel::bottom("update waiting").show(ui,|ui|{
                    ui.label("Update ready. Finish your current command or close the dialog to review restart.");
                });
            }
            ctx.request_repaint_after(Duration::from_millis(250));
            return false;
        }
        if let Some(restart) = self.updates.dialog(ui) {
            self.restart = Some(restart);
            if let Some(a) = &mut self.editor {
                a.begin_group_review(&ctx, Scope::Exit);
            } else {
                let ids = self
                    .files
                    .views()
                    .filter_map(|v| {
                        if let super::super::EditorView::Free(id) = v {
                            Some(id)
                        } else {
                            None
                        }
                    })
                    .collect();
                if !self.files.close_selection(ids, true) {
                    self.files.exit_layout = Some(Layout::capture(None, &self.files, &self.nav));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            ctx.request_repaint();
        }
        ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
        ui.disable();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, RawInput, ViewportCommand, ViewportEvent};

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            physical_key: None,
        }
    }
    #[test]
    fn close_during_visible_work_cancels_only_the_worker_and_keeps_drawing() {
        for (shortcut, native, modal) in [
            (true, false, false),
            (false, true, false),
            (true, true, true),
            (true, false, true),
        ] {
            let mut app = Startup::default();
            app.updates.started = true;
            app.creating = modal;
            // Even a completion waiting to be collected must not win a race with close.
            app.updates
                .start(false, Some(100), |_| Ok(Some(Page::Checked)));
            let progress = app.updates.job.as_ref().unwrap().progress.clone();
            progress.bytes.store(31, Ordering::Relaxed);
            let mut input = RawInput::default();
            if shortcut {
                input.events.push(press(Key::F4, Modifiers::ALT));
            }
            if native {
                input
                    .viewports
                    .get_mut(&input.viewport_id)
                    .unwrap()
                    .events
                    .push(ViewportEvent::Close);
            }
            let mut output = egui::Context::default().run_ui(input, |ui| {
                assert!(!app.update_frame(ui), "editor draw skipped");
                assert!(!ui.input(|i| i.viewport().close_requested()));
                assert!(!free::exact_key(ui, Key::F4, |m| m.alt
                    && !m.ctrl
                    && !m.shift));
                ui.label("editor");
            });
            output.textures_delta.clear();
            assert_eq!(
                output.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .iter()
                    .any(|c| matches!(c, ViewportCommand::CancelClose)),
                native
            );
            assert_eq!(app.creating, modal);
            assert!(progress.cancel.load(Ordering::Relaxed));
            assert!(app.updates.job.is_none() && app.updates.page.is_none());
            assert!(!app.exited && app.restart.is_none());
        }
    }

    #[test]
    fn silent_checks_leave_exit_to_the_editor_and_visible_dialog_consumes_it() {
        for visible in [false, true] {
            let mut app = Startup::default();
            app.updates.started = true;
            if visible {
                app.updates.show(Some(Page::Install));
            } else {
                app.updates.start(true, None, |_| Ok(None));
            }
            let input = RawInput {
                events: vec![press(Key::F4, Modifiers::ALT)],
                ..Default::default()
            };
            let mut output = egui::Context::default().run_ui(input, |ui| {
                assert!(!app.update_frame(ui));
                assert_eq!(free::exact_key(ui, Key::F4, |m| m.alt), !visible);
            });
            output.textures_delta.clear();
            assert!(app.updates.page.is_none());
        }
    }

    fn frame(app: &mut Startup, ctx: &egui::Context, input: RawInput) {
        let mut output = ctx.run_ui(input, |ui| {
            assert!(!app.update_frame(ui));
            assert!(!ui.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Enter)));
            ui.label("editor");
        });
        output.textures_delta.clear();
        assert!(!app.exited && app.restart.is_none() && app.updates.job.is_none());
    }

    #[test]
    fn default_action_dismisses_after_each_transition() {
        let mut recovery = Info::default();
        recovery.recovery = "Update interrupted".into();
        assert_eq!(Page::Checked.action(), "Check again");
        for (page, label) in [
            (Page::Checked, "Done"),
            (Page::Installed, "Done"),
            (removal_result(Ok(())), "Done"),
            (Page::Manage(Box::new(recovery)), "Close"),
            (Page::Error("Offline".into()), "Close"),
            (
                Page::local_error("Cannot restart", anyhow::anyhow!("Busy")),
                "Close",
            ),
            (Page::Install, "Cancel"),
            (Page::Remove, "Cancel"),
        ] {
            assert_eq!(page.dismiss_label(), label);
            let mut app = Startup::default();
            app.updates.started = true;
            let ctx = egui::Context::default();
            app.updates.show(Some(page));
            frame(&mut app, &ctx, RawInput::default());
            assert!(app.updates.showing && ctx.memory(|m| m.focused().is_some()));
            frame(
                &mut app,
                &ctx,
                RawInput {
                    events: vec![press(Key::Enter, Modifiers::NONE)],
                    ..Default::default()
                },
            );
            assert!(app.updates.page.is_none(), "{label} should dismiss");
        }
    }

    #[test]
    fn partial_workspace_preserves_activation_and_recovery() {
        for key in [Some(Key::Enter), Some(Key::Escape), None] {
            let mut app = Startup::default();
            app.updates.started = true;
            let mut active = Info::default();
            active.rolled_back = Some("1.0.1".into());
            app.show_activation(active, Err(anyhow::anyhow!("Project missing or replaced")));
            let page = app.updates.page.as_ref().unwrap();
            assert_eq!(page.action(), "Restore…");
            assert_eq!(page.dismiss_label(), "Done");
            let Page::Switched(_, Some(warning)) = page else {
                panic!("missing warning")
            };
            assert!(warning.contains("Could not reopen") && warning.contains("Project missing"));
            let ctx = egui::Context::default();
            frame(&mut app, &ctx, RawInput::default());
            let mut input = RawInput::default();
            if let Some(key) = key {
                input.events.push(press(key, Modifiers::NONE));
            } else {
                input
                    .viewports
                    .get_mut(&input.viewport_id)
                    .unwrap()
                    .events
                    .push(ViewportEvent::Close);
            }
            frame(&mut app, &ctx, input);
            assert!(app.updates.page.is_none());
            assert!(app.error.contains("Project missing"));
        }
    }

    #[test]
    fn removal_refusal_returns_to_management_instead_of_checking_for_releases() {
        let page = removal_result(Err(anyhow::anyhow!(
            "Additional or missing files · keep this version"
        )));
        assert_eq!(page.action(), "Back to Installation & Recovery");
        let Page::LocalError(title, message) = page else {
            panic!("Expected local recovery")
        };
        assert_eq!(title, "Cannot remove previous version");
        assert!(message.contains("keep this version"));
        assert_eq!(
            Page::local_error("Cannot restart", anyhow::anyhow!("Busy")).action(),
            "Back to Installation & Recovery"
        );
        assert_eq!(Page::Error("Offline".into()).action(), "Retry");
    }
}

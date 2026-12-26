//! One worker across project switches. Each request owns its receiver.
//! Dropping the receiver invalidates even a same-revision, same-settings
//! result delivered after disable/re-enable or closing and reopening a PCB.
use super::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, TryRecvError, channel},
    },
    time::Duration,
};

static BUSY: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

#[derive(Default)]
pub(super) struct Live {
    target: Option<(Id, ProjectRevision)>,
    result: Option<Receiver<Report>>,
    failed: bool,
}

fn compute(s: ProjectState, revision: ProjectRevision, enabled: HashSet<String>) -> Report {
    let raw = if enabled.len() == 1 && enabled.contains("DRC_NET_ANTENNAE") {
        eda_engine::checks::net_antennae(&s)
    } else {
        eda_engine::checks::drc(&s)
    };
    let review = reporting::WaiverReview::new(&s.manifest, &raw);
    Report {
        document: s.pcb.id,
        revision,
        review,
        omitted: 0,
        selected: None,
        findings: raw
            .into_iter()
            .filter(|f| enabled.contains(key(f)))
            .collect(),
    }
}

impl BoardReview {
    pub(super) fn invalidate_live(&mut self) {
        self.live = Live::default();
        self.online = None;
        if self.show_online {
            self.highlight = None;
            self.details = None;
        }
    }

    fn poll(&mut self, ctx: &egui::Context, state: &ProjectState, revision: ProjectRevision) {
        if self.online.is_some() || self.live.failed {
            return;
        }
        if let Some(rx) = &self.live.result {
            match rx.try_recv() {
                Ok(report) => {
                    self.online = Some(report);
                    self.live.result = None;
                    ctx.request_repaint();
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    self.live.failed = true;
                    self.live.result = None;
                    return;
                }
                Err(TryRecvError::Empty) => (),
            }
        } else if !BUSY.swap(true, Ordering::Acquire) {
            // Do not queue or clone intermediate states during rapid edits.
            let permit = Permit;
            let (tx, rx) = channel();
            let snapshot = state.clone();
            let fill = eda_engine::pours::PreparedFill::cached(state);
            let enabled = self.settings.online.clone();
            if std::thread::Builder::new()
                .name("online-drc".into())
                .spawn(move || {
                    let _permit = permit;
                    if let Some(fill) = fill {
                        fill.install(&snapshot);
                    }
                    let _ = tx.send(compute(snapshot, revision, enabled));
                })
                .is_err()
            {
                self.live.failed = true;
                return;
            }
            self.live.result = Some(rx);
        }
        ctx.request_repaint_after(Duration::from_millis(40));
    }
    pub(super) fn live_notice(&self, ui: &mut egui::Ui) {
        if self.live.failed {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Online DRC failed · reopen DRC and press OK to retry",
            );
        } else if self.live.target.is_none() {
            ui.label("Online DRC · no result");
        } else if self.online.is_none() {
            ui.label("Checking online DRC…");
        } else {
            ui.label(format!(
                "Online · {} enabled checks",
                self.settings.online.len()
            ));
        }
    }
}
impl DesktopApp {
    pub(in crate::desktop::ui) fn suspend_online(&mut self) {
        let d = &mut self.diagnostics;
        if d.board.show_online {
            d.marker = None;
        }
        d.board.invalidate_live();
    }
    pub(super) fn update_online(&mut self, ctx: &egui::Context) {
        let d = &mut self.diagnostics;
        let b = &mut d.board;
        let (Some(s), Some(rev)) = (&self.state, self.revision) else {
            b.invalidate_live();
            return;
        };
        if !b.settings.master
            || b.settings.online.is_empty()
            || s.pcb.id.is_nil()
            || self.documents.project_closed
            || !self.documents.tabs.contains(&Tab::Pcb)
        {
            b.invalidate_live();
            b.show_online = false;
            return;
        }
        if b.live.target != Some((s.pcb.id, rev)) {
            b.invalidate_live();
            b.live.target = Some((s.pcb.id, rev));
            // Mode is chosen at invalidation, never by result delivery.
            if d.reports[1]
                .as_ref()
                .is_none_or(|r| !r.current(Some(rev), Some(s)))
            {
                b.show_online = true;
            }
        }
        if self.board_failed {
            b.live.failed = true;
        } else if self.preparing.is_none() {
            b.poll(ctx, s, rev);
        }
    }
    pub(in crate::desktop::ui) fn online_status(&self, ui: &mut egui::Ui) -> bool {
        let b = &self.diagnostics.board;
        if b.show_online
            && b.online
                .as_ref()
                .is_none_or(|r| !r.current(self.revision, self.state.as_ref()))
        {
            if b.live.failed {
                ui.colored_label(Color32::LIGHT_RED, "Online DRC failed");
            } else {
                ui.label("Checking online DRC…");
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A manual channel gates delivery without sleeps or assumptions about
    // timing, even when the batch and the live report have identical keys.
    fn pending(app: &mut DesktopApp) -> (std::sync::mpsc::Sender<Report>, Report) {
        let (tx, rx) = channel();
        let b = &mut app.diagnostics.board;
        b.invalidate_live();
        b.settings.master = true;
        b.settings.online = HashSet::from(["DRC_NET_ANTENNAE".into()]);
        b.show_online = true;
        let r = compute(
            app.state.as_ref().unwrap().clone(),
            app.revision.unwrap(),
            b.settings.online.clone(),
        );
        b.live.target = Some((r.document, r.revision));
        b.live.result = Some(rx);
        (tx, r)
    }

    #[test]
    fn late_online_delivery_preserves_mixed_batch_and_navigation() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("Mixed.edaproj");
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/kicad_rules/Dual.kicad_pro");
        let (mut state, _) = eda_engine::kicad_project::convert_project(&source)?;
        // Strip the generated contour and its host record together before
        // creating the deliberately incomplete route.
        state.pcb.board.fixed_copper.clear();
        state.pcb.board.drops = Default::default();
        state.pcb.board.pours.polygons.clear();
        state.pcb.tracks.truncate(1);
        state.pcb.vias.clear();
        state.pcb.tracks[0].vertices[0].x = eda_model::stack::native_um(11550);
        state.pcb.board.routing.planning.check_incomplete = true;
        eda_format::project_io::save_all(&file, &state)?;
        let host = Host::start(&file, SessionMode::Visible)?;
        let mut app = DesktopApp::new(Client::attach(&file)?, Some(host));
        app.select_tab(Tab::Pcb);
        let ctx = egui::Context::default();
        let (tx, r) = pending(&mut app);
        assert!(app.panel_report().is_none());
        let mut first = Some((tx, r));
        for waived in [false, true] {
            let (tx, r) = first.take().unwrap_or_else(|| pending(&mut app));
            app.try_batch(None)?;
            let report = app.panel_report().unwrap();
            let poor = report
                .findings
                .iter()
                .find(|f| f.rule_id == "DRC_INCOMPLETE_CONNECTION")
                .unwrap();
            let k = finding_key(poor);
            assert_eq!(key(poor), "DRC_UNROUTED");
            assert_eq!(report.review.applied.contains_key(&k), waived);
            assert!(report.findings.iter().any(|f| f.rule_id == "DRC_UNROUTED"));
            assert_eq!(
                r.findings,
                report
                    .findings
                    .iter()
                    .filter(|f| f.rule_id == "DRC_NET_ANTENNAE")
                    .cloned()
                    .collect::<Vec<_>>()
            );
            assert_eq!(r.findings.len(), 1);
            app.step_message(MessageStep::Next);
            let before = app.panel_report().unwrap().selected.unwrap();
            tx.send(r).unwrap();
            app.update_online(&ctx);
            assert!(app.diagnostics.board.online.is_some());
            assert!(!app.diagnostics.board.show_online);
            assert_eq!(app.panel_report().unwrap().selected, Some(before));
            if !waived {
                app.apply_waiver(k, "Review".into(), true, "Alex".into());
                app.await_batch()?;
            }
        }
        app.diagnostics
            .board
            .settings
            .disabled
            .insert("DRC_UNROUTED".into());
        app.try_batch(None)?;
        assert!(
            app.panel_report()
                .unwrap()
                .findings
                .iter()
                .all(|f| key(f) != "DRC_UNROUTED")
        );
        app.try_batch(Some(vec!["DRC_UNROUTED".into()]))?;
        assert_eq!(app.panel_report().unwrap().findings.len(), 2);
        app.diagnostics.board.settings.no_markers = true;
        app.try_batch(None)?;
        assert!(app.panel_report().is_none());
        assert!(app.diagnostics.reports[1].is_some());

        let (tx, r) = pending(&mut app);
        app.diagnostics.board.settings.master = false;
        app.update_online(&ctx);
        assert!(tx.send(r).is_err());
        let (tx, r) = pending(&mut app);
        app.finish_close(Tab::Pcb);
        assert!(tx.send(r).is_err());
        app.select_tab(Tab::Pcb);
        let (tx, _) = pending(&mut app);
        drop(tx);
        for _ in 0..2 {
            app.update_online(&ctx);
            let b = &app.diagnostics.board;
            assert!(b.live.failed && b.live.result.is_none() && b.online.is_none());
        }
        let (tx, r) = pending(&mut app);
        app.suspend_online();
        assert!(tx.send(r).is_err());
        // Hold the replacement request while delivering the old one.
        app.board_failed = true;
        for change in 0..3 {
            let (tx, r) = pending(&mut app);
            match change {
                0 => app.revision = app.revision.map(ProjectRevision::next),
                1 => app.revision = Some(ProjectRevision::new_session()),
                _ => app.state.as_mut().unwrap().pcb.id = Id::new_v4(),
            }
            app.update_online(&ctx);
            assert!(tx.send(r).is_err());
            assert!(app.diagnostics.board.online.is_none());
        }
        Ok(())
    }
}

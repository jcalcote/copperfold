use super::super::{Client, Operation};
use super::*;
use eda_format::{
    cfb, manifest, project_io,
    recovery::{self, Policy, Rotation, Source},
};
use eda_model::{DocumentKind, Id, ProjectState};
use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Timer {
    policy: Option<Policy>,
    due: Option<Instant>,
    rotation: Rotation,
    job: Option<JoinHandle<(Rotation, Vec<String>)>>,
    fence: Arc<AtomicBool>,
    owners: Vec<(Id, PathBuf)>,
    loose: Vec<(Id, PathBuf, usize)>,
}
impl Drop for Timer {
    fn drop(&mut self) {
        free::Files::service_history(true);
        self.fence.store(false, Ordering::Release);
    }
}
impl Timer {
    fn schedule(&mut self, now: Instant, policy: Policy) {
        if self.policy.as_ref() != Some(&policy) {
            self.fence.store(false, Ordering::Release);
            self.due = policy
                .backup
                .enabled
                .then(|| now + Duration::from_secs(u64::from(policy.backup.minutes) * 60));
            self.policy = Some(policy);
        }
    }
}
impl Startup {
    pub(super) fn backups(&mut self, ctx: &egui::Context) {
        let t = &mut self.backup;
        let now = Instant::now();
        let (busy, mut messages) = free::Files::service_history(false);
        if busy {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        messages.extend(recovery::warnings());
        if t.policy.is_none() || super::super::preferences::recovery_changed() {
            match Policy::load() {
                Ok(p) => t.schedule(now, p),
                Err(e) => {
                    t.schedule(now, Policy::default());
                    messages.push(format!("Could not load recovery settings: {e}"));
                }
            }
        }
        let files = self.editor.as_ref().map_or(&self.files, |a| &a.free);
        if t.job.is_some() || t.due.is_some_and(|d| d <= now) {
            let owners = self
                .editor
                .iter()
                .flat_map(|a| a.editors())
                .map(|a| (a.session(), a.client.record.manifest_path.clone()))
                .collect::<Vec<_>>();
            let loose = files.recovery_keys();
            if t.owners != owners || t.loose != loose {
                t.fence.store(false, Ordering::Release);
                t.owners = owners;
                t.loose = loose;
            }
        }
        if t.job.as_ref().is_some_and(|job| job.is_finished()) {
            match t.job.take().unwrap().join() {
                Ok((rotation, report)) => {
                    t.rotation = rotation;
                    messages.extend(report);
                }
                Err(_) => messages
                    .push("Auto Save stopped unexpectedly. Prior recovery files retained.".into()),
            }
        }
        if let Some(due) = t.due {
            if due <= now && t.job.is_none() {
                let p = t.policy.clone().unwrap();
                t.due = Some(now + Duration::from_secs(u64::from(p.backup.minutes) * 60));
                let clients = self
                    .editor
                    .iter()
                    .flat_map(|a| a.editors())
                    .map(|a| a.client.clone())
                    .collect::<Vec<_>>();
                let docs = files.recovery_documents();
                let mut rotation = std::mem::take(&mut t.rotation);
                t.fence = Arc::new(AtomicBool::new(true));
                let fence = t.fence.clone();
                let ctx = ctx.clone();
                t.job = Some(std::thread::spawn(move || {
                    let current = || fence.load(Ordering::Acquire);
                    let mut report = vec![];
                    let mut copies = 0;
                    if let Err(e) = rotation.retry(&p) {
                        report.push(format!("{e:#}"))
                    }
                    for c in clients {
                        if let Err(e) =
                            project(&c, &mut rotation, &p, current, &mut copies, &mut report)
                        {
                            report.push(format!(
                                "Auto Save {}: {e:#}",
                                c.record.manifest_path.display()
                            ));
                        }
                    }
                    for (path, doc) in docs {
                        let result = (|| -> Result<()> {
                            let doc = doc?;
                            let source = Source {
                                project: None,
                                path: path.clone(),
                                id: doc.id,
                                revision: doc.revision,
                            };
                            let temp = tempfile::tempdir()?;
                            let bytes = project_io::cfb_bytes(&doc, temp.path())?;
                            ensure!(cfb::read_bytes(&bytes)? == doc, "Invalid native backup");
                            copies += usize::from(
                                rotation
                                    .backup(&source, &bytes, vec![], &p, recovery::now()?, current)?
                                    .is_some(),
                            );
                            Ok(())
                        })();
                        if let Err(e) = result {
                            report.push(format!("Auto Save {}: {e:#}", path.display()));
                        }
                    }
                    if let Err(e) = rotation.retry(&p) {
                        report.push(format!("{e:#}"))
                    }
                    if copies > 0 {
                        report.push(format!("Auto Save · {copies} copies in {}. Only committed edits included. Finish input fields and placement to include them.",p.recovery().unwrap_or_default().display()));
                    }
                    report.extend(recovery::warnings());
                    ctx.request_repaint();
                    (rotation, report)
                }));
            }
            ctx.request_repaint_after(
                t.due
                    .unwrap()
                    .saturating_duration_since(now)
                    .max(Duration::from_millis(100)),
            );
        }
        if t.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if !messages.is_empty() {
            self.feedback(messages.join("\n"));
        }
    }
}

fn project(
    client: &Client,
    rotation: &mut Rotation,
    policy: &Policy,
    current: impl Fn() -> bool,
    copies: &mut usize,
    report: &mut Vec<String>,
) -> Result<()> {
    let project = &client.record.manifest_path;
    let root = project.parent().context("Missing project folder")?;
    let response = client.request(Operation::EditorDocuments)?;
    let revision = response.project_revision;
    let (state, _, pending, dirty, _): (
        ProjectState,
        serde::de::IgnoredAny,
        BTreeMap<Id, bool>,
        HashSet<Id>,
        serde::de::IgnoredAny,
    ) = serde_json::from_value(response.result.context("Cannot read editor")?)?;
    let mut saved = state.manifest.clone();
    saved.documents.retain(|d| !pending.contains_key(&d.id));
    for id in dirty {
        let attempt = (|| -> Result<()> {
            let (path, bytes, rev) = if id == state.manifest.id {
                let text = manifest::write_project(&state.manifest)?;
                let m = manifest::parse_project(&text)?;
                ensure!(m.id == id, "Incorrect manifest");
                (project.clone(), text.into_bytes(), m.revision)
            } else {
                let doc = state
                    .manifest
                    .documents
                    .iter()
                    .find(|d| d.id == id)
                    .context("Missing project document")?;
                let bytes = project_io::snapshot_bytes(project, &state, doc, &saved)?;
                let (check, rev) = match doc.kind {
                    DocumentKind::OutputJob => {
                        let job = manifest::parse_output_job(std::str::from_utf8(&bytes)?)?;
                        (job.id, job.revision)
                    }
                    DocumentKind::ActiveBom => {
                        let bom = project_io::parse_bom(&bytes)?;
                        (bom.id, bom.revision)
                    }
                    DocumentKind::Drawing => {
                        let d: eda_model::project::DrawingFile = serde_json::from_slice(&bytes)?;
                        (d.id, d.revision)
                    }
                    _ => {
                        let d = cfb::read_bytes(&bytes)?;
                        (d.id, d.revision)
                    }
                };
                ensure!(check == id, "Incorrect document");
                (root.join(&doc.path), bytes, rev)
            };
            let source = Source {
                project: Some(project.clone()),
                path,
                id,
                revision: rev,
            };
            let companions = std::iter::once(project.clone())
                .chain(state.manifest.documents.iter().map(|d| root.join(&d.path)))
                .filter(|p| p != &source.path)
                .collect();
            let valid = || {
                current()
                    && client.request(Operation::DocumentStatus).is_ok_and(|r| {
                        r.project_revision == revision
                            && r.result
                                .and_then(|v| serde_json::from_value::<HashSet<Id>>(v).ok())
                                .is_some_and(|ids| ids.contains(&id))
                    })
                    && current()
            };
            *copies += usize::from(
                rotation
                    .backup(&source, &bytes, companions, policy, recovery::now()?, valid)?
                    .is_some(),
            );
            Ok(())
        })();
        if let Err(e) = attempt {
            report.push(format!("Auto Save {} · {id}: {e:#}", project.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elapsed_reschedules_and_cancels() {
        let mut timer = Timer::default();
        let now = Instant::now();
        let mut policy = Policy::default();
        timer.schedule(now, policy.clone());
        assert!(timer.due.is_none());
        policy.backup.enabled = true;
        timer.schedule(now, policy.clone());
        assert_eq!(timer.due, Some(now + Duration::from_secs(1800)));
        policy.backup.minutes = 1;
        timer.schedule(now, policy.clone());
        assert_eq!(timer.due, Some(now + Duration::from_secs(60)));
        timer.schedule(now + Duration::from_secs(10), policy);
        assert_eq!(timer.due, Some(now + Duration::from_secs(60)));
        timer.schedule(now, Policy::default());
        assert!(timer.due.is_none());
    }
    #[test]
    fn dirty_owner_snapshot_round_trip() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("power_io.edaproj");
        let state = eda_engine::fixture::power_io();
        project_io::save_all(&path, &state)?;
        let sheet = temp.path().join(
            &state
                .manifest
                .documents
                .iter()
                .find(|d| d.id == state.schematic.id)
                .unwrap()
                .path,
        );
        let original = fs::read(&sheet)?;
        let (client, host) = Opening::start(path.clone())
            .worker
            .join()
            .unwrap()?
            .unwrap();
        host.as_ref().unwrap().activate();
        let mut policy = Policy::default();
        policy.backup.enabled = true;
        policy.backup.path = temp.path().join("Recovery").display().to_string();
        let mut rotation = Rotation::default();
        let mut copies = 0;
        let mut report = vec![];
        let before = client.request(Operation::DocumentStatus)?.project_revision;
        let changed = client.execute(
            before,
            super::super::super::Command::SetNetLabel {
                label_id: state.schematic.labels[0].id,
                name: Some("SENSE".into()),
                position: None,
            },
        )?;
        ensure!(changed.error_code.is_none(), "{:?}", changed.error_message);
        let dirty = client.request(Operation::DocumentStatus)?;
        for _ in 0..2 {
            project(
                &client,
                &mut rotation,
                &policy,
                || true,
                &mut copies,
                &mut report,
            )?;
        }
        ensure!(report.is_empty(), "{report:?}");
        assert_eq!(copies, 1);
        let after = client.request(Operation::DocumentStatus)?;
        assert_eq!(after.result, dirty.result);
        assert_eq!(after.project_revision, changed.project_revision);
        assert_eq!(fs::read(sheet.canonicalize()?)?, original);
        let sheet = sheet.canonicalize()?;
        let copy = recovery::catalog()?
            .into_iter()
            .find(|s| s.original == sheet)
            .unwrap();
        assert_ne!(copy.read()?, original);
        let destination = temp.path().join("Recovered.edasch");
        copy.extract(&destination)?;
        assert!(copy.extract(&sheet).is_err());
        assert_eq!(cfb::read(&destination)?.id, state.schematic.id);
        Ok(())
    }
}

//! References identify immutable local inputs. They never carry a filesystem path.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Source {
    pub project: Id,
    pub document: Id,
    pub digest: String,
    pub revision: Revision,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Revision {
    Git(String),
    Local { time: u64, sequence: Option<u64> },
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    source: Source,
    object: String,
}

impl Source {
    pub fn encode(&self, key: &str) -> Option<String> {
        let id = key.rsplit('/').next()?.parse::<Id>().ok()?;
        if id.is_nil() || self.project.is_nil() || self.document.is_nil() {
            return None;
        }
        Some(format!(
            "copperfold-review/1 {}",
            serde_json::to_string(&Reference {
                source: self.clone(),
                object: key.into()
            })
            .ok()?
        ))
    }
}

impl Manager {
    pub(super) fn lookup(&mut self, desk: &Desk) -> Result<()> {
        self.result = None;
        let text = self.reference.trim();
        ensure!(text.len() <= 2048, "Malformed review reference");
        let reference: Reference = serde_json::from_str(
            text.strip_prefix("copperfold-review/1 ")
                .context("Unsupported review reference")?,
        )
        .context("Malformed review reference")?;
        let source = reference.source;
        ensure!(
            source.encode(&reference.object).is_some()
                && source.digest.len() == 64
                && source.digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "Malformed review reference"
        );
        let Desk::Project(app) = desk else {
            bail!("Open the referenced project first")
        };
        let mut owners = app.editors().filter(|a| {
            !a.documents.project_closed
                && a.state
                    .as_ref()
                    .is_some_and(|s| s.manifest.id == source.project)
        });
        let owner = owners
            .next()
            .context("Wrong project. Open the referenced project first.")?;
        ensure!(owners.next().is_none(), "Ambiguous project identity");
        let state = owner.state.as_ref().unwrap();
        let manifest = &owner.client.record.manifest_path;
        let docs = desk.docs();
        let mut matches = docs
            .iter()
            .filter(|d| d.owner == owner.session() && d.id == Some(source.document));
        let current = matches.next();
        ensure!(matches.next().is_none(), "Ambiguous document identity");
        let (path, title, bytes, context) = match &source.revision {
            Revision::Git(commit) => {
                let (path, bytes, context) = Repo::new(manifest)
                    .review_member(commit, state, source.document)
                    .context(
                        "Original Git revision unavailable or ambiguous. Check local history.",
                    )?;
                (
                    PathBuf::from(&path),
                    format!("Git {commit} · {path}"),
                    bytes,
                    Some(context),
                )
            }
            Revision::Local { time, sequence } => {
                let doc =
                    current.context("Document deleted or replaced. Local history unavailable.")?;
                let review = desk.review(doc)?;
                let mut events = review.events.iter().filter(|e| {
                    e.time == *time && e.sequence == *sequence && e.content == source.digest
                });
                let event = events
                    .next()
                    .context("Local history expired or unavailable")?;
                ensure!(events.next().is_none(), "Ambiguous local history");
                (
                    doc.path.clone(),
                    format!("Local {} · {}", event.name(), date(event.time)),
                    event.bytes()?,
                    None,
                )
            }
        };
        ensure!(
            recovery::digest(&bytes) == source.digest
                && eda_format::cfb::read_bytes(&bytes)?.id == source.document,
            "Original document changed or replaced"
        );
        let mut files = vec![(path, title, bytes)];
        let mut owners = vec![context.as_ref()];
        self.subjects.clear();
        self.watched.clear();
        let mut notice = "Current document deleted or replaced".to_owned();
        if let Some(doc) = current {
            match desk.bytes(doc) {
                Ok(bytes) if eda_format::cfb::read_bytes(&bytes)?.id == source.document => {
                    files.push((
                        doc.path.clone(),
                        format!(
                            "Current editor{} · {}",
                            if doc.dirty { " * unsaved" } else { "" },
                            doc.path.display()
                        ),
                        bytes,
                    ));
                    owners.push(Some(state));
                    self.subjects.push(doc.clone());
                    self.watched
                        .push(recovery::timeline::Artifact::read(&doc.path)?.0);
                    notice.clear();
                }
                _ => {
                    notice = "Current document unavailable or replaced. Refresh and review.".into()
                }
            }
        }
        let mut result =
            compare::Comparison::new(files, &compare::Options::default(), self.dim, &owners)?;
        result.focus_reference(&reference.object, notice)?;
        self.result = Some(result);
        self.active_open = None;
        self.differences = true;
        Ok(())
    }
    pub(super) fn reference_dialog(&mut self, ctx: &egui::Context, desk: &mut Desk) {
        if !self.paste {
            return;
        }
        let mut open = false;
        let dialog=surface::dialog(ctx,"open review reference").show(ctx,|ui|{
            ui.heading("Open Review Reference");
            ui.label("Requires the same project and retained local history or a local Git commit. No network access.");
            ui.add(egui::TextEdit::multiline(&mut self.reference).desired_rows(5).char_limit(2049));
            ui.horizontal(|ui|{
                open=ui.button("Open").clicked();
                if ui.button("Cancel").clicked(){ui.close();}
            });
            ui.colored_label(Color32::GOLD,&self.error);
        });
        if open {
            self.error.clear();
            match self.lookup(desk) {
                Ok(()) => {
                    self.paste = false;
                    // On Wayland the old floating panel may retain focus as
                    // the modal closes. Preserve its selection for Return.
                    desk.files_mut()
                        .docks
                        .layout
                        .set_open(PanelTab::Storage, false);
                }
                Err(e) => self.error = format!("{e:#}"),
            }
        } else if dialog.should_close() {
            self.paste = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_git_source_survives_rename_and_missing_object() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let folder = root.join("Nested Project");
        fs::create_dir(&folder)?;
        let project = folder.join("Versions.edaproj");
        let mut state = project_io::load_project(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/power_io_routed/power_io.edaproj"),
        )?;
        project_io::save_all(&project, &state)?;
        let git = |args: &[&str]| -> Result<String> {
            let out = std::process::Command::new("git")
                .current_dir(&root)
                .args([
                    "-c",
                    "user.name=Review",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()?;
            ensure!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            Ok(String::from_utf8(out.stdout)?.trim().into())
        };
        git(&["init", "-b", "main"])?;
        git(&["add", "."])?;
        git(&["commit", "-m", "Same"])?;
        let hash = git(&["rev-parse", "HEAD"])?;
        let object = format!("tracks/{}", state.pcb.tracks[0].id);
        let old = folder.join("power_io.edapcb");
        let bytes = fs::read(&old)?;
        let source = Source {
            project: state.manifest.id,
            document: state.pcb.id,
            digest: recovery::digest(&bytes),
            revision: Revision::Git(hash.clone()),
        };
        let path = folder.join("New Board.edapcb");
        fs::rename(old, &path)?;
        let member = state
            .manifest
            .documents
            .iter_mut()
            .find(|m| m.id == source.document)
            .unwrap();
        member.path = "New Board.edapcb".into();
        fs::write(
            &project,
            eda_format::manifest::write_project(&state.manifest)?,
        )?;
        git(&["add", "."])?;
        git(&["commit", "-m", "Same"])?;
        let timeline = Repo::new(&path).timeline(&path)?;
        assert_eq!(timeline.last().unwrap().hash, hash);
        assert_eq!(
            Repo::new(&path).file_revision(timeline.last().unwrap())?,
            bytes
        );
        state.pcb.tracks[0].id = Id::new_v4();
        state.pcb.revision += 1;
        project_io::save_one(&project, &state, state.pcb.id)?;
        let host = Host::start(&project, SessionMode::Visible)?;
        let mut app = Box::new(DesktopApp::new(
            Client::attach_as(&project, eda_engine::undo::Origin::Desktop)?,
            Some(host),
        ));
        app.reserve_members()?;
        let desk = Desk::Project(&mut app);
        let mut m = Manager {
            reference: source.encode(&object).unwrap(),
            ..Manager::default()
        };
        m.lookup(&desk)?;
        assert!(m.result.as_ref().unwrap().caption().contains(&hash));
        assert_eq!(m.subjects[0].path, path);
        assert!(
            m.result
                .as_ref()
                .unwrap()
                .notice
                .contains("deleted or replaced")
        );
        let record = desk.review(&m.subjects[0])?;
        let event = &record.events[0];
        let mut local = source.clone();
        local.revision = Revision::Local {
            time: event.time,
            sequence: event.sequence,
        };
        local.digest = event.content.clone();
        m.reference = local.encode(&object).unwrap();
        m.lookup(&desk)?;
        assert!(
            m.result
                .as_ref()
                .unwrap()
                .notice
                .contains("deleted or replaced")
        );
        m.reference = "copperfold-review/1 {}".into();
        assert!(m.lookup(&desk).is_err());
        assert!(m.result.is_none());
        let mut wrong = source.clone();
        wrong.project = Id::new_v4();
        m.reference = wrong.encode(&object).unwrap();
        assert!(
            m.lookup(&desk)
                .unwrap_err()
                .to_string()
                .contains("Wrong project")
        );
        wrong = source.clone();
        wrong.revision = Revision::Local {
            time: 1,
            sequence: Some(1),
        };
        m.reference = wrong.encode(&object).unwrap();
        assert!(m.lookup(&desk).unwrap_err().to_string().contains("expired"));
        // A same-second Git revision newer than a local backup must be first.
        m.tree.focus(path.clone());
        m.load(&desk)?;
        let (mut rows, errors) = m.pending.take().unwrap().join().unwrap();
        assert!(errors.is_empty());
        assert_eq!(rows.len(), 2);
        let local = m
            .rows
            .iter_mut()
            .find(|r| matches!(r.origin, Origin::Local(_)))
            .unwrap();
        local.time = rows[0].time + 999;
        rows[0].native_revision = Some(local.native_revision.unwrap() + 1);
        m.rows.extend(rows);
        m.order();
        m.selected = m
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| matches!(r.origin, Origin::Git(_)).then_some(i))
            .collect();
        let old = m
            .rows
            .iter()
            .position(|r| matches!(r.origin, Origin::Local(_)))
            .unwrap();
        assert!(m.selected[0] < old);
        fs::write(&path, b"external replacement")?;
        m.view(&desk, true)?;
        assert!(m.result.is_some());
        m.selected = vec![old];
        assert!(m.view(&desk, false).is_err());
        assert_eq!(fs::read(path)?, b"external replacement");
        assert_eq!(git(&["rev-parse", "HEAD~1"])?, hash);
        Ok(())
    }
}

//! Root documents join a session before they join the saved project.
use super::*;
use anyhow::{Context, Result, ensure};
use eda_format::project_io;
use eda_model::{DocumentKind as Kind, DocumentRef};
use std::{collections::BTreeMap, path::Path};

fn filename(kind: Kind, name: &str) -> Result<String> {
    use eda_format::native::*;
    let suffix = match kind {
        Kind::Pcb => BOARD,
        Kind::Schematic => SHEET,
        Kind::ActiveBom => BOM,
        Kind::OutputJob => JOB,
        _ => anyhow::bail!("Choose Schematic, PCB or Output Job File"),
    };
    ensure!(
        eda_format::native::suffix(name).is_none_or(|s| s == suffix),
        "Wrong document extension"
    );
    let stem = suffix.stem(name);
    ensure!(
        super::rename::valid_stem(stem.rsplit('/').next().unwrap_or_default()),
        "Enter a valid file name"
    );
    Ok(suffix.filename(name))
}

fn jobs(job: &eda_model::OutputJob) -> impl Iterator<Item = &eda_model::OutputJob> {
    std::iter::once(job).chain(
        job.layout
            .iter()
            .flat_map(|l| l.inactive.iter().map(|(_, j)| j)),
    )
}

// Keep the pre-draft order through every automatic stack migration. Only
// deliberate changes to that profile's plot list relinquish its prior order.
pub(super) type DraftPlots = BTreeMap<Id, Vec<String>>;

fn plot_lists(job: &eda_model::OutputJob) -> impl Iterator<Item = (Id, &Vec<String>)> {
    let active = job.layout.as_ref().map_or(job.id, |l| l.active.id);
    std::iter::once((active, &job.gerber_layers)).chain(
        job.layout
            .iter()
            .flat_map(|l| l.inactive.iter().map(|(p, j)| (p.id, &j.gerber_layers))),
    )
}

impl Engine {
    pub(super) fn record_plot_edits(&mut self, next: &ProjectState) -> Option<DraftPlots> {
        if self.pending_plots.is_empty() || self.state.output_job == next.output_job {
            return None;
        }
        let previous = plot_lists(&self.state.output_job).collect::<BTreeMap<_, _>>();
        let mut old = None;
        for (id, layers) in plot_lists(&next.output_job) {
            if self.pending_plots.contains_key(&id) && previous.get(&id) != Some(&layers) {
                old.get_or_insert_with(|| self.pending_plots.clone());
                self.pending_plots.remove(&id);
            }
        }
        old
    }

    pub fn pending(&self) -> &BTreeMap<Id, bool> {
        &self.pending
    }

    pub fn add_document(
        &mut self,
        manifest: &Path,
        kind: Kind,
        name: Option<&str>,
        page: Option<eda_model::schematic::SheetDefaults>,
    ) -> Result<DocumentRef> {
        if kind == Kind::ActiveBom && page.is_none() {
            return self.add_bom(
                manifest,
                name.context("Name the ActiveBOM document")?,
                Default::default(),
            );
        }
        self.add_root(manifest, kind, name, page, None, None)
    }

    pub fn add_bom(
        &mut self,
        manifest: &Path,
        name: &str,
        settings: eda_model::bom::Settings,
    ) -> Result<DocumentRef> {
        ensure!(
            self.state.active_bom.is_none(),
            "Project already has an ActiveBOM Document"
        );
        let doc = DocumentRef {
            id: Id::new_v4(),
            kind: Kind::ActiveBom,
            path: filename(Kind::ActiveBom, name)?,
            format_version: 1,
        };
        let b = eda_model::bom::Document {
            id: doc.id,
            revision: 1,
            format_version: 1,
            settings,
        };
        self.publish_bom(manifest, Some((doc.clone(), b)))?;
        Ok(doc)
    }

    pub fn remove_bom(&mut self, manifest: &Path) -> Result<()> {
        let id = self
            .state
            .active_bom
            .as_ref()
            .context("Missing ActiveBOM")?
            .id;
        ensure!(
            !self.dirty.contains(&id),
            "Save the ActiveBOM or close and discard its edits before removing it."
        );
        self.publish_bom(manifest, None)
    }

    // Apply membership to the saved project separately so unrelated edits stay dirty.
    // This is an immediate file operation like Rename. Keep the design's undo stack.
    fn publish_bom(
        &mut self,
        manifest: &Path,
        member: Option<(DocumentRef, eda_model::bom::Document)>,
    ) -> Result<()> {
        let revision = self.next_membership_revision()?;
        let update = |manifest: &mut eda_model::Manifest,
                      active_bom: &mut Option<eda_model::bom::Document>| {
            manifest.freeze_order();
            manifest.documents.retain(|d| d.kind != Kind::ActiveBom);
            *active_bom = member.as_ref().map(|(r, b)| {
                manifest.documents.push(r.clone());
                b.clone()
            });
            manifest.sync_display_order();
            manifest.revision = revision;
        };
        let mut saved = self.saved.clone();
        let mut current = self.state.clone();
        update(&mut saved.manifest, &mut saved.active_bom);
        update(&mut current.manifest, &mut current.active_bom);
        project_io::validate_project(&current)?;
        let mut group = vec![saved.manifest.id];
        if let Some((d, _)) = &member {
            ensure!(
                !self
                    .state
                    .manifest
                    .documents
                    .iter()
                    .any(|other| attachments::member_conflict(&other.path, &d.path)),
                "Name in use"
            );
            group.push(d.id);
        }
        project_io::save_additions(manifest, &saved, &group, &group[1..])?;
        if let Some(b) = &self.state.active_bom {
            self.undo
                .retain(|item| !item.changed_document_ids.contains(&b.id));
            self.redo
                .retain(|item| !item.changed_document_ids.contains(&b.id));
        }
        for item in self.undo.iter_mut().chain(&mut self.redo) {
            update(&mut item.state.manifest, &mut item.state.active_bom)
        }
        self.state = current;
        self.saved = saved;
        self.revision = self.revision.next();
        Ok(())
    }

    pub fn add_pcb(&mut self, manifest: &Path, board: &eda_model::Board) -> Result<DocumentRef> {
        self.add_root(manifest, Kind::Pcb, None, None, Some(board), None)
    }

    pub fn add_job_default(
        &mut self,
        manifest: &Path,
        job: eda_model::OutputJob,
    ) -> Result<DocumentRef> {
        self.add_root(manifest, Kind::OutputJob, None, None, None, Some(job))
    }

    /// Editing an unrelated job in the same session does not make it
    /// part of a PCB's first save. Couple only layer-dependent settings.
    pub fn pending_job(&self) -> bool {
        if !self.pending.contains_key(&self.state.pcb.id)
            || !self.saved.manifest.has(Kind::OutputJob)
            || !self.dirty.contains(&self.state.output_job.id)
            || self.state.pcb.board.copper_layers <= 2
        {
            return false;
        }
        let uses_inner = jobs(&self.state.output_job).any(|j| {
            j.gerber_layers
                .iter()
                .any(|name| matches!(Layer::from_plot(name), Some(Layer::Inner(_))))
        });
        // If the user edited away the new foils, leaving the old complete
        // selection on disk would silently turn it into a subset.
        let layers = self.state.pcb.board.layers();
        let saved = &self.saved.output_job;
        let needs_expansion = jobs(saved).enumerate().any(|(i, j)| {
            let intent = saved.layout.as_ref().and_then(|l| {
                if i == 0 {
                    l.active.all_copper
                } else {
                    l.inactive[i - 1].0.all_copper
                }
            });
            intent.unwrap_or_else(|| crate::job_default::both_outer(j))
                && layers
                    .iter()
                    .any(|l| !j.gerber_layers.contains(&l.gerber()))
        });
        uses_inner || needs_expansion
    }

    fn add_root(
        &mut self,
        manifest: &Path,
        kind: Kind,
        name: Option<&str>,
        page: Option<eda_model::schematic::SheetDefaults>,
        board: Option<&eda_model::Board>,
        job: Option<eda_model::OutputJob>,
    ) -> Result<DocumentRef> {
        use Kind::*;
        ensure!(
            matches!(kind, Schematic | OutputJob) || !self.state.manifest.has(kind),
            "A {kind:?} already exists. Only one root of each type is supported. Use Add Child Sheet for hierarchy."
        );
        ensure!(
            kind == Schematic || page.is_none(),
            "Sheet settings require a schematic"
        );
        let mut seed = crate::fixture::empty_project(&self.state.manifest.name);
        let mut next = self.state.clone();
        let mut doc = seed
            .manifest
            .documents
            .iter()
            .find(|d| d.kind == kind)
            .context("Unsupported document type")?
            .clone();
        if let Some(name) = name {
            doc.path = filename(kind, name)?;
            project_io::new_path(manifest.parent().context("Project directory")?, &doc.path)?;
        } else if kind == OutputJob {
            doc.path = (1..)
                .map(|i| format!("OutJob{i}.cfoutjob"))
                .find(|path| {
                    !manifest.with_file_name(path).exists()
                        && !next
                            .manifest
                            .documents
                            .iter()
                            .any(|d| d.path.eq_ignore_ascii_case(path))
                })
                .unwrap();
        }
        let resources = kind != OutputJob && !next.manifest.has(SymbolLibrary);
        let mut additions = vec![doc.clone()];
        if resources {
            next.symbols = seed.symbols;
            next.footprints = seed.footprints;
            additions.extend(
                seed.manifest
                    .documents
                    .into_iter()
                    .filter(|d| matches!(d.kind, SymbolLibrary | FootprintLibrary)),
            );
        }
        match kind {
            Schematic => {
                if let Some(page) = page {
                    page.install(&mut seed.schematic.sheets[0])
                        .map_err(anyhow::Error::msg)?;
                }
                if next.schematic.id.is_nil() {
                    next.schematic = seed.schematic;
                } else {
                    anyhow::ensure!(
                        next.manifest.automatic_root().is_some()
                            || next.schematic.sheets.iter().all(|p| p.symbols.is_empty()),
                        "Cannot convert an existing explicit hierarchy to Automatic scope"
                    );
                    next.manifest.set_automatic(Some(next.schematic.id));
                    seed.schematic.sheets[0].file = Some((doc.id, seed.schematic.revision));
                    if name.is_none() {
                        doc.path = format!("Sheet{}.cfsch", next.schematic.sheets.len() + 1);
                        additions[0] = doc.clone();
                    }
                    seed.schematic.sheets[0].name =
                        eda_format::native::SHEET.stem(&doc.path).to_owned();
                    next.schematic
                        .replace_document(doc.id, Some(seed.schematic));
                }
            }
            Pcb => {
                next.pcb = seed.pcb;
                next.pcb.applied_constraints.clear();
                next.pcb.board.outline = vec![
                    Point::new(0, 0),
                    Point::new(60_000_000, 0),
                    Point::new(60_000_000, 40_000_000),
                    Point::new(0, 40_000_000),
                ];
            }
            OutputJob => {
                let job = match job {
                    Some(j) => crate::job_default::instantiate(&next, j, doc.id)?,
                    None if next.manifest.has(OutputJob) => crate::outputs::blank(doc.id),
                    // Named first jobs are the original flat Fabrication workflow.
                    // Keep its no-clobber destination until an explicit layout edit.
                    None if name.is_some() => seed.output_job,
                    None => crate::outputs::initial(&next, seed.output_job),
                };
                if next.manifest.has(OutputJob) {
                    next.other_jobs.insert(job.id, job);
                } else {
                    next.output_job = job;
                }
            }
            _ => anyhow::bail!("Unsupported document type"),
        }
        if let Some(board) = board {
            // Project-wide settings already have a destination scope. Net
            // settings require ECO to establish their electrical references.
            next.pcb.applied_constraints = next
                .manifest
                .constraints
                .iter()
                .filter(|c| c.scope_kind == "project" && c.scope_id == next.manifest.id)
                .map(|c| Constraint {
                    id: Id::new_v4(),
                    ..c.clone()
                })
                .collect();
            next.pcb.board = crate::board_default::instantiate(board, next.pcb.board.id)?;
        }
        ensure!(
            !next
                .manifest
                .documents
                .iter()
                .any(|other| attachments::member_conflict(&other.path, &doc.path)),
            "Another project document uses {}",
            doc.path
        );
        next.manifest.freeze_order();
        next.manifest.documents.extend(additions.iter().cloned());
        if let Some(id) = self.state.manifest.primary_job() {
            next.manifest.pin_primary_job(id);
        }
        next.manifest.sync_display_order();
        next.manifest.update_membership();
        next.manifest.revision += 1;
        if kind == Pcb && next.manifest.has(OutputJob) {
            for j in next.jobs().flat_map(jobs) {
                ensure!(
                    !j.gerber_layers
                        .iter()
                        .filter_map(|s| Layer::from_plot(s))
                        .any(|l| l.bit() & next.pcb.board.mask() == 0),
                    "Reselect missing Gerber layers in Output Job '{}' before adding this PCB",
                    j.name
                );
            }
        }
        let migrated = if (kind == Pcb || (kind == OutputJob && doc.id == next.output_job.id))
            && next.manifest.has(Pcb)
            && next.manifest.has(OutputJob)
            && let Some(job) = migrated_job(
                &next,
                &[Layer::TopCopper, Layer::BottomCopper],
                &next.pcb.board,
            )? {
            next.output_job = job;
            super::check_job_revisions(&next, &[next.output_job.id])?;
            next.output_job.revision += 1;
            true
        } else {
            false
        };
        project_io::validate_project(&next)?;
        if kind == Pcb && self.saved.manifest.has(OutputJob) {
            self.pending_plots = plot_lists(&self.state.output_job)
                .map(|(id, layers)| (id, layers.clone()))
                .collect();
        }
        if migrated {
            self.dirty.insert(next.output_job.id);
        }
        for d in additions {
            self.pending.insert(d.id, d.id == doc.id && name.is_none());
            self.dirty.insert(d.id);
        }
        self.dirty.insert(next.manifest.id);
        self.state = next;
        // Membership is a session boundary. Discard through the close review.
        // Undo never detaches a file that has already been published.
        self.undo.clear();
        self.redo.clear();
        self.revision = self.revision.next();
        Ok(doc)
    }

    pub fn resolve_pending(
        &mut self,
        path: &Path,
        save: &[Id],
        discard: &[Id],
        names: &BTreeMap<Id, String>,
    ) -> Result<()> {
        self.resolve_pending_for_close(path, save, discard, names, false)
    }

    /// Stage first-save group removal without touching the live editor. Call
    /// under the same engine lock as the eventual replacement. As with a
    /// single pending group removal, its undo chain cannot survive removal.
    pub fn stage_pending_discard(&self, path: &Path, discard: &[Id]) -> Result<Self> {
        ensure!(
            discard.iter().any(|id| self.pending.contains_key(id)),
            "No pending document selected"
        );
        ensure!(
            self.state.manifest.documents.iter().all(|d| {
                !self.pending.contains_key(&d.id)
                    || matches!(d.kind, Kind::SymbolLibrary | Kind::FootprintLibrary)
                    || discard.contains(&d.id)
            }),
            "Review all pending documents before discarding drafts"
        );
        let mut next = Self::new(self.saved.clone());
        next.state = self.state.clone();
        next.pending = self.pending.clone();
        next.pending_plots = self.pending_plots.clone();
        next.dirty = self.dirty.clone();
        next.revision = self.revision;
        next.drafts = self.drafts;
        next.resolve_pending_for_close(path, &[], discard, &BTreeMap::new(), false)?;
        Ok(next)
    }

    pub fn resolve_pending_for_close(
        &mut self,
        path: &Path,
        save: &[Id],
        discard: &[Id],
        names: &BTreeMap<Id, String>,
        defer_discard: bool,
    ) -> Result<()> {
        let root = self.state.manifest.id;
        let keep = self.pending.keys().any(|id| save.contains(id));
        let drop_group = self.pending.keys().any(|id| discard.contains(id));
        ensure!(
            !(drop_group && keep) && !(discard.contains(&root) && !drop_group),
            "Save or discard all new documents together. Saving them also saves project settings."
        );
        ensure!(
            drop_group || !self.pending_job() || !discard.contains(&self.state.output_job.id),
            "The Output Job depends on the new PCB. Close the PCB tab and discard the draft, or close the project and discard both together."
        );
        let mut candidate = Self::new(self.saved.clone());
        candidate.state = self.state.clone();
        candidate.dirty = self.dirty.clone();
        candidate.revision = self.revision;
        let mut ids = save.to_vec();
        let mut discarded = discard.to_vec();
        let mut new = Vec::new();
        if drop_group {
            // Check links before clearing a root. Once it is gone the sheet
            // hierarchy can no longer identify its child files.
            let board = self.pending.contains_key(&self.state.pcb.id);
            let sheet = self.pending.contains_key(&self.state.schematic.id);
            let mut removed = self.pending.clone();
            for doc in &self.state.manifest.documents {
                if !self.pending.contains_key(&doc.id)
                    && ((board && doc.kind == Kind::Drawing)
                        || (sheet && doc.kind == Kind::Schematic))
                {
                    ensure!(
                        discard.contains(&doc.id),
                        "Save or discard related documents together. Use project close review to discard {} with its new source.",
                        doc.path
                    );
                    removed.insert(doc.id, false);
                    candidate.state.drawings.remove(&doc.id);
                }
            }
            for &id in removed.keys() {
                candidate.dirty.remove(&id);
                discarded.retain(|&d| d != id);
            }
            let s = &mut candidate.state;
            macro_rules! reset {
                ($field:ident) => {
                    if self.pending.contains_key(&s.$field.id) {
                        s.$field = Default::default();
                    }
                };
            }
            if board && self.pending_job() && !discard.contains(&s.output_job.id) {
                ensure!(
                    !save.contains(&s.output_job.id),
                    "Discard the Output Job with the new PCB or save both together"
                );
                // Keep unrelated job edits when closing only the board tab.
                if let Some(job) = migrated_job(s, &s.pcb.board.layers(), &self.saved.pcb.board)? {
                    s.output_job = job;
                }
            }
            if board && !self.pending_plots.is_empty() && !discard.contains(&s.output_job.id) {
                // Match by profile ID, even if the active job changed. Preserve
                // edits to other fields and any user-modified plot selection.
                let restore = |id: Id, layers: &mut Vec<String>| {
                    if let Some(prior) = self.pending_plots.get(&id) {
                        layers.clone_from(prior);
                    }
                };
                let job = &mut s.output_job;
                restore(
                    job.layout.as_ref().map_or(job.id, |l| l.active.id),
                    &mut job.gerber_layers,
                );
                if let Some(layout) = &mut job.layout {
                    for (p, j) in &mut layout.inactive {
                        restore(p.id, &mut j.gerber_layers);
                    }
                }
            }
            if !sheet {
                for &id in removed.keys() {
                    if s.schematic.document(id).is_some() {
                        s.schematic.replace_document(id, None);
                    }
                }
            }
            s.manifest
                .set_automatic(self.saved.manifest.automatic_root());
            reset!(schematic);
            reset!(pcb);
            reset!(symbols);
            reset!(footprints);
            reset!(output_job);
            s.other_jobs.retain(|id, _| !removed.contains_key(id));
            s.manifest
                .documents
                .retain(|d| !removed.contains_key(&d.id));
            s.manifest
                .display_order
                .retain(|id| !removed.contains_key(id));
            s.manifest
                .addition_order
                .retain(|id| !removed.contains_key(id));
            if s.manifest.documents == self.saved.manifest.documents {
                s.manifest
                    .addition_order
                    .clone_from(&self.saved.manifest.addition_order);
                s.manifest
                    .display_order
                    .clone_from(&self.saved.manifest.display_order);
            }
            s.manifest.update_membership();
            candidate.update_dirty(&[root]);
            if (self.pending_job() || !self.pending_plots.is_empty())
                && !discard.contains(&candidate.state.output_job.id)
            {
                candidate.update_dirty(&[candidate.state.output_job.id]);
            }
        } else if keep || self.related_documents(save).contains(&root) {
            new.extend(self.pending.keys().copied());
            ids.extend(&new);
            ids.push(root);
            if self.pending_job() {
                ids.push(self.state.output_job.id);
            }
            for doc in &mut candidate.state.manifest.documents {
                if self.pending.get(&doc.id) == Some(&true) {
                    doc.path = filename(
                        doc.kind,
                        names.get(&doc.id).context(
                            "Use Save As in the editor to name all new documents before saving.",
                        )?,
                    )?;
                }
            }
        } else {
            anyhow::bail!("Select a new document or the project");
        }
        // Supporting library names are automatic, including when a user file
        // has claimed the conventional name since the draft was opened.
        for doc in &mut candidate.state.manifest.documents {
            if new.contains(&doc.id)
                && matches!(doc.kind, Kind::SymbolLibrary | Kind::FootprintLibrary)
            {
                let parent = path.parent().context("Project directory")?;
                if project_io::new_path(parent, &doc.path).is_err() {
                    let (stem, extension) =
                        doc.path.rsplit_once('.').context("Library extension")?;
                    doc.path = format!("{stem}-{}.{extension}", doc.id);
                }
            }
        }
        let group = candidate.related_documents(&ids);
        // A related child or drawing in the same first publication must
        // receive the same exclusive creation and rollback guarantees.
        for d in &candidate.state.manifest.documents {
            if group.contains(&d.id)
                && !new.contains(&d.id)
                && !self
                    .saved
                    .manifest
                    .documents
                    .iter()
                    .any(|saved| saved.id == d.id)
            {
                new.push(d.id);
            }
        }
        for doc in candidate
            .state
            .manifest
            .documents
            .iter()
            .filter(|doc| new.contains(&doc.id))
        {
            ensure!(
                !candidate
                    .state
                    .manifest
                    .documents
                    .iter()
                    .any(|other| other.id != doc.id
                        && attachments::member_conflict(&other.path, &doc.path)),
                "Another project document uses {}",
                doc.path
            );
        }
        ensure!(
            !group.iter().any(|id| discard.contains(id))
                && candidate
                    .related_documents(&discarded)
                    .iter()
                    .all(|id| discarded.contains(id)),
            "Save or discard related documents together"
        );
        if !discarded.is_empty() && (!defer_discard || drop_group) {
            let prepared = candidate
                .prepare_discard(&discarded)
                .map_err(anyhow::Error::msg)?;
            candidate.commit_discard(prepared)?;
        }
        let job_revisions: Vec<_> = new
            .iter()
            .filter_map(|&id| candidate.state.job(id).map(|j| (id, j.revision)))
            .collect();
        for &(id, revision) in &job_revisions {
            candidate.state.manifest.record_job_revision(id, revision);
        }
        project_io::validate_project(&candidate.state)?;
        candidate
            .validate_library_save(&group)
            .map_err(anyhow::Error::msg)?;
        candidate.mark_saved(&group);
        project_io::validate_project(&candidate.saved)?;
        if !group.is_empty() {
            let restored = self
                .saves
                .publish_additions(path, &candidate.state, &group, &new)?;
            candidate.apply_saved_revisions(&restored);
        }
        if defer_discard && drop_group {
            // The published manifest excludes drafts. Keep them live until
            // handoff, including any dependencies and the undo stack.
            self.saved = candidate.saved;
            self.update_dirty(&group);
            self.revision = self.revision.next();
            return Ok(());
        }
        if drop_group || (!defer_discard && !discarded.is_empty()) {
            self.undo.clear();
            self.redo.clear();
        } else {
            for h in self.undo.iter_mut().chain(&mut self.redo) {
                for &(id, revision) in &job_revisions {
                    h.state.manifest.record_job_revision(id, revision);
                }
                for doc in &mut h.state.manifest.documents {
                    if let Some(d) = candidate
                        .state
                        .manifest
                        .documents
                        .iter()
                        .find(|d| d.id == doc.id)
                    {
                        doc.path.clone_from(&d.path);
                    }
                }
            }
        }
        self.pending.clear();
        self.pending_plots.clear();
        self.saved = candidate.saved;
        self.state = candidate.state;
        self.dirty = candidate.dirty;
        self.revision = self.revision.next();
        Ok(())
    }
}
impl Command {
    pub(super) fn require_documents(&self, m: &eda_model::Manifest) -> Result<(), EngineError> {
        use Kind::*;
        m.require(match self {
            Self::EditCells { edits, .. } => {
                if edits
                    .first()
                    .is_some_and(|e| e.field == cells::Field::Width)
                {
                    &[Pcb]
                } else {
                    &[Schematic]
                }
            }
            Self::Connections { edit } => match edit {
                crate::connections::Edit::Symbol { .. } => &[SymbolLibrary],
                crate::connections::Edit::Footprint { .. } => &[FootprintLibrary],
                crate::connections::Edit::Pins { .. } => &[Schematic],
                crate::connections::Edit::BackAnnotate { .. } => &[Pcb, Schematic],
                _ => &[Pcb],
            },
            Self::ResolveDimensions { command, .. } => return command.require_documents(m),
            Self::SetActiveBom { .. } => &[ActiveBom],
            Self::SignalTools {
                spec:
                    crate::signals::Action::Swap { .. }
                    | crate::signals::Action::ApproveSwap { .. }
                    | crate::signals::Action::ReverseGateSwap { .. }
                    | crate::signals::Action::SwapParts { .. },
            } => &[Schematic, Pcb],
            Self::SignalTools {
                spec:
                    crate::signals::Action::Directives { .. }
                    | crate::signals::Action::SwapGroups {
                        instance: Some(_), ..
                    },
            }
            | Self::Hierarchy { .. }
            | Self::PlaceSheetInstance { .. }
            | Self::AddChildSheet { .. }
            | Self::AddFormattedChildSheet { .. }
            | Self::SetSheetGeometry { .. }
            | Self::RefactorToSheet { .. }
            | Self::TransferToSheet { .. }
            | Self::PlaceSheetTerminal { .. }
            | Self::EditSheetTerminal { .. }
            | Self::SynchronizeChannelEntries { .. }
            | Self::SynchronizeSheetTerminals { .. }
            | Self::RestoreSchematic { .. }
            | Self::EditVariantGroup { .. }
            | Self::VaryComponents { .. }
            | Self::MoveJunction { .. }
            | Self::DeleteJunction { .. }
            | Self::PlaceWithCaptions { .. }
            | Self::ReviewAnnotation { .. }
            | Self::AnnotateSchematic { .. }
            | Self::SetWireWidth { .. }
            | Self::MoveStyledLabel { .. }
            | Self::SetLabelStyle { .. }
            | Self::PlaceStyledLabel { .. }
            | Self::CutWire { .. }
            | Self::BreakWire { .. }
            | Self::SetComponentValues { .. }
            | Self::PlaceLibrarySnapshot { .. }
            | Self::AddComponent { .. }
            | Self::SetSchematicAppearance { .. }
            | Self::EditParameter { .. }
            | Self::SetSchematicCaptions { .. }
            | Self::SetSchematicTextPositions { .. }
            | Self::SetSchematicTextPosition { .. }
            | Self::SetGraphicalMode { .. }
            | Self::SetSymbolMode { .. }
            | Self::SetPartOptions { .. }
            | Self::PackComponents { .. }
            | Self::SwapPackageUnits { .. }
            | Self::SetComponentUnit { .. }
            | Self::SetComponent { .. }
            | Self::OrientSchematicSelection { .. }
            | Self::RepositionSchematicSelection { .. }
            | Self::SmartPaste { .. }
            | Self::PasteSchematicSelection { .. }
            | Self::TransformSchematicComponent { .. }
            | Self::MoveSchematicComponent { .. }
            | Self::SetSheetDrawing { .. }
            | Self::NumberSheets { .. }
            | Self::SetSchematicPage { .. }
            | Self::SetSchematicGrid { .. }
            | Self::DeleteSchematicSelection { .. }
            | Self::DeleteSchematicComponent { .. }
            | Self::PlaceSignalHarness { .. }
            | Self::SetDirective { .. }
            | Self::SetCompileMasks { .. }
            | Self::SetSchematicBus { .. }
            | Self::PlaceInterfaceWire { .. }
            | Self::PlaceBranchedWire { .. }
            | Self::PlaceWire { .. }
            | Self::SetWireVertices { .. }
            | Self::MoveSchematicWireSegment { .. }
            | Self::DeleteWireSegments { .. }
            | Self::DeleteSchematicWire { .. }
            | Self::PlaceJunction { .. }
            | Self::PlacePowerPort { .. }
            | Self::SetPowerPort { .. }
            | Self::PlaceNetLabel { .. }
            | Self::SetNetLabel { .. }
            | Self::DeleteNetLabel { .. } => &[Schematic],
            Self::SignalTools {
                spec: crate::signals::Action::SwapGroups { .. },
            } => &[SymbolLibrary],
            Self::FreeBody { .. }
            | Self::ComponentClearance { .. }
            | Self::MechanicalRules { .. }
            | Self::RestoreBoard { .. }
            | Self::SetPadProbeAccess { .. }
            | Self::SetTestpoint { .. }
            | Self::ManageTestpoints { .. }
            | Self::ArrangeComponents { .. }
            | Self::SetProbeStyle { .. }
            | Self::SetProbeUsage { .. }
            | Self::ResetViaTenting { .. }
            | Self::SetViaTenting { .. }
            | Self::SetPadFaces { .. }
            | Self::SetPadExpansions { .. }
            | Self::SetDesignatorStroke { .. }
            | Self::SetDesignatorStyle { .. }
            | Self::SetViaDimensions { .. }
            | Self::DragFreePad { .. }
            | Self::DrawStroke { .. }
            | Self::MoveCopperText { .. }
            | Self::ReviewCopperText { .. }
            | Self::TextParameters { .. }
            | Self::DrawingVisibility { .. }
            | Self::DrawingLayer { .. }
            | Self::PlaceViaWithTenting { .. }
            | Self::EditPrimitive { .. }
            | Self::SetFixedCopper { .. }
            | Self::RemoveFixedCopper { .. }
            | Self::SetBoardGraphic { .. }
            | Self::SetMountingHole { .. }
            | Self::RemoveMountingHole { .. }
            | Self::SetDrcWaiver { .. }
            | Self::MoveBoardEdge { .. }
            | Self::CopperTools { .. }
            | Self::SignalTools { .. }
            | Self::BoardTools { .. }
            | Self::ApplyLayoutBatch { .. }
            | Self::ApplyRouteBatch { .. }
            | Self::ApplyGuidedRoutes { .. }
            | Self::ApplyRouteTrial { .. }
            | Self::SetRoutingPlan { .. }
            | Self::SetRoutingPolicy { .. }
            | Self::PublishStack { .. }
            | Self::SetStack { .. }
            | Self::RepourPolygons { .. }
            | Self::SetPolygons { .. }
            | Self::SetLocationMark { .. }
            | Self::SetBoardOutline { .. }
            | Self::MoveBoard { .. }
            | Self::SetViaDrills { .. }
            | Self::UnrouteRoom { .. }
            | Self::UnrouteComponent { .. }
            | Self::UnrouteConnection { .. }
            | Self::SetCopperLocked { .. }
            | Self::SetPreserveLoops { .. }
            | Self::CleanNets { .. }
            | Self::UnrouteAll { .. }
            | Self::UnrouteNet { .. }
            | Self::DeleteRoutedCopper { .. }
            | Self::SetTrackWidths { .. }
            | Self::SetDocumentation { .. }
            | Self::DragPcbComponent { .. }
            | Self::MovePcbComponent { .. }
            | Self::GlossTracks
            | Self::UnwindRoutes { .. }
            | Self::Teardrops { .. }
            | Self::EditRoutes { .. }
            | Self::DeformRouteCorner { .. }
            | Self::DragRouteJunction { .. }
            | Self::DragVia { .. }
            | Self::SlideTrackSegment { .. }
            | Self::CommitRoute { .. }
            | Self::InteractiveDrag { .. }
            | Self::ReviseRouting { .. }
            | Self::RouteStep { .. }
            | Self::CommitRouteWithVias { .. } => &[Pcb],
            Self::CreateVariant { .. }
            | Self::EditVariant { .. }
            | Self::DeleteVariant { .. }
            | Self::SetVariantPaste { .. }
            | Self::SetProjectOptions { .. }
            | Self::SetProjectParameters { .. }
            | Self::SetErcMode { .. }
            | Self::RemoveConstraint { .. }
            | Self::ReplaceRequirements { .. }
            | Self::SetConstraint { .. }
            | Self::Undo { .. }
            | Self::Redo { .. } => &[],
            Self::ForOutputJob { operation, .. } => {
                m.require(&[OutputJob]).map_err(EngineError::Output)?;
                return operation.require_documents(m);
            }
            Self::RestoreOutputJob { .. }
            | Self::SetOutputVariant { .. }
            | Self::SetFabricationOutput { .. }
            | Self::AddJobOutput { .. }
            | Self::SetAssemblyOutput { .. }
            | Self::EditOutputs { .. }
            | Self::SetOutputJob { .. } => &[OutputJob],
            Self::ReplaceVirtual { .. }
            | Self::PutSimulationSymbol {
                placement: Some(_), ..
            } => &[SymbolLibrary, Schematic],
            Self::PutSimulationSymbol {
                placement: None, ..
            }
            | Self::AcquireResistor { .. }
            | Self::SetStepModel { .. }
            | Self::DeleteCustomParts { .. }
            | Self::SaveCustomPart { .. }
            | Self::UpdateFromLibraries { .. }
            | Self::UseRevision { .. }
            | Self::EditSolutions { .. }
            | Self::GenerateFootprints { .. }
            | Self::PutGeneric { .. }
            | Self::ImportLibraryPart { .. }
            | Self::SetPlacementMode { .. }
            | Self::UpdateLibraryUnits { .. } => &[SymbolLibrary],
            Self::InteractiveGateSwap { .. }
            | Self::StageBoardGateSwap { .. }
            | Self::ResolveBoardGateSwap { .. }
            | Self::SetComponentLinks { .. }
            | Self::ApplyEco { .. } => &[Schematic, Pcb],
        })
        .map_err(EngineError::Hierarchy)
    }
}

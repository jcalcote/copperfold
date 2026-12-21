//! Root documents join a session before they join the saved project.
use super::*;
use anyhow::{Context, Result, ensure};
use eda_format::project_io;
use eda_model::{DocumentKind as Kind, DocumentRef};
use std::{collections::BTreeMap, path::Path};

fn filename(kind: Kind, name: &str) -> Result<String> {
    let extension = match kind {
        Kind::Pcb => "edapcb",
        Kind::Schematic => "edasch",
        Kind::OutputJob => "edaoutjob",
        _ => anyhow::bail!("Choose Schematic, PCB or Output Job File"),
    };
    let suffix = format!(".{extension}");
    let stem = if name.to_lowercase().ends_with(&suffix) {
        &name[..name.len() - suffix.len()]
    } else {
        name
    };
    ensure!(
        super::rename::valid_stem(stem.rsplit('/').next().unwrap_or_default()),
        "Enter a valid file name"
    );
    Ok(format!("{stem}{suffix}"))
}

impl Engine {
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
        use Kind::*;
        ensure!(
            !self.state.manifest.has(kind),
            "A {kind:?} already exists. Only one root of each type is supported. Use Add Child Sheet for hierarchy or the existing Output Job File for additional jobs."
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
            doc.path = "OutJob1.edaoutjob".into();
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
                next.schematic = seed.schematic;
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
            OutputJob => next.output_job = seed.output_job,
            _ => anyhow::bail!("Unsupported document type"),
        }
        next.manifest.documents.extend(additions.iter().cloned());
        next.manifest.update_membership();
        next.manifest.revision += 1;
        project_io::validate_project(&next)?;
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
        let root = self.state.manifest.id;
        let keep = self.pending.keys().any(|id| save.contains(id));
        let drop_group = self.pending.keys().any(|id| discard.contains(id));
        ensure!(
            !(drop_group && keep) && !(discard.contains(&root) && !drop_group),
            "Save or discard all new documents together. Saving them also saves project settings."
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
            reset!(schematic);
            reset!(pcb);
            reset!(symbols);
            reset!(footprints);
            reset!(output_job);
            s.manifest
                .documents
                .retain(|d| !removed.contains_key(&d.id));
            s.manifest.update_membership();
            candidate.update_dirty(&[root]);
        } else if keep || self.related_documents(save).contains(&root) {
            new.extend(self.pending.keys().copied());
            ids.extend(&new);
            ids.push(root);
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
        ensure!(
            !group.iter().any(|id| discard.contains(id))
                && candidate
                    .related_documents(&discarded)
                    .iter()
                    .all(|id| discarded.contains(id)),
            "Save or discard related documents together"
        );
        if !discarded.is_empty() {
            let prepared = candidate
                .prepare_discard(&discarded)
                .map_err(anyhow::Error::msg)?;
            candidate.commit_discard(prepared)?;
        }
        project_io::validate_project(&candidate.state)?;
        candidate.mark_saved(&group);
        project_io::validate_project(&candidate.saved)?;
        if !group.is_empty() {
            project_io::save_additions(path, &candidate.state, &group, &new)?;
        }
        if drop_group || !discarded.is_empty() {
            self.undo.clear();
            self.redo.clear();
        } else {
            for h in self.undo.iter_mut().chain(&mut self.redo) {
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
            Self::SignalTools {
                spec: crate::signals::Action::Directives { .. },
            }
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
            | Self::VaryComponents { .. }
            | Self::MoveJunction { .. }
            | Self::DeleteJunction { .. }
            | Self::AnnotateSchematic { .. }
            | Self::BreakWire { .. }
            | Self::SetComponentValues { .. }
            | Self::AddComponent { .. }
            | Self::SetSchematicAppearance { .. }
            | Self::SetSchematicTextPositions { .. }
            | Self::SetSchematicTextPosition { .. }
            | Self::SetSymbolMode { .. }
            | Self::SetPartOptions { .. }
            | Self::PackComponents { .. }
            | Self::SwapPackageUnits { .. }
            | Self::SetComponentUnit { .. }
            | Self::SetComponent { .. }
            | Self::RepositionSchematicSelection { .. }
            | Self::PasteSchematicSelection { .. }
            | Self::TransformSchematicComponent { .. }
            | Self::MoveSchematicComponent { .. }
            | Self::SetSheetDrawing { .. }
            | Self::SetSchematicPage { .. }
            | Self::SetSchematicGrid { .. }
            | Self::DeleteSchematicSelection { .. }
            | Self::DeleteSchematicComponent { .. }
            | Self::PlaceSignalHarness { .. }
            | Self::SetSchematicBus { .. }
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
            Self::MechanicalRules { .. }
            | Self::RestoreBoard { .. }
            | Self::SetPadProbeAccess { .. }
            | Self::SetTestpoint { .. }
            | Self::ManageTestpoints { .. }
            | Self::ArrangeComponents { .. }
            | Self::SetProbeStyle { .. }
            | Self::SetProbeUsage { .. }
            | Self::SetViaTenting { .. }
            | Self::SetPadExpansions { .. }
            | Self::SetDesignatorStroke { .. }
            | Self::SetDesignatorStyle { .. }
            | Self::SetViaDimensions { .. }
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
            | Self::SetStack { .. }
            | Self::SetPolygons { .. }
            | Self::SetBoardOutline { .. }
            | Self::MoveBoard { .. }
            | Self::SetViaDrills { .. }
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
            | Self::EditRoutes { .. }
            | Self::DeformRouteCorner { .. }
            | Self::DragRouteJunction { .. }
            | Self::DragVia { .. }
            | Self::SlideTrackSegment { .. }
            | Self::CommitRoute { .. }
            | Self::CommitRouteWithVias { .. } => &[Pcb],
            Self::CreateVariant { .. }
            | Self::EditVariant { .. }
            | Self::DeleteVariant { .. }
            | Self::SetVariantPaste { .. }
            | Self::SetProjectParameters { .. }
            | Self::SetErcMode { .. }
            | Self::RemoveConstraint { .. }
            | Self::SetConstraint { .. }
            | Self::Undo { .. }
            | Self::Redo { .. } => &[],
            Self::SetOutputVariant { .. }
            | Self::SetFabricationOutput { .. }
            | Self::AddJobOutput { .. }
            | Self::SetAssemblyOutput { .. }
            | Self::EditOutputs { .. }
            | Self::SetOutputJob { .. } => &[OutputJob],
            Self::AcquireResistor { .. }
            | Self::SetStepModel { .. }
            | Self::SaveCustomPart { .. }
            | Self::UpdateFromLibraries { .. }
            | Self::UseRevision { .. }
            | Self::EditSolutions { .. }
            | Self::GenerateFootprints { .. }
            | Self::PutGeneric { .. }
            | Self::ImportLibraryPart { .. }
            | Self::UpdateLibraryUnits { .. } => &[SymbolLibrary],
            Self::StageBoardGateSwap { .. }
            | Self::ResolveBoardGateSwap { .. }
            | Self::ApplyEco { .. } => &[Schematic, Pcb],
        })
        .map_err(EngineError::Hierarchy)
    }
}

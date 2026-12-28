//! History owns complete snapshots, even if an earlier item is later removed
//! (e.g. ActiveBOM removal). Share only exactly equal adjacent libraries.
//! An inactive library is a value in its own right, never a reuse marker.
use super::HistoryItem;
use eda_model::{
    FootprintLibrary, Id, Manifest, OutputJob, Pcb, ProjectState, Schematic, SymbolLibrary,
    bom::Document, project::DrawingFile,
};
use std::{collections::BTreeMap, sync::Arc};

pub(super) struct Snapshot {
    pub(super) manifest: Manifest,
    pub(super) active_bom: Option<Document>,
    pub(super) schematic: Schematic,
    pcb: Pcb,
    symbols: Arc<SymbolLibrary>,
    footprints: Arc<FootprintLibrary>,
    pub(super) other_jobs: BTreeMap<Id, OutputJob>,
    unavailable_jobs: BTreeMap<Id, String>,
    pub(super) output_job: OutputJob,
    drawings: BTreeMap<Id, DrawingFile>,
}

fn share<T: Eq>(value: T, previous: Option<&Arc<T>>) -> Arc<T> {
    if let Some(prior) = previous
        && **prior == value
    {
        return Arc::clone(prior);
    }
    Arc::new(value)
}

impl Snapshot {
    pub(super) fn capture(
        current: &mut ProjectState,
        next: ProjectState,
        stack: &[HistoryItem],
    ) -> Self {
        let ProjectState {
            manifest,
            active_bom,
            schematic,
            pcb,
            symbols,
            footprints,
            other_jobs,
            unavailable_jobs,
            output_job,
            drawings,
        } = std::mem::replace(current, next);
        let prior = stack.last().map(|item| &item.state);
        Self {
            manifest,
            active_bom,
            schematic,
            pcb,
            symbols: share(symbols, prior.map(|p| &p.symbols)),
            footprints: share(footprints, prior.map(|p| &p.footprints)),
            other_jobs,
            unavailable_jobs,
            output_job,
            drawings,
        }
    }

    pub(super) fn restore(self) -> ProjectState {
        ProjectState {
            manifest: self.manifest,
            active_bom: self.active_bom,
            schematic: self.schematic,
            pcb: self.pcb,
            symbols: Arc::unwrap_or_clone(self.symbols),
            footprints: Arc::unwrap_or_clone(self.footprints),
            other_jobs: self.other_jobs,
            unavailable_jobs: self.unavailable_jobs,
            output_job: self.output_job,
            drawings: self.drawings,
        }
    }
}

#[cfg(test)]
mod tests;

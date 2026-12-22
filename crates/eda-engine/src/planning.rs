//! Phase 9A. The electrical graph is independent of preferred connection order.
pub mod batch;
mod graph;
pub mod guided;
mod index;
mod job;
mod topology;
mod trial;
pub use graph::{Connection, Graph, Terminal, ratsnest};
pub use index::Index;
pub use job::{Job, Progress, Report, Scope, preflight};
pub(crate) use trial::apply;
pub use trial::{Proposal, Score, Trial, Workspace, evaluate};

/// Imported zero minima mean unconstrained. They cannot be drawn as a track.
pub fn route_width(r: &eda_model::RuleSettings) -> i64 {
    let min = r.default_track_width;
    let fallback = if min > 0 {
        min
    } else {
        eda_model::RuleSettings::default().default_track_width
    };
    r.preferred_track_width
        .filter(|w| *w > 0)
        .unwrap_or(fallback)
        .min(r.maximum_track_width.unwrap_or(i64::MAX))
        .max(min)
}

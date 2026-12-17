//! Phase 9A. The electrical graph is independent of preferred connection order.
mod graph;
pub mod guided;
mod index;
mod job;
mod trial;
pub use graph::{Connection, Graph, Terminal, ratsnest};
pub use index::Index;
pub use job::{Job, Progress, Report, Scope, preflight};
pub(crate) use trial::apply;
pub use trial::{Proposal, Score, Trial, Workspace, evaluate};

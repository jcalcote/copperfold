use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type Id = Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRevision {
    pub session_id: Id,
    pub sequence: u64,
}

impl ProjectRevision {
    #[must_use]
    pub fn new_session() -> Self {
        Self {
            session_id: Id::new_v4(),
            sequence: 0,
        }
    }

    #[must_use]
    pub fn next(self) -> Self {
        Self {
            sequence: self.sequence + 1,
            ..self
        }
    }
}

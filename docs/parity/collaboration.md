# Collaboration and revision control

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**COL · Baseline review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.16.0 onward.

## Starting points

- Copperfold specifications — [version control](../specs/version-control.md) · [session](../specs/session.md) · [mcp](../specs/mcp.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W12, W13 for Copperfold agent integration
- Track MCP as a Copperfold extension. Agent actions alone do not demonstrate coverage of human collaboration features.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COL-001 Review design changes between revisions | [AD](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) 2026-12-18 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/vcs.rs) | [Matrix](../specs/workflow-matrix.md#project-version-control) | Local Git history comparison on Power IO. |
| COL-002 Recover a previous design revision | [AD](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) 2026-12-18 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/vcs.rs) | [Matrix](../specs/workflow-matrix.md#project-version-control) | Restore and undo retained clean disk state. |
| COL-003 Resolve concurrent changes on separate branches | [AD](https://www.altium.com/documentation/altium-designer/using-external-version-control/git) 2026-12-18 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/vcs.rs) | [Matrix](../specs/workflow-matrix.md#project-version-control) | Local three-way merge. Competing edits rejected. Review manual conflict resolution. |
| COL-004 Review design feedback from a collaborator | [AD](https://www.altium.com/documentation/altium-designer/document-commenting) 2026-12-18 | Undecided | Absent | — | [Spec](../specs/version-control.md) | Unverified | No object-linked comment review workflow found. |
| COL-005 Share managed design data across a team | [AD](https://www.altium.com/documentation/altium-designer/sharing-design) 2026-12-18 | No | Deferred | — | [Spec](../specs/version-control.md) | Unverified | Team hosting deferred. Independent local version control remains in scope. |

# Collaboration and revision control

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**COL · Baseline review 2026-12-18. Scope limited to the tasks below.** Original review window — 0.16.0 onward.

[0.16.0 revision audit](../verification/016-revision-audit.md) · 2026-12-27. M11 will exercise historical comparison and local reconciliation. Live presence, permissions and hosted review require separate evidence.

## Starting points

[S11 agent review](../verification/012-s11.md#acceptance) · 2026-12-24 · [Shared schematic and experiment operations](../specs/012-s11.md). Local wiring advice, engine experiments and proposed model review. Extended ERC queries remain open under DC-409.

- Copperfold specifications — [version control](../specs/version-control.md) · [session](../specs/session.md) · [mcp](../specs/mcp.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W12, W13 for Copperfold agent integration
- Compare [open-design MCP tasks](../specs/retro-14-session.md) against public AD documentation checked 2026-12-21. Track local background ownership and transaction guards separately. Agent actions alone do not demonstrate coverage of human collaboration features.

[0.10.0 audit](../verification/0.10.0-audit.md) · [0.14.0 chapter comparison and follow-up schedule](../verification/0.14.0-audit.md) · 2026-12-26.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COL-001 Review design changes between revisions | [AD](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) 2026-12-27 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/vcs.rs) · [T05](../verification/retro-t05-git.md) · [U1](../verification/011-undo.md) | [Matrix](../specs/workflow-matrix.md#project-version-control) [N1](../verification/011-names.md) | [M11](../verification/016-m11.md) · Two Git and local versions, mixed historical context and unsaved edits. |
| COL-002 Recover a previous design revision | [AD](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) 2026-12-27 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/vcs.rs) · [T05](../verification/retro-t05-git.md) | [Matrix](../specs/workflow-matrix.md#project-version-control) | [M11](../verification/016-m11.md) · Restore, undo and separate recovery copy. |
| COL-003 Resolve concurrent changes on separate branches | [AD](https://www.altium.com/documentation/altium-designer/using-external-version-control/git) 2026-12-27 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/vcs.rs) · [T05](../verification/retro-t05-git.md) | [Matrix](../specs/workflow-matrix.md#project-version-control) | [M11](../verification/016-m11.md) · Local stage selection with backups. External Git completion. |
| COL-004 Review design feedback from a collaborator | [AD](https://www.altium.com/documentation/altium-designer/document-commenting) 2026-12-27 | Undecided | Partial | Alternative | [Spec](../specs/version-control.md) | [Matrix](../specs/workflow-matrix.md#2026-12-27--0160-m11--review-and-recover-revisions) | [M11](../verification/016-m11.md) · Local review references only. Shared threads remain DC-110. |
| COL-005 Share managed design data across a team | [AD](https://www.altium.com/documentation/altium-designer/sharing-design) 2026-12-18 | No | Deferred | — | [Spec](../specs/version-control.md) | Unverified | Team hosting and Renesas 365 system model ECOs deferred to post-1.0. Independent local version control remains in scope. |
| COL-006 Configure Workspace roles and lifecycle permissions | [AD](https://www.altium.com/documentation/altium-designer/connected-workspace) 2026-12-20 | No | Deferred | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | Post-1.0 hosting review including assigned process tasks and PLM approvals. Local revisions cannot enforce Workspace promotion rights. |
| COL-007 Reconcile live PCB or BOM edits by another designer | [AD](https://www.altium.com/documentation/altium-designer/pcb/codesign) 2026-12-20 | No | Deferred | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | Post-1.0 collaboration review including presence indicators and soft locks. Manual local reconciliation remains under COL-003. |

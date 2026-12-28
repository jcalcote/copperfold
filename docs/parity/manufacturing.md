# Manufacturing and assembly

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**MFG · Baseline review 2026-12-18. Scope limited to the tasks below.** Original review window — 0.10.0.

## Starting points

- Copperfold specifications — [outputs](../specs/outputs.md) · [assembly variants](../specs/assembly-variants.md) · [version control](../specs/version-control.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W10

## 0.10.0 chapter audit

[M10 qualification](../verification/0.10.0-m10.md) · 2026-12-20 · MFG-001 through MFG-006. Independent data checks and a saved-job desktop follow-on exercise selected paths. Electrical CAM reconstruction still rejects the external boards, and unassigned checks remain unchecked. No promotion of whole tasks on the strength of a single fixture.

[Capability inventory and named deferrals](../specs/manufacturing-audit.md) · [Independent review](../verification/0.10.0-m1.md) · [Plan](../plans/0.10.0.md). The six rows describe their existing examples only. Track additional objects and follow-on edits by the inventory's subtask IDs.

[0.10.0 audit](../verification/0.10.0-audit.md) · [0.14.0 chapter comparison and follow-up schedule](../verification/0.14.0-audit.md) · 2026-12-26.

2026-12-23 · [M01 output precision and standalone document history](../verification/011-m01.md) adds focused evidence without promoting the parent workflow.

[0.15.0 packaged board revision](../verification/015-m13.md) · [Matrix](../specs/workflow-matrix.md#2026-12-27--0150-m13--lay-004-rul-005-mfg-001002) · 2026-12-27. LAY-004, RUL-005 and MFG-001/002 exercise one saved slide, deletion and repair, regenerated artwork and restoration. Scope unchanged.

[0.16.0 local qualification](../verification/016-m14.md) · [Matrix](../specs/workflow-matrix.md#2026-12-28--0160-m14--local-qualification) · 2026-12-28. Power IO revision, checker and delivery evidence. Parent scope unchanged.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| MFG-001 Configure and rerun an output job | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs) 2026-12-18 | Yes | Partial | Native | [Spec](../specs/outputs.md) | [T12](../verification/retro-t12-exit.md) [R15](../verification/retro-15-reconciliation.md) [Walkthrough](../verification/gate5-power-io/README.md) [R13](../verification/retro-13-outputs.md) | [Named jobs and ordered folders](../verification/0.10.0-m2.md). [PDF containers and ordered print pages](../verification/0.10.0-m8.md). [Independent files, report templates and combined packet](../verification/016-m09.md) · 2026-12-27. Extended PDF settings and managed reuse remain DC-020/105/376.  [Local job adoption](../verification/retro-01-job-default.md) exercised on Linux. |
| MFG-002 Inspect plots and drill spans independently | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data) 2026-12-18 | Yes | Verified | Native | [R15](../verification/retro-15-reconciliation.md) [Walkthrough](../verification/gate5-power-io/README.md) | [W10](../specs/workflow-matrix.md) [R13](../verification/retro-13-outputs.md) | [Two and four foils, X2 and NC](../verification/0.10.0-m3.md). Advanced film and rout profiles remain deferred. |
| MFG-003 Generate variant-specific assembly and placement data | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/assembly-data) [AD2](https://www.altium.com/documentation/altium-designer/variant-manager) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/assembly_variants.rs) | [Walkthrough](../verification/power-io-variants/README.md) [R13](../verification/retro-13-outputs.md) | Economy and dim BOMs, placement and population stencil checked. [M6](../verification/0.10.0-m6.md) covers alternate selection, purchase quantities and separate output variants. [M5](../verification/016-m05.md) and [tests](../../crates/eda-engine/tests/variant_channels.rs) cover Right-only fit and alternate orders with shared metadata. Report templates remain separate. [Test access and cam comparison](../verification/0.10.0-m7.md) limited to supported profiles. |
| MFG-004 Reproduce a manufacturing release from a saved revision | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local) 2026-12-27 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/vcs.rs) | [M9](../verification/0.10.0-m9.md) [T05](../verification/retro-t05-git.md) [Matrix](../specs/workflow-matrix.md#project-version-control) | [Local Project Releaser](../verification/0.10.0-m9.md) and separate tagged workflow. [M12 replay](../verification/016-m12.md) checked two isolated ZIPs. Job settings DC-527/528 and Workspace deferred. |
| MFG-005 Exchange a fabrication package with a CAM tool | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data) 2026-12-18 | Yes | Partial | Native | [Spec](../specs/outputs.md) | [Walkthrough](../verification/gate5-power-io/README.md) [R13](../verification/retro-13-outputs.md) [T06](../verification/retro-t06-readiness.md) | Gerber and NC drill plus a [limited IPC-2581 A review export](../specs/intelligent-exchange.md) ([checks](../verification/0.10.0-m4.md)). [CAM inspection](../specs/cam-inspection.md) of Gerber and drill snapshots ([checks](../verification/0.10.0-m5.md)). No revision B, ODB++ or vendor qualification. [Test access and cam comparison](../verification/0.10.0-m7.md) limited to supported profiles. [Q05](../verification/retro-q05-fabrication.md). [M10](../verification/016-m10.md) · 2026-12-27 · DC-130 qualified. Extended fabrication profiles DC-524, Extended CAM DC-525/526. |
| MFG-006 Change fitted state without changing board copper | [AD](https://www.altium.com/documentation/altium-designer/variant-manager) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/assembly_variants.rs) | [Walkthrough](../verification/power-io-variants/README.md) [R13](../verification/retro-13-outputs.md) | Separate population and paste policies tested. [M6](../verification/0.10.0-m6.md) covers alternate selection, purchase quantities and separate output variants. [M5](../verification/016-m05.md) and [tests](../../crates/eda-engine/tests/variant_channels.rs) cover Right-only fit and alternate orders with shared metadata. Report templates remain separate. |

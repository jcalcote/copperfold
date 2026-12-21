# Project management

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**PRJ · Baseline review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.15.0.

## Starting points

- Copperfold specifications — [session](../specs/session.md) · [native files](../specs/native-files.md) · [domain](../specs/domain.md) · [eco](../specs/eco.md) · [commands](../specs/commands.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W01, W06

[M11 audit](../verification/0.10.0-audit.md) · 2026-12-20 · Current chapter comparison and follow-up schedule.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| PRJ-001 Create a project and manage its documents | [AD](https://www.altium.com/documentation/altium-designer/creating-projects-documents) 2026-12-18 | Yes | Partial | Native | [Spec](../specs/session.md) | [Walkthrough](../verification/document-selection/README.md) | Local creation, [rename](../specs/session.md#document-renaming) and selective close. [Local starter](../verification/retro-01-create.md) tested on Linux. [Design parameters and default locations](../verification/retro-01-options.md) tested on Linux. [Empty projects and first save](../verification/retro-01-empty.md) exercised on Linux. [Local templates](../verification/retro-01-templates.md) exercised on Linux. [Local schematic defaults](../verification/retro-01-defaults.md) exercised on Linux. [PCB defaults and output migration](../verification/retro-01-pcb-default.md) exercised on Linux. [Local job defaults](../verification/retro-01-job-default.md) exercised on Linux. [Drawing defaults](../verification/retro-01-drawing-default.md) exercised on Linux. [Footprint settings](../verification/retro-01-footprint-default.md) exercised on Linux. [Symbol settings](../verification/retro-01-symbol-default.md) exercised on Linux. [ActiveBOM and simultaneous defaults](../verification/retro-01-bom-default.md) exercised on Linux. [Project constraint choice](../verification/retro-01-constraint-mode.md) exercised on Linux. Verify adding and excluding arbitrary sources. |
| PRJ-002 Move a project with local dependencies | [AD](https://www.altium.com/documentation/altium-designer/project-packager) 2026-12-18 | Yes | Partial | Alternative | [Matrix](../specs/workflow-matrix.md#i4--project-owned-component-data--2026-12-17) | Unverified | Imported local dependencies copied. Audit portable archive creation and missing paths. |
| PRJ-003 Recover from an interrupted multi-document save | [AD](https://www.altium.com/documentation/altium-designer/saving-projects-documents) 2026-12-18 | Yes | Verified | Alternative | [Walkthrough](../verification/gate6/README.md) | [Walkthrough](../verification/gate6/README.md) | Per-document recovery on Linux with injected interruptions. Repeat on current builds and other platforms. |
| PRJ-004 Validate and selectively execute a schematic-to-PCB ECO | [AD](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/net_change_eco.rs) | [Walkthrough](../verification/net-split-merge/README.md) | Row validation and split review work. Audit partial execution across dependent rows. |
| PRJ-005 Reopen a project from a previous release | [AD](https://www.altium.com/documentation/altium-designer/saving-projects-documents) 2026-12-18 | Yes | Partial | Native | [Walkthrough](../verification/parity-baseline/README.md) | [Linux checks](../verification/0.10.0-m11.md) | Two shared fixtures across five tags. [Linux checks](../verification/0.10.0-m11.md) include 0.9.0 Power IO. Repeat edited projects from more releases and platforms. |
| PRJ-006 Add a test point to a routed design | [AD](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized) 2026-12-18 | Yes | Verified | Native | [Walkthrough](../verification/power-io-revision/README.md) | [Walkthrough](../verification/power-io-revision/README.md) | TP6 revision on Power IO. Verify equivalent alternate menu entries separately. |
| PRJ-007 Navigate instances of a reused sheet | [AD](https://www.altium.com/documentation/altium-designer/sch-pcb/navigator-panel) 2026-12-18 | Yes | Partial | Native | [Desktop](../../apps/copperfold/src/desktop/ui/hierarchy.rs) | [Matrix](../specs/workflow-matrix.md#w03-03) | Eight nested tabs exercised. Verify parent and child navigation across compiled paths. |

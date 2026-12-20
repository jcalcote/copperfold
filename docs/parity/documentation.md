# Technical documentation

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**DOC · Workflow review 2026-12-19. Scope limited to the tasks below.** [0.9.0 development](../specs/technical-documentation.md)

[Draftsman chapter audit and outstanding coverage](../plans/draftsman-audit.md)

## Starting points

- Copperfold specifications — [assembly variants](../specs/assembly-variants.md) · [outputs](../specs/outputs.md) · [ui](../specs/ui.md)
- [Workflow matrix](../specs/workflow-matrix.md) — Page Options

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DOC-001 Print a schematic at its configured sheet size | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) 2026-12-19 | Yes | Implemented | Native | [Tests](../../crates/eda-engine/tests/publishing.rs) | [Linux checks](../specs/workflow-matrix.md#technical-documentation) | Thin lines may disappear in small previews. Simulated Linux queue verified. Physical print and other platforms unverified. |
| DOC-002 Publish a multi-sheet PDF | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) 2026-12-19 | Yes | Implemented | Native | [Tests](../../crates/eda-engine/tests/publishing.rs) | [Linux checks](../specs/workflow-matrix.md#technical-documentation) | Verify native export chooser and reader navigation. |
| DOC-003 Apply a reusable drawing template | [AD](https://www.altium.com/documentation/altium-designer/draftsman/creating-templates) 2026-12-19 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/publishing.rs) | [Linux checks](../specs/workflow-matrix.md#technical-documentation) | Local drawing layouts. Managed and schematic template workflows remain open. |
| DOC-004 Dimension a fabrication drawing | [AD](https://www.altium.com/documentation/altium-designer/draftsman) 2026-12-19 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/publishing.rs) | [Linux checks](../specs/workflow-matrix.md#technical-documentation) | Tabbed editor with shared job storage. Feature-first placement and tolerance conventions remain open. |
| DOC-005 Refresh an assembly drawing after an ECO | [AD](https://www.altium.com/documentation/altium-designer/draftsman) 2026-12-19 | Yes | Implemented | Alternative | [Tests](../../crates/eda-engine/tests/publishing.rs) | [Linux checks](../specs/workflow-matrix.md#technical-documentation) | Verified refresh after board movement. Exercise desktop ECO refresh and stale recovery. |
| DOC-006 Place a drill table and layer stack illustration | [AD](https://www.altium.com/documentation/altium-designer/draftsman/tables) 2026-12-19 | Yes | Implemented | Alternative | [Tests](../../crates/eda-engine/tests/publishing.rs) | [Linux checks](../specs/workflow-matrix.md#technical-documentation) | Drill key and nominal stack illustration. Verify manual placement and independent counts. |

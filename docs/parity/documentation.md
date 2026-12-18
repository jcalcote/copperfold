# Technical documentation

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**DOC · Baseline review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.9.0.

## Starting points

- Copperfold specifications — [assembly variants](../specs/assembly-variants.md) · [outputs](../specs/outputs.md) · [ui](../specs/ui.md)
- [Workflow matrix](../specs/workflow-matrix.md) — Page Options

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DOC-001 Print a schematic at its configured sheet size | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) 2026-12-18 | Yes | Absent | — | [Desktop](../../apps/copperfold/src/desktop/ui/sheet_page.rs) | Unverified | Paper settings exist. No direct schematic print path found. |
| DOC-002 Publish a multi-sheet PDF | [AD](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) 2026-12-18 | Yes | Absent | — | [Spec](../specs/outputs.md) | Unverified | No multipage schematic PDF generator found. Datasheet downloads are unrelated. |
| DOC-003 Apply a reusable drawing template | [AD](https://www.altium.com/documentation/altium-designer/schematic/creating-templates) 2026-12-18 | Yes | Partial | Native | [Desktop](../../apps/copperfold/src/desktop/ui/sheet_page.rs) | [Walkthrough](../verification/sheet-options/README.md) | Per-sheet title and border settings. No reusable drawing template library found. |
| DOC-004 Dimension a fabrication drawing | [AD](https://www.altium.com/documentation/altium-designer/draftsman) 2026-12-18 | Yes | Absent | — | [Spec](../specs/outputs.md) | Unverified | Board measurement tools do not create an editable dimensioned drawing. |
| DOC-005 Refresh an assembly drawing after an ECO | [AD](https://www.altium.com/documentation/altium-designer/draftsman) 2026-12-18 | Yes | Partial | Alternative | [Spec](../specs/assembly-variants.md) | [Walkthrough](../verification/power-io-variants/README.md) | Regenerate SVGs from an output job. No linked drawing editor found. |
| DOC-006 Place a drill table and layer stack illustration | [AD](https://www.altium.com/documentation/altium-designer/draftsman/tables) 2026-12-18 | Yes | Partial | Alternative | [Desktop](../../apps/copperfold/src/desktop/ui/drill_plots.rs) | Unverified | Generated drill data. Verify table placement and layer stack illustration independently. |

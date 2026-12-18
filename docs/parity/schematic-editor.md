# Schematic editor

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**SCH · Baseline review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.8.0.

## Starting points

- Copperfold specifications — [schematic wiring](../specs/schematic-wiring.md) · [connected drag](../specs/connected-drag.md) · [power ports](../specs/power-ports.md) · [schematic buses](../specs/schematic-buses.md) · [multi part components](../specs/multi-part-components.md) · [schematic symbol rendering](../specs/schematic-symbol-rendering.md) · [schematic colors](../specs/schematic-colors.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W02, W03

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SCH-001 Place and annotate a multi-unit device | [AD](https://www.altium.com/documentation/altium-designer/schematic/annotating-design-components) [AD2](https://www.altium.com/documentation/altium-designer/schematic/placed-components) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/multipart.rs) | [Desktop](../../apps/copperfold/src/desktop/ui/multipart.rs) | Independent units and package identity. Exercise project-wide reannotation and undo. |
| SCH-002 Drag a wired selection past a junction | [AD](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/connected_drag.rs) | [Matrix](../specs/workflow-matrix.md#2026-12-15--drag-a-connected-schematic-section) | Power IO boundary rewiring verified. Repeat with a multiway junction in the drag path. |
| SCH-003 Connect named supplies across sheets | [AD](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/power_ports.rs) | [Matrix](../specs/workflow-matrix.md#2026-12-15--schematic-power-ports) | Exact global names. Audit alternative scope policies separately. |
| SCH-004 Move a labeled bus and its entries | [AD](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/buses.rs) | [Matrix](../specs/workflow-matrix.md#w03-04) | Indexed D bus and attached scalar entries. Group aliases excluded. |
| SCH-005 Revise a repeated channel | [AD](https://www.altium.com/documentation/altium-designer/schematic/creating-multi-channel-design) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/hierarchical_sheet.rs) | [Matrix](../specs/workflow-matrix.md#w03-03) | Explicit instances. Nested repeats and physical annotation need work. |
| SCH-006 Reuse a circuit block in another design | [AD](https://www.altium.com/documentation/altium-designer/schematic/design-reuse/snippets) 2026-12-18 | Yes | Partial | Native | [Desktop](../../apps/copperfold/src/desktop/ui/schematic_blocks.rs) | [Matrix](../specs/workflow-matrix.md#w02-02) | Clipboard blocks in one project. No catalog of portable circuit snippets found. |
| SCH-007 Insert a resistor into an existing connection | [AD](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/series_revision.rs) | [Walkthrough](../verification/series-resistor/README.md) | Power IO input split and ECO reviewed. Audit multi-wire placements separately. |
| SCH-008 Rotate and mirror a placed component | [AD](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) 2026-12-18 | Yes | Verified | Native | [Matrix](../specs/workflow-matrix.md#w02-01) | [Matrix](../specs/workflow-matrix.md#w02-01) | Linux placement and selection gestures. Review imported mirrored annotations separately. |
| SCH-009 Connect dissimilar nets through a signal harness | [AD](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses) 2026-12-18 | Undecided | Absent | — | [Spec](../specs/schematic-buses.md) | Unverified | Indexed buses cannot express typed harness entries. Distinct from physical cabling. |
| SCH-010 Change schematic page size and title block | [AD](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document) 2026-12-18 | Yes | Verified | Native | [Walkthrough](../verification/sheet-options/README.md) | [Walkthrough](../verification/sheet-options/README.md) | Check printed output under DOC-001. |

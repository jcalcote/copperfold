# Component management

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**CMP · Release review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.6.0 P11.

## Starting points

- Copperfold specifications — [component management](../specs/component-management.md) · [component authoring](../specs/component-authoring.md) · [library import](../specs/library-import.md) · [generic library](../specs/generic-library.md) · [parametric packaging](../specs/parametric-packaging.md) · [part providers](../specs/part-providers.md)
- [Workflow matrix](../specs/workflow-matrix.md) — P5–P11

[M11 audit](../verification/0.10.0-audit.md) · 2026-12-20 · Current chapter comparison and follow-up schedule.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| CMP-001 Acquire a manufacturer part | [AD](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts) 2026-12-18 | Yes | Partial | Alternative | [Spec](../specs/library-import.md) | [Matrix](../specs/workflow-matrix.md#part-provider-integration--2026-12-10) | Independent provider and model acquisition. Check missing or ambiguous package matches. |
| CMP-002 Author a component with linked models | [AD](https://www.altium.com/documentation/altium-designer/components-libraries/single-component-editing) [AD2](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) [AD3](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) 2026-12-18 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/authoring.rs) | [Matrix](../specs/workflow-matrix.md#component-authoring--030-development) | Local symbol, lands and models. Placed definition changes limited. |
| CMP-003 Review alternatives in ActiveBOM | [AD](https://www.altium.com/documentation/altium-designer/activebom/managing-solutions) 2026-12-18 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/active_bom.rs) | [Matrix](../specs/workflow-matrix.md#p5p6-and-p8--part-choices-and-activebom) | Independent offers and manual refresh. Recheck price changes and variant effects. |
| CMP-004 Identify outdated library links | [AD](https://www.altium.com/documentation/altium-designer/schematic/updating-components-database-file-based-libraries) 2026-12-18 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/library_updates.rs) | [Matrix](../specs/workflow-matrix.md#p11) | Local project scan including repeated channels. Managed libraries require an adapter. |
| CMP-005 Compare a placed component with its source | [AD](https://www.altium.com/documentation/altium-designer/schematic/updating-components-database-file-based-libraries) 2026-12-18 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/library_updates.rs) | [Matrix](../specs/workflow-matrix.md#p11) | Side-by-side artwork, pads, parameters and model summaries. No STEP surface comparison. |
| CMP-006 Update selected instances across sheets | [AD](https://www.altium.com/documentation/altium-designer/schematic/updating-components-database-file-based-libraries) 2026-12-18 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/library_updates.rs) | [Matrix](../specs/workflow-matrix.md#p11) | Selected generic instances across sheets, local overrides and excluded references. Shared channels update together. |
| CMP-007 Replace a device and verify pin mapping | [AD](https://www.altium.com/documentation/altium-designer/schematic/item-manager) 2026-12-18 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/library_updates.rs) | [Matrix](../specs/workflow-matrix.md#p11) | Mapped replacement and PCB review for single-part project symbols. Multipart and hidden pins remain open. |
| CMP-008 Transfer a reusable generic revision between projects | [AD](https://www.altium.com/documentation/altium-designer/schematic/updating-components-database-file-based-libraries) [AD2](https://www.altium.com/documentation/altium-designer/activebom/managing-solutions) 2026-12-18 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/active_bom.rs) | [Matrix](../specs/workflow-matrix.md#p7--portable-generic-design-revisions) | Local revision files. Destination must review supplier choices. See P7 for desktop evidence. |
| CMP-009 Generate a batch of footprint variants | [AD](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) 2026-12-18 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/generic.rs) | [Matrix](../specs/workflow-matrix.md#p4-project-footprint-batches) | Local tables, fixture templates and repeated generation tested. |
| CMP-010 Copy and edit components in batches | [AD](https://www.altium.com/documentation/altium-designer/components-libraries/batch-component-editing) 2026-12-20 | Undecided | Unassessed | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | Investigate reusable parameter and model copies separately from footprint generation in 0.16.0. |

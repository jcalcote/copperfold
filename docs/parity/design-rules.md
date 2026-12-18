# Design rules and constraints

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**RUL · Baseline review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.7.0.

## Starting points
[0.7.0 reconciliation and qualification plan](../plans/0.7.0.md)

- Copperfold specifications — [rule coverage](../specs/rule-coverage.md) · [rules](../specs/rules.md) · [physical rules](../specs/physical-rules.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W04, W05, W09
- Link individual PCB and schematic check IDs from the rule inventory. Record workflow evidence here without counting the same check twice.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| RUL-001 Diagnose schematic connectivity errors | [AD](https://www.altium.com/documentation/altium-designer/schematic/design-validation) 2026-12-18 | Yes | Partial | Native | [Spec](../specs/rule-coverage.md) | [W04](../specs/workflow-matrix.md) | See SCH01–SCH74. Hidden pins, root ambiguity and duplicate net diagnostics need review. |
| RUL-002 Resolve conflicting rule scopes and priorities | [AD](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/physical.rs) | [Matrix](../specs/workflow-matrix.md#w08-28) | Classes and priority exist. Arbitrary predicate scopes remain narrower. |
| RUL-003 Transfer a schematic constraint to the board | [AD](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/physical.rs) | [W05](../specs/workflow-matrix.md) | Inspect inherited net widths and ECO. Expand cross-domain coverage. |
| RUL-004 Compare interactive enforcement with batch DRC | [AD](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules) [AD2](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/rule_coverage.rs) | [Matrix](../specs/workflow-matrix.md#w08-29) | Test interactive and batch results against the same negative controls across all applicable rules. |
| RUL-005 Locate and resolve a reported violation | [AD](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations) 2026-12-18 | Yes | Verified | Native | [Walkthrough](../verification/power-io-repair/README.md) | [Walkthrough](../verification/power-io-repair/README.md) | Power IO repair path. Rule breadth is separate. |
| RUL-006 Assign and review fabrication testpoints | [AD](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/testpoints.rs) | [Walkthrough](../verification/power-io-test/README.md) | Reopen and filter assigned sites. Expand hidden-side checks. |

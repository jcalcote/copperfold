# Design rules and constraints

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**RUL · Baseline review 2026-12-18. Scope limited to the tasks below.** [0.7.0 local review](../verification/0.7.0-rules.md).

## Starting points
[0.7.0 reconciliation and qualification plan](../plans/0.7.0.md)

- Copperfold specifications — [rule coverage](../specs/rule-coverage.md) · [rules](../specs/rules.md) · [physical rules](../specs/physical-rules.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W04, W05, W09
- Link individual PCB and schematic check IDs from the rule inventory. Record workflow evidence here without counting the same check twice.

[M11 audit](../verification/0.10.0-audit.md) · 2026-12-20 · Current chapter comparison and follow-up schedule.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| RUL-001 Diagnose schematic connectivity errors | [AD](https://www.altium.com/documentation/altium-designer/schematic/design-validation) 2026-12-18 | Yes | Partial | Native | [Spec](../specs/rule-coverage.md) | [Local checks](../verification/0.7.0-rules.md) · [R08](../verification/retro-08-validation.md) [T06](../verification/retro-t06-readiness.md) | See SCH01–SCH74. Hidden pins, sheet references, multipart identity and scalar bus terminals have controls. [X02](../verification/retro-x02-sources.md) checks batch policy and repair. Port pairs, online reporting and alternate views remain incomplete (DC-067, DC-283). |
| RUL-002 Resolve conflicting rule scopes and priorities | [AD](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules) 2026-12-22 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/physical.rs) | [Local checks](../verification/0.7.0-rules.md) · [V09](../verification/retro-v09-rules.md) | Per-cell overrides, object pairs, opposing nets and inheritance tested. [Source and local precedence](../verification/retro-01-constraint-mode.md) exercised on Linux. [X01](../verification/retro-x01-width.md) covers local overrides. See DC-068, DC-222 and DC-281–282 for sets, broader scope handling, navigation and connected copper. |
| RUL-003 Transfer a schematic constraint to the board | [AD](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/physical.rs) | [Local checks](../verification/0.7.0-rules.md) · [R08](../verification/retro-08-validation.md) | Net width ranges and ECO tested. [Power class transfer](../verification/retro-01-constraint-mode.md) exercised on Linux. Changed membership needs reassignment. Directive coverage remains open. |
| RUL-004 Compare interactive enforcement with batch DRC | [AD](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules) [AD2](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/rule_coverage.rs) | [Local checks](../verification/0.7.0-rules.md) [R12](../verification/retro-12-checks.md) [T06](../verification/retro-t06-readiness.md) [T11](../verification/retro-t11-coverage.md) [V04](../verification/retro-v04-cleanup.md) | Width, angle, region spacing and daisy branch controls passed. 0.11.0 compare ordinary DRC with RUL-007 forced manufacturer checks. |
| RUL-005 Locate and resolve a reported violation | [AD](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations) 2026-12-18 | Yes | Verified | Native | [Walkthrough](../verification/power-io-repair/README.md) | [Walkthrough](../verification/power-io-repair/README.md) [R12](../verification/retro-12-checks.md) [T06](../verification/retro-t06-readiness.md) [T11](../verification/retro-t11-coverage.md) | Power IO repair path. Rule breadth is separate. |
| RUL-006 Assign and review fabrication testpoints | [AD](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/testpoints.rs) | [Walkthrough](../verification/power-io-test/README.md) [R12](../verification/retro-12-checks.md) | Reopen and filter assigned sites. Expand hidden-side checks. |
| RUL-007 Switch between saved sets of design rules | [AD](https://www.altium.com/documentation/altium-designer/new) 2026-12-20 | Undecided | Absent | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | Open beta. No equivalent rule set switch found. 0.11.0 check import, switching and Force Batch Check for an additional labeled lower-priority width violation under RUL-004. |
| RUL-008 Diagnose board integrity in PCB Health Check Monitor | [AD](https://www.altium.com/documentation/altium-designer/pcb/health-check-monitor) 2026-12-20 | Undecided | Unassessed | — | [M11 audit](../verification/0.10.0-audit.md) | Unverified | Compare structural checks and repair with existing diagnostics in 0.11.0. |

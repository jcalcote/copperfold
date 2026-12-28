# Design rules and constraints

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**RUL · Baseline review 2026-12-18. Scope limited to the tasks below.** [0.7.0 local review](../verification/0.7.0-rules.md).

## Starting points
[0.7.0 reconciliation and qualification plan](../plans/0.7.0.md)

- Copperfold specifications — [rule coverage](../specs/rule-coverage.md) · [rules](../specs/rules.md) · [physical rules](../specs/physical-rules.md)
- [Workflow matrix](../specs/workflow-matrix.md) — W04, W05, W09
- Link individual PCB and schematic check IDs from the rule inventory. Record workflow evidence here without counting the same check twice.

[0.10.0 audit](../verification/0.10.0-audit.md) · [0.14.0 chapter comparison and follow-up schedule](../verification/0.14.0-audit.md) · 2026-12-26.

[0.15.0 packaged board revision](../verification/015-m13.md) · [Matrix](../specs/workflow-matrix.md#2026-12-27--0150-m13--lay-004-rul-005-mfg-001002) · 2026-12-27. LAY-004, RUL-005 and MFG-001/002 exercise one saved slide, deletion and repair, regenerated artwork and restoration. Scope unchanged.

[0.16.0 local qualification](../verification/016-m14.md) · [Matrix](../specs/workflow-matrix.md#2026-12-28--0160-m14--local-qualification) · 2026-12-28. Power IO revision, checker and delivery evidence. Parent scope unchanged.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| RUL-001 Diagnose schematic connectivity errors | [AD](https://www.altium.com/documentation/altium-designer/schematic/design-validation) 2026-12-27 | Yes | Partial | Native | [Spec](../specs/rule-coverage.md) | [Local checks](../verification/0.7.0-rules.md) · [R08](../verification/retro-08-validation.md) [T06](../verification/retro-t06-readiness.md) [M7](../verification/016-m07.md) | See SCH01–SCH74. Hidden pins, sheet references, multipart identity and scalar bus terminals have controls. [X02](../verification/retro-x02-sources.md) checks batch policy and repair. Port pairs, online reporting and alternate views remain incomplete (DC-067, DC-283). |
| RUL-002 Resolve conflicting rule scopes and priorities | [AD](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules) 2026-12-22 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/physical.rs) | [Local checks](../verification/0.7.0-rules.md) · [X06](../verification/retro-x06-spacing.md) · [V09](../verification/retro-v09-rules.md) | Per-cell overrides, object pairs, opposing nets and inheritance tested. [Source and local precedence](../verification/retro-01-constraint-mode.md) exercised on Linux. [X01](../verification/retro-x01-width.md) covers local overrides. See DC-068, DC-222 and DC-281–282 for sets, broader scope handling, navigation and connected copper. |
| RUL-003 Transfer a schematic constraint to the board | [AD](https://www.altium.com/documentation/altium-designer/sch-pcb/constraint-manager) 2026-12-18 | Yes | Partial | Native | [Tests](../../crates/eda-engine/tests/physical.rs) | [Local checks](../verification/0.7.0-rules.md) · [R08](../verification/retro-08-validation.md) | Net width ranges and ECO tested. [Power class transfer](../verification/retro-01-constraint-mode.md) exercised on Linux. Changed membership needs reassignment. [X05](../verification/retro-x05-widths.md) · [DC-054 directive transfer](../verification/013-m08k2.md) verified. [M6](../verification/016-m06.md) verified layer-specific set changes and comments. DC-292 impedance profiles and DC-520 composite sets remain open. |
| RUL-004 Compare interactive enforcement with batch DRC | [AD](https://www.altium.com/documentation/altium-designer/pcb/defining-scoping-managing-design-rules) [AD2](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations) 2026-12-27 | Yes | Partial | Alternative | [H1–4](../specs/016-m07.md) | [M7](../verification/016-m07.md) | Single-ended portable width sets and forced batch comparison. Broader rule types DC-521. |
| RUL-005 Locate and resolve a reported violation | [AD](https://www.altium.com/documentation/altium-designer/pcb/drc/interrogating-resolving-design-violations) 2026-12-23 | Yes | Verified | Native | [Walkthrough](../verification/power-io-repair/README.md) | [Walkthrough](../verification/power-io-repair/README.md) [X09](../verification/retro-x09-exit.md) [R12](../verification/retro-12-checks.md) [T06](../verification/retro-t06-readiness.md) [T11](../verification/retro-t11-coverage.md) [M03](../verification/011-m03.md) | Power IO repair path. [X03](../verification/retro-x03-integrity.md) checks placement and edge diagnosis. [X04](../verification/retro-x04-waivers.md) covers individual waiver review. See DC-026, 098, 152 and 290–291 for separate workflows. |
| RUL-006 Assign and review fabrication testpoints | [AD](https://www.altium.com/documentation/altium-designer/pcb/adding-testpoints) 2026-12-18 | Yes | Verified | Native | [Tests](../../crates/eda-engine/tests/testpoints.rs) | [Walkthrough](../verification/power-io-test/README.md) [R12](../verification/retro-12-checks.md) | Reopen and filter assigned sites. Expand hidden-side checks. |
| RUL-007 Switch between saved sets of design rules | [AD](https://www.altium.com/documentation/altium-designer/new) 2026-12-27 | Undecided | Partial | Alternative | [H1–4](../specs/016-m07.md) | [M7](../verification/016-m07.md) [Release](../verification/016-m12.md) | Single-ended portable width sets and forced batch comparison. Broader rule types DC-521. |
| RUL-008 Diagnose board integrity in PCB Health Check Monitor | [AD](https://www.altium.com/documentation/altium-designer/pcb/health-check-monitor) 2026-12-27 | Undecided | Partial | Alternative | [H1–4](../specs/016-m07.md) | [M7](../verification/016-m07.md) [Release](../verification/016-m12.md) | Shelved polygons, reviewed restoration and output safeguards. More health checks DC-522. |

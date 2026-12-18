# Altium workflow parity inventory

Permanent inventory · 2026-12-18 · [Permanent 1.0 release criterion](../adr/0068-permanent-release-criterion.md) · [Roadmap](../plans/road-to-1.0.md)

The inventory answers which Altium tasks Copperfold must support and what remains. The initial audit is pending. Earlier informal coverage estimates are unsuitable as a baseline.

## Topic register

Each file owns its task IDs. Use the topic prefix and the next unused number, such as `CMP-008`. Keep IDs stable when sorting or revising tasks. Link related work across topics by ID. The existing W, PCB and SCH rule references retain their original meanings. Use the hyphen to distinguish inventory entries from those references.

| Topic | Prefix | Proposed review window | Chapter audit |
| --- | --- | --- | --- |
| [Design environment](design-environment.md) | ENV | 0.14.0 | Pending |
| [Project management](project-management.md) | PRJ | 0.15.0 | Pending |
| [Schematic editor](schematic-editor.md) | SCH | 0.8.0 | Pending |
| [PCB editor](pcb-editor.md) | LAY | 0.11.0 | Pending |
| [Component management](component-management.md) | CMP | 0.6.0 P11 | Pending |
| [Design rules and constraints](design-rules.md) | RUL | 0.7.0 | Pending |
| [Circuit simulation](simulation.md) | SIM | 0.12.0 | Pending |
| [Manufacturing and assembly](manufacturing.md) | MFG | 0.10.0 | Pending |
| [Technical documentation](documentation.md) | DOC | 0.9.0 | Pending |
| [Mechanical integration](mechanical.md) | MEC | 0.15.0 | Pending |
| [Design interoperability](interoperability.md) | IO | 0.13.0 | Pending |
| [Collaboration and revision control](collaboration.md) | COL | 0.16.0 onward | Pending |
| [Advanced systems](advanced-systems.md) | ADV | Specialist scope review | Pending |

The initial rows are prompts for investigation. They do not assert Altium behavior, establish 1.0 requirements or measure Copperfold coverage. Replace Pending with a dated source during review. Update each chapter audit to In progress or Reviewed with the date and scope. Record subsequent changes when the reference evolves.

## Initial audit

1. Walk the [Altium Designer documentation](https://www.altium.com/documentation/altium-designer) by chapter under the [reference-use policy](../specs/reference-provenance.md). Record source URL, date and version when available.
2. Expand the topic files as each area is audited. Cover design environment, project management, schematic editor, PCB editor, component management, design rules, simulation, manufacturing, documentation, mechanical integration, interoperability, collaboration and advanced systems.
3. Give each independently testable user task a stable ID. Include the next ordinary edit, failure and recovery. Cross-link shared tasks instead of counting them repeatedly.
4. Match tasks to specifications, code, tests and [workflow evidence](../specs/workflow-matrix.md). Reuse existing rule and workflow IDs where possible. Distinguish unexamined behavior from a confirmed gap.
5. Review required tasks, proposed deferrals and blockers against the roadmap. Publish counts by area with unassessed entries visible. Record unaudited chapters separately. Revisit affected entries with every milestone.

## Entry format

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |

Use **Yes**, **No** or **Undecided** for scope. Start at **Unassessed** until inspected. Use **Absent** for a confirmed missing workflow, **Partial** for incomplete operations, **Implemented** for an available workflow awaiting verification, **Verified** for both acceptance checks and **Qualified** for successful representative real-world use. Mark intentionally excluded tasks **Deferred** with a reason.

Record **Alternative** in the counterpart column when Copperfold substitutes independent infrastructure or a different interaction. Describe its effect on the user. This lets an alternative also carry a verification status.

For design evidence record the fixture, build, platform, action and verified outcome. For interaction evidence record actual menu and context entries, keys, mouse targets, feedback, completion and recovery. Identify untested alternatives explicitly. Link to detailed evidence rather than duplicating it. Reopen affected checks after regressions or significant changes.

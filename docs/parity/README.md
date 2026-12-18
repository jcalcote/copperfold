# Altium workflow parity inventory

Proposed method · 2026-12-18 · [Roadmap and 1.0 criteria](../plans/road-to-1.0.md)

The inventory answers which Altium tasks Copperfold must support and what remains. The initial audit is pending. Earlier informal coverage estimates are unsuitable as a baseline.

## Initial audit

1. Walk the [Altium Designer documentation](https://www.altium.com/documentation/altium-designer) by chapter under the [reference-use policy](../specs/reference-provenance.md). Record source URL, date and version when available.
2. Create topic files as each area is audited. Cover design environment, project management, schematic editor, PCB editor, component management, design rules, simulation, manufacturing, documentation, mechanical integration, interoperability, collaboration and advanced systems.
3. Give each independently testable user task a stable ID. Include the next ordinary edit, failure and recovery. Cross-link shared tasks instead of counting them repeatedly.
4. Match tasks to specifications, code, tests and [workflow evidence](../specs/workflow-matrix.md). Reuse existing rule and workflow IDs where possible. Distinguish unexamined behavior from a confirmed gap.
5. Review required tasks, proposed deferrals and blockers against the roadmap. Publish counts by area with unassessed entries visible. Record unaudited chapters separately. Revisit affected entries with every milestone.

## Entry format

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |

Use **Yes**, **No** or **Undecided** for scope. Start at **Unassessed** until inspected. Use **Absent** for a confirmed missing workflow, **Partial** for incomplete operations, **Implemented** for an available workflow awaiting verification, **Verified** for both acceptance checks and **Qualified** for successful representative real-world use. Mark intentionally excluded tasks **Deferred** with a reason.

Record **Alternative** in the counterpart column when Copperfold substitutes independent infrastructure or a different interaction. Describe its effect on the user. This lets an alternative also carry a verification status.

For design evidence record the fixture, build, platform, action and verified outcome. For interaction evidence record actual menu and context entries, keys, mouse targets, feedback, completion and recovery. Identify untested alternatives explicitly. Link to detailed evidence rather than duplicating it. Reopen affected checks after regressions or significant changes.

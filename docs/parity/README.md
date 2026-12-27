# Altium workflow parity inventory

Permanent inventory · 2026-12-26 · [Permanent 1.0 release criterion](../adr/0068-permanent-release-criterion.md) · [Roadmap](../plans/road-to-1.0.md)

The inventory answers which Altium tasks Copperfold must support and what remains. The [first baseline](../verification/parity-baseline/README.md) reviews selected tasks across every topic. It identifies further areas to inventory. Earlier informal percentages are not comparable with these counts.

See [Deferred capabilities](../plans/deferred-capabilities.md) for work found during release audits, its user impact and the check required to close each item.

The [finding roadmap](../plans/finding-roadmap.md) assigns open items to milestones. These planning estimates earn no verification credit.

## Topic register

The [0.14.0 comprehensive review](../verification/0.14.0-audit.md) revisited all 13 topics on 2026-12-26. It updates the [0.10.0 audit](../verification/0.10.0-audit.md) and sets the next checks. The table preserves original windows and selected topic reviews. The [candidate snapshot](history/2026-12-26-v0.14.0-candidate.json) records 121 required tasks, including 41 verified within their stated limits. Eleven tasks await scope decisions and eleven are deferred.

Each file owns its task IDs. Use the topic prefix and the next unused number, such as `CMP-008`. Keep IDs stable when sorting or revising tasks. Link related work across topics by ID. The existing W, PCB and SCH rule references retain their original meanings. Use the hyphen to distinguish inventory entries from those references.

| Topic | Prefix | Original review window | Earlier review |
| --- | --- | --- | --- |
| [Design environment](design-environment.md) | ENV | 0.14.0 | Initial pass 2026-12-18 |
| [Project management](project-management.md) | PRJ | 0.15.0 | Initial pass 2026-12-18 |
| [Schematic editor](schematic-editor.md) | SCH | 0.8.0 | [Release review](../verification/0.8.0-schematic.md) |
| [PCB editor](pcb-editor.md) | LAY | 0.11.0 | Initial pass 2026-12-18 |
| [Component management](component-management.md) | CMP | 0.6.0 P11 | [Release review 2026-12-18](../verification/0.6.0-p11.md) |
| [Design rules and constraints](design-rules.md) | RUL | 0.7.0 | [Local review 2026-12-18](../verification/0.7.0-rules.md) |
| [Circuit simulation](simulation.md) | SIM | 0.12.0 | [Simulation review 2026-12-24](../verification/012-s12.md) |
| [Manufacturing and assembly](manufacturing.md) | MFG | 0.10.0 | [Scope review 2026-12-20](../verification/0.10.0-m1.md) |
| [Technical documentation](documentation.md) | DOC | 0.9.0 | [Retrospective 2026-12-23](../verification/retro-z09-exit.md) |
| [Mechanical integration](mechanical.md) | MEC | 0.15.0 | Initial pass 2026-12-18 |
| [Design interoperability](interoperability.md) | IO | 0.13.0 | [Migration review 2026-12-26](../verification/013-m12.md) |
| [Collaboration and revision control](collaboration.md) | COL | 0.16.0 onward | Initial pass 2026-12-18 |
| [Advanced systems](advanced-systems.md) | ADV | Specialist scope review | Initial pass 2026-12-18 |

## Reports and recurring reviews

From the repository root, run `python3 scripts/parity.py` and open `target/parity.html` locally. The report links to Copperfold evidence. Keep dated third-party references in the engineering inventory. The [user guide](../for-altium-users.md) links once to the documentation home and explains differences without depending on specific external pages. It needs no network connection to display. Filter by area, status, scope or text. Click a task ID for its source inventory. Regenerate after editing. CI checks the inventory, including historical task IDs, dated sources and local links. Human review determines whether linked evidence is sufficient.

Run `python3 scripts/parity.py --update-readme` when the counts or snapshot change. Commit the summary along with the underlying edits. CI checks it on pull requests. On main the [Pages workflow](../../.github/workflows/pages.yml) publishes the dashboard at [Progress](https://jcalcote.github.io/copperfold/progress/) as part of the Copperfold website. Public links to engineering evidence and tests use the exact commit checked by the workflow. Issue links open GitHub drafts and never submit them automatically.

Follow the [website build instructions](../website.md) to preview the dashboard with the rest of the site. Source links resolve publicly after the commit reaches GitHub.

| Review | When | What to record |
| --- | --- | --- |
| Baseline | Before P11 | Record current scope, evidence, gaps and unreviewed areas. |
| Release | Before every release | Review changed tasks, ordinary follow-on edits, reported regressions and affected adjacent workflows. Reopen stale evidence. Compare the candidate with the previous snapshot. |
| Comprehensive | Every three to four development releases, next in 0.17.0 or 0.18.0 | Revisit all public chapters, including new features, deferred areas and prior scope decisions. Update the roadmap and refresh evidence for critical workflows. |

After reviewing the report, run `python3 scripts/parity.py --snapshot YYYY-MM-DD-label --update-readme` with a dated release or audit label. Commit the new file in [history](history/) with the inventory and verification notes. Keep previous snapshots unchanged. Each preserves task IDs, scope and status. Git retains the corresponding source and evidence links. Compare the same IDs before interpreting changes in totals. A newly discovered requirement can increase the open count without any regression.

The required denominator includes every **Yes** row. The verified count within it includes **Verified** and **Qualified**. Report other scopes separately. A required task can be incomplete or lack evidence. Neither passing tests alone nor the aggregate count satisfies [ADR 0068](../adr/0068-permanent-release-criterion.md). Scope assignments are working recommendations until reviewed for release.

## Chapter review procedure

Apply the [four conformance checks](../../AGENTS.md#feature-completeness-and-conformance) to each major subsystem. Include lifecycle gaps, independent review findings and tutorial failures in the release review.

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

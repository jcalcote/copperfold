# First parity baseline

2026-12-18 · Linux x86-64 · source 81f7ab5 · 0.6.0 development after P10

## Snapshot

[2026-12-18 baseline](../../parity/history/2026-12-18-p10.json) · 94 tasks across 13 areas. The 83 proposed 1.0 requirements include 32 verified in their recorded scope, four implemented pending acceptance, 42 partial and five absent. No task is marked qualified. Four scope decisions remain open and seven specialist tasks are deferred. These counts describe the audited set only.

The five absent requirements are project-wide library freshness checks, selective updates across sheets, schematic printing, multipage schematic PDF and fabrication drawing dimensioning. The four undecided tasks concern shortcut customization, schematic signal harnesses, native Altium migration and object-linked collaboration.

## Scope and limits

The [topic register](../../parity/README.md) covers 13 areas. The review followed public Altium documentation linked on each row, Copperfold specifications, implementation, regression scenarios and previous desktop records. The reference is the [public documentation overview](https://www.altium.com/documentation/altium-designer) and the linked task pages as of this review. ADV-005 used the publicly indexed overview of Power Analyzer because the page required JavaScript verification. No licensed installation or Altium output was used.

This is a first pass over selected workflows. It does not establish exhaustive chapter coverage, fresh desktop acceptance on every build or equivalent behavior in a live Altium session. A reference may describe an adjacent capability when the Copperfold goal is interoperability or an independent alternative. In particular, the import of Altium files into Copperfold is a migration goal. Older evidence applies only to its stated scope and platform. A link to code or a spec identifies the area inspected. It cannot by itself establish interaction verification.

Topics still needing a deeper inventory include individual editor commands and shortcuts, every rule predicate and exception, variants of the simulation analyses, component editor primitives, drawing objects, CAM editing, import dialects, scripting and extensions, MCAD collaboration, managed data and requirements, workspace administration, installation and deployment. Review the 139 [rule rows](../../specs/rule-coverage.md) separately. Their counts would distort workflow totals.

## Checks rerun

- Locked workspace build, formatting, Clippy with warnings denied, 558 tests passed, 19 ignored. MCP smoke advertised 164 tools and exercised selected edits, stale requests, routing, save and reopen.
- The offline inventory guard initially rejected the added physical recipe field. Reviewed generic fit, density, stencil and ECO cases, updated the field inventory and reran the guard. 47 rule identifiers and 79 scenario links. No new rule credited.
- PRJ-005 used disposable copies extracted with `git archive` from tags v0.1.0 through v0.5.0. For each tag extract `fixtures/power_io` and `fixtures/catalog_power_io` in a separate directory. Run `target/debug/copperfold cli <manifest> <action>` in separate processes for project, eco, erc, drc, save, project, eco, erc and drc. Compare JSON result values. All ten project summaries were unchanged, both checks were clean and ECO counts remained 24 for the unpopulated board and zero for the routed board. Each fixture has one Git tree across all five tags. Add edited examples containing each generation’s new records before claiming broad migration coverage.

## Decisions to revisit

1. Keep P11 next. CMP-004 and CMP-006 lack a workflow. CMP-005 and CMP-007 have narrower alternatives. Rehearse a late device replacement on a repeated sheet with attached copper.
2. Keep the 0.7 rule audit and explicit negative controls. A successful suite cannot by itself establish detection of an unsupported rule.
3. Preserve a separate documentation milestone. Test printing, PDF and dimensioned fabrication drawings independently of Gerber and drill output.
4. Assess the undecided requirements before release. In particular, distinguish schematic harnesses from physical cable design, and design migration from native file compatibility.

## Qualification backlog

Use authorized disposable designs. Retain reproducible public or synthetic equivalents for any private evidence. Record build, OS, expected and measured results, desktop gestures, cancellation and observed defects. Never add private project data to the repository.

| Workload | Existing evidence | Required extension |
| --- | --- | --- |
| Ordinary board | [Power IO](../power-io-revision/README.md) and [two populations](../power-io-variants/README.md) | Perform a late component update through ECO and regenerated outputs in one run. |
| Repeated channels | [Import and revision evidence](../../specs/workflow-matrix.md#i5--private-two-layer-import-acceptance--2026-12-17) | Update one instance and then all instances, compare connectivity, DRC and CAM against the intended changes. |
| Dense multilayer board | [Small routing benchmark](../../benchmarks/batch-routing.md) | Acquire an independently licensed representative board, verify constrained escape, plane edits, recovery and CAM. A six-net maze does not qualify. |
| Recovery and scale | [Fault injection](../gate6/README.md) | Repeat on current Linux, Windows and macOS builds with mixed objects and extended edit sessions. |

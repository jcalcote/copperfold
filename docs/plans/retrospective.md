# Requalifying releases 0.1.0 through 0.9.0

Authorized 2026-12-21. Work on current main before 0.11.0. Preserve the original tags, releases, later behavior and unrelated local work. Local commits only.

## Order and status

Complete and commit each release's review, fixes, regressions and evidence before opening the next. These entry points are reminders. Derive the complete inventory from each tag, including changes absent from release notes.

| Release | Tagged commit | Starting material | Status |
| --- | --- | --- | --- |
| [0.1.0](../releases/0.1.0.md) | d6f1e5f | [Initial desktop journey and tooling](retro-0.1.0.md) | [Reviewed locally](../verification/retro-15-reconciliation.md) · 2026-12-22 |
| [0.2.0](../releases/0.2.0.md) | 60d24fd | [KiCad projects, channels, pours, simulation](retro-0.2.0.md) | [Reviewed locally](../verification/retro-q09-exit.md) · 2026-12-22 |
| [0.3.0](../releases/0.3.0.md) | eebd17e | [Part authoring, assembly, simulation, project history](retro-0.3.0.md) | [Reviewed locally](../verification/retro-t12-exit.md) · 2026-12-22 |
| [0.4.0](../releases/0.4.0.md) | 13a3817 | Generic parts, footprints and schematic workflows | [Reviewed locally](../verification/retro-u10-exit.md) · 2026-12-22 |
| [0.5.0](../releases/0.5.0.md) | 5176e61 | Buses, board construction and routing | [Reviewed locally](../verification/retro-v19-exit.md) · 2026-12-22 |
| [0.6.0](../releases/0.6.0.md) | 08f9b40 | Packages, revisions and sourcing | [Reviewed locally](../verification/retro-w09-exit.md) · 2026-12-22 |
| [0.7.0](../releases/0.7.0.md) | 324f9df | Rule selection, violations and repair | [Reviewed locally](../verification/retro-x09-exit.md) · 2026-12-23 |
| [0.8.0](../releases/0.8.0.md) | 0eedfc6 | Reuse, repeated channels and transfer | [Reviewed locally](../verification/retro-y07-exit.md) · 2026-12-23 |
| [0.9.0](../releases/0.9.0.md) | 28e802f | Drawing creation, editing and publication | [Reviewed locally](../verification/retro-z09-exit.md) · 2026-12-23 |

## Review policy

Use the [milestone skill](../../.agents/skills/copperfold-milestone/SKILL.md) and the [coverage review](retro-0.1.0.md#mandatory-design-coverage-review) for each workflow. Compare the previous and current tag, inspect the actual historical surfaces and reconcile with current behavior. Include follow-on operations, defaults, other entry paths, cancellation and failure. Record replaced or removed functions. Trace fixes forward to cover later extensions and reopen affected checks.

For a Copperfold-specific function with **no public Altium counterpart**, record the dated search, nearest related workflow and why comparison cannot answer the question. Only that portion may skip independent design review per the author's instruction. Pin the intended behavior from the repository's specs, historical contract, user intent and testable invariants. Review any comparable user interaction normally, even if its backend is unique.

Every workflow requires fresh independent implementation review, including unchanged code. Require reproducible counterexamples and adversarial tests against the contract. Route fixes through the implementer and independently retest. Preserve previous findings and their disposition. Record inspected versus exercised behavior and platform limitations. Follow the integration, quality, evidence and local commit gates before advancing. No retrospective certification of historical binaries.

## Scope of retrospective fixes

Author decision 2026-12-21, effective after finishing R03b-S. Applies across 0.1.0–0.9.0 and supersedes earlier automatic expansion of required children. Preserve completed work. Keep the broad independent design inventory. Before handoff, map each finding to an original user task and ask what step fails, becomes unfamiliar, loses work or gives an incorrect result without the fix. Repair those steps fully, including ordinary alternate paths and recovery. Do not require new adjacent workflows to close the original task. Recheck scope at implementation review if new evidence changes the answer.

Keep separate capabilities in the release audit inventory with public or historical evidence, user impact, named owner and a reproducible future check. Link from parity or matrix. A later release owns review of what it actually delivered. If no tag included the capability, assign a named future milestone. These items remain visible, receive no parity credit and do not block the current release audit. Use the [deferred capabilities register](deferred-capabilities.md) for every release. Check for an existing ID before adding one. Reconcile both discoveries and incoming assignments at each release exit.

## Verification batches

Group related fixes under one reviewed workflow. Collect findings before returning the set to the implementer. During iteration run the smallest relevant crate tests and build a desktop binary only when exercising changed behavior. Share the same verified binary for independent exercises against the same revision. Avoid concurrent Cargo jobs waiting on the same target directory.

After independent retest run one full acceptance suite on the combined candidate before the local commit. Record the candidate hash, commands, results and any remaining limitations once. A failing check reopens affected tests and dependencies. Repeat full acceptance if the candidate code changes after the suite. Documentation-only edits need the affected documentation and link checks. Keep the design comparison, independent implementation review, desktop exercise and release reconciliation.

## Cross-release evidence

Use these earlier exercises to target new counterexamples and identify regressions. They do not count as approval of a later release. At each release record which earlier results still apply, which changed and which findings came from newly examined behavior. Keep design omissions separate from implementation defects and regressions. Compare findings per reviewed workflow alongside elapsed review time. An early release with many shared workflows is a poor basis for projecting the remaining duration.

| Later release | Evidence already available from 0.1.0 review | Examples still requiring independent review |
| --- | --- | --- |
| 0.2.0 | [Default simulation deck after copying and relocating a project](../verification/retro-02-save.md) | Model mapping, solver results and probe interaction |
| 0.3.0 | [Editing paired libraries](../verification/retro-02-libraries.md) | Custom model authoring, assembly and project history |
| 0.4.0 | [Wizard validation and placement from a standalone library](../verification/retro-02-free-parts.md) | Generated geometry, numbering and family coverage |
| 0.5.0 | [Four-layer board defaults and fabrication job interaction](../verification/retro-01-pcb-default.md) | Routing and layer transitions, bus editing |
| 0.6.0 | [Package wizard and offline reuse](../verification/retro-02-free-parts.md) | Manufacturer dimensions, revision and sourcing changes |
| 0.7.0 | [Constraint workflow selection and migration](../verification/retro-01-constraint-mode.md) | Actual rule evaluation and violation repair |
| 0.8.0 | [Hierarchical copy and compiled pin groups](../verification/retro-02-save.md) | Repeated channel editing and transfer |
| 0.9.0 | [Drawing defaults](../verification/retro-01-drawing-default.md) and [document saves](../verification/retro-02-save.md) | Dimension interaction, refresh and printed results |

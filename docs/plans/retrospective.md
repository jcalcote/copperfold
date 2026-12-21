# Requalifying releases 0.1.0 through 0.9.0

Authorized 2026-12-21. Work on current main before 0.11.0. Preserve the original tags, releases, later behavior and unrelated local work. Local commits only.

## Order and status

Complete and commit each release's review, fixes, regressions and evidence before opening the next. These entry points are reminders. Derive the complete inventory from each tag, including changes absent from release notes.

| Release | Tagged commit | Starting material | Status |
| --- | --- | --- | --- |
| [0.1.0](../releases/0.1.0.md) | d6f1e5f | [Initial desktop journey and tooling](retro-0.1.0.md) | In progress |
| [0.2.0](../releases/0.2.0.md) | 60d24fd | KiCad projects, channels, pours, simulation | Queued |
| [0.3.0](../releases/0.3.0.md) | eebd17e | Part authoring, assembly, simulation, project history | Queued |
| [0.4.0](../releases/0.4.0.md) | 13a3817 | Generic parts, footprints and schematic workflows | Queued |
| [0.5.0](../releases/0.5.0.md) | 5176e61 | Buses, board construction and routing | Queued |
| [0.6.0](../releases/0.6.0.md) | 08f9b40 | Packages, revisions and sourcing | Queued |
| [0.7.0](../releases/0.7.0.md) | 324f9df | Rule selection, violations and repair | Queued |
| [0.8.0](../releases/0.8.0.md) | 0eedfc6 | Reuse, repeated channels and transfer | Queued |
| [0.9.0](../releases/0.9.0.md) | 28e802f | Drawing creation, editing and publication | Queued |

## Review policy

Use the [milestone skill](../../.agents/skills/copperfold-milestone/SKILL.md) and the [coverage review](retro-0.1.0.md#mandatory-design-coverage-review) for each workflow. Compare the previous and current tag, inspect the actual historical surfaces and reconcile with current behavior. Include follow-on operations, defaults, other entry paths, cancellation and failure. Record replaced or removed functions. Trace fixes forward to cover later extensions and reopen affected checks.

For a Copperfold-specific function with **no public Altium counterpart**, record the dated search, nearest related workflow and why comparison cannot answer the question. Only that portion may skip independent design review per the author's instruction. Pin the intended behavior from the repository's specs, historical contract, user intent and testable invariants. Review any comparable user interaction normally, even if its backend is unique.

Every workflow requires fresh independent implementation review, including unchanged code. Require reproducible counterexamples and adversarial tests against the contract. Route fixes through the implementer and independently retest. Preserve previous findings and their disposition. Record inspected versus exercised behavior and platform limitations. Follow the integration, quality, evidence and local commit gates before advancing. No retrospective certification of historical binaries.

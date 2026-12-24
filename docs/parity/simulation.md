# Circuit simulation

[Parity inventory](README.md) · [Roadmap](../plans/road-to-1.0.md) · [Reference policy](../specs/reference-provenance.md)

**SIM · Baseline review 2026-12-18. Scope limited to the tasks below.** Proposed review window — 0.12.0.

## Starting points

- Copperfold specifications — [simulation](../specs/simulation.md)
- [Workflow matrix](../specs/workflow-matrix.md) — Simulation Dashboard

[M11 audit](../verification/0.10.0-audit.md) · 2026-12-20 · Current chapter comparison and follow-up schedule.

[S1 audit](../verification/012-s01-audit.md) · 2026-12-23 · [0.12.0 sequence](../plans/0.12.0.md) covers the five tasks and related open findings. No status change from desk review.

## Tasks

| ID and user task | Altium source and date | Required for 1.0 | Status | Counterpart | Design evidence | Interaction evidence | Gap, next release or deferral reason |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SIM-001 Bind a vendor model to device pins | [AD](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) 2026-12-18 | Yes | Partial | Alternative | [Tests](../../crates/eda-engine/tests/simulation.rs) | [Matrix](../specs/workflow-matrix.md#simulation-model-acquisition-and-verification--linux--2026-12-14) | [S3](../specs/workflow-matrix.md#vendor-model-compatibility--2026-12-24) covers Windows-1252, inheritance and failure recovery. [S2 discovery](../specs/workflow-matrix.md#simulation-model-discovery--2026-12-24) covers configured libraries and acquired suggestions. Restricted syntax and explicit mapping review. More vendor libraries needed. [Q07](../verification/retro-q07-simulation.md) [T01](../verification/retro-t01-assets.md) [T02](../verification/retro-t02-drivers.md) [T04](../verification/retro-t04-logic.md) [S4](../specs/workflow-matrix.md#simulation-assignment-management--2026-12-24). |
| SIM-002 Diagnose unsupported model inputs | [AD](https://www.altium.com/documentation/altium-designer/circuit-simulation/verifying-preparing-project) 2026-12-18 | Yes | Partial | Alternative | [Spec](../specs/simulation.md) | [Matrix](../specs/workflow-matrix.md#simulation-model-acquisition-and-verification--linux--2026-12-14) | [S3](../specs/workflow-matrix.md#vendor-model-compatibility--2026-12-24) covers Windows-1252, inheritance and failure recovery. [S2](../verification/012-s02.md) rejects stale definitions. Parser rejects unsupported constructs. Audit error recovery and source locations. [Q07](../verification/retro-q07-simulation.md) [T01](../verification/retro-t01-assets.md) [T02](../verification/retro-t02-drivers.md) [T04](../verification/retro-t04-logic.md) [S4](../specs/workflow-matrix.md#simulation-assignment-management--2026-12-24). |
| SIM-003 Inspect a DC operating point | [AD](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running) 2026-12-18 | Yes | Implemented | Alternative | [Tests](../../crates/eda-engine/tests/simulation.rs) | [Matrix](../specs/workflow-matrix.md#simulation-dashboard--2026-12-13) | ngspice DC path. Recheck readouts on a clean install. [Q07](../verification/retro-q07-simulation.md) [Q08](../verification/retro-q08-probes.md) [T01](../verification/retro-t01-assets.md) [T02](../verification/retro-t02-drivers.md) [T04](../verification/retro-t04-logic.md) [S4](../specs/workflow-matrix.md#simulation-assignment-management--2026-12-24). |
| SIM-004 Probe a transient waveform on the schematic | [AD](https://www.altium.com/documentation/altium-designer/circuit-simulation/results) 2026-12-18 | Yes | Implemented | Alternative | [Tests](../../crates/eda-engine/tests/simulation.rs) | [Matrix](../specs/workflow-matrix.md#schematic-simulation-probes-and-offline-package--2026-12-14) | Synthetic AC editor result and separate transient solver tests. Exercise a real transient through the UI. [Q07](../verification/retro-q07-simulation.md) [Q08](../verification/retro-q08-probes.md) [Portable solver](../verification/retro-q09-exit.md) [T02](../verification/retro-t02-drivers.md) [T04](../verification/retro-t04-logic.md) |
| SIM-005 Compare parameter sweep traces | [AD](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running) [AD2](https://www.altium.com/documentation/altium-designer/circuit-simulation/results) 2026-12-18 | Yes | Verified | Alternative | [Tests](../../crates/eda-engine/tests/simulation.rs) | [Matrix](../specs/workflow-matrix.md#repeated-analyses-and-waveform-comparison--linux--2026-12-14) | Supply sweep, pass selection and limit results. Broader analysis modes unassessed. [T03](../verification/retro-t03-sweeps.md) [T04](../verification/retro-t04-logic.md) |

# Documentation

The design documents explain planned changes. Specifications will define behavior that implementations and tests must satisfy. Architecture decision records (ADRs) will record choices and their reasons.

## Designs

| Document | Status | Scope |
| --- | --- | --- |
| [Altium Designer clone](designs/altium-eda-application.md) | Proposed | First complete power and I/O board workflow, shared engine, native files, desktop, CLI, and MCP. |

The accepted [concepts brief](../concepts_brief.md) records the project direction that led to this design.

## Specifications

The [specification index](specs/README.md) lists the first-slice contracts and fixture. The [desktop workflow reference](specs/ui.md) and [workflow matrix](specs/workflow-matrix.md) record the Altium-documented first-board journey and its evidence limits. The [implementation sequence](plans/first-slice.md) gives buildable gates. The [ADR index](adr/README.md) records accepted architecture choices.

Keep the relevant specification, workflow evidence, ADR, and index current when behavior changes. Proposed contracts become released only with implementation tests and golden artifacts.

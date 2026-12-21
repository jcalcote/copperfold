# Copperfold documentation

The design documents explain planned changes. Specifications will define behavior that implementations and tests must satisfy. Architecture decision records (ADRs) will record choices and their reasons.

[Website build and maintenance](website.md) · [Roadmap to 1.0](plans/road-to-1.0.md) · [Altium workflow parity inventory](parity/README.md)

[Copperfold for Altium Designer users](for-altium-users.md) explains differences, alternatives and limits.

[Check probe assignments and compare exported films](electrical-checks.md)

## Running a milestone

Use the repository skill [`$copperfold-milestone`](../.agents/skills/copperfold-milestone/SKILL.md) from a Copperfold checkout. Example requests include the following.

- `$copperfold-milestone Specify M2 and complete its independent design review. Stop before coding.`
- `$copperfold-milestone Implement M2 through M4 in order, including both reviews and local acceptance.`
- `$copperfold-milestone Resume the authorized sequence from the last recorded review.`

See the [specification template](../.agents/skills/copperfold-milestone/assets/specification.md), [review record](../.agents/skills/copperfold-milestone/assets/review.md) and [decision](adr/0081-milestone-reviews.md).

## Designs

| Document | Status | Scope |
| --- | --- | --- |
| [Copperfold application design](designs/altium-eda-application.md) | Proposed | First complete power and I/O board workflow, shared engine, native files, desktop, CLI, and MCP. |

The accepted [concepts brief](../concepts_brief.md) records the project direction that led to this design.

## Specifications

The [specification index](specs/README.md) lists the first-slice contracts and fixture. The [desktop workflow reference](specs/ui.md) and [workflow matrix](specs/workflow-matrix.md) record the Altium-documented first-board journey and its evidence limits. The [implementation sequence](plans/first-slice.md) gives buildable gates. The [ADR index](adr/README.md) records accepted architecture choices.

Keep the relevant specification, workflow evidence, ADR, and index current when behavior changes. Proposed contracts become released only with implementation tests and golden artifacts.

## Verification

The [external board regression inventory](verification/external-boards.md) tracks six pinned KiCad designs, conversion blockers, visual comparisons and redistribution review.

The [2026-11-28 partial-board desktop journey](verification/desktop-journey-2026-11-28.md) records capture, ECO, two placements, one manual route, checks, save/reopen, outputs, and visible MCP edits. The [2026-11-29 routed-board verification](verification/desktop-routed-2026-11-29.md) records opening and inspecting a fully connected golden board, a clean DRC, passing outputs, and Save All/reopen. The [Gate 4 desktop journey](verification/gate4-power-io/README.md) records full placement and routing from the starter. The [Gate 5 verification](verification/gate5-power-io/README.md) records independent CAM geometry and matching desktop, CLI and MCP exports.

The [Gate 6 record](verification/gate6/README.md) covers interrupted-save recovery, Linux high-DPI interaction, Windows packaging and the measured five-second save target.

The routed-board revision walkthrough adds TP6 to IO_IN and checks what survives a late change, from schematic wiring through re-export. It includes the revised native project and independently decoded fabrication files. [TP6 desktop revision](verification/power-io-revision/README.md)

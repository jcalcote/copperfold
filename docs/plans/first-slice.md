# First-slice implementation sequence

**Status:** Proposed plan, 2026-11-28

The target is an **Altium Designer clone**. Each gate produces an observable part of the first power and I/O journey, then extends it. The [workflow matrix](../specs/workflow-matrix.md) is the parity ledger; the [reference board](../specs/reference-board.md) is authored by the implementation team.

When planning a milestone, review the [open parity gaps](../specs/workflow-matrix.md#parity-gap-backlog) for the workflows it touches and name the IDs selected for implementation. At closeout, update those entries with the result and evidence. Carry unfinished IDs forward with their current status.

Before implementing a supported desktop task, read the public Altium documentation for the actions a designer normally takes immediately afterward. Write a fixture journey that includes an ordinary change of mind after the board has acquired more state. For placement and routing, place D1, route both pins, then reposition it using connected-track drag. Check the preview, physical contacts, undo and saved board. The implementation team runs the journey and records which steps work, which have a workaround, and which block completion. A result for initial placement covers only initial placement.

For this workflow experiment, milestone evidence should identify which ordinary continuation gaps the team found during reference review or desktop testing and which the author first encountered after handoff. That distinction shows whether successive milestones reduce the UX discovery work falling to the author. PhotoCraft publishes a comparable end-to-end workflow assessment and a ranked list of behavioral gaps. [PhotoCraft roadmap](https://github.com/storytold/photocraft/blob/main/docs/roadmap.md) · [PhotoCraft gaps](https://github.com/storytold/photocraft/blob/main/docs/gaps.md)

| Gate | Buildable result | Acceptance evidence |
| --- | --- | --- |
| 0. Freeze fixture and bytes | Complete fixture footprint geometry, canonical native serialization order, golden CFB/manifest/output-job files, text inspection grammar, and source-pinned Rust workspace. | Golden files parse/reopen; schema and fixture checks are reviewed; format gaps in [native files](../specs/native-files.md) are closed. |
| 1. Model and files | Project, documents, IDs, fixed-point units, component/pin/pad binding, save/reopen, and local history. | Netlist oracle matches fixture; deterministic no-edit save; malformed-stream and interrupted-save tests pass. |
| 2. Engine and ECO | Shared commands, revisioned queries, undo, compile/connectivity, ECO proposal/validation/execute. | Reference schematic updates PCB; rename preserves identity/routing; partial valid ECO and stale ECO cases pass. |
| 3. Session and agent surface | One visible/background owner, same-user IPC, CLI, stdio MCP, revision broadcast. | Two-process lock tests; visible MCP edit and stale edit; background save/reopen on all three target OSes. |
| 4. Desktop journey | Altium-oriented shell, schematic capture, footprint binding, ECO review, placement, and manual routing. | The implementation team completes the fixture in the desktop, records each action and blocker against [ui.md](../specs/ui.md), and updates the workflow matrix. This is an internal journey check, not a live Altium comparison. |
| 5. Checks and fabrication | ERC/DRC, output job, Gerber/drill/report generation. | Fixture passes; seeded faults return exact rule IDs; independent parsers validate exported geometry. |
| 6. Recovery, scale, portability | Fault-injected save recovery, 50k/500k-object benchmarks, Windows/macOS/Linux CI and smoke checks. | Actual timing report, durable-flush status, clean Clippy, tests, and platform UI findings. |

Each gate runs formatting, build, meaningful tests, and Clippy with warnings denied on the pinned toolchain. A gate may prototype later work, but its acceptance cannot rely on unimplemented later capabilities. When Altium documentation can settle a supported interaction, use that evidence and update the workflow matrix before changing behavior. A proposed departure needs an ADR stating its effect on an Altium user's task.

Gate 4 passed the complete Power IO desktop journey on Linux on 2026-11-30. See the [saved project, GUI evidence and CAM check](../verification/gate4-power-io/README.md). The implementation team supplies the board and records blockers; it does not ask the author to design or certify the fixture. Live Altium product/output research is subject to the [reference-use boundary](../specs/reference-provenance.md).

**Interim status, 2026-11-29:** Gate 0 now has both the empty ECO fixture and a separate fully routed golden board, each with pinned native bytes; the routed fixture has readable footprint geometry and board layout exports. Gate 5 now has independent Gerber/Excellon parser checks for both the post-ECO empty board and routed board, with the latter reporting clean DRC and `passed` outputs. Gate 4 has a partial human journey on the empty fixture, plus desktop open/inspection/check/save/reopen/output on the routed fixture. A complete human placement and manual-route pass from the empty fixture is still the main acceptance gap. The [routed desktop evidence](../verification/desktop-routed-2026-11-29.md) distinguishes these paths.

The first-slice documents are proposals for review, not evidence that implementation exists. Gate 0 closes their explicitly named byte-level fixture gaps; later gates report observed behavior and remaining differences rather than claiming full parity from a feature list.

Gate 5 passed the Power IO software checks on Linux on 2026-11-30. The saved desktop board passed full CAM geometry comparison, seeded fault detection and repair, and same-session output equivalence across desktop, CLI and MCP. Gate 6 covers recovery, scale and portability. [Gate 5 evidence](../verification/gate5-power-io/README.md)

Gate 6 passed recovery, 50k/500k mixed-object saves and the scaled desktop walkthrough on Linux on 2026-12-01. Windows x64 has a cross-built trial package. Apple Silicon passed the compiler and Clippy checks. Native Windows and macOS acceptance are open. [Platform and recovery evidence](../verification/gate6/README.md)

# First-slice implementation sequence

**Status:** Proposed plan, 2026-11-28

The target is an **Altium Designer clone**. Each gate produces an observable part of the first power and I/O journey, then extends it. The [workflow matrix](../specs/workflow-matrix.md) is the parity ledger; the [reference board](../specs/reference-board.md) is authored by the implementation team.

| Gate | Buildable result | Acceptance evidence |
| --- | --- | --- |
| 0. Freeze fixture and bytes | Complete fixture footprint geometry, canonical native serialization order, golden CFB/manifest/output-job files, text inspection grammar, and source-pinned Rust workspace. | Golden files parse/reopen; schema and fixture checks are reviewed; format gaps in [native files](../specs/native-files.md) are closed. |
| 1. Model and files | Project, documents, IDs, fixed-point units, component/pin/pad binding, save/reopen, and local history. | Netlist oracle matches fixture; deterministic no-edit save; malformed-stream and interrupted-save tests pass. |
| 2. Engine and ECO | Shared commands, revisioned queries, undo, compile/connectivity, ECO proposal/validation/execute. | Reference schematic updates PCB; rename preserves identity/routing; partial valid ECO and stale ECO cases pass. |
| 3. Session and agent surface | One visible/background owner, same-user IPC, CLI, stdio MCP, revision broadcast. | Two-process lock tests; visible MCP edit and stale edit; background save/reopen on all three target OSes. |
| 4. Desktop journey | Altium-oriented shell, schematic capture, footprint binding, ECO review, placement, and manual routing. | A person completes the fixture using the supported Altium-style journey; UI evidence in [ui.md](../specs/ui.md) and the workflow matrix is updated. |
| 5. Checks and fabrication | ERC/DRC, output job, Gerber/drill/report generation. | Fixture passes; seeded faults return exact rule IDs; independent parsers validate exported geometry. |
| 6. Recovery, scale, portability | Fault-injected save recovery, 50k/500k-object benchmarks, Windows/macOS/Linux CI and smoke checks. | Actual timing report, durable-flush status, clean Clippy, tests, and platform UI findings. |

Each gate runs formatting, build, meaningful tests, and Clippy with warnings denied on the pinned toolchain. A gate may prototype later work, but its acceptance cannot rely on unimplemented later capabilities. When Altium documentation can settle a supported interaction, use that evidence and update the workflow matrix before changing behavior. A proposed departure needs an ADR stating its effect on an Altium user's task.

The first-slice documents are proposals for review, not evidence that implementation exists. Gate 0 closes their explicitly named byte-level fixture gaps; later gates report observed behavior and remaining differences rather than claiming full parity from a feature list.

# U05 · Wire spans and port direction

[Contract](../specs/retro-u05-wires.md) · [Plan](../plans/retro-0.4.0.md). Baseline 7a2ea1c. Linux x86-64, 2026-12-22.

Baseline. MCP tools/list specified object for target. On temporary three-wire T, scalar target refused, coordinate slide accepted and stale slide refused. Undo restored IDs and vertices. Batch containing a full span across T rejected. Removing left interval up to T and separate straight wire in one action retained right half and vertical branch. Undo restored both records and IDs. On hierarchical Power IO, changed first IO port Right, Down, Left, Up and Auto by MCP. All other port fields stayed identical.

X11. Opened IO, zoomed four Page Ups at IO_OUT, clicked body. X reversed horizontal, Space rotated and Y switched vertical direction. Ctrl+S, fresh readback showed Down, retained original anchor and I/O, PDF text bounds were vertical.

Design returned 0b7fcf31. Blocking physical partitions and cleanup, major tutorial, editing, transforms and automation, minor evidence mapping. Approved 7a2a842c. Adjacent DC-052–054, 057, 182 and 187–188.

Baseline Linux X11 tutorial. Disposable generic R1 and R3 (20k, 0805) and Q1 (NPN). Zoom three Page Ups, Ctrl+W, R1 lower pin click, Space and Q1 base click. Without relaunch, hovered R3 lower pin, Enter, then Q1 collector, Enter. Esc and Ctrl+S. Compiled readback confirmed R1.2–Q1.1 and R3.2–Q1.3. The automatic value text overlapped the vertical exit, marked DC-189 for U07. Selected R3 wire and dragged right into U with fixed ends. Returned to straight. Right-click first bend on R1 run → Edit Wire Vertex 2. Row 2 marked. Add inserted duplicate row 3 with Apply disabled and distinct-points prompt. Canceled.

## Implementation review

9c813324 returned. The independent reviewer exercised eight slide and return cases, malformed spans with Redo available, and T cleanup across split, unsplit and separate records including Undo and Redo. All 37 connected-drag tests passed. Additional challenges surfaced four issues.

- D1 blocking. A bus entry touching the interior of a wire was left behind during a slide. Four nets became five and ERC reported a broken bus and single pin.
- D1 blocking. Exposing an endpoint on a bare bus crossing during a cut joined two independent D0 pins.
- D4 major. X11 selected IO_OUT, dragged its body while holding Space. Reopen showed Auto. Moving up had happened to produce the desired Down tip by inference. Moving down instead exposed the lost rotation.
- D5 major. Native sheet order varied on reopen. The orientation test failed five times in ten when checking by list index.

Candidate X11 and MCP. First build 96babf23 repeated tutorial including save and native readback, U out and back, vertex 2 Add and cancel. On 9c813324 repeated the MCP batch and five facings. Selected IO_OUT and lengthened with its tail handle. Reopen retained native length 5692817. On a fresh tutorial sheet Ctrl+W, anchor, Insert and three Shift+Space changes reached Auto Wire. Fixed first leg and pressed Tab. Point to Point Router showed Avoid crossing wires. Resume retained the earlier leg. Hover through Q1 produced a detour. Clicking inside the body showed blocked feedback with no commit. Guided around the outside using a waypoint, blue cross on the base, Enter then Esc and save. Readback contained one five-point path ending at Q1.1. The router avoids the body but its leg can cross the NPN caption (DC-189). Crossing preference, label hotspot, sheet symbol and enclosed end also exercised by the connected-drag tests.

Linux X11 T fixture. Selected horizontal at left then clicked interval for red handles. Two Shift-clicks on the lower wire gave a two-segment count. Delete and Ctrl+S left only the upper right and downward legs. Ctrl+Z and Ctrl+S. New MCP sessions on original and reopened copies returned identical wire records sorted by ID (SHA-256 f641b71e…).

Corrected ecc05b28. D1 compares bus taps and diagnostics on slide and rejects exposed bus endpoints on gap, break and interval removal. D4 checks the selected kind before consuming rotation. D5 compares by sheet ID. Focused engine checks passed including both reported bus cases and cut variants. 30 consecutive KiCad reopens passed. Held drag test covers both Space directions. Repeated real MCP batch and port checks. Repeated downward X11 drag with Space held mid-gesture. Down persisted instead of inferred Up. The lead and remote pin remained connected. Independent native readback against original hierarchical Power IO found zero ECO and equal BOM, ERC, DRC and PCB after excluding revision. The explicit direction can put a wire behind the port. Auto avoids that in this example. Print uses an estimate for automatic text length.

Independent retest approved ecc05b28. Both counterexamples rejected with connectivity intact. Nearby valid slide retained four nets and clean ERC, with exact wire restoration through Undo, rejected slide and Redo. Passed 20 more KiCad repeats, 37 connected drag, 21 bus, seven desktop hierarchy and five independent scratch cases. No licensed comparison.

Batch u05A. The first workspace run passed 1,268 tests with 33 ignored and one failure. The unrelated free document publication_roundtrip_and_local_history test received local history lock warnings. Retried its whole binary on unchanged inputs, 361 passed with two ignored. DC-190 records the intermittent warning for investigation.

Acceptance ecc05b28. 1,269 passed after retry and 33 ignored. Formatting, locked workspace build, all-target Clippy with warnings denied, MCP and desktop smokes, parity generation, 84 paired rule scenarios and Windows GNU compile passed. No native Windows or macOS session.

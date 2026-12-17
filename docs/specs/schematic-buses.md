# Schematic buses

Reference reviewed 2026-12-17, Altium Designer [Bundling Multiple Nets into Buses & Signal Harnesses](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses). Public documentation only. See [ADR 0061](../adr/0061-schematic-buses.md) and [acceptance evidence](workflow-matrix.md#w03-04).

## Draw and connect

1. Choose **Place → Bus** on a schematic, in the canvas context menu or from the wiring group on the Active Bar. Click or press Enter to start and fix vertices. Shift+Space cycles 90°, 45° and any angle. Space changes the leading segment. Backspace or Delete retracts a point. Esc or right-click finishes the current drawing, then exits on a second use. A snapped connection can finish it earlier.
2. Use **Place → Net Label**, Tab and the Net Name field to put a name such as `D[0..3]` on the trunk. An ascending or descending range is inclusive. It declares valid names D0 through D3. Only used nets are emitted.
3. Run a wire to the trunk and label that wire with its member name. For two members sharing a tap use **Place → Bus Entry**. Click the bus end first, then wire to the free diagonal endpoint with the wire tool. Space and Shift+Space rotate the preview in opposite directions. X and Y reflect it. Tab opens placement properties including the run in grid steps. Esc or right-click exits. Two bare wires meeting at one point still connect to each other.
4. To cross a sheet boundary, put a bus and a range label on each side. Place the matching range port on the child and sheet entry on its parent symbol. Use the same order throughout. Existing sheet synchronization and interface direction checks apply. Entries and ports alone do not assign member names.
5. Select or double-click the line for width and color in Properties. A branch vertex on another trunk creates a junction. Crossing segment interiors have no junction. Move, box select, copy, paste, rotate, Delete and Undo use the drawing selection machinery. Copy captures exactly the selected objects. With connected drag, a trunk carries attached branches, entries and range labels. Attached wire ends stretch. A displaced interface can receive an orthogonal bus extension. A change that loses a previously resolved tap or scalar island is rejected. An ordinary disconnected move can require subsequent repairs.

## Compilation and diagnostics

The native model stores a sheet-local ID, ordered points, entry flag, width in µm and optional RGB. A diagonal entry has two points in trunk-to-wire order. Independent coordinate rounding permits one native unit of difference between nonzero axial lengths. Copperfold permits 10–5000 µm widths and at most 65,536 consecutive unsigned indices. Numeric suffixes are canonical decimal. Existing scalar name scope and case handling apply. Matching local names on separate sheets need an interface or global connection. A range label never creates a scalar junction.

**ERC_BUS** diagnoses missing or malformed ranges, conflicting declarations, detached entries, mismatched terminal ranges and unresolved or out-of-range members. **ERC_BUS_ORDER** defaults to warning for reversed declarations of the same range on a trunk. Select the reported position, repair the name or connection and validate again. Unused indices create no phantom wires, pins or PCB nets.

## Verification and limits

Run `cargo run -p eda-engine --example bus_reference -- /tmp/copperfold-bus` with a new directory, then open `bus.edaproj`. Sheet1 uses entries and Receiver uses direct connections. Validate, inspect the four independent connector nets and update the PCB. The fixture already has placements. The ECO should be empty. The buses integration tests also start from an empty board and apply a new ECO.

The default entry run rounds 2.54 mm to grid steps. Width, color and run defaults are Copperfold choices. Bus junction dots are derived. Breaking existing segments at autojunctions, arbitrary segment reshaping in the canvas, automatic cross-sheet block refactoring with buses, alternate notation, group aliases, indexed Repeat fan-out and signal harnesses remain open. Use the shared set-bus command to replace an explicit path. No live Altium comparison.

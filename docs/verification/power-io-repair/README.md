# Power IO repair workflows

## Replace a routed connection

On 2026-12-03 the Linux desktop opened a copy of routed Power IO. With Bottom active and the other layer hidden, selecting and deleting the short GND track between (33.5, 10) and (33.5, 12) mm opened the connection. The shared DRC returned one `DRC_UNROUTED` for two GND islands. Interactive Routing picked up the interior of the adjacent bottom diagonal near (35.5, 14) mm. The destination ring identified the existing GND via at (33.5, 10) mm. Clicking it committed the repair. [Preview](track-to-via.png)

Readback showed the new Bottom track ending at the exact via center, unchanged via count, and zero DRC findings. Undo brought back the open connection. Redo, Save All and a fresh desktop open retained the same 35 tracks and eight vias with zero findings. The engine regression also deletes a mixed track/via selection, rejects non-copper members atomically and restores the original objects on undo. [Regression](../../../crates/eda-engine/tests/reference_board.rs)

## Repair a floating net label

On December 3 the Linux desktop placed a second label on a copy of Power IO. In Net Label mode, Tab opened Properties. The operator entered `vin12`, resumed placement, clicked empty sheet space and pressed Escape. The attached session reported exactly one floating-label error at that anchor, even though another label named VIN12 was electrically connected.

Dragging the label text onto the wire between J1 and F1 removed the error. The shared session reported zero ERC findings and zero ECO rows. Properties showed the attached position at (26.999946, 35) mm. Delete Net Label, Undo, Save All, Close Project and a fresh desktop launch retained the repaired label's ID, spelling and coordinates. [Selected label and anchor fields](net-label-properties.png)

## Locate and correct a check finding

On 2026-12-03 the Linux desktop opened the repaired copy of Power IO. The attached session moved the extra VIN12 label to (50, 90) mm and narrowed a bottom-layer GND track to 0.10 mm. All diagnosis and correction then used the desktop.

1. Project » Validate PCB Project reported one floating label. Locate violation zoomed to its anchor. F11 opened the selected label's Properties. Applying (27, 35) mm restored its wire contact. Messages showed the old revision, disabled its navigation links, and Run ERC returned zero findings.
2. The DRC tab ran independently. Double-clicking its width violation from the schematic opened the PCB, activated Bottom Layer and marked the GND trace. Messages displayed the measured 0.10 mm and required 0.25 mm. Applying 0.25 mm in Properties and rerunning DRC returned zero findings. Save All and Close Project completed the pass. [Width violation and Properties](locate-track-width.png)
3. After reopening, removing that track through the attached session separated two GND islands. From the schematic, double-clicking the DRC row opened the PCB at the gap with both contributors selected. Clicking the U1 pad 2 link centered that individual pad and its Properties showed GND. Undo restored the route. Both checks returned zero at the same revision. [Gap and individual contributor links](locate-ground-gap.png)

The desktop pass covered a floating label, insufficient width and an open connection. Unit tests additionally check diagnostic coordinates for intersecting tracks, separated copper and a hole inside a rounded land. Other finding types have engine coverage of varying depth. Windows and macOS interaction remain unverified for this workflow.

## Slide the labeled wire from TP4 to U2

On 2026-12-03 the Linux desktop opened a disposable copy of routed Power IO. Before the fix, selecting the horizontal wire between TP4-1 and U2-2 and dragging it down produced “schematic drag would change net connectivity” at revision 0. The wire had an interior IO_IN label. A separate IO_IN label connects the J3 stub to the same net.

After the fix, the same drag formed two orthogonal jogs and carried the IO_IN hotspot down. ERC returned zero findings at revision 1. Undo restored the straight wire and label together. Dragging up a short distance succeeded with zero ERC findings at revision 3. Extending the upward drag past the neighboring U2-1 pin was rejected at revision 3. The accepted upper position survived Save All and reopening. Dragging that reopened segment back through the pin baseline and down again kept the label attached and passed ERC. [Reopened wire dragged below the pins](tp4-labeled-wire.png)

The engine regression checks both directions on the horizontal IO_IN and vertical LED_A wires. It compares the compiled nets, checks the other label coordinates and returns the segment to its original line. Undo restores the wire and label geometry together. [Regression](../../../crates/eda-engine/tests/reference_board.rs)

## Drag the branched +5V rail

On 2026-12-04 the Linux desktop opened a disposable copy of routed Power IO. Before this change, dragging the U1-3 to J2-1 rail down was rejected at revision 0. The following run used pointer input in the desktop and read-only inspection of its live project session.

| Gesture | Observed result |
| --- | --- |
| Select the +5V rail and drag it down one 0.5 mm grid step. | Four rings marked the prospective T-junctions. The C2, C3 and R1 wires shortened, the TP2 wire lengthened, and the +5V label followed. Both rail ends stayed attached to their pins. Readback at revision 1 found five changed wires, four moved junctions and one moved label. ERC reported zero findings and Update PCB proposed zero rows. [Live preview](rail-branch-preview.png) |
| Drag the middle segment back to its starting line and release. | The rail returned to two vertices. At revision 2 every wire, label, junction, component and pin binding matched its baseline data exactly. |
| Undo once, then drag the rail down past J2-2. | Undo restored the entire one-step offset. The blocked preview circled J2-2 on GND and named the pin beside the pointer. Releasing kept revision 3 and the last accepted geometry. [Blocked drag](rail-blocked-j2.png) |
| Save All and reopen in a fresh desktop owner. | Readback matched the accepted one-step geometry exactly. ERC again returned zero findings. |

The regression also covers a vertical rail with an implicit T-junction, a branch drawn toward the rail, and two physically separate wires carrying the same net name. A drag joining those separate runs is rejected atomically. [Fixture regression](../../../crates/eda-engine/tests/schematic_rail.rs)

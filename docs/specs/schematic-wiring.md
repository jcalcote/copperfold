# Schematic wiring

The interaction reference is Altium's [Creating Circuit Connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) and [Schematic Preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic), reviewed 2026-12-15. [ADR 0031](../adr/0031-schematic-wire-spans.md) records the implementation decisions.

## Place

Choose **Place → Wire**, canvas **Place → Wire**, the active bar, **Ctrl+W** or **P, W**. Click or press Enter for the start. A blue cross identifies an electrical snap. Shift+E toggles object snapping during wiring. The grid remains independent. Tab pauses for Properties. Resume or Esc returns from the pause.

Shift+Space cycles the modes in the following order.

| Mode | Click or Enter | Space |
| --- | --- | --- |
| 90° (initial) | Fix the solid segment. The dashed leg follows the pointer. | Alternate horizontal and vertical first |
| 45° | Fix the solid segment. The dashed leg follows the pointer. | Alternate diagonal first and last |
| Any Angle | Place a direct segment | No visible bend |
| Auto Wire | Place a complete orthogonal path to this waypoint | No manual bend |

Clicking a snapped destination finishes the whole path. Backspace or Delete retracts one committed draft leg. Esc or right-click finishes anchored geometry, then exits on repetition. A single anchor leaves no wire. Auto Wire checks straight, elbow and offset lanes against component and sheet bodies, reserved wire spans and electrical points. Avoid crossing wires increases the cost of crossings. When blocked, the draft remains in place for an intermediate click. Copperfold uses bounded candidates and a checkbox. Altium's timeout and continuous crossing control remain open.

## Edit

- Drag an unselected wire to pick up the whole object. Always Drag and Ctrl govern external connections as in [connected selection drag](connected-drag.md).
- Click once to select a wire. Hover for the segment cursor or vertex ring. Drag a selected segment to slide it with its ends anchored. On rectilinear wires, attached perpendicular branches, junctions and labels follow where connectivity permits. Angled slides use a vertical offset. Complex branch changes may be refused.
- Click a selected span again to see red handles. Shift-click another wire and Shift-click again on the desired segment to extend the set. Delete removes the marked intervals up to the next junction. Esc clears sub-selection. The context menu also offers **Delete Wire Segment**. A whole-wire delete remains available in Properties.
- Drag a vertex to reshape adjacent edges. Dragging a free end can change connectivity. A blue cross shows a snap and a free-end warning identifies a drop without a target. Escape or right-click cancels a drag. Check ERC after intentional disconnection.
- Hold a vertex and press Delete, or right-click it to delete or edit that numbered row. Removing a corner joins its neighbors directly. Right-click a segment and choose **Insert Wire Vertex…** to adjust a new row before applying. The vertex table uses millimeters. An unchanged inline insertion is redundant with optimization enabled.
- Use Undo to recover the original geometry and IDs. See [straight runs](connected-drag.md#straight-runs) for automatic cleanup. The existing Break Wire gap tool remains axis-aligned. Sub-selection does not yet provide Altium's SCH List panel.

## Display

Preferences → Schematic → Graphical Editing chooses the [generic symbol mode](generic-library.md#display-modes), including ANSI zigzags or unfilled IEC rectangles for generated two-pin resistors and the fixed resistor template. Authored imported graphics retain their library style. The default is a Copperfold choice. No cleanup action or retroactive library edit is required.

Child ports scale with sheet text. Dragging one [reroutes its lead to the first fixed node](connected-drag.md#first-fixed-node). Select a port or float one during placement. X reverses a horizontal tip and Y reverses a vertical one. Space rotates counterclockwise, Shift+Space clockwise. **Properties → Point toward** sets an explicit direction or Auto. The anchor stays fixed. A port's I/O type remains independent. Altium's separate flat off-sheet connector semantics are outside this change.

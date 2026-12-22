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
- Use Undo to recover the original geometry and IDs. See [straight runs](connected-drag.md#straight-runs) for automatic cleanup. Break Wire clips to an electrical span on straight and angled wires. Sub-selection does not yet provide Altium's SCH List panel.

## Display

Preferences → Schematic → Graphical Editing chooses the [generic symbol mode](generic-library.md#display-modes), including ANSI zigzags or unfilled IEC rectangles for generated two-pin resistors and the fixed resistor template. Authored imported graphics retain their library style. The default is a Copperfold choice. No cleanup action or retroactive library edit is required.

Child ports scale with sheet text. Dragging one [reroutes its lead to the first fixed node](connected-drag.md#first-fixed-node). Select a port or float one during placement. X reverses a horizontal tip and Y reverses a vertical one. Space rotates counterclockwise, Shift+Space clockwise. **Properties → Point toward** sets an explicit direction or Auto. The anchor stays fixed. A port's I/O type remains independent. Altium's separate flat off-sheet connector semantics are outside this change.

## Wiring and repair · 2026-12-21

See the [R06 acceptance cases and dated sources](retro-06-wiring.md) and [ADR 0120](../adr/0120-native-schematic-connectivity.md). Additional references are the [shortcut table](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) and [schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic), consulted 2026-12-21.

View → Grids separates the document's visible eye and snap interval from user preferences for snapping, electrical capture radius in screen pixels and visible interval. A visible interval of zero follows the snap step. View → Toggle Units selects the presets for G and Shift+G. Ctrl+Shift+G toggles visibility. Ctrl+Shift temporarily bypasses the snap lattice. Shift+E toggles electrical snapping. User presets and Break Wire options live under Schematic wiring. The page's border, ink, paper and font scale use the document's page transaction. Applying a page format preserves existing title fields, including Drawn by.

Insert while wiring adds a point. Hold a selected span and press Insert to open its coordinates in the indexed vertex editor. Enabling automatic splitting inserts handles at new T contacts during wire placement and preserves the original wire IDs. Automatic dots and orthogonal crossover bridges are display choices. Use Place → Junction to join a crossing explicitly.

Edit → Break Wire targets the span under the cursor. Space cycles grid multiple, fixed length and whole segment. Click or Enter repeats cuts and Esc or right-click exits. The highlighted interval is the actual cut, limited by the picked span. Properties controls the length and independent box and end markers. The preview and command use integer points on the original line so taps outside the cut stay attached. If a gap is too small for that line’s exact coordinate spacing, choose a larger gap or Segment. A cut or segment deletion that would expose an endpoint on an unjoined crossing is refused. The original ID follows the first remaining fragment. A second fragment gets a fresh ID. Automation retains the positive, strictly interior half-gap for an axis-aligned segment.

Net labels repeat with the primary increment on trailing decimal digits, preserving zero padding. Space and Shift+Space rotate the text. X and Y switch the side and baseline. A label's optional overline is visual only. Automatic justification favors less occupied space on the canvas. The printed default is left justified. Explicit justification, height and rotation travel with the label. Properties accepts independent mm and mil suffixes. With in-place editing enabled, select a label, pause and click it again. Press Enter or click away to finish, or Esc to discard. Hover a wire or label for physical and logical counts. Alt+click opens Navigator on the compiled net.

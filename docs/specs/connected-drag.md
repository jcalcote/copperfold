# Connected selection drag

## User workflow

In an editable schematic, draw a rectangle around a section. A left-to-right rectangle encloses whole objects. A right-to-left crossing also picks up touched wires. Include the internal wires, junctions, power symbols and labels that should travel together. Grab a selected body, port or wire. Starting on blank canvas draws a new selection box. Shift-click a component caption to toggle the component. Dragging a separate caption still adjusts its text.

**Always Drag** starts enabled under Schematic preferences. Ctrl at pickup reverses the mode. **Edit → Move → Drag Selection** explicitly requests connection preservation. **Move Selection** and **Move Selection by X, Y** can disconnect external wires. Check the active mode before dropping. Ctrl+A selects the active drawing including the ports and sheet symbols.

A green check means the proposed physical connections match the original. Rings show junctions at new positions. Red highlights identify affected circuits on a rejected trial. An exclamation mark indicates the drop is blocked. Move the pointer to try another position. Release to commit a mouse drag, or click to place a menu pickup. Escape or right-click cancels. An invalid release leaves the project untouched. Undo reverses a committed drag. An immediate equal and opposite translation of the same objects recovers their original wire paths. The pointer can pick up another member of the set.

## Routing and limitations

* Keep selected wires rigid. Stretch lone external wire tips up to the next bend or attachment. A fixed branch or shared pin may need an additional wire. Sliding along a continuous wire can reuse it.
* Consider straight, elbow and two-bend paths with offsets based on the sheet grid. Prefer original exit directions, clear symbol bodies and separate lanes. Permit interior crossings without contact. Simplify duplicate and collinear points on affected paths. Recompute automatic junctions. Retain explicit junctions and authored drawing IDs.
* Validate physical connections, including hierarchical terminals and flag attachments, even when two separate islands share a name. The check covers connectivity. It does not guarantee visual clearance or an optimal solution. Symbol bodies may be crossed in congested layouts. The search is local, so a proposed position can be rejected even when a longer legal path exists.
* MCP uses the same engine through `eda.schematic_reposition_selection` with `keep_connections` true. An intervening edit, a different selection, rotation or reopening can require fresh routing rather than exact restoration.
* Remaining work includes manual corner-mode cycling, diagonal wiring, buses, harnesses, rotation of sheet symbols and longer obstacle detours.

## Public references

Reviewed 2026-12-15. [Schematic editing](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) and [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) distinguish Drag Selection from Move Selection. [Schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) describe Always Drag and orthogonal wiring. [Creating connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) documents junction previews, cleanup and cursor warnings. Copperfold always shows connected selection feedback and blocks connectivity-changing drops. The search algorithm, mandatory rejection and history policy are Copperfold decisions. [ADR 0028](../adr/0028-connected-selection-drag.md)

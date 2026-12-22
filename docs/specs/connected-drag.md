# Connected selection drag

## User workflow

In an editable schematic, draw a rectangle around a section. A left-to-right rectangle encloses whole objects. A right-to-left crossing also picks up touched wires. Include the internal wires, junctions, power symbols and labels that should travel together. Grab a selected body, port or wire. Starting on blank canvas draws a new selection box. Shift-click a body to toggle the component. Dragging a separate caption still adjusts its text.

**Always Drag** starts enabled under Schematic preferences. Ctrl at pickup reverses the mode. **Edit → Move → Drag Selection** explicitly requests connection preservation. **Move Selection** and **Move Selection by X, Y** can disconnect external wires. Check the active mode before dropping. Ctrl+A selects the active drawing including the ports and sheet symbols.

A green check means the proposed physical connections match the original. Rings show junctions at new positions. Red highlights identify affected circuits on a rejected trial. An exclamation mark indicates the drop is blocked. Move the pointer to try another position. Release to commit a mouse drag, or click to place a menu pickup. Escape or right-click cancels. An invalid release leaves the project untouched. Undo reverses a committed drag. An immediate equal and opposite translation of the same objects recovers their original wire paths. The pointer can pick up another member of the set.

## Move captions together

With nothing selected, open **Properties → Selection Filter**. Choose **Text only** for component designators, values and power-symbol captions together, or restrict selection to one of those fields. Drag a box around the text even if the box contains circuit objects. Shift-click toggles individual fields, Shift-box adds and Ctrl+A selects the filtered captions on the active sheet. Orange outlines show the selection. Drag any outlined caption to translate the group. The grabbed center snaps and the other captions retain their spacing. Ctrl+Shift allows fine positioning. Escape cancels a drag. Escape while idle returns to **Objects**.

In **Objects** mode a rectangle that selects no circuit objects can still pick up captions. Circuit objects take precedence in a mixed box. Ordinary net labels have electrical anchors and travel with connected wiring in Objects mode. Grab the glyph to move a power symbol with a circuit selection. Grab its caption to reposition the lettering independently.

A group edit stores each field's manual position relative to its owner in one undo transaction. It leaves the owners, electrical positions and wires fixed. Caption selection is separate from the circuit selection used for deletion, copying and rotation.

Reviewed 2026-12-15. Altium documents the [Properties selection filter](https://www.altium.com/documentation/altium-designer/selection-filter) and [manual schematic parameters](https://www.altium.com/documentation/altium-designer/preferences/schematic). The field-specific choices, empty-box fallback and Escape behavior are Copperfold decisions. The [multiple designator example](https://www.altium.com/documentation/knowledge-base/altium-designer/select-multiple-designators) concerns PCB editing and does not establish a schematic Ctrl-drag requirement.

## Routing and limitations

* Keep selected wires rigid. Reroute unselected external leads up to the [first fixed node](#first-fixed-node). A fixed branch or shared pin may need an additional wire. Sliding along a continuous wire can reuse it.
* Consider straight, elbow and two-bend paths with offsets based on the sheet grid. Prefer original exit directions, clear symbol bodies and separate lanes. Permit interior crossings without contact. Simplify duplicate and collinear points on affected paths. Recompute automatic junctions. Retain explicit junctions and the ID of the wire at the moving end when joining records.
* Validate physical connections, including hierarchical terminals and flag attachments, even when two separate islands share a name. The check covers connectivity. It does not guarantee visual clearance or an optimal solution. Symbol bodies may be crossed in congested layouts. The search is local, so a proposed position can be rejected even when a longer legal path exists.
* MCP uses the same engine through `eda.schematic_reposition_selection` with `keep_connections` true. An intervening edit, a different selection, rotation or reopening can require fresh routing rather than exact restoration.
* Remaining work includes manual corner-mode cycling, diagonal wiring, buses, harnesses, rotation of sheet symbols and longer obstacle detours.

## First fixed node

Drag a child port by its body and release to place it. Each preview and drop replaces the route from the port tip to the **first fixed electrical attachment along the wire**. An ordinary corner or a change of wire record does not pin the path. With no intervening attachment the route runs all the way to the component pin. Moving the port back into line can reduce the lead to one straight segment. The router favors the chosen port facing and the existing pin exit axis.

A T branch, connected crossing, junction, pin, terminal, endpoint label, shared label, power symbol or ERC flag fixes the route at that point, even between vertices. With optimization enabled, a [free interior label](ui.md#labels-during-connected-drag--2026-12-17) follows its wire, including at a bend. Retain the path and branches on the far side of a fixed contact. An interior crossing without contact does not stop the search. When the port starts directly on a shared contact, keep that contact fixed and extend a single lead. Subsequent drops reuse the lead. Dropping back on the contact can remove it.

With **Optimize Wires & Buses** enabled, follow matching orthogonal records through unbranched corners. Stop at a style boundary, protected ID or selected wire. Disabling optimization prevents merging across records. Reopening a file does not change its wiring. Drag the port to reflow an older path. An existing electrical branch still counts as a stop even if it arose from an earlier edit.

Connected selection drags and ordinary component translations use the same routing logic. Parallel leads to a column of labels retain their dedicated fanout layout. Rotation, mirroring and alternate bend mode retain their separate handling. The same port edit is available through `eda.schematic_set_sheet_geometry`. See [ADR 0036](../adr/0036-schematic-lead-routing.md).

A caption-only selection cannot authorize cutting or deleting the component. Use Ctrl+Arrow to translate by one grid increment or Ctrl+Shift+Arrow for ten. The general Move Selection and X,Y group commands are unavailable for captions. Use field Properties for a single absolute position. [U02 reference and differences](retro-u02-captions.md) reviewed 2026-12-22.

## Public references

Reviewed 2026-12-15. [Schematic editing](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) and [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) distinguish Drag Selection from Move Selection. [Schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) describe Always Drag and orthogonal wiring. [Creating connectivity](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) documents junction previews, cleanup and cursor warnings. Copperfold always shows connected selection feedback and blocks connectivity-changing drops. The search algorithm, mandatory rejection and history policy are Copperfold decisions. [ADR 0028](../adr/0028-connected-selection-drag.md)

## Straight runs

With **Optimize Wires & Buses** enabled (default), finish a component or selection move, wire placement, reshape, slide or deletion by normalizing affected runs in the same undo transaction. Collapse redundant inline vertices and join matching straight end segments, including straight overlaps, across wire records. Preserve real branches, explicit junctions, terminal anchors, color boundaries and physical island membership. Prefer a pre-existing wire ID over a bridge. Undo restores even the retired IDs. A numerical edit adding only an inline point will therefore appear unchanged unless optimization is disabled. Opening a document never performs this cleanup.

Reviewed 2026-12-15. Altium [schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) document overlap cleanup and [wire editing](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) describes merging after T branch removal. The transaction policy and ID rules are Copperfold choices.

## Whole-wire drag · 2026-12-17

[Altium graphical wire editing](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity), reviewed 2026-12-17, distinguishes dragging an unselected wire from dragging a segment of a selected wire. With connected drag enabled, translate the entire unselected wire and carry its free interior labels. Add extensions to fixed contacts as required. Copperfold checks that each bus entry still connects to the same labeled physical net even when an extension now touches the entry. Reject a short or lost connection and retain the previous drawing.

## Section movement · 2026-12-22

[U03 references and decisions](retro-u03-connected.md). Use the Active Bar Select menu for selection and deselection. The Move menu includes selection movement and numeric offset. Enter mm or mil on either axis, or omit units for the current unit. Ctrl at direct pickup inverts Always Drag. Release Ctrl to restore snapping while retaining the picked mode. Alt holds the initial axis. A canceled pickup leaves the revision and Redo intact.

A sheet symbol carries its entries exactly once even if the selection also lists them. Unlock locked components before moving a group. A selected hierarchy interface limits the group to translation. A free net label on a wire lead can follow the adjusted lead across records of equal style up to the next fixed contact. Width changes remain boundaries. Test physical membership even when separate branches already share a logical net name.

## Individual pickup and refitting · 2026-12-22

[Movement commands](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques) and [V01 checks](retro-v01-leads.md). Use Edit → Move → Drag or Active Bar → Move → Drag to pick up a component, port, power port or whole wire even with Always Drag off. Click to pick up, preview, click to place and Esc to leave the command. For direct dragging, Ctrl inverts Always Drag.

Treat an ordinary label exactly at an unbranched, compatible join as part of the continuous lead. A real terminal, junction, power object or change of style remains a boundary. Keep free labels distinct when a leg collapses. Reject a connected change that creates or removes physical connections, including an extra direct tap on an already connected bus member. Existing bus diagnostics can move with their objects. An intentional disconnected Move is a separate operation.

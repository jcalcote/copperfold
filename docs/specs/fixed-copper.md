# PCB fills and solid regions

Implemented subset, 2026-12-16. Public references reviewed on that date include Altium's [Polygons & Copper Regions](https://www.altium.com/documentation/altium-designer/defining-managing-copper-areas) and [PCB design objects](https://www.altium.com/documentation/altium-designer/quicknav/pcb-design-objects). See [ADR 0042](../adr/0042-fixed-copper.md) and [desktop evidence](workflow-matrix.md#w08-16).

## Draw

In 2D PCB layout, choose **Place → Fill** or **Place → Solid Region** from the menu or the canvas context menu. The Active Bar has rectangle and polygon icons. Copperfold also offers P then F and P then R as local accelerators.

- **Fill** uses two opposite corners. Click or press Enter at each one. Placement repeats until right-click or Esc.
- **Solid Region** accepts successive snapped points. Shift+Space cycles 45°, 90° and Any Angle. Space reverses the bend. Backspace retracts the previous click including any generated corner. Right-click or Esc after at least three vertices completes the closed boundary. Clicking the first point also closes it. Right-click or Esc before three vertices exits. After completing a region, repeat or exit.
- **Tab** pauses for Properties. Choose the layer, net and lock state. Resume Placement continues with the same vertices. Cancel Placement discards the entire unfinished shape, even if Esc would finish it. L before the first point switches faces. Layer tabs and the layer controls in Properties follow the active placement.
- **Auto** adopts the single net in physical contact with the new shape on its layer. Empty space gives No Net. If several nets touch, placement stays open for correction. Pick an explicit net or No Net in Properties, then retry. Copperfold chooses this recovery because an arbitrary assignment could hide a design mistake.

## Edit

Click inside the active-layer shape. Drag its body to translate, or Ctrl+drag to copy on Linux. Drag a corner to resize a fill or move a region vertex. A midpoint moves one side of a fill or inserts a vertex in a region. Esc cancels a drag. Open **Place → Edit Fixed Copper** to reach shapes behind pads, tracks or components. The board selection filter includes **Fills / Regions**.

Properties shows a fill's opposite corners or a region's ordered vertices in millimeters. Edit the coordinates, remove a region vertex, change the net or layer, or set Locked. **Apply Changes** commits the draft. **Reset** restores stored values. Unlock and apply before editing a locked shape. Delete removes the selected shape. A rejected edit leaves the previous board and history intact. Board edits support Undo and Redo.

## Electrical behavior and limits

The boundary survives repour, shelving, ECO updates to unrelated circuitry and save/reopen. Moving a shape keeps its assigned net. Same-net contact can join previously separate copper groups and remove the airwire. Foreign pours clear the shape. An explicit different-net overlap reports a short under DRC_CLEARANCE. A near miss reports the measured spacing. No Net remains conductive material for clearance and manufacturing. It gives no credit for logical connectivity.

[Altium PCB connectivity](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity) and [Un-Routed Net](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/electrical) reviewed 2026-12-16 inform the electrical model. Copperfold counts an isolated assigned shape as a separate group even before a trace reaches it. A group containing fixed copper and no pads uses a boundary vertex as its airwire anchor. DRC measures the remaining gap against actual edges. Start or end Interactive Routing inside assigned copper on the active layer. A nearby pad, via or track has pickup priority.

Both signal layers accept axis-aligned fills and straight-edged simple regions of up to 4,096 vertices. Copperfold rejects crossing boundaries, duplicate consecutive points and folded edges. Arbitrary fill rotation, arc corners, interior holes, compound regions, multi-object editing and other layers remain open. Use separate solder mask artwork for a mask opening. Fixed metal alone creates no mask or paste aperture, drill, part, BOM entry or ECO addition. The [MCP tools](mcp.md#fixed-copper) use the same transactions.

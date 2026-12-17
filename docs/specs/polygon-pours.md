# Polygon pours

Public reference reviewed 2026-12-13. [Altium Designer, Polygons on Signal Layers](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons) describes placement, properties, rules, order, cutouts, shelving, repour and management. The following describes Copperfold's tested subset. See [ADR 0015](../adr/0015-derived-polygon-copper.md).

## Desktop

Open the PCB. Choose **Place → Polygon Pour**. Confirm the net and layer. The editor suggests GND when available. **Use Board Outline** copies the current outline once. **Start Placement** accepts snapped corners by click or Enter. Backspace removes the last corner. Click the first vertex, right-click or press Escape to close. Right-click or Escape before three corners cancels. A self-intersection leaves the preview available for correction. The same Place menu offers a polygon cutout and a pour-only keepout.

**Tools → Polygon Pours → Polygon Manager** lists each polygon, priority, layer, net or exclusion type, and island count or shelving state. Select a row to edit, shelve, restore or delete it. Apply commits the draft. Edit Vertices permits dragging corners, right-click to finish or Escape to cancel. Right-click inside an active-layer boundary for **Polygon Actions**. The highest priority containing boundary wins. Shelved objects remain accessible in the manager. Undo and redo operate on whole board transactions. The MCP tool `eda.pcb_set_polygons` takes the complete `polygons` array in native units and the expected revision.

## Geometry and checks

- Positive copper on top and bottom. Clip against the inset board, exclusions and already poured copper. Higher numbers pour first. Ties follow document order. Cutouts and pour keepouts exclude every pour on the same layer. Footprint-local pour prohibitions follow the part.
- Apply the maximum relevant board, pad and polygon copper clearance and account for nonplated holes and foreign drills, including plated slots. Curved obstacles use circumscribed straight segments. The solid pour minimum neck control erodes and re-expands by half the setting, then intersects the result with the original allowed area.
- Pads default to thermal relief and vias to direct connection. Select direct, relief or none separately. Relief uses two horizontal or four axial conductors with editable conductor width and air gap. Explicit supported imported pad overrides take precedence. A no-connect setting clears the pour around the land. Existing tracks can still connect it.
- Remove dead copper discards islands without same-net contacts. With removal disabled, a positive minimum dead area in square millimeters filters isolated islands below that threshold. Contacts to pads, vias and tracks contribute to the ratsnest, route completion and DRC. A final clearance check compares poured regions with foreign primitives. Shelving removes fill from checks, connectivity, display and output.
- Edits automatically rebuild when copper is next needed. Repour Selected and Repour All invalidate the entire dependency set. CAM orders the outer and inner contours by descending absolute area, clears voids and restores dark polarity before flashing ordinary copper. See [output checks](outputs.md).

## Limits and departures

The initial properties window and the board-outline shortcut are Copperfold choices. Connection settings live on polygons with imported pad overrides. Full Design Rules scoping, thermal angle control, corner-mode cycling, arc edges, insert/remove vertex handles, targeted cutouts, automatic stitching, negative planes and extra layers remain open. Island cleanup uses contacts to existing primitives, without proving a return path's electrical quality. Higher priority islands rejected before a lower priority pour cannot be rescued by that later pour. The clearance recheck covers primitives and does not certify fabrication tolerances. Large boards can pause during repour.

## Pad relief orientation · 2026-12-14

[Altium polygon connection style](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons) governs direct, relief and no-connect behavior. For native round pads without an override use four diagonal spokes by default, consistent with [KiCad's writer defaults](https://docs.kicad.org/doxygen/pcb__writer__v9_8cpp_source.html). The pad's thermal angle overrides the default. Transform in the footprint frame, including placement rotation and mirroring. Rectangular relief starts on the axes. Vias retain their independent connection settings. Apply the ordinary obstacle, neck and island filters to the result. Existing boards repour on load. Inspect changed plots before fabrication.

## Patterned copper · 2026-12-16

[Altium signal-layer polygon fill modes](https://www.altium.com/documentation/altium-designer/pcb/signal-layer-polygons) and [ADR 0043](../adr/0043-patterned-pours.md). Choose **Fill Mode** in Polygon Manager during placement or through **Polygon Actions → Properties**. Solid remains the default. Hatched and Outline Only both draw a track centered on the boundary. Outline Only corresponds to Altium's None. For Hatched, select 45° or 90° crosshatching, Horizontal or Vertical. Grid Size is perpendicular center spacing. Track Width at least as large as Grid Size covers the interior. Copperfold starts at 0.30 mm width and 1 mm spacing, with a grid anchored at the board coordinate origin.

Min Prim Length filters individual perimeter edges and interior stripe spans after intersection with the authored outline. This implementation can leave shorter fragments after subsequent obstacle or thermal clipping. Relief only retains metal where the pattern crosses the relief spokes. No extra tracks bridge holes. The solid neck control is inactive. Board edge clearance can remove a boundary drawn on the board edge. Remove dead copper can remove an entire isolated mesh. If the status reports no retained copper, review placement and settings in the manager.

Use actual retained metal for island contacts, clearance, rendering, 3D and Gerbers. Apply track width rules to the configured conductor width. Clipped slivers have no separate width guarantee. Copperfold approximates round ends and exports regions. True arcs and independently editable generated primitives remain open. Reject grids estimated above 65,536 cells or single-direction tracks per polygon before generation. Large patterns may still be slow.

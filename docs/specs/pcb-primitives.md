# Direct PCB placement

Public Altium Designer documentation reviewed 2026-12-16. [Pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias). See [workflow checks](workflow-matrix.md#w08-18). [V06 review and acceptance criteria](retro-v06-primitives.md), 2026-12-22.

## Pads and vias

Use Place → Pad or Via, the right-click Place submenu, the Active Bar or P then P/V. Click or Enter places repeatedly. Tab pauses for Properties. Resume or Tab continues. Right-click or Esc ends placement. Auto adopts the one connected net touching a new pad or via on the relevant layers. Empty space leaves the object unassigned. If several nets touch, choose explicitly or cancel. Check the status for foreign copper and review DRC after a deliberate overlap. Assign Net picks a connected object. No Net gives no named routing target.

A free pad starts on the active copper layer. Choose Multi-Layer for a plated hole. Set width and height for round, oval or rectangular lands. The bore must be smaller than both dimensions. Through pads have no paste. Use Properties → Apply for precise edits. Ctrl+drag copies. Delete removes the object. Esc abandons pending edits.

## Shared commands and storage

Use eda.pcb_edit_primitive with expected_revision and item. Omit object_id to create. Pass an existing object_id to replace with a complete item, or with null item to delete. Example free surface land in native units:

```json
{"kind":"pad","face":"top","points":[{"x":2000000,"y":4000000}],"width":600000,"height":400000,"rectangular":true}
```

Use face bottom or multi as needed. For kind via specify multi, width (diameter), drill and optional net_id. An unassigned via requires a through span. Read assigned vias in pcb.vias and unassigned vias in board.primitives. Both use the same ID across reassignment. See [ADR 0136](../adr/0136-unassigned-through-vias.md). For pads, drill applies only to multi. Optional mask_expansion and paste_expansion override rules. The pair tented is ordered top, bottom. Board-only primitives never add a component. See [ADR 0044](../adr/0044-board-primitives.md).

## Lines and arcs

[Altium tracks and arcs](https://www.altium.com/documentation/altium-designer/pcb/tracks-arcs), 2026-12-16. Place → Line chains strokes. Shift+Space cycles corner modes, Space reverses direction and 1 toggles one-edge look-ahead. Place → Arc (Center) takes four clicks for center, radius, start ray and end ray. Edge uses two anchors for a quarter circle. Any Angle uses start, center and end. Full Circle uses center and radius. Coincident start and end rays close a circle. Space reverses the sweep. Backspace corrects an anchor. Select a stroke to drag a handle or change coordinates. These objects permit conflicts for subsequent DRC and do not invoke interactive routing. Choose a net for electrical connections. Overlay strokes join the legend. Mechanical 1 is a drawing layer.

MCP kinds line and arc use the same point order and optional clockwise flag. Faces are top, bottom, top_overlay, bottom_overlay and mechanical. Native center geometry survives editing. Display, checks and CAM sample the circular path to 1 μm nominal sagitta, capped at 4096 chords. DC-213 tracks native Gerber interpolation.

## Keepouts

[Object-specific keepouts](https://www.altium.com/documentation/altium-designer/pcb/object-specific-keepouts), 2026-12-16. Place → Keepout offers Track, arc modes, Fill and Solid Region. Choose All or a signal layer. Enable one or more restrictions. Click opposite corners for a fill. A region takes consecutive vertices and closes on first point, right-click or Esc when valid. Exit repeat with Esc. Use line or center arc entry for strokes. Keepouts appear in magenta and generate no artwork. Manual edits may introduce DRC_BOARD_KEEPOUT. Track preview and route validation use these areas. Copper areas exclude pours with clearance and restrict fixed copper. Global edge clearance applies to restricted categories even when objects do not overlap. Scoped spacing to keepout edges and imported graphic restrictions are open.

MCP uses keepout_track, keepout_arc, keepout_fill or keepout_region with restrictions in order [tracks, vias, surface pads, through pads, copper areas]. Multi means all signal layers. Region points omit the closing repeat. Width applies to strokes. Use a positive nominal width on areas.

## Physical routing

[V07 checks and public references](retro-v07-profiles.md), 2026-12-22. In 2D use **Design → Board Shape → Define Board Cutout**. In Board Planning Mode use **Place → Define Board Cutout**. Make a closed region strictly inside the board, avoiding other internal profiles. Right-click or Esc completes a valid shape. Select a cutout for vertex editing or use **Polygon Actions → Modify Polygon Border**. A routed slot has two end centers and a diameter. Both remove substrate through the full stack. Edge checks, pours, mechanical geometry and legend clipping must account for the void.

During Edit Board Shape use Shift+Space twice to reach Arc mode. Drag a right-angle corner to round it. Revisit a point on the rounded corner in Arc mode to revise the radius. Shift+drag bypasses coordinate alignment. Use Arc mode for rounding. Inspect the resulting contour. General curved segments remain DC-077.

Copperfold plots closed non-plated profiles in `board_outline.gbr`. Internal routing adds no NC drill hit. Confirm the intended path with the manufacturer. Tool compensation is separate (DC-220). For MCP use cutout or slot on the mechanical face. Plated pad slots are a different construction (DC-079).

## Drawing and process layers

- **Place → String** starts with String on the active signal layer, overlay or mechanical drawing. Select **Artwork** first for Top Overlay, Bottom Overlay or Mechanical 1. Tab opens Properties. Space and Shift+Space use quarter turns, X/Y mirror, and L flips sides. Use the selected string handles to change size and orientation about its reference. Current Stroke captions preserve case. Legacy fixed lettering keeps its original font. Check the stored text and preview before plotting. DC-217 covers richer typography.
- **Place → Dimension → Linear** measures in the PCB editor on Mechanical 1. Click or press Enter at each highlighted reference. Hold Alt for a free point. The third point sets the dimension line. A adjusts text, B changes extension and C/D edit the references. Detach before moving an attached dimension independently. Use Properties for the axis, primary units and precision. The mechanical plot requires mechanical_1 in the output job.
- In the PCB layer strip select **Artwork**, choose Top or Bottom Solder or Paste and use **Place → Fill** to specify opposite corners. Direct **Solder Mask Opening** and **Paste Mask Opening** commands use a center and size. Check face and visibility. A positive mark on either plot defines an opening. Removing the manual artwork leaves underlying pad and via settings intact. Check enabled output layers independently.

For MCP, text takes one anchor, content, rotation and mirror flags. Width is stroke thickness on annotations. Mask and paste use a center, width, height, rectangular flag and face. No hole or conductive net is implied.

## Interactive route pickup

Reviewed 2026-12-16 against [Altium interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive). Assigned free pads participate in pad-center pickup, completion, route selection boundaries and via-in-pad protection. Assigned fixed line and arc strokes accept route pickup on their centerlines. They remain independent of routed-track cleanup. Deliberately unassigned primitives do not supply a routing net. Drag a connected free pad to carry supported attached tracks. Edit → Move → Move leaves tracks behind. Review connectivity after changes.

## PCB linear dimension references · 2026-12-22

[V07 contract and public sources](retro-v07-profiles.md). A free dimension measures between its stored points. An attached dimension also saves the identity of each referenced object and the feature picked on that object. Moving an owner updates the referenced point in the same transaction. If a change would make an attachment ambiguous, detach the affected reference before making that change. A coincident object cannot inherit another object's attachment.

For MCP use `kind=dimension`, `face=mechanical`, two reference locations and the line offset point. Coordinates and sizes are native integers. Optional `references` contains two entries. Use null for a free point or an object with `owner` UUID and zero-based `feature`. Use index zero for a pad center, via center, text anchor or component origin. An arc uses center, start and end in that order. For board outline vertices use the PCB document model ID and vertex index. For tracks, polygons and fixed copper use the stored point order. The selected coordinates must agree with those features. Resolve a dependent before deleting its owner through MCP. Use explicit replacement with a free point or remove the dimension itself. Read fresh revisions between operations.

`axis` is aligned by default. Horizontal and vertical measure the corresponding projection. `units` accepts auto, mm, mil, inch and cm. Precision defaults to two decimal places. Existing coordinate-only records remain free measurements. The reference resolver runs again after assembling the project on open.

## Copper strings · 2026-12-25

[M8M2](013-m08m2.md) supersedes the former signal-layer restriction for strings. With a signal layer active, **Place → String** previews unassigned metal. Click or Enter commits and repeats. Esc or right-click ends placement. Tab opens Properties, keypad +/− cycles visible signal layers and L exchanges the outer layers and mirrors the lettering. A second L restores the first side. Enable Strings in the selection filter to pick glyphs. Shift+click additional copper strings and drag a selected stroke for a rigid group move. Unlock all members first. Ctrl+drag a single unlocked string to copy it.

Use **Properties** with nothing selected to find pending imports. **Locate** reveals the physical layer, fits the lettering and grips beside open panel flyouts and opens the selected string. If the layer is hidden or the string is outside the visible canvas, use **Locate on board** to enable review again. Explicit removal remains available for hidden source text. Fit All Objects includes exterior lettering. The imported shape is a proposal until reviewed. See [migration](kicad-project-import.md#signal-layer-lettering--2026-12-25) and [plot safeguards](outputs.md#signal-layer-text-and-fabrication-notes--2026-12-25).

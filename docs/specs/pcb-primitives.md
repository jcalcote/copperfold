# Direct PCB placement

Public Altium Designer documentation reviewed 2026-12-16. [Pads and vias](https://www.altium.com/documentation/altium-designer/pcb/pads-vias). See [workflow checks](workflow-matrix.md#w08-18).

## Pads and vias

Use Place → Pad or Via, the right-click Place submenu, the Active Bar or P then P/V. Click or Enter places repeatedly. Tab pauses for Properties. Resume or Tab continues. Right-click or Esc ends placement. A via uses the ordinary through-via model, editing, tenting, locking and connected drag rules. Copperfold requires a board net and suggests GND, falling back to the first net. Check the net before placing. A free pad starts unassigned on the active copper layer. Choose Multi-Layer for a plated hole. Edit width and height for round, oval or rectangular lands. The hole must be smaller than both dimensions. Through pads have no paste. On free pads drag to move, Ctrl+drag to duplicate, use Properties → Apply for precise edits, Delete to remove, Esc to abandon edits. No automatic conversion between pads and vias, custom stacks or blind spans yet.

## Shared commands and storage

Use eda.pcb_edit_primitive with expected_revision and item. Omit object_id to create. Pass an existing object_id to replace with a complete item, or with null item to delete. Example free surface land in native units:

```json
{"kind":"pad","face":"top","points":[{"x":2000000,"y":4000000}],"width":600000,"height":400000,"rectangular":true}
```

Use face bottom or multi as needed. For kind via specify multi, width (diameter), drill and net_id. For pads, drill applies only to multi. Optional mask_expansion and paste_expansion override rules. The pair tented is ordered top, bottom. Board-only primitives never add a component. See [ADR 0044](../adr/0044-board-primitives.md).

## Lines and arcs

[Altium tracks and arcs](https://www.altium.com/documentation/altium-designer/pcb/tracks-arcs), 2026-12-16. Place → Line chains two-point free-angle strokes. Place → Arc (Center) takes four clicks for center, radius, start ray and end ray. Coincident rays close a circle. Space reverses the sweep. Backspace corrects an anchor. Select a stroke to drag a handle or change coordinates. These objects permit conflicts for subsequent DRC and do not invoke interactive routing. Choose a net for electrical connections. Overlay strokes join the legend. Mechanical 1 is a drawing layer.

MCP kinds line and arc use the same point order and optional clockwise flag. Faces are top, bottom, top_overlay, bottom_overlay and mechanical. Native center geometry survives editing. Display, checks and CAM sample the circular path to 1 μm nominal sagitta, capped at 4096 chords. True Gerber arc commands, alternative arc entry modes and corner cycling remain open.

## Keepouts

[Object-specific keepouts](https://www.altium.com/documentation/altium-designer/pcb/object-specific-keepouts), 2026-12-16. Place → Keepout offers Track, Arc, Fill and Region. Choose All or either signal layer. Enable one or more restrictions. Click opposite corners for a fill. A region takes consecutive vertices and closes on first point or right-click. Escape discards the pending shape. Use line or center arc entry for strokes. Keepouts appear in magenta and generate no artwork. Manual edits may introduce DRC_BOARD_KEEPOUT. Track preview and route validation use these areas. Copper areas exclude pours with clearance and flag intersecting fixed copper. Direct overlap is tested for other primitives. Scoped spacing to keepout edges and imported graphic restrictions are open.

MCP uses keepout_track, keepout_arc, keepout_fill or keepout_region with restrictions in order [tracks, vias, surface pads, through pads, copper areas]. Multi means all signal layers. Region points omit the closing repeat. Width applies to strokes. Use a positive nominal width on areas.

## Physical routing

[Altium board shape](https://www.altium.com/documentation/altium-designer/pcb/defining-board-shape) and [board cutouts](https://www.altium.com/documentation/altium-designer/defining-managing-copper-areas), reviewed 2026-12-16. Design → Board Shape → Define Board Cutout uses region entry. Routed Slot takes two end centers and an editable width. Mechanical cutout and slot objects remove substrate through both layers. Require isolated closed profiles strictly inside the board. Repours and board edge checks include these voids. Output uses closed non-plated outlines in board_outline.gbr. No duplicate NC holes. Inspect internal profiles with the manufacturer. Silkscreen clears voids. MCP uses kind cutout or slot with mechanical face.

Copperfold shortcut for axis-aligned right angles in Design → Edit Board Shape is Shift+drag a corner. The larger snapped displacement sets the tangent radius. This bakes a circular approximation into editable vertices, also available via the board outline command. Exact native perimeter arcs, blind milling, castellations and plated routing remain open.

## Drawing and process layers

Reviewed 2026-12-16. Altium [text objects](https://www.altium.com/documentation/altium-designer/pcb/text-objects), [mechanical layers](https://www.altium.com/documentation/altium-designer/pcb/including-design-details) and [drawing dimensions](https://www.altium.com/documentation/altium-designer/tutorial/pcb-drawing). The dimension reference is a drawing tutorial. Copperfold applies its reference and offset entry sequence directly in the PCB editor.

- Place → String. Choose either overlay or Mechanical 1. Text uses Copperfold's uppercase stroke glyphs, numbers and the displayed punctuation. Space and Shift+Space rotate by quarter turns during placement. X and Y mirror the corresponding coordinate. Bottom overlay defaults to mirrored X. Select the string and edit its text, height, stroke and orientation in Properties. Formatted frames and arbitrary fonts remain open.
- Place → Linear Dimension. Click two reference points and set the dimension line offset with the third click. Aligned length updates when anchors move. Units are mm to two decimals. The points do not follow other objects. Lines, center arcs, strings and dimensions on Mechanical 1 plot only when mechanical_1 is enabled in the output job.
- Place → Solder Mask Opening or Paste Mask Opening. Copperfold provides explicit commands for these positive apertures. Choose face, width, height and rectangle or round/oval. Placement reveals the relevant process layer. No electrical net or hole is created. Check the corresponding mask and paste layers in the output job.

MCP uses kinds text, dimension, mask and paste. Text has one anchor, text, rotation in degrees and mirror_x and mirror_y flags. Dimension has three points on the mechanical face. Width sets stroke thickness on annotations. Apertures use a single center point, top or bottom face, width, height and rectangular flag. See the schema in tools/list.

## Interactive route pickup

Reviewed 2026-12-16 against [Altium interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive). Assigned free pads participate in pad-center pickup, completion, route selection boundaries and via-in-pad protection. Assigned fixed line and arc strokes accept route pickup on their centerlines. They remain independent of routed-track cleanup. Deliberately unassigned primitives do not supply a routing net. Do not assume that moving a free object drags attached routes. Review connectivity after changes.

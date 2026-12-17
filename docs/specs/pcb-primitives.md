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

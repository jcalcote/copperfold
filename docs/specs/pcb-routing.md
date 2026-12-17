# Interactive PCB routing

[Altium Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and the [PCB editor shortcut table](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors) were reviewed 2026-12-16. The shortcut table governs the size pickers. The following subset is implemented on two copper layers. See [Linux evidence](workflow-matrix.md#w08-08) and [remaining work](../plans/pcb-0.5.md).

## Path and size

Start Interactive Routing with Ctrl+W on the PCB and click copper. Shift+Space cycles 45°, 90° and Any Angle. Space reverses the bend order in constrained modes. In Any Angle the cursor defines a straight line from the last click. Walkaround can accept a clear free bearing. A blocked free bearing needs a different waypoint. Constrained sliding, arc modes and automatic curved obstacle avoidance do not extend to arbitrary angles yet.

Use 3 for track width source, 4 for via size source, Shift+W for Choose Width and Shift+V for Choose Via Size. The pickers offer common and board sizes, applied rules and custom millimetre entries. Invalid entries explain the limit and disable OK. Escape dismisses the picker without changing the draft. Properties offers the same sizes. Choices last for this desktop session.

A width change after a waypoint fixes earlier sections at their current widths. The next section starts at that waypoint. This is Copperfold's manual neck-down policy. No hole is drilled at a same-layer width change. A layer switch at the same waypoint adds only one transition. The via preview shows the land and drill at the chosen sizes. An existing same-net through via keeps its dimensions. A through pad can start on either layer.

The path remains a draft until completed. Backspace retracts a point or returns across a size or layer boundary, restoring the earlier width. A completed path undoes as one edit, including displaced copper. Save stores ordinary tracks and vias, so existing native files require no migration. See [rules](rules.md#routing-via-style) and the [MCP contract](mcp.md#route-legs).

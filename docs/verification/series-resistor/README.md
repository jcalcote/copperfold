# Insert a series resistor at the Power IO input

Verified on the Linux desktop on 2026-12-04 with a disposable copy of routed Power IO, an isolated X11 display and software Vulkan. Unpack [the completed project](power_io_r2.zip) into a new folder and open `power_io.edaproj` to inspect the result.

| Schematic net | Connected PCB pads |
| --- | --- |
| IO_IN_RAW | J3-3, R2-1 |
| IO_IN | R2-2, TP4-1, U2-2 |

## Schematic and ECO

1. Make room on the J3-3 stub. The fixture’s original stub is shorter than the resistor’s pin span. Using the attached session, extend its free end to X = 125 mm and move its IO_IN label there. Preserve the original wire Y. Update PCB still has zero rows.
2. In Components, double-click the local **1k** part. Hover over the extended wire around X = 145 mm and press Space to turn the resistor horizontally. Both pins highlight. Click to insert R2 and press Esc to finish. Undo restores the unbroken wire and removes R2. Redo reinstates the insertion. [Placement preview](insert.png)
3. Name the connector-side branch **IO_IN_RAW**. This pass placed the label through the attached MCP session. With the branch unnamed, ECO validation had flagged the split and identified the missing name. After naming, refresh the comparison and validate. Both **Add component R2** and **Split IO_IN** pass. The pin list shows the intended memberships, and the copper warning identifies the two tracks still bridging them. Execute. [ECO review](eco.png)

## PCB and saved revision

1. Use **Route » Un-Route » Connection** twice, once on each old IO_IN path terminating at J3-3. Each pick removes one obsolete pad-to-pad route. The fixture originally wired TP4 to U2 through the J3 pad.
2. Select the staged R2. In PCB Properties, rotate twice and use Location to set its origin to (43.50, 13.08) mm. Pin 1 faces J3. Earlier drag attempts reported pad clearance and left R2 in staging.
3. Use Ctrl+W to route J3-3 to R2-1, U2-2 to R2-2, and R2-2 to TP4-1. Save All and reopen the desktop. Tools » Design Rule Check returned zero violations. A fresh Update PCB comparison was empty. ERC also returned zero. [Reopened board with DRC](repaired.png)
4. Read the saved native board independently of the editor. It has 18 components and 36 tracks. The three new top-copper tracks replaced two old tracks. All 33 unrelated tracks, eight vias, 17 original placements and the board geometry matched the starting records. IO_IN retained its PCB identity.

The [engine regressions](../../../crates/eda-engine/tests/series_revision.rs) cover the split and its memberships, Undo/Redo, a label inside the proposed cut, redundant wire vertices, ambiguity, a branch inside a single track record, a through-via, a shared via, and layer preference when picking a plated pad. Copperfold conservatively stops at branches. A copper crossing without an identifiable centerline node can make a connection unavailable for automatic removal.

Public references checked 2026-12-04 cover the placement preferences and connection un-routing. [Altium schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) · [Altium interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive)

On the reopened board, picking the repaired R2–J3 connection highlighted one track, Enter removed it and one Undo restored clean DRC. [Un-route preview](unroute.png)

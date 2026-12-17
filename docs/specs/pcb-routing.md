# Interactive PCB routing

[Altium Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and the [PCB editor shortcut table](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors) were reviewed 2026-12-16. The shortcut table governs the size pickers. Check the individual workflows for multilayer coverage. See [Linux evidence](workflow-matrix.md#w08-08) and [remaining work](../plans/pcb-0.5.md).

## Path and size

Start Interactive Routing with Ctrl+W on the PCB and click copper. Shift+Space cycles straight and arc corner modes and Any Angle. Space reverses the bend order in constrained modes. In Any Angle the cursor defines a straight line from the last click. Walkaround can accept a clear free bearing. A blocked free bearing needs a different waypoint. Constrained sliding, arc modes and automatic curved obstacle avoidance do not extend to arbitrary angles yet.

Use 3 for track width source, 4 for via size source, Shift+W for Choose Width and Shift+V for Choose Via Size. The pickers offer common and board sizes, applied rules and custom millimetre entries. Invalid entries explain the limit and disable OK. Escape dismisses the picker without changing the draft. Properties offers the same sizes. Unpinned choices last for this desktop session.

A width change after a waypoint fixes earlier sections at their current widths. The next section starts at that waypoint. This is Copperfold's manual neck-down policy. No hole is drilled at a same-layer width change. A layer switch at the same waypoint adds only one transition. The via preview shows the land and drill at the chosen sizes. An existing same-net through via keeps its dimensions. A through pad can start on either layer.

The path remains a draft until completed. Backspace retracts a point or returns across a size or layer boundary, restoring the earlier width. A completed path undoes as one edit, including displaced copper. Save stores tracks, vias and any routed arcs. See [rules](rules.md#routing-via-style) and the [MCP contract](mcp.md#route-legs).

## Via pushing

[Interactive sliding and via dragging](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed 2026-12-16 describes Allow Via Pushing for Push Obstacles and HugNPush. In Copperfold, select a track or via or start routing, then enable **Allow Via Pushing** in Properties. It starts off to preserve existing boards' editing behavior. Push Obstacles can move a conflicting through via with its connected tracks. HugNPush tries to fit the route around obstacles first. The preview marks displaced copper in orange. A failed fit identifies the obstruction when available. Push and HugNPush retain the last legal preview when available.

Dragging a via or a T-junction directly in either push mode tries the local bend choices before asking nearby tracks to move. The via option controls whether another via is eligible. Automatic motion skips testpoint vias, vias centered in pads and coincident vias. A via cannot separate from an attached contact or violate clearance on either side. The solver uses bounded trial positions and may reject a move that could be routed by hand. Full neighbor gloss settings, arbitrary stacks, jumping and general-purpose object locks remain open. See [W08-09](workflow-matrix.md#w08-09).

## Connection pickup

[Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed 2026-12-16 describes connection-line starts, 9, 7 and Pickup From Existing Routes. Open Route → Interactive Routing or press Ctrl+W. Click a visible connection line to start at the nearer pad on an eligible layer. Actual pad, via and track hits take priority over nearby lines. Copperfold accepts a line within five screen pixels. The yellow ring identifies the start and the green ring and guide identify the destination.

Before placing the first segment, press 9 to swap ends or 7 to cycle other connections from the same pad. A waypoint prevents either shortcut from discarding existing work. Ctrl+click attempts the selected destination. A blocked completion leaves the draft available. Esc drops it. An ordinary pad start retains cursor-based completion unless a line is explicitly selected.

In Properties, enable **Pickup From Existing Routes** to use the clicked track's width for a new route. This session setting starts off. Choosing a width manually supersedes pickup. The next pad start uses the original source. See [W08-10](workflow-matrix.md#w08-10).

## Reroute and remove loops

[Altium Interactive Routing, Reroute and Remove Loops](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed 2026-12-16 describes automatic removal, Shift+D, per-net control and separate handling of vias and antennas.

Start on routed copper and draw a new path back to the same net. Desktop routing defaults to removing the old track span. Shift+D toggles removal until toggled again. Properties also offers **Remove Loops with Vias**, off initially. To keep parallel copper on one net, select **Preserve Loops** in PCB → Nets or right-click the net. This is an undoable board setting. It takes precedence over the route setting. Changing it alone never removes existing copper. It follows retained net identities through ECO and propagates through shared pads on a split or merge.

The engine only replaces an unambiguous continuous centerline path between the two contacts. It can split a track at either end and traverse multiple records. Internal pads, branches, protected testpoints, ambiguous contacts and pre-existing alternative paths stop automatic removal. A via is removed only when enabled, internal and unused by the new transition. A failed reroute restores the original board. Explicit Un-Route remains separate. Identification of every off-center contact, isolated plane paths and dense imported overlaps remain open. See [W08-11](workflow-matrix.md#w08-11).

For 45° desktop drafts, grid conversion can leave a microscopic jog between two long segments. Copperfold uses their exact native intersection if it lies within 196 native units (about half a micron) of both intended bends. This engineering tolerance preserves the leg's endpoints, width boundaries and vias. A half-unit intersection retains its connecting segment. Explicit command vertices and stored files are never globally rounded.

## Remove Net Antennas

[Altium Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed 2026-12-16 describes a loop-removal option for dangling routing and explicitly protects via-ended stubs. In Properties during routing, enable **Automatically Remove Loops** and **Remove Net Antennas**. Copperfold starts with antenna removal off to preserve partial routing while a board is being laid out. Shift+D suspends both. Per-net Preserve Loops overrides both.

At each route end, follow existing copper out along each arm. Trim only an uninterrupted, unlocked arm ending in free space. Keep via and pad endings, branches, ambiguous contacts, distant stubs and traces on layers with a live pour on this net. The preview shows the same removals as commit. Cancel leaves the original in place, and one undo restores the old path and all trimmed tails. The scope is the two picked contacts. Cleanup of branches at interior crossings and identifying actual attachment to a filled polygon remain open. See [W08-13](workflow-matrix.md#w08-13).

## Lock routed copper

[PCB placement and editing techniques](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) and [PCB editor preferences](https://www.altium.com/documentation/altium-designer/preferences/pcb-editor) reviewed 2026-12-16 describe locking individual objects, bulk selection, confirmation and optional protection against selection.

Select a track or via and toggle **Locked** in Properties, or right-click the object and toggle **Track Locked** or **Via Locked**. A track here is the complete stored path with one width and layer. A mixed track and via selection has one shared checkbox. Edit → Select → All Locked collects all locked tracks and vias on this board. Locked objects remain selectable for inspection. Starting a drag offers Cancel, Esc or Unlock. Unlock records one reversible edit. Drag again to move so that confirming the dialog cannot move copper by accident.

The router treats locked copper as fixed. A connected via cannot move if either attached track must change and is locked. Skip locked spans in automatic gloss and loop removal. Reject a requested edit as a unit if it would remove or reshape any locked object. Only an explicit Include Locked choice during Un-Route permits removal. Locks preserve geometry through ECO while permitting net reassignment. They do not suppress checks or freeze tenting and testpoint assignments. The mode that prevents graphical selection of locked objects, other object types and individual segments within a stored path remain open. See [W08-12](workflow-matrix.md#w08-12).

## Clean and un-route nets

[Altium Interactive Routing, Cleaning and Clearing the Routes](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed 2026-12-16 describes stacked segment removal, picking a net or specifying its name, and an explicit choice when routing is locked.

- **Design → Netlist → Clean Single Nets** highlights exactly superimposed segments under the pointer on that net. Click or press Enter to clean. **Clean All Nets** does the same for the board. Require equal endpoints in either order, width, layer and net. Preserve locked copies preferentially and retain non-overlapping runs. No merging of arbitrary partial overlaps or different-width traces. Vias are reviewed separately.
- **Route → Un-Route → Net** removes routed tracks and vias of a net. Click a pad, track or via, or press Enter while pointing to it. Click empty space to open Net Name, filter by typing or list everything with `?`, then choose a row or press Enter on a unique match. Copperfold also offers this chooser during Clean Single Nets. Esc or right-click exits the tool.
- **Route → Un-Route → All** removes routes on the whole board. Pads, pours, components and logical connections remain. All four Un-Route scopes stop at a prompt when the scope includes locked copper. Keep Locked removes only unlocked objects. Include Locked releases and removes the affected locks in that same operation. Cancel, Esc or a changed session revision dismisses the pending action without modifying the design. One undo restores geometry and locks. Room un-routing remains open.

See [W08-14](workflow-matrix.md#w08-14).

## Un-route a component

[Altium Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) reviewed 2026-12-16 describes removing the connections of a package up to the next pad. Choose **Route → Un-Route → Component**. Hover a component body or pad to preview affected track intervals and vias in yellow. Click or press Enter to apply. Pick more components or exit with Esc or right-click. Click empty space for the Designator dialog, type an exact name or filter the list. The `?` query lists the available packages. Alternatively, right-click the footprint and choose **Component Actions → Unroute Component**.

Start on each connected land of the picked package. Follow the physical track network across branches and through vias until the next pad on each arm. Stop at intermediate pads within a stored polyline and preserve the remaining runs. A rounded elbow grazing the destination land immediately before entry follows the short final approach to the pad. Remove only vias internal to the removal, preserving shared transitions. For an individual Connection, continue to stop at the first branch. Lock handling is identical to All and Net. Counts refer to affected objects, including a track when only a section is removed.

This is an interval graph of the routed copper. It does not traverse a pour to reach distant routes. Exact centerline junctions are supported. A midspan pad overlap without a usable split point can block an edit, and incidental copper contact without a centerline junction can leave a branch outside the preview. See [W08-15](workflow-matrix.md#w08-15).

## Local routing assistance · 2026-12-17

[Altium interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [default keys](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors) reviewed 2026-12-17. See [ADR 0049](../adr/0049-local-routing-edits.md).

- Expand **Routing favorites** in Interactive Routing Properties to save the current track width, via land and drill in user preferences. Recall validates against current limits and fixes the earlier draft width. Remove with ×. Transition rules are checked again at the destination layer.
- **Auto neck-down** tries the resolved minimum width before displacing obstacles. It subdivides straight and 45° edges to approximately one requested width at a transition. Other bearings narrow as a unit. This covers copper obstacles, excludes room boundaries and does not bypass the active conflict mode when even the minimum does not fit. Review final clearances with DRC.
- Push Obstacles tries direct displacement first. If blocked during a segment drag it tries the HugNPush contour at the pickup. Both modes can drop at the last valid preview, with a status message. Escape cancels. With Allow Via Pushing, a bounded search may displace up to twelve through vias along a tight row, refitting arms from the original geometry. Locked, coincident, testpoint and in-pad vias remain protected. Arbitrary via stacks and unrestricted jumping remain open.
- Connected Tracks tries a direct or single-bend refit on already bent arms, retaining earlier paths as fallbacks. Reject lost contacts, fixed copper detachment, changed islands and clearance violations. A stored track boundary still limits the refit.

## Selected routing and curved tracks · 2026-12-17

[Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) and [teardrops](https://www.altium.com/documentation/altium-designer/pcb/removing-unused-pads-adding-teardrops) reviewed 2026-12-17. See [Linux evidence](workflow-matrix.md#w08-33).

- Use Route → Gloss Selected to simplify selected polylines at constant width. Retrace Selected applies the resolved preferred width or minimum. Right-click a segment for Gloss Track, Retrace Segment, Round Following Corner or Un-Route Segment. Segment operations split off surviving pieces and preserve their layer, width and net. The original identity stays on the first surviving run. Existing interactive loop removal still replaces an unambiguous bypass.
- In Select, click a track and press Ctrl+Delete to remove the picked edge and advance selection on both sides. Repeat to follow successive touching edges through unlocked routed arcs and vias. White strokes mark picked track edges. Pads, protected testpoints and locks are never selected as continuation targets. Backspace removes one free end with exactly one contact. In a draft, Backspace continues to retract the last point. Undo reverses each committed step.
- Start routing with Ctrl+W. Shift+Space cycles 45°, 45° with arc, 90°, 90° with arc and Any Angle. Space reverses bend order. Set radius in Properties, initially 0.5 mm. The preview trims runs and fits tangent circular copper at interior corners within each constant-width track. A waypoint on a straight leg can disappear. A tight radius, overlapping trims, an obstruction or a lost contact can reject the operation. Reduce the radius or move the waypoint. Use Route → Round Selected Corners on existing tracks. The right-click variant follows stored track order. All corners in one operation succeed or fail together.
- Routed arcs count toward Board Information by circular length. Un-Route Net and All honor their locks and leave independently drawn arcs alone. Display, collision checks and Gerber output use the existing sampled arc path. Whole-connection and component traversal, loop replacement, dragging a complete curved run and glossing across stored arc boundaries still need work. Differential pair retrace, implicit spans between separately selected endpoints, gloss effort controls and snake routing remain open.
- Tools → Teardrops adds or removes straight-edged fixed regions at eligible centered pad and via contacts. Select tracks first or choose all unlocked tracks in the empty-scope dialog. The terminal must be wider than the trace and the run long enough to taper. Repeating Add skips matching terminal regions. Remove recognizes Copperfold's terminal geometry on the current run. Inspect and edit moved or imported regions directly. Regions stay fixed after rerouting. Automatic updates, curved edges, T-junctions and neck junctions remain open.

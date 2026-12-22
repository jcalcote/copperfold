# Shared engine commands: first slice

**Status:** Proposed contract  
**Scope:** One open project owned by one session; desktop, CLI, and MCP are adapters to this contract.

Altium defines the visible editing workflow, validation, and ECO review. The concurrency envelope below is project-specific. See the [open-design MCP comparison and shortcut sources](retro-14-session.md), 2026-12-21. [Altium validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) · [Altium ECO](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

## Identity, revisions, and snapshots

- IDs are lowercase canonical UUID text at protocol boundaries and 16 bytes in native records. Object and document IDs are stable across save/reopen. See [domain.md](domain.md).
- `ProjectRevision` is `{session_id: UUID, sequence: u64}`. `session_id` is newly generated when the owning process opens the project. `sequence` starts at zero and increases by one for each accepted design mutation, including undo. Thus a token from a closed owner can never authorize a mutation in a later owner, even when unsaved edits were discarded.
- Each document has a persistent `document_revision: u64`, incremented once per accepted transaction that changes it. A save does not increment it. On load, the stored value is authoritative for that document. An ECO records its input document revisions; a fabrication run records the checked revision token **and** document revision vector so the result remains traceable after the owner exits.
- A query reads one consistent snapshot. Its result includes `ProjectRevision`, the requested document revisions, and source revision keys for derived views. A client must re-query after a `StaleRevision` error. The engine does not silently retry a mutation against newer state.

## Request and result envelope

Every query has `request_id: UUID`, `project_id: UUID`, `operation`, and typed arguments. Every mutation additionally has `expected_revision: ProjectRevision`. The GUI fills this from its current session snapshot at dispatch time; CLI and MCP callers supply the revision they observed. An absent expected revision is `MissingRevision`, not “latest.”

A successful query returns `request_id`, `project_revision`, `document_revisions`, `value`, and optional `findings`. A successful mutation additionally returns `transaction_id`, `previous_revision`, `new_revision`, `changed_object_ids`, `changed_document_ids`, and findings calculated from the committed state. Findings include `rule_id`, `severity`, affected object IDs, optional document and coordinates, and an explanation. Errors return a stable code, human-readable message, affected IDs, and the actual revision when relevant. No error may report success after partial mutation.

## First-slice operations

| Operation | Required arguments beyond envelope | Result / effect |
| --- | --- | --- |
| `project.get` | None | Project and document tree, IDs, types, paths and revisions. Query document status for modified IDs. |
| `document.get` | `document_id` | Document metadata and typed objects, paged when requested. |
| `object.get` | `object_id` | Object properties, location, relationships, and revision. |
| `object.find` | `document_id`, type/filter, page cursor | Stable-ID discovery for people and agents. |
| `schematic.add_component` | sheet ID, symbol ID, position, rotation, designator | New component and pin-instance IDs; one undo item. |
| `schematic.set_component` | component ID and changed fields | Designator/value/footprint binding update, preserving component ID. |
| `schematic.move_component` | component ID, position, rotation; optional `snap_grid_native` | One undoable placed-part move; attached wires follow pins with orthogonal bends. Parallel pin fanout uses the requested snap interval, defaulting to 196,850 native units (about 0.5 mm) when omitted. A changed compiled net membership rejects the move. |
| `schematic.set_grid` | sheet ID, snap grid in native units, visible grid flag | One undoable schematic-document setting change; saved and restored with the sheet. The accepted snap interval is 0.05–10 mm. |
| `schematic.delete_component` | component ID | Removes the part and its pin bindings in one undoable edit; existing wires remain editable. |
| `schematic.place_wire` | sheet ID and ordered integer-unit vertices | Updates connectivity for straight or angled runs. Rejects zero-length edges. An extension may join an existing wire. |
| `schematic.set_wire_vertices` | wire ID and ordered integer-unit vertices | Reshapes a wire with distinct adjacent vertices. Refresh wire IDs after automatic joining. |
| `schematic.move_wire_segment` | wire ID, zero-based segment index, unit-bearing target point | Moves an orthogonal segment and its attached perpendicular branch tips, junctions and labels. The returned object IDs identify the affected items. Physical connectivity is checked before grouping by net name. One undo item on success. |
| `schematic.delete_wire_segments` | segments with wire UUID, zero-based edge, ordered native points a and b | Remove exact junction-limited spans as one edit. Reject stale endpoints. |
| `schematic.delete_wire` | wire ID | Removes one wire in an undoable edit; ERC can report resulting disconnections. |
| `schematic.place_junction` | sheet ID and position | Explicit crossing junction and derived connectivity update. |
| `schematic.place_net_label` | sheet ID, anchor, name | Label ID and derived connectivity update. |
| `constraints.set` | scope ID, supported rule ID, typed value and unit | Constraint-state update. |
| `eco.propose` | schematic/PCB IDs | Read-only proposal with input revisions and row IDs. |
| `eco.validate` | proposal ID and enabled row IDs | Read-only per-row results and dependency status. |
| `eco.execute` | proposal ID and enabled row IDs | Valid rows execute as one transaction; invalid rows stay pending; [eco.md](eco.md). |
| `pcb.move_component` | component ID, position, rotation, side | Placement update, not footprint-library mutation. |
| `pcb.commit_route` | Net ID, layer/width, ordered vertices | One single-layer route transaction; preview points are never committed commands. |
| `pcb.commit_route_with_vias` | Net ID, width, ordered legs with optional widths and exit via sizes | Creates tracks and through vias at layer changes as one undoable transaction. Both route commands support [loop removal](mcp.md#loop-removal). |
| `pcb.clean_nets` | Optional net ID | Remove exact stacked segments and keep locked tracks and unmatched runs. |
| `pcb.unroute_component` | PCB component ID, optional include_locked flag | Remove the connected track intervals and internal vias from its pads to the next pads. Preserve locked objects unless explicitly included. |
| `pcb.unroute_all` / `pcb.unroute_net` | Optional include_locked flag, net ID required for Net | Remove routing in the specified scope in one revision. Only explicit true may remove locks. |
| `pcb.set_copper_locked` | Unique track and via IDs and enabled boolean | Protect or release geometry as one board edit. Unknown or repeated IDs reject the entire request. |
| `pcb.set_preserve_loops` | Net ID and enabled boolean | Change the saved automatic removal policy without modifying existing copper. |
| `checks.run_erc` | schematic scope | Read-only findings from one snapshot. |
| `checks.run_drc` | PCB ID, ruleset ID | Read-only findings from one snapshot. |
| `history.undo` | expected revision, transaction ID | Reverses the current tip transaction as one new mutation. |
| `history.redo` | expected revision, undone transaction ID | Restores the current redo tip with its original object identities. A successful new edit clears the redo branch. |
| `document.save` | document ID | Persists one dirty document; does not change design revision. |
| `project.save_all` | None | Saves dirty documents sequentially; returns per-document outcomes. |
| `outputs.generate` | output-job ID, destination path, checked revision | Generates reports, Gerbers, drill, and manifest from one checked snapshot. |
| `outputs.set` | Gerber layer list, drill and DRC toggles | Updates the native output-job document. |

`project.create`, `document.add`, and library-object creation use the same mutation envelope once the project owner exists; their detailed form is fixed by the native file and fixture specs. The first desktop slice must expose these actions even if CLI/MCP initially use only project/document queries and editing operations. No UI gesture may bypass the engine to modify authoritative model data.

## Commit versus finding

- Reject before commit: stale revision; unknown ID; wrong object/document type; malformed geometry; unit overflow; missing required library object; impossible pin-to-pad binding; duplicate persistent ID; unsupported required file record; violated internal invariant. Return an error and keep the previous revision and undo history.
- Commit and report findings: duplicate visible designator, missing footprint binding on an otherwise editable component, unconnected required pin, incompatible electrical pin types, unrouted net, insufficient copper clearance, narrow track, or other DRC violation. These are design states a user must be able to create and correct. Altium's validation and DRC report such conditions while editing remains possible. [Schematic validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation) · [Board verification](https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design)
- ECO execution is special: rows with failed mapping or missing dependencies remain unapplied; independent valid rows may execute. `StaleEco` rejects every row. See [eco.md](eco.md).
- `ConnectivityChanged` rejects a connected component drag or anchored segment drag whose compiled net membership would change; neither the committed state nor the local preview retains the rejected geometry. A user can deliberately edit wire endpoints through the vertex command and then rerun ERC.
- A command that does not change authoritative state returns a no-op result with the unchanged revision and no undo item. A route preview, selection change, pan, zoom, or panel move is transient UI state, not a design command.

## Serialization, undo, and long operations

The owner serializes commits in arrival order. Queries may run concurrently only against immutable snapshots. A long read operation pins its input revision and returns that revision with its result. If a long mutation cannot commit against its original revision, it fails as stale. Progress events identify `request_id`, phase, completed work, and total work when known.

The first slice uses one project-wide linear transaction history because one ECO can touch several documents and an MCP edit must be undoable from the visible desktop. `history.undo` requires the current revision and the ID of the latest transaction; it never silently undoes an older or another actor's intervening edit. The GUI labels the pending undo with its action and origin (desktop, CLI, or MCP). Undo selection and conflict presentation may be refined later without changing this engine rule. History is in-memory for the owning session; saved local versions provide recovery after close. This project-specific concurrency rule has no Altium counterpart and is recorded as a deliberate first-slice difference in the workflow matrix.

## Contract cases

1. Two clients read revision R. A desktop command commits at R, producing R+1. The MCP command carrying R returns `StaleRevision`, with no changed IDs or undo item.
2. Place a component with a duplicate designator. The edit commits, then ERC reports the duplicate. Fixing the designator clears the finding.
3. A malformed pad mapping request returns `InvalidMapping` before commit. An unbound footprint may exist as an editable schematic state and yields a finding.
4. Undo the latest agent edit in the visible session. The object reverts, a new revision is broadcast, and both CLI and MCP query the same result.
5. A background save persists the current document revisions. Reopening creates a new `session_id`, so an old expected-revision token is rejected even if its sequence equals the new session's sequence.
6. Run DRC at revision R, then edit to R+1. The R result remains labeled R and cannot be misrepresented as current. Output generation requires an explicit checked revision and records the source document vector.

`GlossTracks` and its MCP tool `eda.pcb_gloss_tracks` take an expected project revision. They simplify the active board's copper geometry as described in the [UI specification](ui.md#pcb-copper-corners-and-trace-cleanup-2026-11-30). A pass with no eligible edits creates no undo transaction.

`import_library_part` validates a resolved source part and inserts its symbol and footprint as one undoable edit. The normalized command and source lookup contracts are described in [Library import](library-import.md).

`SlideTrackSegment` takes the track UUID, zero-based segment index and relative pointer offset as a unit-bearing coordinate. The engine projects the offset perpendicular to the original segment and preserves track identity, width, layer, net and terminal coordinates. A slide that violates the supported constraints returns `SlideBlocked` without changing the project or undo history. A legal change produces one PCB transaction. Both desktop preview and commit compute from the pre-drag vertices. For every supported segment orientation, the optional boolean `zero_miter` allows the selected segment to shrink to zero at the intersection of the adjoining legs, including a leg formed at a fixed terminal. The default preserves a small chamfer.

From 2026-12-02, `SlideTrackSegment`, `CommitRoute` and `CommitRouteWithVias` accept an optional boolean `push_obstacles`. A true value requests constrained displacement of neighboring tracks. Changed object IDs include the displaced tracks and any new copper. A failed search leaves the revision and undo tip intact. Omitting the field preserves prior command behavior.

From 2026-12-04, supplying a pickup coordinate in `hug_at` selects HugNPush for `SlideTrackSegment`. On either route commit command, `walkaround: true` requests octilinear clearance detours through the supplied waypoints. Pair it with `push_obstacles: true` to allow displacement when a fixed-neighbor attempt fails. The engine validates all legs and transitions together. A rejected command leaves the board and undo history intact. [Routing evidence](../verification/routing-obstacles/README.md)

`DragPcbComponent` takes a component UUID and the absolute position of its footprint reference point. The desktop resolves origin or pad pickup to this position before issuing the command. It translates the footprint and replans attached track ends using the geometry of the currently bound pads. Layer and rotation are preserved. Preview and commit use the same planner, which checks layer-aware attachment, physical copper islands, pad and track clearances, drill clearance, and the board edge. A successful edit returns the component and edited track IDs in one PCB transaction. `ComponentDragBlocked` leaves the owner revision and undo tip intact. `MovePcbComponent` continues to support plain translation, rotation and side changes.

`DragRouteJunction` accepts a track ID, original junction coordinate and destination. The engine identifies at least three incident centerline directions on the same net and layer. `DragVia` accepts a via ID and destination and reshapes centered connections on its layer mask. Both commands preserve persistent track and via identities. A trunk slide also updates eligible branch endpoints on the moved centerline. Connected tracks, via and drill clearances, and board edge checks apply before committing. A blocked candidate leaves data and history intact. [Desktop evidence](../verification/routed-copper-edits/README.md)

From 2026-12-16, `DragRouteJunction` and `DragVia` can also push neighboring tracks. These commands, both route commits and `SlideTrackSegment` support `push_vias` in push modes. It defaults to false. See [via pushing](pcb-routing.md#via-pushing) and [route leg overrides](mcp.md#route-legs).

A `DeformRouteCorner` command addresses an interior square vertex by track ID and vertex index at the expected revision. Dragging into the corner replaces it with a chamfer. The two new points stay on the incident legs, limited by the shorter leg. Existing connections and clearance must survive the edit. An outward drag is a no-op. A successful change is one undo transaction. [Power IO regression](../../crates/eda-engine/tests/slide_corners.rs)

### Undo and redo attribution

On schematic and PCB canvases use Edit → Undo and Redo, Ctrl+Z and Ctrl+Y, or the Quick Access Bar. The controls disable when the corresponding stack is empty. Hover for the transaction ID. A focused text editor keeps its own editing shortcuts. Each live history entry keeps its transaction ID, action and originating adapter. Desktop Undo and Redo show the action and origin and send the displayed ID with the displayed revision. An intervening edit can make that request stale. Moving an entry between the stacks preserves its original attribution. The editor receives both tips alongside its drawing snapshot under the same engine lock. MCP exposes the descriptions with `eda.history_actions`; the existing tip queries keep their ID-only response. A client that omits the origin is displayed as Client. Attribution identifies the adapter and is not an authenticated user identity.

For a split or merge, the ECO operation is `review_nets`. Its change contains the old and proposed nets, member pad IDs, copper island pad/track/via IDs and optional routed arc IDs, scoped net IDs and the optional `retain` pair. The pair contains an existing PCB net ID followed by a proposed destination ID from this comparison. MCP clients can change that pair and send the proposal to `eda.eco_validate` and `eda.eco_execute` with the enabled row IDs. Validation resolves identity choices and row dependencies at the checked revision. The whole reviewed change executes in one transaction. [ECO contract](eco.md#review-a-net-split-or-merge)

### Insert a series component and un-route one connection

`AddComponent` accepts an optional `cut_wire` UUID. The exact placement and rotation must put two symbol pins on that wire. The engine validates the gap, places the component, applies bindings and cuts the wire in the same transaction. Omit the field for ordinary placement. `UnrouteConnection { object_id, position, layer }` resolves the revision-checked track/pad/via pick in the engine and removes the indicated intervals. Surviving track fragments retain their geometry, with the first surviving run keeping the original ID. Both commands participate in project Undo/Redo. [Acceptance evidence](../verification/series-resistor/README.md)

### Schematic orientation and selection edits, 2026-12-04

`AddComponent` accepts `mirrored` (default false). `TransformSchematicComponent` accepts a component ID, a position with units, rotation, mirrored state, snap interval in native units, and wiring mode (`move`, `drag` or `alternate_bend`). A local X reflection precedes the existing native quarter-turn rotation in sheet coordinates, where Y increases downward. The existing `MoveSchematicComponent` command preserves the component’s mirror state.

`RepositionSchematicSelection` accepts sheet object IDs, a transform and a keep-connections flag. The transform maps a native-coordinate anchor to a destination after 0, 90, 180 or 270 degrees of native rotation. `PasteSchematicSelection` uses the same transform and a captured block, target sheet and reset-designators flag. One accepted edit produces one owner transaction. Redo restores the assigned IDs. MCP exposes the operations through `eda.schematic_transform_component`, `eda.schematic_reposition_selection`, `eda.schematic_copy_selection` and `eda.schematic_paste_selection`. [Verification](../verification/schematic-editing/README.md)

For `RepositionSchematicSelection` and MCP `eda.schematic_reposition_selection`, include sheet port and sheet symbol IDs explicitly. A symbol translates its owned entries. Rotation of a group containing sheet symbols is rejected. Objects must share one source sheet. During a connected drag, ports and entries participate in boundary detection and physical island validation. Clipboard capture remains restricted to ordinary circuit objects.

### Schematic appearance

MCP `eda.schematic_set_appearance` takes `expected_revision` and an array
`edits` applied as one undoable transaction. Each edit has a `kind`.

| Kind | Arguments |
| --- | --- |
| component | Placement `id`, `colors` with fill, lines and pins or null to inherit |
| primitive | Wire or label `id`, `color` or null |
| graphic | Symbol graphic `id`, boolean `filled`, `ink` with background, line and fill |
| frame | Symbol `symbol_id`, boolean `filled` and `ink` for one verified multi-stroke outline. Use this edit for a joined body, preserving its source sides. |
| net | Physical `wire_id` scoped to the channel when repeated, `color` or null |
| clear_nets | No other fields |

Colors use [red, green, blue] byte arrays. [Net colors](schematic-colors.md)
reach the PCB only after ECO execution.

### Direct ECO commands · R09 · 2026-12-21

Pass the complete result of `eda.eco_propose` to `eda.eco_validate` and `eda.eco_execute` along with a unique array of `enabled_row_ids`. Execution also requires the current revision. The owner reconstructs the proposal, including on legacy projects, before accepting enabled choices and retained identities. A desktop manual net match records the remove and add row IDs in `net_matches` and rebuilds the corresponding review. The owner checks that transformation too. An empty selection applies nothing. Forward validation and execution return `PendingGateSwap` for an unresolved package swap. Unattended `apply-eco` stops when matching needs review.

The owner execution response preserves historical ECO row IDs in `changed_object_ids` and adds `proposal_id`, `executed_row_ids`, `affected_object_ids`, pending checks with reasons in `pending`, and `synchronized` from a new comparison. Inspect `previous_revision`, `new_revision` and the proposal’s document vector for provenance. Run DRC separately for post-transfer electrical findings. [ECO behavior](eco.md)

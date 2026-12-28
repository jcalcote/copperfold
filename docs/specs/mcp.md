# Built-in MCP reference

`copperfold mcp` uses local stdio MCP and forwards to the desktop-owned or background project session. It exposes the same typed queries and mutations defined by [commands.md](commands.md), with no separate model mutation path. The official [Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk) documents local stdio transport. The project's adapter and tool schemas remain project-owned.

The MCP handshake identifies the server as `copperfold` and displays the title **Copperfold**. Existing client configurations can use the renamed executable with their current project arguments and `eda.*` tool names.

## Discovery and tools

The server advertises a stable `eda.*` tool namespace. Use `tools/list` for the full set of tools and input schemas in your installed build. Read the current revision and object IDs before editing. The following table covers common operations.

| Tool | Engine operation |
| --- | --- |
| `eda.project_open` | Read the session selected at launch. Takes no arguments. |
| `eda.project_get`, `eda.document_get`, `eda.object_get`, `eda.object_find` | Corresponding read queries. |
| `eda.documentation_get`, `eda.documentation_set`, `eda.documentation_pdf` | [Read, edit and publish](technical-documentation.md#automation-and-output) a versioned drawing book and print profiles. |
| `eda.schematic_place_signal_harness`, `eda.schematic_synchronize_channel_entries`, `eda.schematic_set_drawing` | Place a typed trunk, propagate a port to matching sibling entries or replace a sheet’s decorative content. See [schematic reuse](schematic-reuse.md) for required objects and limits. |
| `eda.schematic_copy_selection`, `eda.schematic_paste_selection` | Pass `portable: true` on copy for cross-project snippets. Paste the complete block with its dependencies. |
| `eda.schematic_annotate` | Optional numbering object with start, columns_first and renumber. Locked packages retain their references. |
| `eda.schematic_set_bus` | Create a trunk or diagonal entry using `expected_revision`, `sheet_id`, explicit-unit `vertices` (bus end first), boolean `entry`, integer `width_um` and optional RGB `color`. Optional boolean `split` defaults to false. Enable it to insert vertices at new automatic bus junctions. Include `bus_id` to replace geometry and style of the same kind. Use ordinary labels, sheet terminals and selection commands for [bus connections](schematic-buses.md). |
| `eda.schematic_add_component`, `eda.schematic_set_component`, `eda.schematic_move_component`, `eda.schematic_set_grid`, `eda.schematic_delete_component`, `eda.schematic_place_wire`, `eda.schematic_set_wire_vertices`, `eda.schematic_move_wire_segment`, `eda.schematic_delete_wire_segments`, `eda.schematic_delete_wire`, `eda.schematic_place_junction`, `eda.schematic_place_net_label` | Schematic mutations. |
| `eda.constraints_set` | Supported constraint mutation. |
| `eda.eco_propose`, `eda.eco_validate`, `eda.eco_execute` | ECO review and application. |
| `eda.pcb_move_component`, `eda.pcb_commit_route`, `eda.pcb_commit_route_with_vias` | Board mutations. |
| `eda.datasheet_dimensions`, `eda.generic_preview`, `eda.schematic_put_generic` | Discover drawing fields with `spec`, then supply mapped `evidence`. Inspect the proposed spec, defaults and generated geometry before placing or editing. Use `include_step: true` on preview for an enabled generated model. |
| `eda.footprint_batch_preview`, `eda.footprint_batch_generate` | Preview with no arguments for templates. Preview the filled `tables`, correct errors and generate the reviewed set in the project library. |
| `eda.active_bom`, `eda.edit_solutions` | Inspect demand, offers and order CSV for a board count. Use the line’s `design_id` to edit candidates. Approval is a separate edit. |
| `eda.library_capture_revision`, `eda.library_compare_revision`, `eda.library_use_revision` | Capture a portable generic entry. Compare it for a specific target before using it. The client handles file I/O. |
| `eda.library_scan`, `eda.library_preview_updates`, `eda.library_apply_updates` | Scan decoded entries, then preview and apply a selection of updates, restorations or replacements. Review the board ECO separately. |
| `eda.erc_run`, `eda.drc_run` | Read-only checks. |
| `eda.history_get`, `eda.history_undo`, `eda.history_redo_tip`, `eda.history_redo`, `eda.document_save`, `eda.project_save_all`, `eda.outputs_set`, `eda.outputs_generate` | Undo, redo, persistence, output-job settings, and output. |

Tool arguments map directly to the named command arguments. Design edits require `expected_revision`. Both save tools accept an optional guard for [legacy callers](session.md#saving-reviewed-changes). Omission saves current changes within the launched session. IDs are UUID text, geometry uses explicit unit fields, and errors retain stable machine codes. Owner command replies include a request ID and current project revision. Some adapter-local queries return only their payload. Large object lists use cursor pagination; a cursor is bound to its source revision and returns `StaleCursor` after a commit.

`eda.schematic_move_wire_segment` takes `expected_revision`, `wire_id`, a zero-based `segment_index` and a required `target` coordinate. For example, `"target": {"x":"167.46","y":"125.54","unit":"millimeter"}`. Both axes are decimal strings. The unit is `millimeter`, `mil` or `native`. A horizontal span follows Y and a vertical span follows X. The connectivity guard still applies. The stdio regression in `scripts/smoke_mcp.py` checks both `tools/list` and `tools/call` on a Power IO copy.

`eda.schematic_delete_wire_segments` takes `expected_revision` and a nonempty `segments` array. Each member identifies a wire by UUID `wire`, a zero-based `edge` and ordered endpoints `a` and `b` of the selected interval. Both endpoints use integer native points such as `{"x":28000000,"y":18000000}`. A junction can divide a single edge into multiple selectable intervals. Read the current geometry after cleanup or splitting. A stale interval or invalid member rejects the entire operation. Undo uses the single transaction ID. See [U05](retro-u05-wires.md).

## Project attachment

Start with `copperfold mcp <project.edaproj> [attach|background|visible]`. Set the project path and optional mode in the client launch arguments. To work on a different project, launch another server with its path.

- `attach` requires a running project session.
- `background` is the default. It opens a closed project without a window or uses the existing session.
- `visible` opens a window for a closed project. If a background session already owns it, save and close that session first.

See [session ownership](session.md) for the local IPC rules.

[W12 and W13](retro-14-session.md), 2026-12-21. `eda.project_open` takes no path, mode, variant or revision. It rechecks the live owner. A rename or restart requires reconnecting. A visible launch hands a newly prepared owner to the desktop for its normal review and shutdown. If the owner is already visible, stdio attaches without opening another window. See [background shutdown](session.md#background-shutdown-and-discovery) before disconnecting.

The original tools reject unknown top-level fields. Pass UUID strings and use the nested objects returned by the corresponding reads for library units, clipboard blocks and ECO proposals. Use `object_find` limits from 1 through 500. Pass the returned cursor unchanged with the same document and kind until `next_cursor` is null. A changed filter, document or revision requires starting again. Malformed inputs report InvalidArguments. WrongOwner or OwnerUnavailable requires a fresh connection and inspection before any retry. A successful ERC or DRC reply can contain design findings.

## Progress and safety of results

If an edit reports a stale revision, read the current project and review the change again. After a timeout, check the affected objects before retrying. For long routing trials use `eda.routing_status` or `eda.routing_cancel` with the job ID.

The broader contract for long checks, ECO proposals, saves and output generation remains a target. It calls for request IDs, progress tied to a revision, cancellation before commit, transaction or no-op receipts and status lookup after timeouts. Do not assume every tool implements those guarantees. The [stdio regression](../../scripts/smoke_mcp.py) checks discovery, edits, stale revisions and saving.

**Migrating component scripts to the current source build.** Older clients must supply a `review` on both revision use and library apply. See [component management](component-management.md) and the [Power IO replay](../../scripts/smoke_mcp.py).

- For one revision, include the exact `entry` and `target` in both compare and use. A comparison for inspection alone does not authorize placement or editing.
- For a batch, preview the complete `plan`. Each edit pairs a `component_id` with an `action`. An update indexes the plan’s entries from zero. For `kind: "replace"` specify a project `symbol_id`, linked `footprint_id`, `value` and a complete old-to-new `pin_map` such as `{"1":"2","2":"1"}`. Verify function, polarity, nets, wires and sourcing effects before applying the identical plan.
- In the same MCP process pass the returned `review` and set `expected_revision` to the returned `project_revision`. Compare or preview again after changes, reconnection or an apply attempt. Even a failed new batch preview supersedes the previous review.

External component libraries expose read-only search and preview, plus a revision-checked import command. Use `source: "official:all"` for the complete LibrePCB catalog. Search returns up to 100 entries and accepts an optional zero-based `offset`. Parameters, results and placement behavior are specified in [Library import](library-import.md).

`eda.pcb_slide_track_segment(expected_revision, track_id, segment_index, offset)` uses the same constrained slide as the PCB desktop. The index refers to the centerline segment on the supplied revision and the offset has the same coordinate units as component movement. The optional boolean `zero_miter` defaults to false. Set it to true to allow a shrinking segment to disappear where its two legs meet.

`eda.pcb_slide_track_segment`, `eda.pcb_commit_route` and `eda.pcb_commit_route_with_vias` accept `push_obstacles: true` for a revision-checked multi-track edit. The default for clients omitting the field is false. As of 2026-12-16, via and junction drags also accept this flag. All five commands accept an optional boolean `push_vias` to enable through-via displacement in push modes. It defaults to false. Track and via IDs appear in the transaction result.

`eda.pcb_drag_component(expected_revision, component_id, position)` translates a component with attached tracks. Agents can choose `eda.pcb_move_component` for a plain move that leaves all copper in place. Both commands operate on the same PCB owner session.

`eda.pcb_drag_route_junction(expected_revision, track_id, origin, position)` and `eda.pcb_drag_via(expected_revision, via_id, position)` use the desktop routing commands. Coordinates carry an explicit unit. One transaction includes the attached track edits. [Command contract](commands.md)

`eda.pcb_deform_route_corner(expected_revision, track_id, vertex_index, offset)` uses the desktop corner drag command. The zero-based index identifies the square vertex in the current track. The signed offset uses the same coordinate object as a segment slide. [Command behavior](commands.md)

`eda.schematic_set_page(expected_revision, sheet_id, width_native, height_native, page)` sets the physical sheet size and page style in one undoable command. Use the sheet returned by `eda.document_get` as the editing baseline. The page object includes zone counts, origin, left/top/right/bottom margins in native units, zone and title-block visibility, and title-block parameters. User Preferences are local to the desktop account. [Sheet field definitions](native-files.md)

`eda.document_status` returns modified document IDs. `eda.pcb_set_track_widths(expected_revision, track_ids, width, unit)` and `eda.schematic_set_component_values(expected_revision, component_ids, value)` apply a shared property to one or more objects. Unknown, repeated or empty IDs fail the entire edit. Each successful change has one undo entry.

`eda.pcb_delete_routed_copper(expected_revision, object_ids)` removes the listed tracks and vias together. Any other object type or repeated ID rejects the entire edit. Undo restores all members.

`eda.schematic_set_net_label(expected_revision, label_id, name?, position?)` updates spelling and/or electrical anchor in one reversible edit. The position uses explicit units. `eda.schematic_delete_net_label(expected_revision, label_id)` removes the specified label.

`eda.pcb_unroute_net(expected_revision, net_id)` clears one net. `eda.pcb_unroute_all(expected_revision)` clears board routing. `eda.pcb_unroute_component(expected_revision, component_id)` takes a placed PCB component ID and follows connections [to the next pads](pcb-routing.md#un-route-a-component). These commands and `eda.pcb_unroute_connection` accept optional boolean `include_locked`. True explicitly includes locked copper. False retains it. Omission preserves strict rejection of locked net and connection edits for existing callers and skips locked copper in All and Component. Pads, net membership and pours survive. Repeating a command without eligible copper makes no edit.

`eda.pcb_clean_nets(expected_revision)` removes exact stacked segments. Supply optional `net_id` to limit the operation to one net. See [scope and lock behavior](pcb-routing.md#clean-and-un-route-nets).

`eda.constraints_remove(expected_revision, constraint_id)` removes the source override. The PCB continues using its applied value until the removal ECO executes.

The editing and manufacturing workflows added on 2026-12-03 share desktop transactions. `eda.pcb_set_via_dimensions`, `eda.pcb_set_mounting_hole`, `eda.pcb_remove_mounting_hole` and `eda.pcb_move_board_edge` edit board geometry. `eda.schematic_move_junction`, `eda.schematic_delete_junction`, `eda.schematic_break_wire` and `eda.schematic_annotate` revise capture. `eda.project_set_erc_mode` configures schematic validation. `eda.outputs_set_assembly` enables pick-and-place or BOM output. `eda.local_versions` lists a design document’s retained saves. Supply the returned key, document ID and expected revision to `eda.restore_local_version` to restore it into the current session. Save and Undo use their ordinary tools.

### Board fabrication edits

All four tools require the expected revision of the shared project session.

| Tool | Editable properties |
| --- | --- |
| `eda.pcb_set_designator_style` | Footprint-local offset and quarter-turn rotation, plotted height, stroke and visibility for one component. A null style restores the default. |
| `eda.pcb_set_designator_stroke` | Common stroke width and unit for a list of component IDs. A successful call produces one undoable edit. |
| `eda.pcb_set_via_tenting` | Top and bottom tenting for a list of via IDs. A null face preserves its current setting. |
| `eda.pcb_set_pad_expansions` | Signed radial solder-mask and paste-mask overrides for one placed pad, in native lengths. A null override restores the applied rule for that process. |

The shared assembly commands are `eda.variant_create` (optional `copy_from`), `eda.variant_edit`, `eda.variant_delete`, `eda.variant_set_components`, and `eda.outputs_set_variant`. Project Get returns the named variants and their UUIDs. Component variation takes schematic component IDs and one change, e.g. `{"not_fitted":true}`, `{"comment":"4.7k"}`, `{"comment":null}` or `"reset"`. A null job variant selects the base population. `eda.outputs_set_assembly` configures individual outputs and placement columns. All mutations require the expected revision. [Assembly workflow](assembly-variants.md)

`eda.variant_set_paste(expected_revision, variant_id, enabled)` sets the named population’s stencil policy. The same policy is used by interactive paste inspection and the job selected for export.

## Probe planning, selection and review

`eda.filter_objects(document_id, expression)` returns editable object IDs from the current schematic or board and identifies the observed revision. `eda.testpoint_report(stage)` returns assigned site/face rows for fabrication or assembly and a coverage CSV for both stages. Each site carries the object ID, net, site label, bottom flag, native position when available and access status. The CLI exposes the same operations as `filter pcb "IsFabTestpoint"`, `filter schematic "IsPart"` and `testpoints fabrication` or `testpoints assembly`.

The mutation tools are `eda.pcb_set_testpoint` for one object, `eda.pcb_manage_testpoints` for scoped assignment or clearing, and `eda.pcb_set_pad_probe_access` for a mounting-face declaration. `eda.set_probe_style` and `eda.set_probe_usage` write project rules for reviewed ECO transfer. `eda.arrange_components` applies one group placement to one document. Each mutation requires the expected revision. Use `eda.outputs_set_fabrication` for drill drawings, drill guide, coordinates, electrical netlist and coverage options. Stage assignment reports are switches on `eda.outputs_set_assembly`. [Output semantics](outputs.md)

`eda.schematic_add_component` accepts optional `cut_wire` for an aligned two-pin insertion. `eda.pcb_unroute_connection(expected_revision, object_id, position, layer)` picks a single routed path using an explicit-unit coordinate and active copper layer. The desktop and MCP execute the same commands. [Command contract](commands.md#insert-a-series-component-and-un-route-one-connection)

Use `eda.schematic_place_sheet_instance(expected_revision, parent, child, name, position)` to add a physical channel. Supply parent and child sheet IDs, a project-unique designator and a coordinate with units. The result identifies the new symbol. Its entries mirror the existing child ports at placement. Later changes use the normal synchronization workflow.

Hierarchical editing exposes `eda.schematic_add_child_sheet`, `eda.schematic_transfer_to_sheet`, `eda.schematic_place_sheet_terminal`, `eda.schematic_edit_sheet_terminal` and `eda.schematic_synchronize_sheet_terminals`. The coordinate argument to terminal placement chooses the port location or the nearest point on the symbol perimeter. Use `eda.schematic_set_sheet_geometry` to move a symbol, entry or port, or supply a symbol size to resize it. Use `eda.schematic_refactor_to_sheet` with source and target sheet IDs, object IDs and a destination coordinate to place the selection on another sheet. A single owning sheet symbol can move with its subtree, preserving its child document. Cycles, repeated sources and mixed unsupported selections reject the entire change. Optional port `facing` accepts `Auto`, `Right`, `Down`, `Left` and `Up`. Omit it for entries. The original parent-to-child command retains its source-coordinate behavior. All require the current project revision. Document and object queries identify the owning schematic file. A snapshot contains the complete project graph. [Hierarchy and native records](native-files.md#hierarchical-schematic-members)

## Read project revisions

`eda.project_git_status` lists branch, staged and saved file status and recent project commits. `eda.project_git_compare` takes a full hexadecimal `commit` from history and compares that design to the attached editor. Equivalent CLI actions are `git-status` and `git-compare <commit>`. These tools use the shared session and expose read-only Git operations. See [project version control](version-control.md).

## Power ports and flags

- `eda.schematic_place_power_port(expected_revision, sheet_id, position, style, name?, rotation?, mirrored?, hide_name?)` places a schematic-only object. Use an anchor such as `{"x":"25","y":"10","unit":"millimeter"}`. Stock styles are `ground`, `analog_ground`, `chassis`, `earth`, `positive`, `negative`, `bar` (default name VCC) and `flag`. Omit name for a default. Rotation defaults to 0 and accepts 0, 90, 180 or 270.
- `eda.schematic_set_power_port(expected_revision, label_id, position?, style?, name?, rotation?, mirrored?, hide_name?, color?, fields?, locked?)` edits an existing port or converts a global label when supplied a non-flag style. Both presentation booleans default to false on creation and are preserved when omitted on edit. A hidden name still participates in connectivity. Convert without simultaneously renaming or moving. A conversion that changes the compiled groups is refused. Flags can move or rotate. To change between a flag and a named supply, delete and place separately.
- Use the returned changed object ID with `eda.schematic_delete_net_label` to remove it. Find objects as `power_port` or `power_flag` with `eda.object_find`. The schematic document's `labels` list includes their `power` metadata. [Editor and ERC behavior](power-ports.md).

[Custom power ports, 2026-12-25](013-m08k3.md). Use `style: "custom"` only to restore a port with attached artwork. Read `power.custom` from the schematic label to inspect scope, driver, lock, figures, pin and fields. Supply `color` as three RGB bytes to set inherited ink. Send edited records from `power.custom.symbol.display.fields` as `fields`. Preserve the field IDs, keys, names and source values. Use `name` for electrical renaming. Use `locked: false` alone to unlock before editing. With an attached source field, a power text position refers to its justification anchor and null clears the manual override.

### Schematic text placement

`eda.schematic_set_text_position` takes `expected_revision`, `object_id`, `field` and `position`. Use a component ID for `designator` or `value`, and a power-port or flag label ID for `power`. Position is the absolute text center on the sheet, e.g. `{"x":"12.5","y":"20","unit":"millimeter"}`. Pass JSON null to restore automatic placement. The command leaves electrical anchors unchanged.

### Generic footprint arrays · 2026-12-16

[Generic component operations](generic-library.md#api-and-interactive-atlas) expose array presets, a read-only `eda.generic_preview` and transactional placement and edit through `eda.schematic_put_generic`. Array inputs use integer micrometers. Returned geometry uses native coordinates. An inherited symbol mode previews as ANSI without desktop preferences.

[U09](retro-u09-guides.md) · 2026-12-22. Use a guide supported by the symbol family, or remove the guide and submit valid manual arrays. An explicit package body mark needs a clear direction. A positive or negative sign must agree with any known polarity of the first populated land. Resolve the preview error before submitting the change.

[U08](retro-u08-arrays.md) · 2026-12-22. Inspect `array_mark_warning` in `eda.generic_preview` for a manual pattern without a safe exterior terminal mark. Check pad numbers directly when this message is present. An unsupported rotated land or slot prevents generation.

[U06](retro-u06-generics.md) · 2026-12-22. Supply a string `query` to `eda.generic_search`. An empty string lists all families. Keep the selected result's `spec` separate from its display fields. Send only the spec, target and expected revision to `eda.schematic_put_generic`. Read back the component's `part_options.generic` after an edit. Changing a previously reviewed requirement clears its review even when the submitted spec echoes the old flag. After checking the new value, ratings and geometry, submit an unchanged requirement with `ratings.reviewed` set to true at the new revision. Explicit order reselection is independent of this confirmation. See [ordering](generic-library.md#implemented-inventory).

`eda.generic_search` includes `guided_presets` for compatible pin inventories. Use a one-element array containing the chosen preset for `spec.arrays`. [Guided patterns](generic-library.md#guided-patterns) use the same preview, placement, edit and ECO operations. [Manual placement](generic-library.md#extended-array-placement--2026-12-16) includes circular, staggered, omitted and individually named sites.

## Route legs

As of 2026-12-16, each contiguous leg of `eda.pcb_commit_route_with_vias` requires a copper `layer` and at least two `vertices`. The optional decimal string `width` uses the command's `width_unit` and overrides the command width for that leg only. Adjacent same-layer legs require an explicit width on at least one side. A via is valid only at an actual layer change and belongs to the outgoing leg. For example, `"via":{"diameter":"0.8","drill":"0.4","unit":"millimeter"}` requests a through via. Existing vias are reused. Omission selects applied preferred sizes. Invalid geometry rejects the whole edit.

## Loop removal

Both route commands accept `loop_removal` values `off`, `tracks` or `with_vias`. Omission preserves the existing additive API. Both replacement modes preserve a path containing a track wider than the narrowest bypass section, including neck-downs. Reusing a transition also protects that via. Optional `remove_antennas` defaults to false. When combined with an active loop-removal mode it allows [trimming dangling arms](pcb-routing.md#remove-net-antennas) at the two route contacts. The desktop initially requests `tracks`. Use `eda.pcb_set_preserve_loops(expected_revision, net_id, enabled)` to protect a net from automatic removal across sessions. An explicit request for automatic removal cannot override this setting. See [rerouting](pcb-routing.md#reroute-and-remove-loops).

`eda.pcb_set_copper_locked` takes `expected_revision`, a nonempty `object_ids` array of distinct track or via IDs and boolean `enabled`. A true `locked` in the PCB document protects the entire track or via geometry. Absence means unlocked. A selection can span nets and layers. Edits that would reshape or remove protected copper fail atomically. See [copper locks](pcb-routing.md#lock-routed-copper).

## Fixed copper

Read `board.fixed_copper` in the PCB returned by `eda.document_get`. An omitted collection is empty. Both [fixed copper](fixed-copper.md) tools require `expected_revision`.

- `eda.pcb_set_fixed_copper` accepts `kind` (`fill` or `region`), `layer` (`top_copper` or `bottom_copper`) and `vertices` (integer native X and Y in objects with lowercase keys `x`, `y`). For an axis-aligned fill, supply two opposite corners. For a rotated fill, supply the four corners of the rectangle in perimeter order. Supply the complete stored boundary for a region. Omit `object_id` to create. Supply the ID to replace the full definition. The result includes the ID in `changed_object_ids`.
- Supply a PCB `net_id`, or set `auto_net` to true to adopt on contact. Omitting both requests No Net. Omitted `locked` defaults to false. Preserve the previous net and lock explicitly when replacing an object. Unlock in a separate transaction before altering geometry.
- `eda.pcb_remove_fixed_copper` takes `object_id` and removes one unlocked object.

## Patterned polygon editing · 2026-12-16

Read the PCB with `eda.document_get`. Preserve all polygons and IDs when calling `eda.pcb_set_polygons` with `expected_revision` and the complete `polygons` array. Each copper pour accepts an optional `pattern` object. Omission selects solid. For example, use `{"mode":"hatched","hatch":"grid45","track_width":118110,"grid_size":393701,"min_length":0}` in native units. Other modes are `outline` and `solid`. Other hatch values are `grid90`, `horizontal` and `vertical`. The existing polygon `width` controls thermal conductors. See [polygon pours](polygon-pours.md).

### Direct PCB placement · 2026-12-16

Use [eda.pcb_edit_primitive](pcb-primitives.md#shared-commands-and-storage) to create, replace or explicitly delete one board primitive. Read assigned IDs back from board.primitives or, for assigned vias, pcb.vias. Assigning a through via transfers the same ID from board.primitives to pcb.vias. Omit object_id only for creation. Replacing an item supplies its complete settings. Edits use expected_revision and the standard transaction history.

### PCB physical rules · 2026-12-17

See the [physical rules contract](physical-rules.md#shared-interface-and-limits) for eda.pcb_set_routing_policy and eda.pcb_resolve_rules. Policy dimensions use numeric µm with up to three decimal places. Resolved RuleSettings use native units. Use dimensions_um for the resolved size triples and clearances before projection. Where present, dimensions_pm in a finding gives the measured and required values in picometres. See [M8E](013-m08e.md).

2026-12-22 · Preserve `mechanical_drill_only` on profile replacement. Omission applies that profile drill minimum to both mechanical and laser vias. Size triples use null for inheritance. Read the effective result again after changing class membership, order or fabrication profile.

### Local routing options · 2026-12-17

Both route commit tools accept optional boolean `auto_neck`. A leg can produce multiple tracks without adding vias. For slide, supply `hug_at` at pickup with `push_obstacles` and `push_first` true to match desktop Push fallback. Both new switches default to false. Explicit commands never substitute an earlier pointer position. See [routing](pcb-routing.md#local-routing-assistance--2026-12-17).

2026-12-22 · [Connected route editing](retro-v10-revise.md). With automatic narrowing, compare the resulting individual track widths and clearances. For protected detour behavior request `walkaround`. Do not assume a manual commit without obstacle handling guarantees clearance. Always inspect DRC. Generated terminal regions reference their track and land in the board. Re-read after either host changes. An imported region has no inferred owner.

See [swap groups](pcb-signals.md#mcp-swap-workflow) for signal_tools configuration and revision-bound swap_suggestions. Pass the returned `approve_swap` action with only `reviewed` set to true. If rejected, request a fresh report and review it again. Never reconstruct a recommendation as a manual swap. Use `reverse_gate_swap` on the PCB component to undo a pending gate reassignment after reopening.

### Selected routing · 2026-12-17

- Pass positive integer `radius_um` to either commit tool for tangent arcs within each constant-width leg. Omit for straight segments. A failed fit rejects the command.
- `eda.pcb_edit_routes` takes expected_revision, track_ids and action. Use gloss, retrace, round (with radius_um), teardrops, remove_teardrops or unroute_segment. A zero-based segment_index on one track is required for unroute_segment and optional for retrace or round. Round then selects the corner after the picked edge. Inspect the refreshed document after splits.
- `eda.pcb_unwind_routes` takes expected_revision, picks (object_id and segment_index per edge), and both_directions. Use index zero for a routed arc or via. False requires a single free end with exactly one contact. True removes the explicit picks together. The desktop selects the next touching edges locally. Locks and via testpoints are protected.

## Routing preflight and trials

See [routing planning](routing-planning.md#mcp) for the revision-bound analysis, status, cancellation, policy and application tools. As of 2026-12-22, after requesting a trial or guided review, apply its exact inputs on that connection. Reissue the review after edits, cancellation or supersession. Independent direct requests still undergo engine validation. See [ADR 0143](../adr/0143-routing-intent.md).

[Guided routing](guided-routing.md#mcp) uses the same job controls and a separate atomic application command for selected connections.

[Placement comparison](batch-routing.md#placement-over-mcp) supports explicit groups, proximity limits and placement-only or joint acceptance. [Batch routing](batch-routing.md#mcp) accepts a batch request on routing_start and exposes pause, resume, stop and reviewed application by job ID. As of 2026-12-22, `batch.scope.classes` accepts multiple net classes. A batch can combine `strict_orthogonal` and `via_miser` with Global. [Replay](../adr/0144-batch-review.md) checks the reviewed geometry before committing. The [electrical strategy fields](batch-routing.md#mcp) support congestion-only analysis, custom retries and per-job ratings.

### Named jobs and output folders · 2026-12-27

[Independent Output Job files](016-m09.md) share the [Output Job editor](output-containers.md) with CLI and MCP. Call `eda.outputs_get` with `{}` to discover `project_revision` and `files`. Each entry gives a document UUID in `job_id`, its project-relative `path`, a `primary` flag, a possible `error`, the `job` settings and the `active` profile. A project with no registered Output Job returns `InvalidArguments` and a prompt to add an Output Job File. Unavailable registrations remain listed. If the primary file is unavailable, discovery returns `job: null` and still lists the other files.

Pass `files[].job_id` as the optional top-level `job_id` to `eda.outputs_get`, `eda.outputs_edit`, the `eda.outputs_set` family and `eda.outputs_generate`. Omission targets the stable primary document regardless of editor focus. Explicit unknown or unavailable IDs fail. For an available job, check `job.id`, `active.id` and `active.selected` before editing. They identify the document, logical profile and selected container respectively. Profiles contain rows and folders with ordered links. Legacy files expose an equivalent profile without rewriting the file. `job.layout.inactive` holds pairs of inactive profiles and settings.

The output manifest reports the document as `job_file_id` and `job_path`, and its profile as `job_id`. Release data sets use profile IDs. Resolve unavailable files before release. For [CLI examples and portable BOM templates](../for-altium-users.md#keep-fabrication-and-assembly-settings-separate), use the same document UUIDs. For `configure_report` with `generator: "bom"`, set `report.pdf` for PDF export and supply `report.template` with a source filename in `source` and the [template JSON](../examples/assembly-bom.json) in `content`.

Call `eda.outputs_edit` with `expected_revision` and one `edit` object. Read the new revision before the next edit. The tool schema enumerates all actions and supported generator IDs. For example, send these edits individually to configure a blank job.

```json
[
  {"action":"add_job","name":"Assembly"},
  {"action":"change_folder","name":"Assembly Files","child":"Assembly"},
  {"action":"add","generator":"bom"},
  {"action":"add","generator":"pick_place"},
  {"action":"set_links","links":["bom","pick_place"]}
]
```

Use `select_job` and `select_folder` with `id` to change defaults. Deletion requires the current selection ID. Folder creation and duplication take a distinct name and child. An empty child selects the root. An empty links array disables generation for that folder. Configure members of the fabrication and PDF groups through the existing fabrication and documentation tools, then link the group. `eda.outputs_set` still sets layer choices and the selected folder's drill and DRC flags. Use `eda.project_save_all` for a fresh session. Supply the root as `destination` to `eda.outputs_generate` with `expected_revision`. The first named Fabrication job created by `eda.document_add` or CLI `add-document` preserves flat export until a layout edit. Use a new or empty destination for each flat export. Configured containers can create a revision directory on a repeat run. Resolve `container.directory` under the supplied root to locate the actual published manifest and files.

### Plot registration · 2026-12-20

`eda.outputs_get` returns the effective `registration` even for a legacy job. Use `eda.outputs_edit` with its current `expected_revision` and the following `edit` object to replace the active logical job's layer list and paired settings. Links stay unchanged.

```json
{
  "action": "configure_plots",
  "layers": ["top_copper", "bottom_copper", "board_outline"],
  "registration": {
    "format": "mm43",
    "zeroes": "suppress_leading",
    "x2": true,
    "absolute": false,
    "origin_nm": [1250000, -2500000]
  }
}
```

Supported formats are `mm42`, `mm43`, `mm44`, `inch23`, `inch24` and `inch25`. NC zero modes are `keep`, `suppress_leading` (TZ) and `suppress_trailing` (LZ). Supply the relative X/Y origin in whole nanometres up to ±1,000,000 mm. Absolute requires [0, 0]. Both outputs subtract that origin before rounding to the same grid. X2 writes six fractional digits with that effective resolution. To inspect results compare `fabrication` in the returned manifest with the intended layer keys, registration and physical drill spans, then check file hashes. Direct PCB inspection settings remain separate.

## IPC-2581 A direct review

Call `eda.ipc2581` with `expected_revision` from `eda.project_get`, a new `destination` filename, `units` of `mm` or `inch` and integer `precision` from 3 through 6. Use an absolute path in an existing writable folder. The equivalent CLI is `copperfold cli PROJECT ipc2581 NEW.cvg [mm|inch PRECISION [REVISION_JSON]]`. CLI defaults to six metric places and checks the current session revision. Existing destinations are protected. The response reports source revision, grid resolution, coverage and additional coincident drill hits.

This [two-layer review profile](intelligent-exchange.md) requires the base design and omits mask, paste, legend, mechanical and auxiliary documentation, BOM and AVL. Inspect results before sharing. The routed Power IO fixture requires six metric places to preserve a one-native-unit segment. To exercise both systems of units with the pinned schema and a revised disposable copy, run the following from the repository root after building the debug binary. Supply the absolute path to the archived revision A v2 schema.

```sh
python3 scripts/smoke_ipc2581.py
IPC2581_XSD=/path/to/A.xsd cargo test --locked -p eda-engine --test exchange -- --include-ignored
```

## Local design parameters · 2026-12-20

Read `result.parameters` and `project_revision` from `eda.project_get`. Pass the complete ordered array of `{"name":"Designer","value":"Alex"}` rows and the revision token to `eda.project_set_parameters(expected_revision, parameters)`. An empty array clears all local rows. Unknown arguments and row fields are rejected. The [native validation rules](native-files.md#local-design-parameters--2026-12-20) apply to the entire batch. A successful change edits the manifest in one undo transaction. Unchanged input leaves history and revision intact. Save the project to persist the change.

### PCB drawing references

For linear measurements use [PCB dimension references](pcb-primitives.md#pcb-linear-dimension-references--2026-12-22) with eda.pcb_edit_primitive. Read the project revision and current owners before editing. Explicitly detach or remove dependent measurements before deleting an owner. An automatic dimension update participates in the same board transaction and Undo as its owner edit.

### Stack replacement · 2026-12-22

Supply the complete ordered stack and current revision to `eda.pcb_set_stack`. Use stable layer keys for `via_types` on each first foil, `end` on the last foil, `micro` for adjacent laser drilling and optional `lands_um` pairs of layer and diameter. A change that alters an occupied hole's effective drilling method or lands fails as one operation. Read the affected vias and the current stack before repairing. Reordering or renaming rows cannot be used to change drill technology. Read [the stack contract](layer-stack.md) and [ADR 0138](../adr/0138-occupied-drill-pairs.md).

### V11 placement and package controls · 2026-12-22

[Board tools](pcb-placement.md) use the same revision and transaction as the desktop. Optional room flags `locked` and `members_locked` default to false. For `eda.pcb_board_tools` with `spec.action` set to `fanout`, set `exact_span` true to require the selected foil pair. Default false allows through fallback. The shield action applies to one directed track segment and takes center distances in µm. Inspect clearances and return connectivity after applying.

### V12 lane bundles · 2026-12-22

For `eda.signal_tools` with `spec.action` equal to `route`, `bundle.via_size` selects `minimum`, `preferred` (default) or `maximum` when there is a transition. The transverse offset of the route and the longitudinal position of the transition are separate. See [paired routing](pcb-signals.md) and [path measurement](pcb-timing.md).

### V13 · Pour policy and via spacing · 2026-12-22

Read [polygon behavior](polygon-pours.md) before replacing definitions. The optional polygon field `same_net` accepts `none`, `all` and `polygons_only`. Omission retains an existing policy by ID. A new signal polygon defaults to `polygons_only`.

For `eda.copper_preview` and `eda.copper_tools`, legacy `stitch` and `shield` retain center measurements. Use `stitch_grid` for center pitch with lower-left offsets `x_um` and `y_um`. Use `shield_edges` for edge grid `pitch_um` and track-to-via gap `offset_um`. The optional `selected` array identifies tracks. Both new actions include `clearance_um` and `locked`. Recheck preview coordinates and retain the reviewed revision for apply. Island indices belong only to that revision.

## Electrical reporting · 2026-12-22

[Source diagnostics](retro-x02-sources.md). On projects with a PCB, read `eda.drc_review` for the project revision, PCB findings and unavailable checks, ERC report modes in `erc` and effective pair modes in `matrix`. The structured result includes 66 unordered type pairs and 11 Unconnected keys. Use `eda.erc_run` for schematic findings. Compare revisions when combining separate reads.

For `eda.project_set_erc_mode`, provide `expected_revision`, the exact `rule_id` (such as `pair_Input_Passive` or `pair_Passive_Unconnected`) and `mode` (`warning`, `error`, `fatal`, `no_report` or `inherit`). Explicit suppression differs from removing an override. Unsupported or out-of-order keys fail. Recheck the project and save the manifest after an accepted edit.

### PCB waiver review · 2026-12-22

[X04](retro-x04-waivers.md) · [Storage and identity](../adr/0150-waiver-evidence.md). Use `eda.drc_review` to obtain `project_revision`, `raw_count`, `active_count`, and per-finding `key`, `finding` and `waived`. The `waivers` map still includes saved reasons after repair. Read `waiver_metadata` by key for `created_unix_ns` and local `author` when available. Older decisions may have no metadata. Use the per-finding flag to identify an applied decision.

Call `eda.drc_set_waiver` with that revision as `expected_revision`, one unique current key, `enabled` true, a required reason, and optionally an author. Each field is one line up to 512 UTF-8 bytes after trimming. Revoke using false and an empty reason with no author. Read fresh evidence before each write. `eda.drc_run` returns every raw finding regardless of waiver. A waiver cannot certify release.

### Source and PCB net IDs · [X05](retro-x05-widths.md)

2026-12-23. Call `eda.constraints_get` for the session revision and current IDs. `nets` maps compiled schematic IDs to names. `pcb_nets` maps PCB IDs to names. `scope_ids` explains which namespace each row uses. Read proposed `rows` separately from `applied_rows`. Never assume matching names imply interchangeable UUIDs.

- For `eda.constraints_set`, use project with project_id, or net with the **PCB** ID and a width rule. Supply a decimal string and millimeter or mil. The older stored scalar uses mm or mil.
- For `eda.constraints_replace`, preserve unrelated rows in the complete replacement. SOURCE_WIDTHS uses native units. A source_net row uses the **compiled** ID as both scope and sole member. A class uses its own UUID and a list of compiled members.
- Use the current expected_revision for each mutation. Save the source, propose, validate and execute the enabled ECO rows. Check effective settings with `eda.pcb_resolve_rules` for the PCB ID and layer. Save the board to retain transferred changes.

## Agent-assisted capture and simulation · 2026-12-24

[S11 contract](012-s11.md). These local tools read the active owner's snapshot, including unsaved edits. Keep the returned `project_revision` and `project_id` with each report. Pass that revision as `expected_revision` where required. Reinspect after edits, undo or redo. Inspection and verification require neither a solver nor network access.

### Draw and check

1. Call `eda.schematic_inspect` with no arguments. Choose a source `sheet_id` and, for a repeated channel, its listed `occurrence`. Inspect again with those filters. Coordinates, grid and branch points use native units (10,000 per mil). Wires, labels including power ports, explicit junctions, sheet symbols, ports and buses are editable source geometry. The drawings map resolves compiled drawing IDs to source IDs. Each component includes its source record. Edits to shared sources affect their other occurrences.
2. Choose an existing symbol and footprint via document queries or use `eda.generic_search` and `eda.generic_preview` to choose a resistor. Place with `eda.schematic_add_component` or `eda.schematic_put_generic`. For a divider, set values to 3k and 1k. Inspect the transformed pin positions before wiring. Optional `endpoints` restricts the pin list and nets, retaining the sheet geometry. Use compiled `component_id` plus `symbol_pin_id` or an unambiguous `reference` plus string `pin`. A net index identifies a group only within that snapshot.
3. Use `eda.schematic_place_wire` with orthogonal vertices ending on the actual anchors. Join short runs at a shared tap and place a named label on the wire. Use `eda.schematic_place_junction` for an intended junction at a crossing, and power ports for supply rails. Inspect at sheet and pin scales for overlap and visible endpoints.
4. Call `eda.schematic_check` with the sheet and optional occurrence. For the isolated tap use `"groups":[[{"reference":"R1","pin":"2"},{"reference":"R2","pin":"1"}]]`. Supply disjoint groups of complete expected membership. Use singleton groups for pins expected to have no peers. `matches` and `findings` describe actual compiled membership, including unexpected remote pins. Check their identities when reviewing a hierarchical interface. Unknown pins, splits and unexpected joins require correction or revised expectations. Run `eda.erc_run` separately and filter its locations on the client.
5. Review `readability` separately. On the checked nets a pair of visible pins on the same occurrence within 1,200 mil by Manhattan distance can share a net solely through labels on disconnected islands, including stubs. This advisory compares the compiler's contact graph before logical joins. It exempts nets involving hidden pins, sheet interfaces, resolved buses, power ports, common supply names (GND, AGND, DGND, PGND, VCC, VDD, VSS, VEE, VBAT, AVDD, DVDD) or numeric voltage rails. Inspect other rail names manually. No automatic rerouting, label removal or text collision detection.
6. Revise with `eda.schematic_set_component_values`, `eda.schematic_set_wire_vertices` or ordinary label and junction edits. Keep each transaction ID. Undo in reverse with `eda.history_undo`, redo in order with `eda.history_redo` and compare fresh geometry and membership. Use guarded `eda.project_save_all` after review.

### Verify, run and retrieve

Use `eda.simulation_inspect` with an optional native `setup` object, e.g. `{"setup":{"scope":{"document":"<sheet UUID>","occurrence":"<tab UUID>"}}}`. Omit occurrence for the root sheet. Inspect connected pins, part values, physical and simulation-only sections, available models and terminal order in `details`. Check `assignments`, skipped parts and circuit notes. Always check the polarity of suggestions.

Pass the complete native setup to `eda.simulation_verify` with the revision. For example, on routed Power IO read [the sweep setup](../../fixtures/simulation/power-io-sweep.edasim) as a JSON object. For the new divider, with VDD and GND rails and TAP as the midpoint, use this setup.

```json
{
  "parts": [
    {"reference":"R1","positive":"1","negative":"2","model":"Resistor"},
    {"reference":"R2","positive":"1","negative":"2","model":"Resistor"}
  ],
  "sources":[{"positive":"VDD","negative":"GND","dc":5}],
  "probes":["TAP"],
  "currents":[{"reference":"R1","pin":"1"}],
  "analysis":"OperatingPoint"
}
```

If `enabled` is supplied, list each selected analysis exactly once. Use strings for analysis and primitive model names such as `"Ac"` and `"Resistor"`. Native points contain only integer `x` and `y`. Check findings and warnings. A ready circuit can omit unmodeled loads or have electrical findings. Solver availability is checked on execution. A failed verification has no usable token. Send the returned `verification` and revision to `eda.simulation_experiment` once. The tool regenerates the numeric inputs and checks them before solving. No deck argument is accepted. The independent legacy `eda.simulation_run` still returns its original inline results.

For a completed experiment use `eda.simulation_measure` with the revision, `run_id`, exact `analysis` key and zero-based `pass` from `studies[analysis].passes`. Read `plot.axis`, `plot.varied`, traces, units, phase in degrees, comparisons, limit readings, violations and `chart` waves and measurements. Positive pin current enters the pin. The divider should give 1.25 V and 1.25 mA. Change R2 to 3k, verify again and expect 2.5 V and about 0.8333 mA. An exceeded limit is a result. A failed analysis or measurement gives no complete run.

One verification, one completed experiment and one pending curve proposal can be retained per stdio connection. Verification replaces the previous verification and run. An experiment consumes verification and supersedes the previous run. Measurement never reruns the solver. Edits, including edits during solve, invalidate earlier handles. Reconnects lose them. Submit setups up to 4 MiB and reduce output to fit 16 MiB per experiment. No history or file changes occur. Preserve evidence in the client if needed.

### Estimate a forward diode

Use the actual cited revision and identify page, figure, temperature, test conditions and both axis scales. Read physical forward voltage and current at each sample. On log axes convert tick positions to physical values first. Never submit pixels, logarithms or unseen data. Hold out independent readings before fitting. Use 4 or more training samples spanning at least one current decade and one or more checks, 256 rows total at most. Use explicit units and positive values. The following example uses synthetic data for the Power IO D2 mapping. Supply the current `expected_revision` in addition to these fields and replace `setup` with the desired base setup, leaving D2 unassigned.

```json
{
  "setup": {}, "reference":"D2", "pins":["2","1"],
  "voltage_scale":"linear", "current_scale":"log",
  "curve":{
    "reference":"Copperfold synthetic forward characteristic",
    "revision":"A", "page_figure":"page 1, figure 2",
    "conditions":"Forward DC, 27 °C", "temperature":"27",
    "volts":"V", "amps":"mA",
    "points":[
      {"voltage":"0.718170275","current":"0.01","withheld":false},
      {"voltage":"0.825668413","current":"0.1","withheld":false},
      {"voltage":"0.935839559","current":"1","withheld":false},
      {"voltage":"0.993587504","current":"3","withheld":true},
      {"voltage":"1.072740705","current":"10","withheld":false},
      {"voltage":"1.189888651","current":"30","withheld":false},
      {"voltage":"1.279671091","current":"50","withheld":true}
    ]
  }
}
```

Call `eda.simulation_fit_curve`. The pins are anode then cathode. Inspect the normalized points, predicted minus measured residuals in volts, training range, held-out errors and extrapolation flags. IS is in amperes, N is dimensionless and RS is in ohms. This 27 °C estimate establishes no temperature, reverse, switching or manufacturer validation. The legacy `eda.simulation_fit_diode` uses only two points and assumes zero series resistance.

Decline by discarding the proposal. Refit to replace it. Only when the engineer requests review, call `eda.simulation_draft` with the revision, unchanged `proposal` object and `request_review:true`. Handoff consumes the proposal. It checks the physical link and returns a new, unreviewed `draft` setup. The client can save it to a **new** .cfsim. Never overwrite existing work. Load the copy in the Dashboard. In Edit Model expand **Model Wizard · Curve evidence** above View SPICE source. Compare the cited axes with the normalized linear overlay and the table of held-out checks and residuals. The view uses saved parameters before instance overrides and makes no edits. Check the source and terminal mapping, then cancel or explicitly review and Apply. Save and reopen to verify the assignment. Refit after evidence, mapping or target changes. Sections report the SHA-256 digest of an embedded datasheet when available. The estimate binds all embedded package PDFs, including their absence. A change requires a fresh fit. The engineer must check whether the cited material matches those files and whether external references are current. Setup inputs and embedded source text are snapshots. The review flag in a client-supplied setup records a caller assertion and cannot authenticate a human reviewer.

## Graphical class directives · 2026-12-25

[IO-001/002/005 M8K2](013-m08k2.md) · [Native directive types](../../crates/eda-model/src/directives.rs)

`eda.schematic_inspect` returns each sheet's `directives`, project `class_generation` settings and computed `membership`. The latter includes occurrence scopes, class maps, area exclusions and warnings. Scope keys refer to logical occurrence IDs. Area exclusions are separate from explicit part settings. Review differences before applying them to the PCB.

Pass the complete directive and `expected_revision` to `eda.schematic_set_directive`. Preserve its ID, sheet and source identity when editing. A nil object ID requests insertion of a native Parameter Set or Blanket. Coordinates are native units, 10,000 per mil. Use `eda.schematic_set_part_options` with `options.class_name` for a comma-separated component assignment. Re-inspect after changes to geometry, component values, fields or project options.

### Sheet lettering and tables · 2026-12-25

Use `eda.document_get` to read the sheet, then `eda.schematic_set_drawing` with its sheet ID, expected revision and both complete ordered lists. Preserve [the native sheet text structure](native-files.md#sheet-text-frames-and-tables--2026-12-25). Revise a string or frame through `notes[i].value`. Revise a cell through `notes[i].sheet.table.cells[j].text.value` in row-major order. Follow [0, 0] covered slots to their spanning owner before editing. Indices are revision-local. Keep raw expressions, source IDs, geometry, styles and unrelated objects intact. Unlock a locked drawing in a separate replacement. A stale revision or invalid grid rejects the replacement.

### Embedded schematic images · 2026-12-25

[Image model](native-files.md#embedded-sheet-images--2026-12-25) · [Workflow](013-m08k5.md)

Use `eda.document_get` for ordered graphics or `eda.object_get` for an image UUID. Reads omit `image.data`. To move or edit the frame, retain the returned `image.id`, `sha256` and pixel dimensions. Supply the full lists to `eda.schematic_set_drawing` at the current revision. The engine resolves omitted bytes only against the matching image and digest on that sheet. Set `image.linked` for aspect fit, `turn` to 0, 90, 180 or 270, and `reflected` for horizontal mirroring before rotation. Set `style.border` explicitly. Preserve layer order.

For a new image use a fresh UUID and append to the list. For replacement keep its UUID and index. In either case provide `image.data` as standard base64, lowercase SHA-256 in `image.sha256`, `image.filename` as a basename, and `image.pixels` as [width, height]. Omit `imported` on a new file. Invalid or stale replacements leave the sheet unchanged.

## Live PCB strings · 2026-12-25

For [M8M](013-m08m.md) read the board primitives with `eda.document_get`. When calling `eda.pcb_edit_primitive` to replace live text, round-trip the `caption` object. Preserve owner, field and original. Edit the current expression in `text`. Horizontal and vertical anchors take Start, Center or End, with vertical Start at the top. Character advance is in native units, zero follows height. The engine recomputes `display` and updates dependent strings. Review errors prevent plotting an affected visible film. Edit the offline project and board maps through desktop **PCB text parameters**.

## Copper lettering · 2026-12-25

[M8M2](013-m08m2.md) adds `eda.pcb_copper_text` with no arguments. It returns `project_revision` and one row per signal string or retained copper source. Inspect `item`, `proposal`, `pending` and `disposition`. Compare the replacement glyphs against the intended source in the PCB editor before deciding. The command `eda.pcb_review_copper_text` requires `expected_revision`, `object_id` and the current `disposition`. Choose `metal` for a replacement, `exterior_note` for a separate fabrication instruction, or `exclude` for a hidden, blank or reassigned source. Null means repair is required. A revision mismatch or incompatible decision rejects the edit.

For `eda.pcb_edit_primitive` use text with a single top, bottom or inner signal face and no net. On replacement preserve `caption.copper_source` and `caption.review` exactly. The engine invalidates stale reviews. Re-read before the next operation and rerun `eda.drc_run` before release.

### Exact PCB placement · 2026-12-25

[M8N5](013-m08n5.md) · `eda.pcb_move_component` takes `expected_revision`, `component_id`, `position`, `rotation` and `bottom`. Rotation is absolute CCW degrees, −360 through 360 inclusive, up to six decimals. A full turn becomes zero. To change another field, reuse the returned angle. `eda.pcb_board_tools` accepts absolute rotation for `place` and a relative rotation for `transform`. Named room transforms retain quarter turns.

Both tools accept JSON numbers and exact decimal strings in the same `rotation` field. The MCP transport decodes JSON numbers before validation. This can round excess digits or underflow very small values to zero. Send a string such as `"-22.375001"` to verify every digit, including when using exponent notation. The CLI move command validates the original numeric token directly.

Use `copperfold cli FILE pcb-placements` to read the components and `expected_revision`. Pass the revision as JSON and a second JSON object containing the four remaining move arguments to `copperfold cli FILE pcb-move-component REVISION MOVE`. For instance, the move object can be `{"component_id":"00000000-0000-0000-0000-000000000123","position":{"x":"10","y":"15","unit":"millimeter"},"rotation":-22.375001,"bottom":false}` with a real component UUID substituted. A standalone invocation saves on success. With the project already open, the owner keeps the pending edit for explicit save.

## Imported assembly and process choices

[M8Q](013-m08q.md) · 2026-12-25. Use `eda.schematic_inspect` and `eda.schematic_set_part_options` with `expected_revision`, `component_id` and the boolean patch `options.exclude_from_pos_files`. Toggle `options.reconcile_assembly` to request synchronization of fitting and both exclusions through ECO. Omitted options stay unchanged. The original `source_in_pos_files` is read-only. The CLI counterpart is `copperfold cli PROJECT part-options [UUID [exclude_from_pos_files=true]]`.

`configure_report` accepts optional `report.placement_origin_nm` for Pick and Place, an X/Y pair of signed whole nm in the native frame bounded by ±10¹². Omitting it selects native coordinates. For a pending imported plot review, use `configure_reviewed_plots` with `registration`, `layers` including every foil and `board_outline`, and optional `all_copper`. Inspect original settings and the proposed native replacement first. [Fabrication review](plot-drill-setup.md#imported-reference-and-film-review) applies equally to non-desktop clients.

## Local migration jobs

[M10 B1–4](013-m10.md) · 2026-12-26. The host selects a local JSON job. Start a separate stdio process with `copperfold migrate JOB.json mcp`. This process has no project session. Its only tools are `eda.migration_analyze` with `{}` and `eda.migration_publish` with a required `fingerprint` string and optional `indices`. The tools cannot replace paths, patch options or change the job. Restart the process to use an edited job. Ordinary project MCP servers retain their existing scope.

A complete one-project job, saved beside the source directory, with the output parent already present, is

```json
{"version":1,"items":[{"source":"input/Dual.kicad_pro","destination":"New Dual"}]}
```

A two-project job can explicitly group a loose pair while keeping independent library and report settings.

```json
{
  "version": 1,
  "items": [
    {"source":"first/Dual.kicad_pro","destination":"First","log":{"events":true}},
    {"source":"other/Dual.kicad_sch","destination":"Second","log":{"name":"Review.txt"}},
    {"source":"other/Dual.kicad_pcb"}
  ]
}
```

Paths resolve from the job file. The CLI uses the same request and result. Review the complete analysis and copy its fingerprint before writing.

```sh
copperfold migrate JOB.json analyze
copperfold migrate JOB.json publish "$fingerprint"
```

To stop between designs use `publish "$fingerprint" 0` and later `publish "$fingerprint" 1` for the two-project example. In stdio send `{"fingerprint":"<reviewed 64 hex digits>","indices":[1]}` with the actual returned digest. Indices are zero-based source rows naming group roots. Supply a nonempty subset without duplicates or omit indices for the entire job. Publication follows source order. Member rows specify only their source. A child can belong to several groups. A library-only job has one item with `libraries` and `destination` and omits `source`.

Each root accepts the following optional fields. Unknown fields and invalid types are errors.

- `mode` defaults to `auto`. Use `standalone` on a loose document to keep it independent, or `schematics_only` on a project to compare against its board and retain an empty PCB.
- `libraries` lists local library paths scoped to that root. `prior_project` selects one named interpretation when source annotations compete.
- `log` accepts booleans `errors`, `warnings` and `events` with defaults true, true and false. Its project-relative `name` defaults to `KiCad import.txt`.
- `schematic` accepts booleans `force_passive`, `recognize_power` and `use_colors` with defaults false, true and true.
- `pcb` accepts `names` as semicolon-separated testpoint names, `stage` as `fabrication` or `assembly`, and boolean `condensed`. Defaults are empty, fabrication and false.
- `layers` lists every destination copper layer in source order. Copy target names from the analysis. Only supported inner artwork exchanges are allowed. Set `accept_layers` after reviewing changed artwork. Set `accept_microvias` after reviewing the microvia stack and drill program. Set `repair` only for the exact proposed repair. These three flags default to false. Analyze again after any job change.

Check `ok`, `error` and each item's status, options, source membership, dependency paths, evidence, output files and source fingerprint. Missing inputs, unavailable destinations and stale reviews require correction and fresh analysis. A selected set passes preflight together. Publication is atomic per project. A late failure retains completed siblings and leaves later ones pending. An occupied folder is never overwritten. Inspect projects and reports on disk after interruption, then analyze again and publish only remaining indices. An unavailable row outside an explicit subset can remain occupied by a prior success. A changed source or changed job invalidates the old review across invocations.

## Owner inspection

[M10 B5–7](013-m10.md) · 2026-12-26. Use `eda.operation_status` with `{}` for live DRC and production progress and recent receipts. Reconnect to the same session and compare request IDs, revision and output path. See [progress and recovery](session.md#production-progress-and-model-refresh). For imported placement exclusions use the [part options](#imported-assembly-and-process-choices) patch and review the proposed ECO. A schematic edit alone does not change the saved PCB or its physical placement list.

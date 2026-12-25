# Differential pairs and multi-routing

Phase 6 · 2026-12-17 · [Decision 0051](../adr/0051-related-signals.md) · [Acceptance and open work](workflow-matrix.md#w08-37)

## Transfer or define a pair

1. On a schematic use **Place → Directives → Differential Pair → Add Pair**. Give the pair a name, optional class and two different nets in positive and negative order. Each choice identifies a net label or wire on that sheet. Apply, then use **Design → Update PCB Document**. Review the differential pairs row alongside its net changes, validate and execute. Removing a directive also requires an update.
2. The comparison maps each anchor through compiled pins and their physical pads. Repeated channels receive distinct names and scoped identities. Changing the text of an existing net label preserves its role. Replacing the anchor may require reselecting it. Missing or ambiguous mappings block transfer. Refresh if net identity choices changed the comparison.
3. For board-only intent use **Design → Differential Pairs Editor** or the PCB Nets panel. Add two unassigned nets manually, or set both suffixes and use **Create from Nets**. Defaults are _P and _N. Ambiguous names and occupied members are skipped. Check polarity and edit the class before Apply. Each net belongs to at most one pair. Schematic rows are read-only here. Use Highlight to select a pair's copper.
4. **Add Rule** creates a priority row. Raise moves it above the preceding row. Optional pair name, pair class, shared PCB net class and signal layer must all match. Each field takes its first matching value. Use micrometres with up to three decimal places for minimum, preferred and maximum trace width and edge gap and maximum uncoupled length per lane. Use whole micrometres for maximum length mismatch. See [M8E](013-m08e.md). Leaving fields unchecked inherits lower-priority values. General clearance and fabrication limits still apply.

## Route and revise

- **Route → Interactive Differential Pair Routing**. Choose a pair, or use **Route on PCB** and click either polarity at either end. Choose an active signal layer and optionally **Via to** a second signal layer. Via offset moves the transition along the run from its midpoint, positive toward the destination. Width and Gap override preferences within the limits. Stop blocks conflicts. Walk around tests common lateral offsets at 0.5 mm intervals up to 6 mm on either side. Push tries moving eligible obstacles, with the entire new bank held fixed.
- Move across the run to set the snapped transverse offset. Inspect highlighted copper and the length and gap readout. Click to commit, Tab to return to settings, Esc or right-click to abandon. The 3 key cycles minimum, preferred, maximum and user width on the start layer. Missing choices inherit defaults. **Commit at Offset** uses a numeric offset directly. Ctrl+Z reverses the group and any pushed copper together.
- **Route → Interactive Multi-Routing** starts with selected pads or tracks. Check two to 32 two-pad nets. Reverse lanes as needed. The router orders pads geometrically and rejects crossings. Banks of more than two lanes default to at least 0.35 mm gap plus a rounding allowance. Use the explicit gap for denser banks. Every lane uses the same transition and width per section.
- Right-click a paired trace and choose **Re-route Pair** or use the route dialog's replacement checkbox. The command rebuilds complete two-terminal routes. Review settings before committing. Each lane can contain a single track or two legs joined by one via. Locked copper, extra pads, via testpoints, incomplete legs and fixed copper on a lane block replacement. Ordinary track and via tools still allow independent edits. Inspect the pair again and run DRC afterwards.
- **Tools → Configure Pin Swapping** accepts two compatible pins, or two ordered P/N groups on one independent component. Verify actual interchangeability against the datasheet and check the review box. The engine checks electrical types and unique visible pin mappings. It rejects contacted pads, pours, fixed copper, repeated channels and multipart packages. Apply updates schematic bindings and PCB assignments together. Use existing gate swapping and Update Schematics for interchangeable subparts.

## Measurements and boundaries

The editor shows the current board's track lengths, minimum same-layer edge separation, parallel length, uncoupled remainder, via counts and absolute geometric length mismatch. Coupled length uses the union of parallel projections within the maximum gap, falling back to preferred gap or basic clearance. Short breakouts count toward uncoupled length. With a maximum set, parallel runs entirely outside the limit trigger a finding. Set an uncoupled budget to police local excursions. The tightest skew and uncoupled limits across routed layers apply. DRC_DIFFERENTIAL_PAIR reports these checks, width and minimum gap violations, missing track lanes, unequal via counts and arcs needing manual review. Normal connectivity checks still apply.

The current path is a straight bank with 45° breakouts, coordinated bends and up to one via per lane. Desktop terminals must be unambiguous. Arbitrary waypoint routing, partial route pickup, automatic paired corner dragging, multi-transition escapes, multi-device swap search and escape-route reassignment remain open. Sum-of-track lengths on branched nets need review. [Phase 7](pcb-timing.md) adds explicit endpoint paths, estimated delay, package and barrel lengths and tuning. These measurements cannot certify impedance or timing.

## Automation and verification

Read **eda.signal_report** for the board plan, reports in mm, suffix candidates and per-sheet choices as drawing ID and name tuples. Send **eda.signal_tools** with expected_revision and spec. Each call is one transaction.

| action | Input |
|---|---|
| directives | sheet UUID and complete pairs array with name, class, positive and negative drawing UUIDs |
| configure | complete plan with pairs using net UUIDs, preserving schematic rows, and ordered rules |
| route | bundle with lanes of start and end pad UUIDs, optional pair name, layer, exit, width_um, gap_um, offset_um, via_offset_um, mode (stop, walk, push) and replace |
| swap | first and second pad UUID arrays, each one pin or P then N, and reviewed true |

Generate project copies with `cargo run -p eda-engine --example signals_reference -- /tmp/new-signals`. Each of usb, quad and bus contains an unrouted sample.edaproj, completed project and CAM outputs. Run `cargo test -p eda-engine --test signals`, `python3 scripts/smoke_mcp.py` and `python3 scripts/verify_signals.py` with Gerbonara installed for the final check.

## Swap groups and optimization

Phase 12 · 2026-12-17 · [ADR 0060](../adr/0060-swap-permissions.md) · [Acceptance](workflow-matrix.md#w08-59)

Public reference reviewed 2026-12-17, [Swapping pins, pairs and parts in a design](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts). Altium documents schematic swap attributes, PCB enablement, corresponding sequence IDs, automatic reassignment and partial-route optimization. Copperfold combines configuration and proposal review in one dialog and limits automatic work to a snapshot of one component.

### Configure and review

Open **Tools → Configure Pin Swapping** on a schematic or PCB. From a part or component, use its context actions to target that occurrence. On the PCB use **Tools → Pin/Part Swapping** for configuration and the automatic optimizer. The Library tab edits the project symbol. Select a row and choose **Configure Component** or double-click it. Choose pin numbers, set a group name and right-click to assign or remove. Double-click a group to rename it. Staged edits belong to the current target. When prompted on leaving, Save commits, Discard abandons the draft and Stay keeps editing. A concurrent edit interrupts a dirty draft. Copy or discard it, or choose Review draft when the session, target and declaration still match. Check the active designator before applying.

See the [V16 interaction contract](retro-v16-optimization.md) and [assignment review decision](../adr/0145-reviewed-assignment.md), 2026-12-22.

1. **Library** edits a project symbol's defaults. In **Schematic**, select a component and clear **Inherit library groups** to override the whole definition. An empty override excludes every pin. Re-enable inheritance to remove the override. Group names use exact case. Blank fields give no permission.
2. For a single-unit part, assign the same **Pin group** to mutually interchangeable pins. For differential pairs, put both polarities of both pairs in the same **Pair group**. PCB pair declarations determine P/N order. A pin cannot be in both categories. Hidden, shared and multiple-land pins are excluded.
3. For a multipart symbol give equivalent units a common **Part group** and each corresponding pin the same **Sequence ID** across units. IDs within each unit must be unique. **Number by pin position** provides a starting point. Verify the correspondence. Shape, role, position and existing package checks must still agree.
4. **PCB → Enable in PCB** opts the device into optimization. Explicitly disabling also blocks board swaps. Legacy manual pin swaps on untouched devices retain their review step. Configured mappings must match declared groups.
5. **Optimize → Find improvements** reads the current saved or unsaved project revision. Inspect the proposed pad and net assignments, estimated Manhattan length of airwires across the board and projected crossing count. Check the datasheet, voltage bank, boot straps, peripheral muxing and firmware before approving. No automatic firmware change occurs. Accept one alternative and recompute before considering another. Dismiss the dialog to leave the project unchanged.
6. Pin and pair changes update PCB assignments and schematic pin-to-footprint bindings in one edit. For a staged gate exchange complete **Update Schematics** or revert the pending change. Check ERC, ECO and DRC, then route. Ctrl+Z undoes a committed transaction.

The optimizer ranks pin and pair exchanges using two-terminal distance savings and evaluates up to 128 candidates on the full ratsnest. Multipart search considers up to 128 gate exchanges. It returns up to twelve alternatives, ordered by fewer crossings then shorter length. Neither measure may worsen and at least one must improve beyond rounding tolerance. These geometric estimates ignore routing obstacles and layer assignment. No candidate is evidence of electrical equivalence or guaranteed completion. Existing contacts, protected nets and timing endpoints restrict pin exchanges. The optimizer excludes gate proposals that would modify tracks or vias.

### MCP swap workflow

Use `eda.document_get` on the symbol library, schematic and PCB to resolve the corresponding UUIDs. `eda.signal_report` includes library defaults. Use `eda.signal_tools` with expected_revision and one spec per edit.

| Action | Fields |
| --- | --- |
| `swap_groups` | `symbol` UUID, optional schematic occurrence `instance`, and `groups` containing optional `part` and `pins` keyed by symbol pin UUID. Pin entries accept strings `pin`, `pair` and `sequence`. Null groups remove the definition or override. |
| `enable_swapping` | PCB `component` UUID and boolean `enabled`. |
| `swap` | Ordered pad arrays `first`, `second` and explicit `reviewed: true`. |
| `swap_parts` | Two schematic occurrence UUIDs `first`, `second` and explicit `reviewed: true`. Stages PCB reassignment. |
| `approve_swap` | Use the entire suggestion action, including `component`, `proposal`, `parts` and both ordered ID arrays. Change only `reviewed` to true. |
| `reverse_gate_swap` | PCB `component` UUID. Restore a pending gate assignment before updating the schematic, including after reopening. |

Call read-only `eda.swap_suggestions` with the PCB `component_id`. Each returned action has reviewed false. Present the mapping and consequences to the designer. Only after authorization submit the selected action with reviewed true and the report's project_revision as expected_revision. A stale revision requires a new report.

## Reference boundary

Reviewed 2026-12-17 using Altium's public [differential pair workflow](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/interactively-routing-differential-pairs), [interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), [routing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing) and [pin, pair and part swapping](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts). The combined directive picker, modal editor, bounded bank routing, one-operation swap review and geometric limits are Copperfold implementations. No licensed application comparison or parity claim.

## Interactive controls · 2026-12-22

[V12 contract and public references](retro-v12-signals.md) · [Desktop and copper evidence](../verification/retro-v12-signals.md). Copperfold routes the selected two-terminal lanes as one transaction. Check the destination and conflict mode before committing. A new route preview does not authorize replacing existing traces. Use the replacement control or the explicit re-route context.

- Select a wire before placing a differential pair to supply a starting net. Use the combined picker to confirm both roles. The documented schematic convention uses _P and _N. Projects with other suffixes can use PCB discovery with the suffix fields. Check the proposed nets before applying.
- Shift+R changes conflict mode. On a pair use 3 for width and Shift+6 for gap. A preferred value must still meet the applicable clearance limit. Offsetting a bank moves both lanes. Edge gap is the distance between copper boundaries.
- Use * or Ctrl+Shift+wheel for the layer transition and 4 for via size. Backspace first removes a pending transition, then clears the lateral offset. A whole-bank operation does not have individual placed waypoints to undo. Copperfold uses a perpendicular transition and 45° routing. [DC-233](../plans/deferred-capabilities.md) covers partial pickup, sliding and staggered transitions.
- For a multi-route use B and Shift+B to increase or decrease the edge gap by a snap step. The public interactive routing page describes C inconsistently. Copperfold uses the applicable clearance as the lower bound. With 0.25 mm traces a 0.35 mm gap gives 0.60 mm center pitch.

# Differential pairs and multi-routing

Phase 6 · 2026-12-17 · [Decision 0051](../adr/0051-related-signals.md) · [Acceptance and open work](workflow-matrix.md#w08-37)

## Transfer or define a pair

1. On a schematic use **Place → Directives → Differential Pair → Add Pair**. Give the pair a name, optional class and two different nets in positive and negative order. Each choice identifies a net label or wire on that sheet. Apply, then use **Design → Update PCB Document**. Review the differential pairs row alongside its net changes, validate and execute. Removing a directive also requires an update.
2. The comparison maps each anchor through compiled pins and their physical pads. Repeated channels receive distinct names and scoped identities. Changing the text of an existing net label preserves its role. Replacing the anchor may require reselecting it. Missing or ambiguous mappings block transfer. Refresh if net identity choices changed the comparison.
3. For board-only intent use **Design → Differential Pairs Editor** or the PCB Nets panel. Add two unassigned nets manually, or set both suffixes and use **Create from Nets**. Defaults are _P and _N. Ambiguous names and occupied members are skipped. Check polarity and edit the class before Apply. Each net belongs to at most one pair. Schematic rows are read-only here. Use Highlight to select a pair's copper.
4. **Add Rule** creates a priority row. Raise moves it above the preceding row. Optional pair name, pair class, shared PCB net class and signal layer must all match. Each field takes its first matching value. Use whole micrometres for minimum, preferred and maximum trace width and edge gap, maximum uncoupled length per lane and maximum length mismatch. Leaving fields unchecked inherits lower-priority values. General clearance and fabrication limits still apply.

## Route and revise

- **Route → Interactive Differential Pair Routing**. Choose a pair, or use **Route on PCB** and click either polarity at either end. Choose an active signal layer and optionally **Via to** a second signal layer. Via offset moves the transition along the run from its midpoint, positive toward the destination. Width and Gap override preferences within the limits. Stop blocks conflicts. Walk around tests common lateral offsets at 0.5 mm intervals up to 6 mm on either side. Push tries moving eligible obstacles, with the entire new bank held fixed.
- Move across the run to set the snapped transverse offset. Inspect highlighted copper and the length and gap readout. Click to commit, Tab to return to settings, Esc or right-click to abandon. The 3 key cycles minimum, preferred, maximum and user width on the start layer. Missing choices inherit defaults. **Commit at Offset** uses a numeric offset directly. Ctrl+Z reverses the group and any pushed copper together.
- **Route → Interactive Multi-Routing** starts with selected pads or tracks. Check two to 32 two-pad nets. Reverse lanes as needed. The router orders pads geometrically and rejects crossings. Banks of more than two lanes default to at least 0.35 mm gap plus a rounding allowance. Use the explicit gap for denser banks. Every lane uses the same transition and width per section.
- Right-click a paired trace and choose **Re-route Pair** or use the route dialog's replacement checkbox. The command rebuilds complete two-terminal routes. Review settings before committing. Each lane can contain a single track or two legs joined by one via. Locked copper, extra pads, via testpoints, incomplete legs and fixed copper on a lane block replacement. Ordinary track and via tools still allow independent edits. Inspect the pair again and run DRC afterwards.
- **Tools → Configure Pin Swapping** accepts two compatible pins, or two ordered P/N groups on one independent component. Verify actual interchangeability against the datasheet and check the review box. The engine checks electrical types and unique visible pin mappings. It rejects contacted pads, pours, fixed copper, repeated channels and multipart packages. Apply updates schematic bindings and PCB assignments together. Use existing gate swapping and Update Schematics for interchangeable subparts.

## Measurements and boundaries

The editor shows the current board's track lengths, minimum same-layer edge separation, parallel length, uncoupled remainder, via counts and absolute geometric length mismatch. Coupled length uses the union of parallel projections within the maximum gap, falling back to preferred gap or basic clearance. Short breakouts count toward uncoupled length. With a maximum set, parallel runs entirely outside the limit trigger a finding. Set an uncoupled budget to police local excursions. The tightest skew and uncoupled limits across routed layers apply. DRC_DIFFERENTIAL_PAIR reports these checks, width and minimum gap violations, missing track lanes, unequal via counts and arcs needing manual review. Normal connectivity checks still apply.

The current path is a straight bank with 45° breakouts, coordinated bends and up to one via per lane. Desktop terminals must be unambiguous. Arbitrary waypoint routing, partial route pickup, automatic paired corner dragging, multi-transition escapes, stored swap groups and swap suggestions remain open. Sum-of-track lengths on branched nets need review. [Phase 7](pcb-timing.md) adds explicit endpoint paths, estimated delay, package and barrel lengths and tuning. These measurements cannot certify impedance or timing.

## Automation and verification

Read **eda.signal_report** for the board plan, reports in mm, suffix candidates and per-sheet choices as drawing ID and name tuples. Send **eda.signal_tools** with expected_revision and spec. Each call is one transaction.

| action | Input |
|---|---|
| directives | sheet UUID and complete pairs array with name, class, positive and negative drawing UUIDs |
| configure | complete plan with pairs using net UUIDs, preserving schematic rows, and ordered rules |
| route | bundle with lanes of start and end pad UUIDs, optional pair name, layer, exit, width_um, gap_um, offset_um, via_offset_um, mode (stop, walk, push) and replace |
| swap | first and second pad UUID arrays, each one pin or P then N, and reviewed true |

Generate project copies with `cargo run -p eda-engine --example signals_reference -- /tmp/new-signals`. Each of usb, quad and bus contains an unrouted sample.edaproj, completed project and CAM outputs. Run `cargo test -p eda-engine --test signals`, `python3 scripts/smoke_mcp.py` and `python3 scripts/verify_signals.py` with Gerbonara installed for the final check.

## Reference boundary

Reviewed 2026-12-17 using Altium's public [differential pair workflow](https://www.altium.com/documentation/altium-designer/pcb/high-speed-design/interactively-routing-differential-pairs), [interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive), [routing rules](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing) and [pin, pair and part swapping](https://www.altium.com/documentation/altium-designer/sch-pcb/swapping-pins-pairs-parts). The combined directive picker, modal editor, bounded bank routing, one-operation swap review and geometric limits are Copperfold implementations. No licensed application comparison or parity claim.

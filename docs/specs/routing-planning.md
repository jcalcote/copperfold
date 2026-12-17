# PCB connection planning and route review

Phase 9A · 2026-12-17 · [decision](../adr/0054-routing-planning.md) · [acceptance](workflow-matrix.md#w08-45)

The [public reference audit](../plans/routing-readiness.md) distinguishes [Situs setup](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter) from [ActiveRoute](https://www.altium.com/documentation/altium-designer/pcb/routing/activeroute). Both need the same board interpretation. This phase covers analysis and testing supplied paths. Guide drawing, automatic path search, pass strategies and whole-board routing remain open.

## Desktop

Open **Route → Auto Route → Setup…** on a PCB. Inspect the open connections, priority, electrical groups, protected and replaceable counts. Net, class and room filters narrow the request. Guided checks for common layer access. Board findings include out-of-scope problems. Inspect imported routing notes before relying on a KiCad conversion. They report limitations and manual checks from the physical rule importer. Unsupported rules still need manual transfer. Older conversions cannot recover lost notes.

Connected, missing terminals, protected, pair routing required and no legal endpoint layer explain why a net may have no trial. Eligible means the initial access checks passed. A clear route is still to be demonstrated. A row combines access failures across its selected connections. Access to a group through an existing escape can exceed access at the displayed endpoints.

**Try** tests one straight segment at the resolved preferred or default width on a signal layer common to the two displayed terminals. Inspect the group change, length, bends, via count and cost or read the failure. Try another layer, recheck, or close to discard. Stop requests cancellation between work units. **Apply reviewed route** repeats the checks against the same project revision and creates one undoable edit. A revision change invalidates the review. Save normally. This trial is Copperfold-specific.

**Routing rules…** opens Constraint Manager. Routing Topology edits net intent, Clearance & Escape edits ordered clearances and pad exits, and Routing Costs edits preferred directions and weights. Use Apply PCB Rules and run DRC. Rules may expose existing problems without moving copper.

## Engine contracts

1. **Connectivity.** The desktop ratsnest and preflight share the engine graph. Physical groups come from the copper and pour contact calculation used by DRC. Terminals include pad centers and partial route endpoints. Coincident terminals of one object in the same group combine layer access. Coordinates and group indices belong to one revision.
2. **Topology.** Resolve [From-Tos](https://www.altium.com/documentation/altium-designer/pcb/understanding-connectivity) by pad ID first. Source and load order precede remaining pads in document order. Starburst uses the first source, daisy chains use one branch, mid-driven uses two, and balanced uses the requested branch count with a minimum of two. Branches take loads in turn. Contract already joined groups, skip redundant edges and span remaining groups by shortest distance. These are connection preferences. There is no automatic driver inference, matched-delay guarantee or physical topology certification. xSignals remain separate.
3. **Permissions.** Priority 0–100 sorts high first. Empty allowed layers means every signal layer. The allowlist constrains tracks and routed primitives. Via spans still use stack and fabrication rules. Preferred layer angles contribute cost only. Protect excludes a net from trials. Single-net trials exclude configured differential pairs.
4. **Clearance.** The first matching symmetric track, via, pad or wildcard pair adds a gap floor to physical rules. Match same or different net, optional net on either side, shared layer and room touched by either shape. Touching same-net copper is exempt. DRC_ROUTING_PLAN identifies the offending objects and reports the matching clearance row. This covers indexed conductor shapes. Pour margins, arbitrary query expressions and regional layer stacks remain separate.
5. **Escape.** Optional X/Y surface pad entry and first bend checks use track endpoints and their polyline. Check via overlap and same-net via gap at surface pads. Sum narrow tracks through degree-two endpoints on the same net and layer. A width change, branch or layer change can end a run. This does not reconstruct arbitrary curves or infer an escape across disjoint records.
6. **Obstacles.** A spatial grid narrows candidates by extent and layer, including an overflow path for large shapes. Separation uses actual geometry. Existing route, drill, keepout, cutout, contact and repour checks remain authoritative.
7. **Cost.** Sum weighted length and transverse displacement in µm, bends, new vias, nearby foreign conductor pairs within 1 mm and board timing issue count. A low cost cannot override a failed check.
8. **Ownership.** Only explicitly named, unlocked, generated tracks and vias of the target net may be replaced. Preserve testpoint vias. Manual or imported copper and fixed primitives stay protected. Changing generated geometry manually retires its ownership. Pours regenerate separately.
9. **Transactions.** Evaluate on an isolated copy without shove or automatic cleanup. Require a group reduction or explicit replacement. Reject splitting surviving terminals of a previously connected group. Discard a failed copy. Apply rebuilds the proposal and assigns new IDs, so trial object IDs are temporary.
10. **Incremental screening.** Reuse baseline shapes and per-net graphs across alternatives. Check changed objects and compare the target and all pour or plane nets after regeneration. A full review and apply compare whole-board DRC with the baseline, including timing and supported return checks. Existing unrelated findings may remain. Screening alone cannot authorize fabrication. Copies, shape rebuilding and final DRC still cost board-wide work. Large-board latency is unmeasured.
11. **Jobs.** Snapshot the project and revision. Report processed nets, board analysis, alternatives and optional full review. Cancellation is cooperative between units. A running DRC can finish first. Closing setup discards the worker's result.
12. **Scope.** Intersect net, class, component (either or both), connection and room or polygon filters. Both endpoints must be in a selected area. Scope filters the report. It does not constrain proposed path geometry or substitute for a guide.

## MCP

- Start with `eda.routing_start` and `{"spec":{}}`. Optional `scope` uses `nets`, `class`, `components`, `between`, `connection` (two terminal IDs), `room`, `area` (native points) and `guided`.
- Poll `eda.routing_status` or request `eda.routing_cancel` with `job_id`. One active job per MCP connection. Inspect revision, finished, error, report, screens and trial. A new job supersedes the previous completed ID.
- Supply up to 64 `alternatives` for individual preliminary results and one optional `proposal` for complete review. Each has `net_id`, `width`, `width_unit`, [legs](mcp.md#route-legs), optional `replace` IDs and its own `guided` flag. Guided proposals cannot insert vias. Scope and proposal are independent.
- Pass the reviewed proposal as `spec` to `eda.routing_apply` with `expected_revision`. Apply always validates, even without a prior job. Use `eda.routing_set_plan` to replace only planning intent. The full physical policy setter replaces planning too. Preserve desired fields from document_get. Generated ownership and import notes are engine-owned.

Run `cargo run -p eda-engine --example planning_reference -- /tmp/route-demo` with a fresh destination. The stdio and Gerber check is `scripts/verify_planning.py`.

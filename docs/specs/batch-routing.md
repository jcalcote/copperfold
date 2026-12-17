# PCB Auto Route

Phase 9C · 2026-12-17 · [ADR 0056](../adr/0056-batch-routing.md) · [Checks](workflow-matrix.md#w08-50)

Public reference reviewed 2026-12-17, [Altium Situs Topological Autorouter](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter). Copperfold implements a bounded grid search with its own review step. No licensed reference session or equivalent completion rate is claimed.

## Desktop workflow

1. Open a PCB and choose **Route → Auto Route**. Setup retains the [preflight](routing-planning.md). Choose **All…** to route open connections across the board, or choose Net, Net Class, Connection, Area, Room, Component or connections on or between selected components.
2. For Connection click an airwire. Net accepts an airwire or list entry. Area uses two opposite corners. Both endpoints must be inside an area or room. Routes can leave that perimeter. Use [Route Guide](guided-routing.md) for a hard corridor. Choose a component, class or room from the list. Select components before using the two selection commands. A specific scope needs a selection before starting.
3. Review imported rule notes. Select signal layers, strategy, search resolution, maximum via count per connection, maximum expanded nodes per search, pass count and optional cleanup. All existing copper stays protected. Pre-route pairs separately. **Route All in Scope** starts work on a revision-bound copy.
4. Inspect the pass, current net and progress. **Pause** and **Resume** suspend and continue between work units. **Stop** keeps the best completed work for review. A current validation may finish first. **Cancel**, Reset, Escape and closing the window discard results. A changed revision invalidates the review.
5. Examine the colored preview, original connections completed, length, bends, vias and remaining problems. Widen the set of permitted layers, adjust search limits, refine the grid, try a different strategy or place a manual escape and retry. **Apply reviewed routes** or **Apply partial result** commits the reviewed additions together. Undo removes the entire edit. Save normally.

Copperfold uses one floating strategies window for all scopes. Altium's custom pass editor, component-class picker, alternate context entries, single-net immediate execution and editable pre-route protection are outside this pass. Stopping can interrupt a search earlier than the end of an Altium pass. Strategy settings are transient. Auto Route does not swap pins, change pours by hand or alter existing tracks, including earlier generated copper.

## Search and acceptance

- Take the original preflight connections and retain both terminal identities and positions. Use the current contact group to find a nearby reachable terminal, including fanouts. Skip protected nets and configured pairs with reasons. Schedule high-priority nets first. Order parallel connections across the bank. Only original endpoints joined in the final graph count as completed. A new ratsnest can have a different number of lines when a path also connects a third group.
- Use weighted A* on a lattice anchored at the exact source. Key states by location, layer, heading and vias used. Connect to exact off-grid targets with short checked tails. Default allows eight headings. General Orthogonal restricts movement to four. Via Miser increases via cost fivefold and prefers fewer vias between equally complete passes. Length, bends, per-layer preferred directions and transitions use planning weights. Search is heuristic and does not guarantee shortest paths.
- Resolve widths, permissions, via spans and permitted dimensions from the board. When no positive preferred width or minimum exists, use the normal 0.25 mm fallback within the applied maximum. Surface and inner signal layers are distinct from reference planes. Use existing stack transitions and preferred drill rules. Via budget zero disables new transitions.
- Check conductor geometry through the spatial index, outline, fixed regions, keepouts and holes. Reserve extra spacing for following single-layer lanes near fixed copper and retry without it when needed. Simplify inline runs and optionally try shorter visible elbows. Search does not model every rule. Validate actual candidate copper against route guards, connectivity, repour and DRC before retaining it.
- Retry by removing only the speculative pass, returning to the original snapshot and rescheduling blocked requests first within their priority band. Keep the most complete pass, then prefer cheaper geometry. No existing copper is eligible for rip-up. Cleanup is local to new paths. Selective negotiated congestion, global optimization, automatic pair routing and arbitrary via stacks remain open.
- Apply replays the chosen proposals without running the search again. Check original groups and whole-board DRC before accepting the transaction. A multi-drop net may retain an open finding with changed endpoints while group count decreases. Existing unrelated findings may remain. Completion is not a manufacturing sign-off. The final validation is synchronous and can take time on large boards.

## MCP

Pass `{"spec":{"batch":{}}}` to `eda.routing_start` for the whole board. Optional fields inside batch are `scope` from [preflight](routing-planning.md#mcp), `layers` (empty means all signal layers), `strategy` (default, orthogonal or via_miser), `grid_um` (50–2000), `max_nodes` (1–250000), `max_vias` (0–8), `passes` (1–8) and `cleanup`. Defaults are 500 µm, 25000 nodes, two vias, two passes and cleanup enabled. Use the batch scope alone and leave guided off.

Poll `eda.routing_status` by job_id. Inspect routing progress, paused, finished, error and batch. The result includes proposed tracks and vias, remaining connections with reasons, initial finding count, import notes, elapsed milliseconds and completion metrics. Use `eda.routing_pause`, `eda.routing_resume`, `eda.routing_stop` or `eda.routing_cancel` with job_id. Apply via `eda.routing_apply_batch` with job_id and the original expected_revision on the same connection. Empty results, superseded jobs and stale revisions cannot commit.

## Reproduction

Run `cargo run --release -p eda-engine --example batch_reference -- /tmp/route-maze` with a new directory. Open sample.edaproj, enable only Top Layer and use the defaults. Append `--via` to generate the separate surface-pad barrier board. For read-only real-board measurement pass a disposable .edaproj path instead of a directory. The default sample selects four open two-pad nets. Append `--board` for a single whole-board pass with 8000 nodes per search and a ten-minute cutoff. Neither measurement saves an external project. See [measurements](../benchmarks/batch-routing.md).

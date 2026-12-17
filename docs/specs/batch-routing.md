# PCB Auto Route

Phases 9C and 10A–10D · 2026-12-17 · [ADR 0056](../adr/0056-batch-routing.md) · [Checks](workflow-matrix.md#w08-50)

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
- For Default, General Orthogonal and Via Miser, retry by removing only the speculative pass, returning to the original snapshot and rescheduling blocked requests first within their priority band. Keep the most complete pass, then prefer cheaper geometry. No existing copper is eligible for rip-up. Cleanup is local to new paths. See Globally Optimized Main below for selective retries. Automatic pair routing and arbitrary via stacks remain open.
- Apply replays the chosen proposals without running the search again. Check original groups and whole-board DRC before accepting the transaction. A multi-drop net may retain an open finding with changed endpoints while group count decreases. Existing unrelated findings may remain. Completion is not a manufacturing sign-off. The final validation is synchronous and can take time on large boards.

## Globally Optimized Main

Phases 10A–10D · 2026-12-17 · [ADR 0057](../adr/0057-global-routing.md) · [Checks](workflow-matrix.md#w08-53)

In **Route → Auto Route → All…**, choose **Globally Optimized Main** under Strategy. The other scopes use the same job. Set Passes to at least two to enable conflict negotiation. One pass runs analysis and initial routing, with optional cleanup. Default still selects the faster whole-pass strategy. A progress bar covers the current stage. Inspect the final recovery, displacement, optimization and via savings counts. Hover over them for estimated bottlenecks, conflicts and rollbacks.

The [public Situs routing pass descriptions](https://www.altium.com/documentation/altium-designer/pcb/routing/situs-topological-autorouter), reviewed 2026-12-17, describe escalating conflict costs, Hug, Spread, Straighten and Recorner. Copperfold starts with a legal solution and relaxes only conflicts with its own additions during subsequent searches. The spacing and cleanup behaviors are combined under Cleanup routes. A custom pass editor, independent pass controls, automatic differential pair routing and a visible congestion map remain open.

### 10A · Estimate demand

Probe eight directions from each selected connection endpoint on its enabled contact layers. Rank by electrical priority first, then fewer escapes on the more restricted end, then whether the connection crosses a narrow section. Keep a stable lane order for ties, starting from the opposite side to Default. Sample up to 513 cross-sections along the direct line on each enabled layer, probing five parallel lanes at the greater of search pitch and track width plus clearance. Accumulate demand once per connection in each 1 mm cell, keeping the smallest observed capacity. This sparse map estimates pressure around direct paths. It cannot prove that any escape reaches its destination.

### 10B–10C · Recover blocked connections

Each job records ownership of new tracks and vias per connection. Later passes reverse the search direction on alternate attempts and refine the grid for the blocked request, down to 50 µm. The search can propose conflicts with job-owned objects. Prices increase with owner priority, path complexity and pass number. The planning congestion weight scales estimated excess demand and penalties for previously contested cells. Recheck the complete path including off-grid tails and via spans to identify displaced owners. History includes rejected conflicts.

Remove those owners on a branch and reinsert displaced connections through a queue. A chain can visit up to eight connections. A reinserted path becomes a hard obstacle for the rest of the chain. Accept only after a successful replay on the initial board and verification that all previously joined endpoints remain joined. On failure discard the branch. Stop keeps validated work. Cancel discards the job. A search budget failure is inconclusive.

### 10D · Optimize reviewed additions

With cleanup enabled, reconsider each new connection with the other routes present. Try same-layer routing first and then a via-averse search capped at its existing transition count. Score length, bends, sharp corners, vias, preferred layer direction and congestion. Favor tight spacing above estimated capacity and extra separation elsewhere. Shorten visible paths and miter square corners where legal. Replay improvements in groups of up to 32. A failed group restores its prior geometry. The local score can trade length for fewer vias or better spacing. No global minimum is guaranteed.

## MCP

Pass `{"spec":{"batch":{}}}` to `eda.routing_start` for the whole board. Optional fields inside batch are `scope` from [preflight](routing-planning.md#mcp), `layers` (empty means all signal layers), `strategy` (default, orthogonal, via_miser or globally_optimized_main), `grid_um` (50–2000), `max_nodes` (1–250000), `max_vias` (0–8), `passes` (1–8) and `cleanup`. Defaults are 500 µm, 25000 nodes, two vias, two passes and cleanup enabled. Use the batch scope alone and leave guided off.

For example, pass `{"spec":{"batch":{"strategy":"globally_optimized_main","passes":3}}}`. The optional `batch.optimization` object reports sampled cells, scarce escapes, bottlenecks, conflicts, history cells, displacements, recoveries, rollbacks, optimized routes and vias saved. Recoveries count successful chains. The graph determines the completed count.

Poll `eda.routing_status` by job_id. Inspect routing progress, paused, finished, error and batch. The result includes proposed tracks and vias, remaining connections with reasons, initial finding count, import notes, elapsed milliseconds and completion metrics. Use `eda.routing_pause`, `eda.routing_resume`, `eda.routing_stop` or `eda.routing_cancel` with job_id. Apply via `eda.routing_apply_batch` with job_id and the original expected_revision on the same connection. Empty results, superseded jobs and stale revisions cannot commit.

## Reproduction

Run `cargo run --release -p eda-engine --example batch_reference -- /tmp/route-maze` with a new directory. Open sample.edaproj, enable only Top Layer and use the defaults. Append `--via` to generate the separate surface-pad barrier board. For read-only real-board measurement pass a disposable .edaproj path instead of a directory. The default sample selects four open two-pad nets. Append `--board` for a single whole-board pass with 8000 nodes per search and a ten-minute cutoff. Use `--global 3 8000` in place of `--board` for three global passes with the same per-search limit. The external project is never saved. See [measurements](../benchmarks/batch-routing.md).

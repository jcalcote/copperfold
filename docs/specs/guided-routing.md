# Guided PCB routing

Phase 9B · 2026-12-17 · [Acceptance](workflow-matrix.md#w08-48) · [Decision](../adr/0055-guided-routing.md)

[V14 review](retro-v14-guided.md) · Reference checked 2026-12-22 from the public [ActiveRoute documentation](https://www.altium.com/documentation/altium-designer/pcb/routing/activeroute). No licensed session comparison.

## Desktop

1. On a PCB, Alt+click an airwire or Alt+drag right to left across airwires. Left to right requires both endpoints inside. Ctrl+drag on the idle PCB selects pads. With ActiveRoute open, Ctrl+drag selects connections attached to pads inside the rectangle. Shift adds to a selection. Tab extends it to visible connections on those nets. Use **Route → ActiveRoute**, **Shift+A**, the Active Bar or **Panels → PCB ActiveRoute**. A selected component, pad, via or track can seed the request. Review the highlighted connections and toggle individual rows.
2. Choose signal layers. With no explicit selection the desktop uses the active signal layer. A connection needs a common permitted layer, possibly through an existing escape. Selecting either member of a supported differential pair includes both. Plane nets and nets with over 20 pads are excluded. No vias or pin swaps are created.
3. Optionally choose **Route Guide**. Click two or more points along the desired path. Leave room for pad exits. Backspace removes the last point, Up and Down change width in 100 µm steps within 1–10 times the per-layer width requirement, and right-click finishes. The starting width uses 1.3 times the sum of preferred or default widths and clearance on the first selected layer divided by enabled layer count. Edit the numeric width for tighter control. Clear guide removes it.
4. Press **Shift+A** or **ActiveRoute**. Review the colored copper over the board, lane counts and layers. Stop requests cancellation between candidate checks. Change the selection, layers or guide to discard the result. Escape cancels guide drawing or dismisses the window. Closing leaves the design untouched.
5. **Apply reviewed routes** rechecks the request against the same revision. One Ctrl+Z undoes the whole selection. Save normally. A failure reports the affected net and reason. Widen or reshape the guide, adjust the allowed layers, create a manual escape or reduce the selection and retry.

Copperfold uses a floating window, a selection list and an explicit all-or-nothing review. Altium also documents other panel and selection mechanisms, optional spread, gloss, tune and swap. Those options are outside this pass. The numeric width increment is a local choice.

## Engine

- Use the [planning graph](routing-planning.md) and exact native terminal coordinates. Prioritize nets, order banks across the guide and favor less loaded layers, then preferred directions. Try up to three nearby accessible contacts per group. The terminal can be an existing track end. Protect existing copper, locks and net restrictions.
- Search a bounded set of straight, diagonal-first, diagonal-last and laterally displaced paths. Guided candidates try centered lane slots at the applicable pitch before alternate offsets. Discard redundant forward vertices. Keep the given guide as a hard corridor with terminal leads. Subtract half the trace width and check complete segments against the union of capsules. Conservative subdivision can reject marginal fits.
- Screen single-ended paths in the planning workspace and recheck promising candidates after repour. Differential pairs use the existing paired pad-bank generator with common layer, preferred dimensions and shifted spines. Enforce both lane envelopes and connectivity, including surviving copper after repour. Reject new DRC findings. Existing unrelated findings may remain.
- Run the preview on a snapshot. Reject the entire selection on failure. Apply repeats the search synchronously on the revision-checked command copy. Committed tracks receive generated ownership. Preview IDs are transient. Selection, guide and worker status are editor state. KiCad conversion uses actual imported copper and rules. No source guide is transferred.
- Select 1–64 connections and up to 64 distinct signal layers. An optional guide has 2–64 points with no consecutive duplicates and width 1–100000 µm. A successful route is one legal candidate. Failure does not prove a path impossible. Complex mazes, arbitrary coupled bends, partially escaped differential banks, and automatic swaps remain open. [Batch routing](batch-routing.md) handles via insertion and speculative retries separately. Large-board latency is unmeasured.

## MCP

Read native endpoints from `eda.routing_start` preflight and poll `eda.routing_status`. For each selected connection use the row net UUID and the two terminal position objects. Build a request containing `connections` (array of triples in net, start, end order), `layers` (signal layer keys), optional `guide` (native points) and `width_um`. Optional `seed_tracks` lists existing track UUIDs at selected connection endpoints. A permitted same-layer seed width can override the preferred width. Supply this request under `spec.guided` alone to `eda.routing_start`. Poll by job ID or use `eda.routing_cancel`. Review `guided.tracks`, `completed` (selected edges) and `pairs`. Pass the original request directly as `spec` to `eda.routing_apply_guided` with the reviewed `expected_revision`. Stale requests require a fresh selection.

Reproduce on a new path with `cargo run -p eda-engine --example planning_reference -- /tmp/guide-demo`. Open `sample.edaproj` and its PCB. The two middle connections share a 1.17 mm horizontal guide midway between them on Top Layer.

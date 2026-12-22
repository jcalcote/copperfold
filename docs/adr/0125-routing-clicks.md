# 0125 · Commit each placed PCB routing run

2026-12-21 · [R11 B1 and B2](../specs/retro-11-routing.md) · refines [0049](0049-local-routing-edits.md)

[Interactive routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive) distinguishes placed copper, the run to place on click and the hollow look-ahead. A single mutable draft until termination lost earlier copper on cancellation and could reinterpret previous corners under a new radius.

Use a PCB history transaction for each accepted desktop run, including its layer transition, displaced neighbors and any replaced loop. Solve the candidate against the current document with the same command used to preview it. Keep the start, placed identities and corresponding transaction IDs for the active gesture only. Find redundant spans against copper predating the gesture. Check both revision and undo target before Backspace. A changed document invalidates the gesture. An accepted click is immediately visible to attached clients and eligible for save.

Keep existing whole-route commands atomic for programmatic callers. Continue storing ordinary tracks, routed arcs and vias. An unassigned straight run uses No Net line primitives. It creates no logical net or pad. Each line continued in the same gesture stores the preceding line ID in an optional `joined_from` field. Only two distinct unassigned copper lines on the same layer sharing the exact end and start in that order qualify for a corner clearance exemption. The check rejects reversals. Preview and DRC both resolve the link against current geometry. A missing or moved predecessor gives no exemption. Coincident lines drawn separately still receive clearance checks.

The field is absent on existing records and on the first line. Existing boards need no migration. Older readers that reject unknown fields cannot open a document containing a saved continuation.

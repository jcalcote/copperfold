# 0049 · Keep routing assistance local and reversible

Accepted 2026-12-17. Extends [0047](0047-routing-policy.md) and [0048](0048-kicad-physical-import.md).

Keep route drafts in the desktop session. Resolve rules, choose neck widths and move adjacent copper in the engine so the preview and transaction use the same planner. Store the resulting ordinary copper in the board. A routing favorite holds a user's nominal track width and via dimensions. It never overrides a project rule or selects the drill span.

Altium documents automatic width changes on room entry. Copperfold does not have spatial width rules yet. Offer clearance-driven necking explicitly and leave it off by default. Keep the original bearing and retain the requested width where space permits. A failed shove must leave no partially displaced row of vias. Distinguish a pointer-driven retry at the last legal position from a rejected MCP command, which has no pointer history.

Reference reviewed 2026-12-17 · [Interactive Routing](https://www.altium.com/documentation/altium-designer/pcb/routing/interactive).

Preserve each tangent corner as a circular copper primitive marked as routed. Keep separate track records on its two sides. This makes net-wide removal and length reporting possible while protecting independent copper drawings. An ambiguous older arc remains independent. For local rewrites, map new segments back to their former owner for checking electrical attachments. Control+Delete unwinds one edge at a time, including through a routed arc or via. Generated terminal teardrops are a distinct fixed region type so removal never guesses from an arbitrary region's appearance. They require review after track edits.

Additional reference reviewed 2026-12-17 · [Altium teardrops](https://www.altium.com/documentation/altium-designer/pcb/removing-unused-pads-adding-teardrops).

2026-12-22 · [ADR 0140](0140-generated-terminal-copper.md) supersedes the handling of generated teardrops after host edits. Legacy shapes without provenance still require manual review.

# 0038. Settle through vias and tracks together

Accepted 2026-12-16.

A via couples two layers. Moving only the visible track can detach the opposite side or create a hidden clearance violation. With [via pushing](../specs/pcb-routing.md#via-pushing) enabled, keep a combined set of changed tracks and vias. Sample long slides to find obstacles. Refit via arms from the original route so intermediate sample points do not accumulate as bends. Check contacts and clearance against the current trial. Include via positions in branch rollback, desktop preview, the change list and undo.

Limit the search to ordinary through vias. Shoving an obstacle via can reshape its arms but cannot recursively start another unbounded via search. A selected via or junction can initiate a track shove. Failed searches leave the previous revision intact.

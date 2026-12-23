# 0150 · Keep waiver evidence independent of visibility

Accepted 2026-12-22 · [X04](../specs/retro-x04-waivers.md) · [ADR 0070](0070-constraint-resolution.md)

A designer can waive one current violation. An old waiver may recur when the same evidence returns. Filtering a view, limiting a report or running one class cannot make an ambiguous finding unique. Resolve the waiver against the raw findings for the reviewed board before filtering. Retain raw engineering counts and manufacturing checks.

Keep the existing extension.drc_waivers map of finding keys to reasons. A parallel extension.drc_waiver_metadata entry binds the same reason to creation time and optional local author. This preserves older projects and clients. A changed or missing reason prevents displaying stale attribution. Revoking a saved decision removes both entries together, including after repair. An old report retains its snapshot. Local author text is self-reported and conveys no authority.

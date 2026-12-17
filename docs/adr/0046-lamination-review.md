# 0046 · Advisory lamination review

Accepted 2026-12-17. See [the layer stack specification](../specs/layer-stack.md#lamination-review).

A geometrically valid drill span can require a different build process. The stack stores foil order, materials and drill pairs but does not select a fabricator or describe a press schedule. Assess conventional double-sided cores with mechanical drilling before pressing. Derive physical layer numbers from the candidate stack. Use the same assessment for the desktop draft and for batch DRC, including unused definitions only in the draft.

Keep process conflicts at warning severity. Permit Apply, editing, routing, import and output, so a designer can use a different process or fix an intermediate design. Keep structural errors such as missing layers and nonadjacent microvias subject to existing validation. Never change the drill process to resolve a conflict automatically.

The review infers candidate core positions and orders nested drills by dependency. A fabricator must confirm the laminate construction, laser steps, hole sizes, aspect ratios and press limits. Future manufacturer profiles can add their own capabilities without changing established via identities.

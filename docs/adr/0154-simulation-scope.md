# 0154. Resolve simulation scope before binding the experiment

2026-12-24 · [S6](../specs/012-s06.md) · extends [0017](0017-scoped-simulation.md)

Dropping a few component models from an already compiled deck leaves conductors, junctions and aliases in place. It also makes it possible for a probe to follow a net name to the wrong side of a cut. Use the intact project as an identity reference. Expand repeated instances, apply the selected document, population and active masks, then compile electrical connectivity again. Compare terminal membership before accepting a saved connection. Stop for explicit resolution on ambiguity.

The experiment owns the document, occurrence and assembly variant selection. A compile mask belongs to its schematic. Write Main sheet field 28 only on sheets with masks. Mark it required when present so that older readers cannot silently skip an exclusion. It applies to explicit validation and simulation. Live editing and manufacturing continue to use the full design. In particular, the experiment cannot suppress the physical release check on simulation-only components.

This costs a second graph computation when filtering. It lets the user restore a disabled region or return to the whole project without reconstructing the bench or making an ECO.

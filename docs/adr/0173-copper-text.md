# 0173 · Review migrated lettering as physical copper

2026-12-25 · [Contract](../specs/013-m08m2.md) · [Controls](../verification/013-m08m2.md)

[Altium PCB text](https://www.altium.com/documentation/altium-designer/pcb/text-objects) can be placed on signal layers. Use the actual pen strokes for material. The reference point and text bounding box include space that carries no current. A letter can cross an outline even when its origin is outside. Copperfold's independent stroke font can also change the width or bearings of otherwise identical lettering.

Keep the migrated record and the editable native string. Require a separate decision for each affected inscription before generating production metal. Show the proposed geometry and warn when the exact source contour is unknown. Confirmation of metal, retaining a wholly exterior fabrication note and excluding a hidden or reassigned source have different consequences. Do not silently clip metal or infer a note from its position. Preserve confirmed exterior notes in the output set and its manifest.

A changed inscription or board boundary can invalidate a decision. Bind decisions to reviewed state, restore through undo and recheck when plotting. A decision does not waive DRC. Test physical contact even on paths without batch DRC. Apply the stricter edge and applicable copper limit to cutouts under the existing rule model. See [DC-285](../plans/deferred-capabilities.md) for the broader edge matrix.

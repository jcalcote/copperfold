# 0140 · Track the owners of generated terminal copper

2026-12-22 · Revises the fixed-after-edit decision in [0049](0049-local-routing-edits.md). [V10](../specs/retro-v10-revise.md) · [Altium teardrops](https://www.altium.com/documentation/altium-designer/pcb/removing-unused-pads-adding-teardrops).

A teardrop remains real, plotted copper. If the track is deleted and its taper survives, a later edit can encounter leftover copper unrelated to the user's visible routing decision. Inferring ownership from taper shape alone risks deleting imported artwork.

Keep the stable track and land identifiers and the generated region snapshot in the PCB. When either host geometry changes, retire an unchanged generated taper in the same edit. Undo must restore the host, the region and their association. A declined preview changes none of them. Do not infer an association on an older board or a KiCad import. Keep manual changes independent. Reapply Tools → Teardrops when the new route is ready.

The tradeoff is an extra record of the generated geometry and a check at edit time. Older readers must refuse an unfamiliar required extension instead of losing that relationship on save.

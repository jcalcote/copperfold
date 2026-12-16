# 0035 · Separate mechanical footprint paths from fabrication artwork

Accepted 2026-12-16. [Altium footprint creation](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) describes overlay graphics, assembly geometry, courtyard layers and silkscreen clearance. Reviewed from public documentation.

Store assembly and courtyard as independent native paths in footprint details. Use the assembly path for assembly drawings and expose both paths in footprint previews. Keep only trimmed legend strokes on the silkscreen layer. Copper, mask, paste and drills have no dependency on mechanical outlines. Courtyards are visual references pending board-level clearance rules.

The first bank carries optional whole-package body inputs. Removing that bank preserves the body. Bank transforms operate on sites, so asymmetric housings have their own footprint-local offset. The final component transform applies to the entire footprint. Older recipes retain their identities when no new settings are present. Save materialized paths even on detached custom copies.

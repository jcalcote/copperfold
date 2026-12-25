# 0177 · Synchronize pinless hardware without inventing contacts

2026-12-25 · [M8N4](../specs/013-m08n4.md)

Altium distinguishes manual Mechanical and Graphical components. KiCad can also link a pinless schematic item to a placed, non-electrical footprint. Losing that link on conversion breaks subsequent placement edits and procurement updates.

Retain the link explicitly. Present Mechanical (linked) or Graphical (linked) according to BOM inclusion. Keep source participation in purchasing, fitting, simulation and placement separate. Preserve board-side disagreements until reviewed. A pinless item contributes no simulation node or electrical pad. Keep unowned drills separate.

A plated fastener can have electrical contacts. Preserve the physical records, one bore and layer-specific metal. Repeated mounting pads with distinct isolated no-connect assignments retain their separate identities. Never infer an electrical bridge from a pad number. Independent stencil apertures belong to process artwork and move with their owner.

This extends native project metadata. Ordinary electrical components and existing manual hardware retain their prior behavior. [Acceptance evidence](../verification/013-m08n4.md).

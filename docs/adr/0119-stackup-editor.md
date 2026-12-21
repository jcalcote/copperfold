# 0119 · Edit stack construction in a board-owned document view

Accepted 2026-12-21 · [R03b-S](../specs/retro-03-stackup.md)

Layer Stack Manager participates in document navigation while its data belongs to the PCB. Keep one draft per owning board. Splitting, detaching and switching focus do not publish the draft. Save to PCB validates against current project state and transfers the draft into the shared engine. Disk publication remains a separate operation with normal review, per-document history and retry.

Represent physical material assignments and symmetry separately from connectivity and layer names. A foil material must never overwrite the dielectric beneath it. An implicit stack can carry material labels without replacing an existing mechanical thickness. Sampling a material name from the tutorial supplies no engineering guarantee about the manufactured board. Preserve the distinction between an absent measurement and a measured value.

Use the existing layer-change checks for drawings, vias and output jobs. Reject changes that invalidate physical references. Preserve independent selection, editing and output settings when the manager is closed.

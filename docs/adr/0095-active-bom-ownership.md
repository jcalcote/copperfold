# 0095 · Separate the purchasing view from sourcing approvals and per-board reports

Accepted 2026-12-21 · [R01d2g](../specs/retro-01-bom-default.md)

An order for 25 boards with two fitted resistors consumes 50 resistors. A minimum order of 60 changes the purchase. The manufacturing BOM must still show two per board.

Give each project at most one optional ActiveBOM document. Persist production quantity and presentation there. Derive rows and demand from current design data and the active output variant. Keep approvals and offers in the project symbol library so removing the view cannot revoke an approval or transfer it when the file becomes a default. Do not persist temporary filters. Show the quantity when adopting a default.

Keep existing and new manufacturing reports on Project with independent variants and layout until the explicit source selection workflow is reviewed. This differs from Altium's automatic Report Manager sourcing. Preserve read access for older projects without requiring membership or a write.

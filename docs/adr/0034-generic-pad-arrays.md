# 0034 · Retain array settings on generic footprints

Accepted 2026-12-16

The [Footprint Wizard](https://www.altium.com/documentation/altium-designer/components-libraries/creating-pcb-footprint) builds library primitives from user dimensions. [Paste Array](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) offers repeated placement and incremented designators. Reviewed 2026-12-16. Copperfold exposes a rectangular array editor inside generic configuration so an offline designer can select the mechanical pattern and inspect its electrical mapping together. This is a deliberate extension. A general PCB library wizard, arbitrary selection replication, circular arrays and IPC land calculations are separate work.

Use integer micrometers for the input parameters, centered about the array origin. Materialize native pads, slots, bores and a first-terminal mark using the shared engine. Persist the optional array list alongside these objects in footprint details. The objects remain authoritative on load. No generation occurs on read. A new recipe yields a separate definition, shared by identical requests. Compatible placement edits attach it as an alternate to the same symbol and rebind only the selected component. Preserve old board geometry until ECO execution. A custom copy detaches the recipe and remains editable as ordinary primitives.

The top view uses positive Y upward. Earlier development builds reflected stock dual-bank patterns and drew their preview with the opposite Y direction from the board. Version the corrected package IDs separately to avoid rewriting an existing library entry. A saved project must be reviewed before moving to corrected footprints. No automatic repair of routed copper.

## Named presets · 2026-12-16

Use one materialization path for stock patterns and editable arrays. The catalog provides input dimensions and historical identity and mark conventions. Preserve the existing distinction between a named footprint and a customized definition, including when their pad geometry matches. This keeps existing library bindings stable and lets the wizard start from an explicit recipe without reconstructing dimensions from rounded native coordinates.

# 0024. Board graphics and material

Accepted 2026-12-14

Use a board-owned graphic with stable identity, side, material and positive triangle geometry. A graphic requires no schematic component, BOM entry or library dependency. Interpret an overlay as ink, copper as No Net metal and solder mask as openings. Independent copies on multiple layers can initially share coordinates. Editing one copy leaves the other unchanged.

The desktop samples images at import and merges identical adjacent runs. The engine receives geometry via SetBoardGraphic and compares the prior object before replacing or removing it. This keeps file access local to the desktop and makes rendering, history, project transfer and fabrication independent of the source path. Scaling a graphic scales its sampled geometry. Reimport to change sampling resolution. KiCad polygons retain their existing vector geometry.

See [interaction and limitations](../specs/board-graphics.md).

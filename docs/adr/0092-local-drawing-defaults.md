# 0092 · Bind fabrication drawings to the destination stack

Accepted 2026-12-21 · [Contract](../specs/retro-01-drawing-default.md)

A template can name a category of fabrication layers. A project drawing must retain precise geometry and stable references when the board changes.

Keep the selected template local to desktop preferences. Expand marked sheets at creation in the shared engine, remapping identities per copy. Store concrete sources separately from viewing direction. Preserve old face-linked views. Require deliberate repair for missing layers and refuse fixed inner-layer transfer between boards. Protect bound keys throughout stack editing. Treat All as an authoring preview that cannot be issued as a finished drawing.

This keeps saved drawings portable. Changing a template or adding a new foil does not silently change an existing set of pages. The user must create a new set or edit individual views to include additional layers.

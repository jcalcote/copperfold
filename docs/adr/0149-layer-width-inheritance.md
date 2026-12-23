# 0149 · Keep inherited routing preferences when overriding minimum width

2026-12-22 · [X01](../specs/retro-x01-width.md) · refines [0139](0139-effective-routing-limits.md)

The [Width reference](https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/routing) describes layer overrides, preferences and limits. It leaves Copperfold's ordered partial rows unresolved. On Power IO a 360 µm minimum on IO_IN Top failed when a shared 150/292/500 row supplied the preference. Editing that shared preference to work around this affects unrelated nets.

A direct, enabled net and layer minimum can raise the **effective** target inherited from a weaker shared rule or transferred baseline. Keep 292 on its source, use 360 on that layer and restore 292 when the local minimum is removed. If the parent later requests 420 the route can follow it. Existing copper retains its actual width for inspection and DRC. A missing preferred value stays absent.

Keep rejecting impossible intervals, contradictory explicit preferences on the same net and layer, and higher priority preferences outside applicable limits. Preserve drill, via and profile validation. No format migration. Use the same resolved widths across inspection, routing and checks.

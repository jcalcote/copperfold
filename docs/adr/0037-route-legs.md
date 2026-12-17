# 0037. Keep route dimensions with the draft legs

Accepted 2026-12-16.

A designer may narrow a route at a waypoint or switch layers with a different drill. Applying the live Properties value to the entire path silently changes copper behind the cursor.

Capture optional width and exit via dimensions alongside each leg. Validate a continuous path against applied board constraints. Share the engine transaction between preview, desktop and MCP. Persist ordinary tracks and vias and leave the document schema unchanged. The command still accepts alternating layers without size overrides. Each width boundary creates a selectable track and no new hole.

See the [routing specification and sources](../specs/pcb-routing.md).

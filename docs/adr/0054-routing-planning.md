# 0054 · Separate routing intent, physical connectivity and candidate copper

Accepted 2026-12-17

Airwires change when copper changes. Persisting an airwire index would make a reviewed plan point to the wrong objects after an edit. A manual track is also indistinguishable from a router-created one by geometry alone.

Store pad-based intent and engine-owned generated object IDs in board policy. Derive the graph from current copper for both desktop and MCP. Compare proposals against a revision-bound snapshot and repeat full validation on application. Only generated, unlocked copper explicitly selected for replacement can be removed by a trial. Default to protection when ownership is unknown.

This preserves ordinary copper editing and undo at the cost of snapshot copies and full final checks. Alternative screening can share baseline work. The [9A specification](../specs/routing-planning.md) records the limits and public references.

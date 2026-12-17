# 0055 · Apply guided selections atomically

Accepted 2026-12-17

The [ActiveRoute workflow](../specs/guided-routing.md) can use existing escape copper. Inserting vias, breaking protected routes or routing only one side of a differential pair would change the user's request.

Use revision-bound airwire endpoints and transient guides. Test a bounded set of paths on a worker copy, reuse single-net trial checks and the coupled route generator, and require the complete selection to succeed. Apply re-evaluates the request through one engine command. Discard on any error. Persist ordinary tracks with generated ownership under [ADR 0054](0054-routing-planning.md).

This trades extra work at apply time for consistent validation across desktop and MCP and avoids trusting arbitrary returned preview geometry. A difficult lane can block the whole request. The designer can narrow the selection or try another guide. Batch routing needs a separate policy for partial completion.

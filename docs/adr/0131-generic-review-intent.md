# 0131 · Review generic requirements independently of their order

Accepted 2026-12-22 · [U06](../specs/retro-u06-generics.md) · [Original decision](0032-generic-components.md)

A client editing a saved component often echoes its current fields. Carrying forward a review flag after a value, rating or package change can qualify the wrong part. Similarly, changing a single supplier field can retain an unrelated manufacturer identity.

Tie desktop configuration, sourcing return and placement to the session revision and destination sheet. Invalidate existing review when requirements change. The user may check the revised configuration before applying it. For a previously reviewed component, an MCP edit that changes requirements must obtain confirmation in a subsequent edit. This costs one additional command when revising an approved part. An initial approval on an unresolved part can still accompany an edit. Explicit order reselection authorizes keeping an ordering identity only. Presentation changes preserve both decisions.

Keep the current per-instance storage. No file migration or supplier service is needed.

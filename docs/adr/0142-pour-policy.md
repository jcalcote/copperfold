# 0142 · Preserve authored copper when adding pour policies

2026-12-22 · Extends [0053](0053-plane-copper.md) · [V13 decisions and public references](../specs/retro-v13-planes.md).

A previous board may rely on copper that touches an isolated via, a small region that reaches a pad, or a track covered by a pour. Changing defaults while reading it can change the manufactured board without an edit.

Keep the legacy pour algorithm when the policy is absent. An explicit same-net policy also selects the new independent area and pad-reachability behavior. Keep this distinction on replacement by ID. Store plans using new semantics in a required field. A reader unaware of these semantics must stop before it can repour or export a different design. Compare legacy copper and drill files with the prior executable.

Keep the existing center measurements in automation. The shield dialog accepts edge distances. Compute centers using actual diameters and track widths, and reject ambiguous or impossible geometry. Stitching still uses center pitch. A preview and the corresponding edit run against the same revision. The result is ordinary via geometry, independently editable as in ADR 0053. [Linked groups](../plans/deferred-capabilities.md) require a separate ownership decision.

Compute same-net connections across touching pours before testing reachability. Reconsider higher-priority pours when an intermediate dead island disappears. If exclusions have not stabilized within the polygon count plus two passes, retain stable exclusions and restart changing sources in priority order, removing unreachable areas from one additional source at a time. This bounds rebuilds for cyclic exclusions. Review connectivity after editing competing pours.

The final fallback is capped at twice the polygon count plus four, counting from pass zero. If a remaining dependency is still unresolved, omit unreachable contours. This conservative choice can leave extra isolation space. Check the affected nets before fabrication.

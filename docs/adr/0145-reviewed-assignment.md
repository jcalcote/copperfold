# 0145 · Keep assignment approval tied to the reviewed alternative

Accepted 2026-12-22 · [V16](../specs/retro-v16-optimization.md) · Extends [0060](0060-swap-permissions.md).

A revision check detects edits to the design. It cannot detect the client changing the proposed pin list between displaying a recommendation and submitting it. Return a dedicated optimizer action carrying the component, exact ordering, swap kind and proposal identity. At approval recompute eligible recommendations against the guarded revision and require a match after changing only the confirmation flag. This costs another bounded search. The identity establishes consistency. Electrical authorization remains the designer's responsibility.

Keep reviewed manual operations distinct. An explicit component veto takes precedence. Recovery remains available after reopen through a separate command that reverses a pending board exchange after checking its owners. Clearing a pending record alone cannot restore pad assignments.

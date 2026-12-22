# 0139 · Resolve size limits for the actual drill process

2026-12-22 · [Physical rules](../specs/physical-rules.md) · [V09](../specs/retro-v09-rules.md)

A layer-specific rule can override one cell of a triple. Checking each row independently permits contradictory limits. A mechanical drill floor can also produce false laser violations on the same physical span.

## Decision

Compose the matching cells first. Reject contradictory explicit limits in the effective context. Then apply manufacturing floors and resolve a legal preference without rewriting the source values. Select the intended drill within its feasible interval and allow enough land for the required ring. Check the whole drilled span, including intermediate foils and a wider fallback drill. Keep actual existing sizes for DRC and review.

Store the mechanical scope of an imported through-hole drill floor explicitly on the profile. The default remains process-independent. An earlier saved profile has no reliable provenance. Guessing its scope from its editable name could weaken a user's actual laser limits.

## Consequences

A locally valid row can be rejected because of another applicable row. Users need the involved scope and constraint to repair a conflict. A fabrication profile can change proposed routing sizes without changing the underlying rules. For older imports, review the saved limits or reimport a disposable copy to compare them. A new import cannot silently revise the rules of a project already being edited.

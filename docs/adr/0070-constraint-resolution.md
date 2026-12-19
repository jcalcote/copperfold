# 0070 · Constraint resolution and review

Accepted 2026-12-18 · [Physical rules](../specs/physical-rules.md) · [Validation](../specs/rules.md)

Keep proposed source constraints in the manifest and applied constraints on the board. Transfer through the existing ECO so a designer can review the effects and retain an older board until ready. Model prerequisite changes explicitly when updating only part of a width range.

Use a single ordered PCB policy for both the rule list and net grid. Each dimension inherits independently. A grid edit can specialize a net and layer without changing the class. Keep the same resolution order for desktop and MCP inspection, routing and checking. Report missing inputs separately from pass results.

Keep exact-result waivers in the project with a reason. They change review visibility. They cannot weaken a rule, suppress raw findings, enable a blocked route or certify manufacturing output. A changed measurement requires new review.

The R12–R16 extension retains ordered resolution on each side of a clearance pair. Combine applicable object-pair floors with the existing safety minimum. Pad-linked copper extends connectivity only through a physical chain. Keep optional manufacturing and topology checks explicit so reopening an older board cannot silently introduce new policy.

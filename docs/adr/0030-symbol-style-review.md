# 0030. Review project symbol fills independently of provider

Accepted 2026-12-15

Different catalogs use different drawing conventions. A closed path can
represent a component body, an internal marking or an intentionally hollow
graphic. Earlier imports also lost some information about source fills.

Extend [0029](0029-schematic-colors.md) with an optional review command.
The engine proposes a single conservative rectangular candidate per symbol.
Record explicit source hollows separately from unknown legacy artwork.
Show these proposals unchecked. Allow manual styling of individual project
graphics regardless of origin. Keep provider identity, pin mappings and
per-placement Local Colors. Use one revision-checked appearance transaction.

Store a project decision even when the designer removes a fill. Reimport
may retain it only on matching graphic identity and geometry. Report a
conflict if a styled contour changes. This favors some manual work over
silently changing artwork or losing a local decision.

[Workflow, evidence and public references](../specs/schematic-colors.md#symbol-fill-normalization)

### 2026-12-15 · Joined outlines

Store the shared fill decision on the perimeter strokes. Joining them in the
editor and renderer preserves the individual source identities required for
reimport. Require actual connected edges. Inferring a closed shape solely
from the artwork bounds could fill intentional gaps or internal details.

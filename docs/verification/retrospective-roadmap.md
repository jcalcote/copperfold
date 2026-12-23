# RMP · Planning review

2026-12-23 · [Contract](../specs/retrospective-roadmap.md) · Independent discovery

1. Reconcile the dated baseline of 354 open findings by stable source ID. Every finding is traceable and counted once, including those grouped into shared work.
2. Identify each finding’s owning subsystem, affected task and user impact. Explain the significance scale.
3. Assess 1.0 necessity separately from significance against the permanent release criterion. Explain borderline decisions and flag unresolved evidence.
4. Estimate complexity using a defined scale. Identify prerequisites, including cross-subsystem dependencies, and distinguish independent work from blocked work.
5. Assign each finding to a named, ordered milestone with an observable outcome. Resolve missing dependencies, cycles and sequencing conflicts. Keep post-1.0 work visible.
6. Make the roadmap discoverable from the public progress dashboard. Readers can follow milestone and subsystem summaries to individual findings and their classifications on wide and narrow screens.
7. Reconcile dashboard counts with the roadmap and source after a finding changes status. Planning alone earns no completion credit.

The request leaves scale labels, milestone boundaries and dashboard controls open. No Altium comparison applies to this planning deliverable.

## RMP · Accepted locally

Baseline 86665f9f. The independent design reviewer approved 48fda5d8. RMP1–2 cover discovery items 1–5 and RMP3–4 cover 6–7. Added the requested status-transition regression. The architect assigned the planning data. A separate implementer built the dashboard and tests.

The independent implementation reviewer challenged hard dependencies in 8763c7ed. A rotated room can already be rectangular, a multipart replacement can use existing models, and per-channel replacement and positional annotation do not require general parameter or reverse ECO support. Rechecked all dependencies. Retained only selective adoption after template revision review. Reviewer approved 0fbfd04f including ongoing skill maintenance. No unresolved review findings.

Reconciled 354 open, 22 verified, 36 groups and 44 required findings. Three Python tests passed including closure, invalid classifications and dependency failures. Chromium checks exercised search, combined filters, empty state, reset and evidence links on both builds. Reviewer inspected narrow layouts at 320 px. Site checks covered 25 pages, the atlas and dashboard. README summary and local links passed. No native code, release, live site or parity status changes. Next planning step is M01 in the [finding roadmap](../plans/finding-roadmap.md).

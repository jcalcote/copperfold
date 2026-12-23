# Requalifying 0.8.0

[Policy](retrospective.md) · [prior exit](../verification/retro-x09-exit.md) · [release](../releases/0.8.0.md) · [delivery scope](0.8.0.md) · [register](deferred-capabilities.md).

2026-12-23. Starting at 2daea311. Seven commits and 59 changed paths, 324f9df..0eedfc6. Current main only. 22 crate paths, 19 docs, 11 app files, three root files, three scripts and one CI workflow. New operations PlaceSignalHarness, SetSheetDrawing and SynchronizeChannelEntries retained with MCP bindings. Reconcile all earlier deferrals at their relevant task.

| ID | Tagged start, task, result and follow-on | Stage |
| --- | --- | --- |
| Y01 | 7acba3c0. Duplicate a selection repeatedly, rotate and recover. Compare physical versus named connectivity and expanded selection. | 2daea311 · reviewed cd7f6b0e · e49bba3e · I1–3 fixed · next Y02 · [contract](../specs/retro-y01-duplicate.md) · [review](../verification/retro-y01-duplicate.md) |
| Y02 | 7acba3c0. Annotate by traversal order with locked references and package units, revise and undo. | 2166feea · reviewed e4af221e · c489be84 · conflict and layout retested · next Y03 · [contract](../specs/retro-y02-annotation.md) · [review](../verification/retro-y02-annotation.md) |
| Y03 | 0c0d1caf. Navigate nested physical instances, edit the shared source and synchronize sibling interfaces, then review PCB identities. DC-060. | 73c8e442 · reviewed 1c01a79f · 38763ba7 · D1,D3,D4 retested · next Y04 · [contract](../specs/retro-y03-channels.md) · [review](../verification/retro-y03-channels.md) |
| Y04 | ce3b003c. Place and revise scalar signal harnesses, validate through sheet interfaces and repair membership errors. | e4853ccb · reviewed f3215263 · 99d53b22 · I1–3 retested · next Y05 · [contract](../specs/retro-y04-harness.md) · [review](../verification/retro-y04-harness.md) |
| Y05 | 43d2704c. Capture a local snippet, reuse it in another project, check dependency closure, collisions and rollback. DC-047. | b3494e15 · reviewed 07d2935b · 23d543be · three findings retested · next Y06 · [contract](../specs/retro-y05-snippets.md) · [review](../verification/retro-y05-snippets.md) |
| Y06 | 4f5c9e35. Edit notes and decorative objects, transfer sheet settings and retain independent design identity. | 750dbcc1 · reviewed 6fe81ebd · aae52f38 · C F G H retested · next Y07 · [contract](../specs/retro-y06-drawing.md) · [review](../verification/retro-y06-drawing.md) |
| Y07 | 30b900f3, 0eedfc68. Reconcile inventory and packaged Channel Demo, eight instances, independent buses and harnesses, 42 changes, revise and reopen. | 6f86ce5b · reviewed be677fc9 · 778bf342 · refreshed illustrations checked · closed · [contract](../specs/retro-y07-exit.md) · [review](../verification/retro-y07-exit.md) |

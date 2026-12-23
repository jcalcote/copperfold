# Requalifying 0.6.0

[Policy](retrospective.md) · [prior exit](../verification/retro-v19-exit.md) · [release](../releases/0.6.0.md) · [deferred capabilities](deferred-capabilities.md).
2026-12-22. Current baseline 9040eda7. 20 commits, 121 paths from 5176e61 to 08f9b40. Serial workflow reviews on current main. Preserve later features and tags. Local only.

| ID | Tagged start, task, result and follow-on | Stage |
| --- | --- | --- |
| W01 | 778bac42, 0401d859, 20914c1e. Open schematic, configure electrical and physical package dimensions and calculated lands, inspect, place, revise one and transfer by ECO. DC-200. | 9040eda7 · reviewed 1b182f03 · 5b1cccee · I1–4 fixed · next W02 · [Design](../specs/retro-w01-physical.md) · [review](../verification/retro-w01-physical.md) |
| W02 | 184b08c8. Add generated bodies, inspect orientation and fit, change alignment and export STEP. | 66cc98e · reviewed 29931cb8 · 6cd54f58 · I1 fixed · next W03 · [contract](../specs/retro-w02-bodies.md) · [review](../verification/retro-w02-bodies.md) |
| W03 | 458ea817. Map dimension tables, preview project batches, resolve errors and regenerate selected footprints. | 23ffaf8 · reviewed 4d3cc908 · 341972f0 · I1 fixed · DC-263 open · next W04 · [contract](../specs/retro-w03-batches.md) · [review](../verification/retro-w03-batches.md) |
| W04 | 153689d8, 822f254f. Placed component to ActiveBOM choices, approval, supplier alternatives and procurement CSV. Recheck changes, fitted BOM and revoked approval. | 0e63294f · reviewed 8c7a0655 · 09a12285 · I1–4 fixed · DC-039 local · next W05 · [contract](../specs/retro-w04-solutions.md) · [review](../verification/retro-w04-solutions.md) |
| W05 | 26389607. Publish immutable generic revision, browse and reuse in second project, compare successor and update. | c8c33e4 · reviewed 6b6ba956 · 6f92c544 · I1–4 fixed · next W06 · [contract](../specs/retro-w05-revisions.md) · [review](../verification/retro-w05-revisions.md) |
| W06 | 98e2a50c, 25515ff9. Review drawing evidence in UI and MCP, correct fields and follow through generation and BOM. | 820eeda · reviewed 6e1a407b · abd0d3d3 · I1–3 fixed · next W07 · [contract](../specs/retro-w06-drawings.md) · [review](../verification/retro-w06-drawings.md) |
| W07 | 7957f28e. Update From Libraries across sheets and review before applying. Verify rollback and board consequences. | 10440fc · reviewed b85fcbff · abdd0539 · I1–3 fixed · next W08 · [contract](../specs/retro-w07-updates.md) · [review](../verification/retro-w07-updates.md) |
| W08 | 7957f28e. Replace a placed single-part symbol, revise terminal mapping, check connections and ECO. | 23786ae · reviewed facff0ff · 6d0f99d1 · I1 fixed · next W09 · [contract](../specs/retro-w08-replace.md) · [review](../verification/retro-w08-replace.md) |
| W09 | 001090e2, 538ee250, 81f7ab5b, 27569709, 578af15c, 80b6f184, eb3dc704, b1699400, 08f9b409. Reconcile tracked capabilities, site/guide and Atlas, exercise packaged drawing-to-order example, parity and UTF-8 tooling. | dc794bc · local contract 2ce51024 · reviewed 9e8add7b · I1 fixed · complete · [contract](../specs/retro-w09-exit.md) · [review](../verification/retro-w09-exit.md) |

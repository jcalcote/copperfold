# Requalifying 0.5.0

[Audit policy](retrospective.md) · [Release](../releases/0.5.0.md) · [Prior exit](../verification/retro-u10-exit.md) · [Deferrals](deferred-capabilities.md) · [Original PCB plan](pcb-0.5.md).

Baseline e740124. 58 commits and 297 changed paths from 13a3817 through 5176e61. Group by original workflow. Reuse shared controls where unchanged. Compare the original design to public documentation before implementation. Verify each PCB group on disposable designs with relevant KiCad and fabrication checks. Review later additions for regression only. No publication.

| ID | Tagged workflows | Stage |
| --- | --- | --- |
| V01 | 26cde0b, 41cc695, 05487e5, b338c95, 9ec1324, 5176e61. Connected lead refit, labels, parallel drags, bus entry protection and MCP segment target. | Accepted |
| V02 | fe74f20, 358bbe6. Bus authoring, terminals, child mapping, edits, highlighting and KiCad. DC-061, DC-186. | Accepted |
| V03 | 2f870bd, 99f41fd, 727400f, dbb9eb6, 75164b7. Interactive route start, per-leg settings, through-via shove, locks and loop replacement. | Accepted |
| V04 | c7fd0fa, 5a2f480, 1f6845c, fe8e862. Stub repair, antenna checks, redundant copper and selective unroute. | Accepted |
| V05 | 6edf583, fb1c4cb, 2d13e6f, 201cdf5. Net fills, regions and patterned pours. DC-125. | Accepted |
| V06 | 8b9d592, ecaba43, 43a9c3e, e4d81ae. Free pads, vias, lines, arcs, keepouts and route pickup. DC-079. | Accepted |
| V07 | 4e539d8, e2166ed. Cutouts, slots, perimeter, text, dimensions and process apertures. | Accepted |
| V08 | 60641cc, 331f4de. Via spans and lamination with multilayer foundation. DC-010–014, DC-089. | Accepted |
| V09 | ac96f3c, 4f748e9, 8b02409, 96a8e6c. Scoped routing policy, net classes, KiCad copper and drill technology, CAM. | Accepted |
| V10 | 11c32a2, 01ebdfa. Route refit, neck-down, segment editing, tangent arcs and teardrops. DC-091. | Accepted |
| V11 | ae1b43d. Placement rooms, repeated channels, package escape. DC-083, DC-085, DC-122. | Accepted |
| V12 | ff5a365, c532b6c. Pair ECO, coupled and parallel routes, xSignals, path measurement and tuning. DC-086, DC-088. | Accepted |
| V13 | f1bbd99. Plane management, thermals, islands, stitching and shielding. DC-126. | Accepted |
| V14 | 7b57ecc, 4ddb680, 50c4e36. Planning, trial routes, guided routing and protected review. DC-087. | Accepted |
| V15 | 605fb1f, a484a32, b0123b4. Layer-aware batch search, retries, electrical groups and negotiation. | Accepted |
| V16 | 2ca8c4d, f37bf0c. Constrained placement, escapes and reviewed pin, gate and pair swaps. DC-048. | Accepted |
| V17 | 60c0c8c, e97c850, ebbe7fb, f96f5bd, 723829f. Portable KiCad dependencies, component metadata, notes, rules, groups, relocation and CAM comparison. | Accepted |
| V18 | 8ebb487, b9bfcbc, 92d36bb, 0c71367. Generic component artwork follow-up and physical requirements handoff. | Accepted |
| V19 | 761a03a, 80fafea. README, examples, compatibility, release rehearsal and reconciliation. | Accepted |

## V01 · Continuous leads

Baseline e740124. [Design](../specs/retro-v01-leads.md) 54414013 · [Review](../verification/retro-v01-leads.md). Independent design accepted. First review of 4f198090 returned three L3 cases for combined correction and independent retest. Approved 2cb2e708, v01A passed. Next V02.

## V02 · Indexed bus authoring and revision

Baseline a506c0a. [Contract](../specs/retro-v02-buses.md) 4b8d29a5 · [Evidence](../verification/retro-v02-buses.md). Design approved. Returned 9be08695 for grouped corrections. Independent retest approved 4e1adfd9, v02A passed. Next V03.

## V03 · Start and revise routed copper

Baseline 88f457d. [Contract](../specs/retro-v03-routing.md) 9fb674f6 · [Evidence](../verification/retro-v03-routing.md). Wider path protection missing on baseline. Independent design approved. Returned c2332492 for grouped R4 corrections. Independent retest approved 41e06d7e. v03A passed. DC-204–206 remain open. Next V04.

## V04 · Repair stubs and clear routed copper

Baseline 5fe6d8e. [Contract](../specs/retro-v04-cleanup.md) 082ae210 · [Evidence](../verification/retro-v04-cleanup.md). Independent design approved after C1–4 amendments. Returned cdaa1a7c for grouped C1 and C4 fixes. Independent retest approved 3d2dc818. v04A passed. Next V05.

## V05 · Fixed and patterned copper

Baseline fdac0f5. [Contract](../specs/retro-v05-fixed-pattern.md) a2329e5e · [Evidence](../verification/retro-v05-fixed-pattern.md). Independent design approved after F1–4 amendments. Returned b9b1e8b2 for F2–4 fixes. Independent retest approved ba019aa6. v05A passed. Next V06.

## V06 · Free terminals, strokes and keepouts

Baseline 5662c05. [Contract](../specs/retro-v06-primitives.md) 354b1471 · [Evidence](../verification/retro-v06-primitives.md). Independent design approved after P1–4 amendments. Returned 8420b85b for grouped fixes. Independent retest approved 905033b9. v06A passed. Next V07.

## V07 · Board profiles and drawing details

Baseline fc55b97. [Contract](../specs/retro-v07-profiles.md) c80d1ef9 · [Evidence](../verification/retro-v07-profiles.md). Design approved after B1–4 amendments. Returned ebd6d8f4, a158a5ff and 8bf4e2b2 for corrections. Independent retest approved 432e2a1f. v07B passed. Next V08.

## V08 · Stack and via spans

Baseline f968576. [Contract](../specs/retro-v08-stack.md) 7e042b8a · [Evidence](../verification/retro-v08-stack.md). Design returned 59f93bab and approved the L1–5 amendments. Returned the initial implementation and successive job rollback corrections. Independent retest approved 7afc82b8. v08B passed. Next V09.

## V09 · Physical rules and fabrication constraints

Baseline 9432309. [Contract](../specs/retro-v09-rules.md) · [Evidence](../verification/retro-v09-rules.md). Design returned 386e2543. Approved amendments a8c9ef15. Returned 393b7ce1. Independent retest approved cc0741b7. v09A passed after updating the profile inventory. Next V10.

## V10 · Revise a connected route

Baseline 9b5387d. [Contract](../specs/retro-v10-revise.md) · [Evidence](../verification/retro-v10-revise.md). Returned bc8020b4. Design approved f8d8070d. Returned 998c1b53, retested 5d4d1961, independent signoff c7c63fd8 after fixture repair. v10B passed with reviewed rule inventory. Next V11.

## V11 · Place a repeated channel and escape a package

Baseline f9aa5fa. [Contract](../specs/retro-v11-rooms.md) · [Evidence](../verification/retro-v11-rooms.md). Design returned fbfc2a53. Approved 800e7996 after binding amendments. Returned 8291562e. Rechecked 45b936c8 and 424e2141, final recovery approval 35ecc753. v11A passed. Next V12.

## V12 · From pair intent to a tuned path

Baseline 1b989b9. [Contract](../specs/retro-v12-signals.md) · [Evidence](../verification/retro-v12-signals.md). Returned 575a4d6a. Binding amendments approved d320f21c. Implementation returned ebc8bd66 and 6025906d. Review passed 5a287227. Batch regression corrected and independently accepted c5567c74. v12B passed. Next V13.

## V13 · Planes, via fields and islands

Baseline f9c0ad9. [Contract](../specs/retro-v13-planes.md) · [Evidence](../verification/retro-v13-planes.md). Design returned 978a36cc and approved 9fb63241 after binding decisions. See DC-236–238. Returned 8c20f0cd, ef94e154 and 75ca4a70. Approved c18920f9 and script 60f2b948. v13A passed after updating schema and inventory checks. Next V14.

## V14 · Planning, trial and guided routing

Baseline 44e1933. [Contract](../specs/retro-v14-guided.md) · [Evidence](../verification/retro-v14-guided.md). Design returned 0e39d61f. Binding decisions approved 6e2a5627. DC-240–242. Returned e1ede2a0. Independent retest approved 32b31a42. v14A passed. DC-087 continues in V15.

## V15 · Automatic routing

Baseline 72722b1. [Contract](../specs/retro-v15-batch.md) · [Evidence](../verification/retro-v15-batch.md). Independent design review returned 5696addf. G1–6 approved a7ccb3ce after binding decisions. DC-087, DC-243–244. Returned ef1be9b5 and approved df76dfbc with script 8bebeb6e. v15A passed. Next V16.

## V16 · Placement and assignment review

Baseline efd9c9e. [Contract](../specs/retro-v16-optimization.md) · [Evidence](../verification/retro-v16-optimization.md). Design approved 37d0444b after G1–5. Returned 1543b180, reviewed 7eccedc1, approved navigation correction e443c124 and MCP inventory 15b5082b. DC-048 covered, DC-245–249 open. v16B passed. Next V17.

## V17 · Portable project transfer

Baseline 9246b81. [Contract](../specs/retro-v17-portability.md) · [Evidence](../verification/retro-v17-portability.md). Design returned 85604433 and approved c1c200ff after G1–5. Implementation returned fde3bdc6 and approved 56855e9c. DC-250–251. v17A passed. Next V18.

## V18 · Generic terminal drawings

Baseline d3bac5c. [Contract](../specs/retro-v18-terminals.md) · [Evidence](../verification/retro-v18-terminals.md). Design returned 0b0f3c2b and approved 434d8519 after G1–6. Implementation returned 2c5aefce and approved fd59093c after three corrections. DC-252. v18A passed. Next V19.

## V19 · Release rehearsal and reconciliation

Baseline fcd3800. [Contract](../specs/retro-v19-exit.md) · [Evidence](../verification/retro-v19-exit.md). Design returned e0995395 and approved 935578c6. Implementation returned bf7ae276 and approved 85a72e11. Local package and retrospective complete.

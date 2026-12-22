# R09 · Engineering changes and board-driven gate swaps

2026-12-21 · [Contract](../specs/retro-09-eco.md) · 50f9020

## Baseline

- Real MCP stdio, disposable tagged routed Power IO. Started synchronized. Renamed TP1 and TP2 to TP10 and TP20, proposed two changes. Added TP4 → TP40. Validation and execution using the old proposal and current revision both returned StaleEco without PCB edits. Refreshed, checked two rows, executed at revision 4. Remaining row applied at revision 5. Empty repeat, zero DRC and identical track, via, net and pad records. Used advertised schemas for the three ECO commands. Mutations without revisions and stale replays failed.
- Same-revision control. On a separate copy, validation returned a result without an error for duplicate and unknown enabled row IDs, a modified designator in the submitted change and a missing proposal row. Legacy verify returns early. Check both validation and execution across project modes. Distinguish a supported change of retained identity from changes to calculated facts.

## Independent design review · 9c42dd29

The reviewer inventoried the tagged work and [public sources in E1–7](../specs/retro-09-eco.md) including ECO, failed UID, component links, net matching, swapping settings and both highlighted pad examples. No licensed observation. Exact timing, preference lifetime, platform behavior and manufacturing readback remain unobserved.

- D1 blocking. A re-created component with the original designator must recover its board link without sacrificing a different unmatched part. Separate the two Cancel results and require PCB-only confirmed link updates.
- D2 blocking. Specify manual net matching, named transfers, survivor validation, copper safeguards and actual W06-01 repair including TP6.
- D3 blocking. Bind proposal and selection to the live project even on legacy input. Include pending swaps, CLI and no-work handling.
- D4 major. Configure and execute a part swap through ordinary paths. Separate interactive restrictions from reviewed copper swaps.
- D5 major. Pin tutorial failure recovery, camera, footprint and transfer effects including imported state.
- D6 major. Define visible vs global scope, selection, report and receipt after partial application.

Amended c635b91d approved for all six findings. DC-069–074 in the [register](../plans/deferred-capabilities.md) cover comparison, general reverse transfer, comparator policy editing, printed reports and broader swapping. DC-040 and DC-048 retain physical placement and optimizer work.

## First implementation · b983baec

- Author checks. 108 focused engine cases passed. Linux X11 schematic Update, Space disabled one rename, Validate/Execute, PCB Design → Import Changes applied the remaining rename. Checked disclosure controls after glyph correction.
- Architect checks. The legacy same-revision negative controls now reject duplicate and unknown enabled IDs, a changed operation and missing row in both validation and execution. No board or revision change. Enabled row schema requires unique IDs. Repeated partial stdio checks including stale proposal, identical geometry and clean DRC.
- E3 Linux X11 1280 × 800. Seeded broken PCB links for routed R1 and TP4, changing only the latter PCB name to TP40. Attached MCP initially showed seven changes. Schematic Design → Update, Failed to Match Unique Identifiers → Automatically Match by Designator. Readback still unchanged before Perform Update. After update only R1 source ID changed. Three rows remained. Closed and repeated with Manual Component Links, selected TP4, double-clicked TP40, Perform Update. Both source links repaired, one designator update. Validate Changes, Execute Changes, Close, Save All. Reopened with no rows. Compared full PCB JSON before and after. Only document revision, two source IDs and TP40 → TP4 changed.
- E6/E7. Used project-owned KiCad 74HC02 with two gates and distinct output labels. Baseline MCP after staging offered two apparently valid forward changes despite a pending swap. Candidate refused validation and preserved the swapped assignments. Both swap commands passed advertised schema, missing and stale revision tests. On another copy opened a saved pending request, PCB → Design → Update Schematics → Execute schematic change, Save All. Attached readback pad 1 OUT_B, pad 4 OUT_A and no remaining proposal rows.

## Independent review · b983baec

Changes requested. Reviewer repeated the staged R1-only link update, undo, error filtering, Space, empty execution and partial receipt. Routed split showed expected members and bridge warning, two clearance, two antenna and one unrouted result. Repeat empty. Stale back-annotation preserved the request.

- IR1 major. Protect OUT_A only, rename its label to OUT_B and reintroduce OUT_A on pad 2. OUT_A lost identity while OUT_B gained its protection. Preserve policies by surviving name.
- IR2 major. Discard and forward transfer recovered numbered pads but both named nets acquired Preserve Loops.
- IR3 major. Cross Probe to Reference on OUT_B rename selected U1A pin 1 instead of U1B pin 4.
- IR4 minor. Missing paired-row separator glyph on Linux.
- IR5 minor. Pending swaps rejected with unrelated LibraryImport vs StaleEco results.
- IR6 blocking, architect. On tagged copy split IO_IN to SENSE at TP4 and U2 via stdio. Same five DRC findings. In desktop deleted both obsolete tracks. I caught a mistaken GND selection via readback and used Undo before selecting the correct track. Ctrl+W TP4-1 to U2-2 created two Top tracks and an arc. Save All, attached DRC clean, comparison empty. Unlike the earlier straight-corner example, the resulting 35 tracks and eight vias also have a routed arc in board primitives. Changed SENSE inline back to IO_IN, pressed Enter, then Update and Validate. Correctly proposed Merge but failed because an arc counted as fixed copper. Undo restored the saved split schematic. Keep the clean routed geometry through a determinate merge.

## Retest · 4efad912

The independent reviewer cleared IR1–6. Focused implementation tests passed 38 cases. Both named nets kept IDs and separate loop settings on transfer and discarded-swap recovery. Cross Probe to Reference selected U1B pin 4. Correct link separators visible. Both pending forward commands returned PendingGateSwap. Reviewer compared merge against undo and redo. IO_IN 305fc440… retained both repaired tracks and arc 2cf65ac8… without geometry changes. Repeat ECO empty and one missing connection as expected.

I reopened a separate copy of the saved split. Inline-edited SENSE to IO_IN. Design → Update PCB Document → Validate Changes showed one pass and disclosed two tracks and one routed arc. Execute Changes left one unrouted connection. Ctrl+W from J3-3 to TP4-1, click, Esc, Save All. Compared attached MCP PCB documents before and after restart. Identical, 36 tracks, one arc and eight vias. Across the entire revision all placements, vias and 33 unrelated tracks matched the starting board. Both repair tracks and arc retained IDs and geometry through merge and final reopen. ERC, DRC and next comparison empty.

Limits. PCB packages have no independently stored Comment. The dialog explains that limit and offers designator and footprint criteria. DC-075 tracks it. The KiCad library exercise used the project-owned 74HC02. No new KiCad project link marker claimed. The current importer creates linked parts through ECO. Independent full import, board planes, all swap configuration paths, every CLI/report variation, TP6, group targeting, multi-platform interaction and all alternate entries remain unverified in this pass. Reconcile outstanding evidence at R15.

Combined acceptance on 4efad912. Formatting, locked workspace build, all-target Clippy with warnings denied, locked workspace tests (1,099 passed, 20 ignored), isolated desktop and MCP smoke, parity validation and Windows GNU compile check passed. Local logs in `target/retro/ecoA`.

# U06 · Offline generic components

[Contract](../specs/retro-u06-generics.md) · [Plan](../plans/retro-0.4.0.md). Baseline 9496d4f, Linux x86-64, 2026-12-22.

MCP inventory on a disposable new project. Empty string returned 98 families, 62 distinct package keys, 214 combinations. Analog and power has 14 families. The inventory in the specification described 97, 61, 213 and 13. Queries 20k tht, 4k7 0603, 100nF, 555, 1206, 1206Ω and 20k 1206 returned the expected family or package. Null and integer queries unexpectedly returned the full catalog despite the required string schema.

Baseline X11. New blank project. P P focused Components. Entered 20k tht and selected the sole axial 7.62 mm tile. Inspected preview, two numbered pads and pin map. Place, Space, two clicks and Esc. R1 and R2 red. Three Page Ups, double-click R1, Properties → Configure Generic, confirmed review, Apply, Ctrl+S and confirmed linked schematic and library saves. A direct Properties change to 47k returned R1 to Review required. Undo, Validate Project. One ERC_GENERIC_COMPONENT for R2, four open pins. Double-clicking the finding selected R2. Readback after reopen showed both 20k at 270° and shared symbol and footprint IDs.

D1 baseline real stdio. Created four 20k 0603 parts with explicit review and identical ratings. Replayed the full spec for 10k. The unsourced part retained its review, an unchanged order was rejected, changing only order_code accepted a stale MPN and review, and explicit order reselection carried review forward. Each should require fresh review. The additional catalog entry since v0.4.0 is the generic QFN with QFN16.

## Design review

Returned 55a58622. Blocking stale review and ordering, target and routed board protection. Major entry and repeated placement, Properties and validation, matching and variant output, catalog and simulation checks. Approved 2e64b607 after D1–6. Managed template work DC-158 and DC-191, supplier alternatives DC-039, expanded replacement CMP-007, drawing modes U07, wizard U08–09.

## Independent architect exercises

- Real stdio. Generated disposable sheet with one placement per supported family and package. All 214 previews had matching numbered pin and pad multisets, positive widths and heights and nonnegative drills. All 214 placements matched the preview symbol and footprint IDs and search value. Fresh process after Save All found 214 instances with 62 distinct footprint IDs. This is an inventory exercise without layout clearance claims.
- Synthetic 20k 0603. Equality at 10,000 ppm and 100 mW passed. One ppm over and one mW under rejected. Ordinary and consolidated CSV both grouped R1/R2 and separated R3 at 99 mW and R4 with a different order. Reduced variant quantity dropped from two to one when R1 was omitted. R5 was unsourced and C1 was manually identified with 25,000 mV. Both remained Placeholder.
- Scratch engine using the routed RC setup from generic.rs. Edited R1 from 1k to 4k7. The generated SPICE line changed from 1e3 to 4.7e3 with unchanged nodes. PCB stayed unchanged. Switching from 0603 to Axial7.62 gave an invalid ECO row warning that existing routes may detach. Execution left the row pending and PCB untouched. Revised to 0805 and applied. Fresh readback kept all three tracks identical with zero DRC and empty ECO.

## Candidate 27747aae

- Linux X11. P P, 4k7 0603, direct Place. Tab highlighted the designator. Changed it to R30. Resume, Space and Shift+Space, X then Y, two placements, Esc. Confirmed linked save and reopened. R30 and R31 both 4k7, 180°, unmirrored, pending review. The configuration tile for 20k tht opened the axial preview. Place stayed fixed across review with device reminder. Preset 100k cleared review. Reviewed again, paused with Tab and changed to 47k. Fresh readback found an unreviewed 47k part.
- Insertion. MCP placed one wire (60,100) to (210,100) mm. Direct 20k tht showed Insert in wire and green contact rings. Clicking, canceling repeat and saving left two separate compiled pins with wire ends at native X 49377850 and 53377850, Y 39370079.
- Real stdio reran all 214. Four stale review edits gave unreviewed, rejected, rejected and unreviewed with selected ordering retained respectively. Rejected missing, numeric, null and extra search keys. Rejected extra keys on spec, ratings, target and position, stale revision, missing sheet and bad value. No revision advance.
- Independent reviewer returned three findings. Blocking G1/G4 split engineering values resolved 20 k as 20 ohms. A synthetic wrong order survived save. Architect reproduced by MCP, plus 1 uF offering 100uF. Major G2 missing owner for catalog rows. X11 reopened a synthetic acquired resistor on a generic symbol and CF_0603. P P, rc06, double-click row then click sheet falsely reported project or sheet change. Blocking G3 invalid 100nF on a catalog resistor lost both catalog and generic review. Independent probes passed all 214 combinations, missing wire insertion and stale edit with Redo. Seven focused tests passed.

## Correction and retest

cc72bc75 approved. Independent reviewer reran all three cases, confirmed incorrect offer rejection and correct SKU after reopen, rejected invalid single and bulk changes, verified placeholder ERC and unaffected sibling, catalog Undo and all 214 placements. Eight targeted tests passed. Implementation ran 57 focused checks including ngspice. Timer, regulator, driver, amplifier and logic check ERC, transfer and output with unrouted findings permitted. Only the routed RC test requires clean DRC. Model review stays independent of part review. Illustrative fixed operating assumptions and absent models remain documented in the generic library.

Architect X11 repeated P P → rc06 → double-click project result → place twice → Esc → save. P P → 20 k 0603 → direct Place → click → right-click → save. New session returned R2 and R3 as 20 kΩ with catalog links and R4 as 20k unreviewed. Real stdio repeated the 214 preview, placement and reopen checks, rejection cases and four review edits. Spaced 20 k 0603, 2.2 k, 100 nF, 1 uF and 1 mH produced correct values. 1M and 1m retained case. 0 0603 and 0Ω yielded no result.

Remaining limits. No licensed comparison, live supplier or network timing test. Normal component row and menu routes retain [R04 evidence](retro-04-parts.md). Not all alternate entries, replacement, sheet or project switching mid-draft, delayed supplier cancellation, keyboard activation of a tile, narrowest panels or mixed variant combinations have independent live evidence. Source and revision guards and focused tests are separate from that interaction coverage. No Windows or macOS interaction claim.

Batch u06A cc72bc75 passed pinned formatting, locked workspace build, all-target Clippy with warnings denied, 1,272 tests with 33 ignored, real MCP and desktop smokes, parity generation, Windows GNU compile and 84 paired rule scenarios.

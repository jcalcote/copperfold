# R11 · Two-layer routing

2026-12-21 · [Contract and public references](../specs/retro-11-routing.md) · 91b3348

## Independent design review

Changes requested on 4521a5b1. The reviewer inspected the routing chapter, tutorial, shortcut table, panels for sliding and via dragging, and size picker. Approved 2b017c10 after the following amendments.

- B1 blocking. Freeze each click, reconcile Esc and Backspace with pushes and changes of arc style.
- B2 blocking. Respect stack order, explicit locked scope, partial removal and net ownership at shared contacts.
- D3 major. Pin tutorial order, preview states, alternate targets, Follow and snap recovery.
- D4 major. Correct W08-06/07 associations, size choice and layer controls. Include duplicate-drill correction.
- D5 major. Distinguish move, drag, selection expansion, unwind and retrace. Record Walkaround panel vs text discrepancy.
- D6 major. Preserve both catalog pickup cases and tagged branch and via repairs.

[DC-085–094](../plans/deferred-capabilities.md) retain independent routing tasks. Later capabilities receive no acceptance credit here.

## Baseline observations

Exercised all fourteen registered R11 stdio tools on a temporary tagged routed Power IO copy. Tested missing revisions and stale replay on successful edits. Via resize, top tenting, grouped drill change and via drag retained clean DRC. Changing the VIN12 track to 0.4 mm produced a width finding. Sliding the middle by 0.5 mm then unrouting at (5,12.5) left diagonal runs inside the pad ends. The following deletion by first matching track ID removed one remnant instead of the new straight connection. Recheck removal scope and geometry with explicit IDs before accepting. Final mixed sequence included an antenna, width and intentional open net. No acceptance claimed from successful command replies alone.

### Via control before edits

Real MCP on a fresh tagged copy. Increased the via at (24.5,20) to 0.70/0.35 mm, tented Top only and changed both this and (33.5,10) to 0.31 mm drills. Fresh CLI export and independent Gerbonara readback found exactly two 0.31 mm plated hits at these points, 0.70 and 0.60 mm flashes on each copper layer, no top opening on the first, 0.70 mm bottom opening and both 0.60 mm openings on the second. Drill report retained six 0.30 mm and eleven 1 mm hits.

### Independent routed arc control

Continued the [R10 isolated KiCad control](retro-10-board.md#kicad-control-and-independent-plots). Gerbonara read one clockwise F.Cu arc from the KiCad plot, centered at (55,−51) mm with radius 2 mm and width 0.2 mm. After subtracting the outline origin, the Copperfold plot has 50 contiguous upper-half chords from (13,9) to (17,9) of the same width. Checked both ends and the nearest point to the center on every chord. Maximum centerline deviation was 0.001180 mm. This explains the extra line count on the isolated arc. It does not establish filled zone equivalence on the original Dual board.

## Candidate 5348eeb3

- Real stdio. Repeated fourteen commands, missing and stale revisions. No VIN12 stubs after connection removal. Straight repair cleared DRC, delete returned one open. Starting on Bottom at J1, transitioning at (5,12) and finishing on Top at F1 restored clean DRC. The opposite layer order leaves F1 open as expected for an SMD pad. Unrouting GND left one open finding before and after gloss. Repeated the independent mask and drill checks, saved and compared identical PCB JSON after reopening.
- Linux X11, VIN12 removed from the tagged fixture. Ctrl+W from J1 on Bottom, Ctrl+L chooser, two Backspaces restored 34 tracks and eight vias. Toggled look-ahead with 1, placed a waypoint at (5,12), used keypad multiply and clicked there for a via, finished at F1. Two tracks, one additional via, no DRC findings. Three undos restored the open connection. Top vertical departure to (3,9.5), angled return and finish at F1 produced clean DRC. Ctrl+S, close, restart and attached document readback matched exactly.
- A1. With default look-ahead, clicking on the horizontal grid at (5,12) from J1 (3,12) committed a diagonal from (1181102,4724409) to (1181111,4724400) native, leaving the useful horizontal run hollow. The residual grid error changed click semantics. Without look-ahead both legs still carried microscopic segments. See DC-084 for broader grid precision.

### Independent review · changes required

Reviewer used Linux X11 and real MCP. Branch, junction, via placement and Backspace, undo, two-click loop replacement, unroute through both runs, Ctrl-click reconnection with clean DRC, stale and unknown inputs passed.

- IR1 blocking. With 0.10 mm annular minimum, 0.60/0.50 via and paired drill changes introduced three ring errors. 6 mm diameter caused foreign contacts.
- IR2 major. TP2–C3 center handle moved 4.5 mm generated a 180° retrace.
- IR3 major. Two consecutive No Net runs caused clearance errors at their shared corner.
- IR4 major. Choosing the original layer tab left a requested transition live. Repeated steps used the original layer.
- IR5 minor. Eight native units left after a diagonal in a two-click repair. Related to A1.
- A2. On tagged Catalog Power IO I moved LED_A down four steps then one above the baseline, then straight. All geometry matched the original. HugNPush directly above D1-C stopped the +5V rail at 19.32 mm. Picking between D1 and R1 created shoulders and displaced LED_A. Returning above and then to the pad height left shoulders at 18.93 and 18.68 mm instead of restoring the straight rail.

The implementer separately exercised Route menu removal of VIN12, Enter, keypad +, Enter, Backspace and Escape. Prior track and via arrays matched. On the populated board D2–R1 displaced only LED_A and GND. Deleted TP1–C1, observed Walkaround obstruction, switched to HugNPush over C1 and displaced only GND. Undo, redo and restart matched, clean DRC.

## Correction retest · cce4a446

- Reviewer closed IR1–5. Both ring failures and the oversized land rejected at unchanged revision 3. Legal 0.70/0.35 mm edit passed. Center drag stopped before retracing. Intentional No Net joint reopened cleanly, reversal rejected. Choosing Top canceled the pending Bottom transition without a via. Exact diagonal endpoints retained without an extra tail.
- I repeated A2 with default sliding Push, separately from Shift+R on new routing. The displaced rail (8,20.32) to (38,20.32) mm returned to its exact two vertices. The reviewer independently reproduced the return and clean DRC, and inspected the HugNPush regression.
- A1 first waypoint now commits the horizontal span. We both saw the continuation fault. Placing a via on that same pixel introduced a tiny additional diagonal from (1968491,4724409) to (1968500,4724400) in either layer direction.
- Precision caveats under [DC-084](../plans/deferred-capabilities.md). A last-legal center drag retained two adjacent one-native-unit horizontal edges. One nominal diagonal with fixed endpoints differed by eight native units between its X and Y spans. Both were clear in DRC.

## A1 final retest · 3bb95e3c

The reviewer repeated both directions. The via landed at (1968491,4724409) with no additional track. Backspace removed only the via and restored the layer. A deliberate grid step added a distinct segment. I placed Bottom from J1, changed layers with keypad multiply and clicked again at the same pixel. Completing on Top at F1 yielded exactly two straight runs, 36 tracks, nine vias and no DRC findings. Repeated the fourteen-tool stdio sequence and independent via plot and reopening controls.

Limitations. No numeric keypad layer shortcuts due to host key conflation. No Net uses single-layer lines. Older readers may reject files containing the new optional No Net joint field. Follow is limited to straight contours. Gloss and hugging remain local. No blanket claim for the complete placed-to-routed tutorial, every shift and snap alternative, locks on all object combinations, multiple layer pairs, retrace combinations, chained pushes, clearance visualization, other platforms or experiential parity. Carry these checks to R15. See [DC-084–094](../plans/deferred-capabilities.md).

Grouped gates on Linux for 3bb95e3c passed. Formatting, locked workspace build, all-target Clippy with warnings denied, 1,116 tests passed and 20 ignored, MCP and desktop smoke checks, parity validation and Windows GNU compile check. Logs in target/retro/routeA.

# CM5 IO Board component interoperability

2026-12-20 · [plan](../plans/0.10.0.md) · [shared acceptance and external source](../specs/cm5-import.md) · Linux X11. Original archive and model files excluded. No live Altium research. Only independently created test data in the repository.

Baseline 66db32e. Inspection of unmodified revision 2 (without vendor models) reproduced 65 readable, 13 blocked in 78 part checks. Separate padless logo. Four sheets, 79 board footprints. Full import stops at H4. For each phase use a new destination with a synthetic linked example, then repeat inspection and full conversion separately. Entries below identify specific checks, other platforms and gestures remain unverified.

## C1 · IO-001.C1

Base 66db32e. c1_design independently checked the public import and pad chapters on 2026-12-20. Draft cc97a0c0 required correction. Blocking D1 missed four plated shield slots with one-sided paste, major D2 ambiguous layer sets and repeated margins, major D3 direct library path and Y inversion. Fixed by C1c/d, independently rechecked and accepted at 13208c45068813cd40880fead4bfa3098cd878bf.

Result. J11 readable in the public source, including pad classification notice. 66/78 readable. Project import still stops at H4. Derived repeated Dual coupon, synthetic 90° parents at different positions. Gerbonara 1.6.3 decoded two 0.65 mm NPTH centers at (7.395,12.890) and (17.395,12.890) mm and 0.85 mm openings on both masks without copper or paste flashes there. Repeated the test with two shield slots per occurrence. Four 0.6 mm G85 slots with 1 mm centerlines, 2.1 × 1.1 mm mask on both faces, 1.94 × 0.94 and 2 × 1 mm front paste, empty bottom stencil. CLI protected the source and populated destination.

Interaction. File → Import Wizard on disposable Power IO. Typed Dual project path, Next. First reproduced rejection. After implementation reviewed the matching group, Cancel left no directory, repeated Next and Finish and opened PCB1 by double-click. Both holes visible. Preview initially undercounted footprint holes.

Integration reopened D2. A mask-only declaration on a valid nonconducting bore in a previously importable private project failed the proposed copper-selector requirement. Restored that case only and required an independent regression. c1_design reapproved 4aa5731d. Wizard retest showed Holes 2 and an occupied destination warning with Finish disabled. c1_review independently decoded the slot and mask coupon. Major I1 missing coordinate or malformed rotation could panic or be rewritten. Blocking I2 a negative expansion could silently remove a requested mask aperture.

I1 and I2 fixed by c1_implement. c1_review independently retested both rejections, mask-only positive case, real J11 and valid geometry. Disconnected test pads intentionally trigger DRC. Private legacy comparison again matched all 289 holes, with previously documented extra strokes. Repeated channel drilled stacks are checked in source order. Reordered identical features may therefore require manual reconciliation.

Accepted 4aa5731d90dadb13b645ec6e045653086ba656da against 66db32e. Gates passed on Linux. Formatting, locked workspace build, 663 tests passed (19 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity, verify_outputs and verify_registration.

## C2 · IO-001.C2

c2_design reviewed 3bc3b02d against public KiCad 9 and Altium electrical, import and pad chapters. Major D1 explicit zero now differs from blank in KiCad 9. Blocking D2 unlinked board holes could silently discard overrides. Major D3 single-path tests missed other rule consumers. Corrected C2a/d to distinguish versions, guard standalone conversion, specify the four centers and check the shared spacing rule and all callers.

c2_design independently accepted cd0c2e88. Parsing Module1 then exposed die_length. Paused that portion, verified 35 explicit lengths, documented C2e. Independent recheck accepted 98c08c1a. Copperfold reports endpoint-based path totals. Branched net total parity remains outside this import.

Interaction. File → Import Wizard, Next, matched group, two holes, 12 notices, Cancel, repeated Next and Finish into a new native project. Gerbonara independently decoded the C1 drill and mask dimensions unchanged with local 1.7 mm clearance. Separate native reopen and DRC on synthetic Dual variants at 0.1 and 1.7 mm produced no DRC_DRILL_COPPER. At 2.5 mm both occurrences showed spacing findings.

Second revealed blocker, two instances of the same STEP file. Consulted Altium 3D Bodies before extending scope. c2_design challenged 37f17df2. Major D4 ambiguous reference identity on an unresolved asset. Major D5 collision across empty space between occurrences. Added the conflicting directory, absent, bad transform and independent placement, gap and export requirements. Rechecked and approved 2a60f6af. No vendor STEP in this source copy. KiCad CLI 10.0.6 and Gerbonara on a separate source copy confirm four 6.1 mm mask openings on each face for Module1 and eight 5.3 mm for H1–8.

Independent CLI check. Set A to 0.010 mm and K to 0.025 mm on both copies, imported into a new destination, reloaded from disk with eda_format. All four timing entries matched the physical pad IDs and 10/25 µm respectively.

Result. Module1 readable, 67/78, full conversion still blocked at H4. Inspection reports both unavailable STEP instances. Library preview compared all 35 source fields by contact including 112 at 10 µm, 200 contacts and four bores. Independent assembly check used one exported synthetic board as the STEP source placed twice per package at 66 mm separation. Reopened after moving the source tree offline. CLI step-export reported zero missing, two 86 mm spans and five MANIFOLD_SOLID_BREP entities including the host. Editing multi-file assemblies remains outside C2.

Independent review by c2_review vs 0d08625. Major I1 malformed quoted XYZ values could insert an extra offset even with no STEP file. Major I2 dragging D1 to (7,10) over an inner fixed fill admitted a bore gap of 143700 native units against 669291. Both returned to c2_implement. Private comparison again matched 284 plated and five nonplated hits.

I1 fixed by finite numeric validation. c2_review independently rejected both malformed controls without output and reproduced both valid imports. I2 fixed with shared DRC region geometry. Retest from a clear start blocked the unsafe move without mutation, allowed the move away and passed 25 related tests. Independent Gerbonara checks on another coupon found two 1.27 mm drills and 1.43 mm openings. Reviewer accepted C2 including 49 focused tests and Module1 checks. Planning, hug, shove and gloss callers inspected, their desktop gestures and per-body editor interactions unverified.

Accepted 2a60f6afd55bc19a96d7b037fb78cd82483a8399 against 0d08625. Gates passed on Linux. Formatting, locked workspace build, 671 tests passed (19 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity, verify_outputs and verify_registration.

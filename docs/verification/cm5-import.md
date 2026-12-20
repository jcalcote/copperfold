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

## C3 · IO-001.C3

Base 1e0d686. c3_design reviewed 05d5d74e against KiCad importer, component placement, mechanical layers and symbol/footprint creation chapters on 2026-12-20. Major D1 courtyard hit and collision expectations incomplete. Major D2 one fixture could miss lost UUIDs and leakage from the locked H6 to other instances. Minor D3 missing fabrication text and participation tests. Rechecked placement area and assembly docs, added C3e/f. Existing rectangular clearance bounds can be conservative at corners.

c3_design independently approved df6ac0dd. Before implementation the synthetic hole stopped both preflight and conversion with symbol has no pins.

Integration. First preflight accepted the eight holes (75/78) while the native file validator still rejected the synthetic project with invalid imported pin-to-pad mapping. Kept the conversion check separate and returned the issue to c3_implement.

Interaction. File → Import Wizard on a disposable project. Reviewed the H1 exclusions, one hole and one matched connectivity group. Cancel wrote nothing. Next and Finish opened Dual. Clicked the schematic circle, double-clicked PCB1 and selected H1 about 2.5 mm from center inside the 2.6 mm courtyard. Native reopen confirmed both drawing layers, one hole and no pads. BOM and pick and place included D1 and D2 and omitted H1. Gerbonara compared a control without the hole. Only both masks and an additional nonplated drill program changed. One 2.7 mm hole at (24,15) mm in CAM, 5.3 mm openings. No differences in DRC codes.

Inspection 75/78. Whole conversion now rejects punctuation in the GPIO sheet designator. A separate disposable copy with a simplified name reaches the documented cross-sheet multipart limitation on Module1. Its unit 1 is on GPIO and unit 2 on HighSpeed with only one package path. Neither sheet conversion nor multipart reconstruction is part of a linked part reader check.

On the isolated X11 desktop, dragged the hole left by 4.5 mm, saw the new PCB position and used Ctrl+Z. Switched to Dual, dragged the schematic symbol to a separate location, saw the document dirty flag, and used Ctrl+Z. Both edits unwound to the original locations.

[Altium Component Part](https://docs.developer.altium.com/cdm/classes/des_ComponentPart/) explicitly supports different logical parts of one physical package on different sheets, reviewed 2026-12-20. This differs from ordinary multiple sheets driving a single board, already exercised here. Track punctuation and cross-sheet unit reconciliation under IO-001. Acceptance must include one physical placement, one procurement entry and combined pin membership without joining unrelated repeated channels.

c3_review tested the synthetic pair and exported films. Blocking I1 a missing embedded Footprint value panicked. Blocking I2 duplicate or empty hide values switched on a hidden reference and added 69 lines to the top legend. Major I3 invalid or unrepresentably small courtyard widths lost the path or collapsed to zero. Major I4 malformed participation flags and nested rotation were accepted. Returned all four to c3_implement.

I1–I4 fixed. c3_review independently retested 27 invalid cases in inspection, full and schematic-only import without destination creation. Unsupported decimal spelling of a schematic rotation (90.0) now fails early. Valid two-hole files retained byte-identical drill and Gerber output and 22 rules tests passed. Repeated wizard cancel/finish and checked saved assembly exclusions and openings on the corrected build. Private regression hit counts unchanged. Variant and locked-movement results are automated, no direct GUI retest of those alternates.

Accepted df6ac0dd6b0c9bc0cdcff2c8fce96548127b5b3f against 1e0d686. Gates passed on Linux. Formatting, locked workspace build, 675 tests passed (19 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity, verify_outputs and verify_registration.

## C4 · IO-001.C4

Base 4d20920. c4_design reviewed 0ff4d421 against Altium import and mechanical layer chapters and KiCad user layer docs 2026-12-20. Major D1 invalid aliases or conflicting fabrication layers could take the older permissive path. Minor D2 mixed spellings cannot both persist in one shared definition. Minor D3 incomplete output deferral. Added C4d including both duplicate layer orders, explicit rejection on different repeated spellings and postponed type and film mapping. Reproduced the Eco1.User line error on the repeated example before changes.

c4_design accepted d9ba8f28. After implementation the wizard showed both mapping notices, excluded from plots. Cancel left no destination. Repeated and finished. In Components searched cf, chose CF-D2, expanded Preview models. Turquoise and pink oblique lines fit the preview beyond both pads. Reopened native output and compared 12 CAM files and 376 decoded primitives with the unmodified Dual control via Gerbonara. Identical including every film and drill file. Both DRC lists empty. 77/78 source parts read. Independent CLI library-preview confirmed both J10 and J22 have 23 contacts, four slots and five 19685-unit plus six 50000-unit strokes on the two correct user layers. Whole project stops on sheet name validation.

Additional CLI copy on B.Cu with 90° placement retained both layer identities with local X reflected exactly once for normalization. Private regression matched prior baseline. c4_review independently confirmed 11 byte-identical Gerbers, one unchanged drill program, occupied destination protection, mixed aliases rejected on both paths and 23 pads per real part. Blocking I1 an arc declaring F.Paste and Eco1.User together bypassed line-only checks and expanded the top paste file from 16 to 113 lines. Returned for correction across graphic tags.

I1 fixed by checking scalar layer identity before graphics dispatch. c4_review independently rejected all four ambiguous arc cases with no writes. Valid drawing arcs left all 12 files identical and valid paste arcs retained 36 paste objects. 25 rules tests passed. No independent GUI retest of follow-on edits.

Accepted d9ba8f28517b53a9b1e240b165630ba6514f87a2 against 4d20920. Gates passed on Linux. Formatting, locked workspace build, 680 tests passed (19 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity, verify_outputs and verify_registration.

## C5 · IO-001.C5

Base 03b9891. c5_design challenged 7cc59988 against Altium import, text objects and footprint creation, plus KiCad 10 source 2026-12-20. Blocking D1 distinguish displayed and stored angles using unlocked. Major D2 hidden and knockout status ambiguous. Major D3 repeated user strings can arrive in different order. Minor D4 separate acquisition route missing. Checked public KiCad parser and GetDrawRotation. Added C5d/e, preserving fixed native strokes after later rotations. Before changes real J4 stopped at justification, synthetic mixed case at unsupported text.

c5_design approved 91978ef0 after independent recheck. Before implementation, reproduced the mixed-case failure on desktop via Components → Import Library Part → Import from File, entered the separate symbol and footprint package folder and searched for CF-C5. This path does not depend on the whole project wizard.

Interaction. File → Import Wizard showed the stroke substitution and editing limitation. Cancel preserved the destination. Repeated and finished. Viewed both labels in PCB1 and Components → CF-D2 → Preview models. Repeated the separate CF-C5 folder search. Resized the dialog to expose Import into project. Imported the part, confirmed it in the panel and undid it. Connected drag correctly blocked movement on a locked route. In an unrouted copy moved D1 and rotated it via Properties → Rotate 90°. Both labels moved and rotated with it. Ctrl+Z twice restored the original placement. Plain Move keyboard rotation unverified.

Result. Independent Gerbonara comparison with Dual found only top and bottom overlay changes. 100 top and 56 bottom new lines, no prior strokes removed. Top text extended to the right and above (8,13) and (18,13) mm and mirrored bottom extended left and above (12,7) and (22,7). Native source metadata matched all nine J4 labels including spelling, height, width, thickness, justification, mirror, side, local position and rotation. Compared stroke endpoints in expected rotated quadrants, not font-exact extents. The tiny synthetic example has a designator near the top text. No automatic text collision correction.

Full component audit. For each of the 13 originally blocked keys used CLI library-preview and compared the multiset of numbered pad identities to the board records. Ran CLI library-import once for every linked key into a new temporary empty Copperfold project, saving and reopening between calls. Independently loaded the native files and compared each persisted footprint, primary symbol and other units with the source reader by ID and full model equality. 78/78 readable and 78/78 acquired. This checks reader-to-disk fidelity, not every source semantic. No vendor 3D files included. Private Rev A comparison remained at its known baseline.

The standalone logo is outside the 78 checks. Full unmodified import still exits on sheet naming with no destination. Next IO-001 work should separate display names from safe document keys and reconcile true cross-sheet units of a package, then recheck connectivity and all board outputs. Full conversion remains unqualified.

c5_design → c5_implement → c5_review. Independent implementation review passed against 91978ef0 with no open findings. 26 rules tests and three silk tests, malformed inputs and occupied destination, Gerbonara comparison to KiCad 10.0.6 on asymmetric mirrored and unlocked text. Back-parent probe retained the same 28 strokes per film. That modified example failed board validation and is transform evidence only. Unrelated films byte-identical. Desktop and standalone package paths exercised by the architect.

Accepted 91978ef0bb7b09f5cddf55adcf6799be0f7a77e3 against 03b9891. Gates passed on Linux. Formatting, locked workspace build, 684 tests passed (19 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity, verify_outputs and verify_registration.

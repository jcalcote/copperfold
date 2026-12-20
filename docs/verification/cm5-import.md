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

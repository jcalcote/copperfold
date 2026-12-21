# R01d2g · ActiveBOM defaults

Baseline 9c4b3e2 · 2026-12-21 · [contract](../specs/retro-01-bom-default.md) · PRJ-001 CMP-003 W01 W10

## Design review

Independent r01d2g_design reviewing 4e7be64ba15a7e4e5b0426af50dd21bc987fdbe2.

First pass requested changes. Blocking B5 left new report sourcing undecided. A9/A10 still require separate report settings. Specified visible Project source for existing and new reports, P8 quantity and override semantics, 25-board discriminator and MFG-003 impact. Major B1–2 added tutorial lifecycle and isolated dirty ownership, review shortcuts and cancellation. Major B3–4 now distinguish current layout, sets, filters and project settings, with alias and invalid inactive tests. Major B4 binds adoption to reviewed bytes and defines project-template precedence. Minor B2/3/6 now mark proposals and define simultaneous checks. Pending independent recheck.

Independent recheck by r01d2g_design on 2026-12-21 confirmed all five fixed at 958dceb398934568650d91c214ae95b7195b033c. Runtime and full Report Manager coverage outside design review.

## Independent implementation review

r01d2g_review on 31124e6aea776bb4f0ce39c7ddbd34d69305536d · changes requested. Built locked, ran BOM checks and probed duplicate, invalid inactive layout, quantity, save/reopen, missing file and stale MCP edits. Findings retained for retest.

1. B2 blocking by inspection. Return via selected component B with unsaved choice for A, both at index zero. Wrong-part replacement could clear B’s approval. A filter could select an unrelated line.
2. B1 major reproduced. A stale CLI payload reset live MCP quantity from 33 to 25.
3. B3/B5 major by inspection. The editor changed shared population when a separate BOM selection controlled rows and export.
4. B1 reproduced creation overflow at maximum manifest revision. Save As shared the unchecked arithmetic.

Architect found unavailable eye, separator and direction glyphs on Linux, registration error below scroll area and B1 document_get failing for advertised ActiveBOM and drawing IDs. Required correction.

## Integrated exercises · Linux X11, isolated preferences

- B1–3. Copied tagged routed Power IO twice. Added R2 and R3 from R1, made R3 not fitted under Pilot, set one reviewed candidate with MOQ 60, approved only on first copy, executed dependent ECO and checked blank repeat comparison. On first copy cancelled + Create, verified no file, then File → New → ActiveBOM Document, Order, Save. Used project Save, changed quantity to 25, filtered 1k, saved two sets, changed alias in Properties, applied via eye and renamed by second click. Changed current sort without updating either set. Source context Save, tab context Close and Projects double-click restored 25, current sort, two independent sets, empty search and all 18 lines. Header context Rename Column, mouse resize and drag order, Ctrl+Z/Y and Save exercised. Copperfold groups initial save of the member and membership.
- B4. Registered Order.edabom outside configured folder via Defaults → Add → From File. Changed quantity to 26 between preview and confirmation. Rejected with no new entry. After fresh review and restart, + Create showed quantity 25 and two sets. Substituted the file before Save, blocked creation, no file. Explicit standard fallback showed 1. Changed to 30, approved candidate, Save Part Choices, closed member and discarded quantity only. Attached MCP returned quantity one and approved EX-001. Removed member, reopened, approval and original detached file intact. After registration of restored file, third copy acquired identical settings under new identity but no approval.
- B5. CSV from Export order review while filtered retained all 17 fitted rows and excluded R3. R1/R2 required 50, order 60, Trial EX-001, supplier code CF-60. Attached MCP 31 boards returned 62, read again without override returned 50/60 at unchanged revision. Direct Reports → Bill of Materials on third copy showed Project per board. Selected Pilot, generated grouped CSV, independent read confirmed 2 for R1/R2, no R3 and no inherited manufacturer. Original project ECO still empty.
- B6. All six stored preference entries and eight source files unchanged after registering the seventh. Restarted and created empty Septet. File → New added schematic with POWER LAB artwork, four-layer PCB with Data return, Output Job with all destination copper in Fabrication and explicit two copper layers in Manufacturing review, empty BOM with 25 boards and no inherited lines, Draftsman from Films with all layer families, Component with cyan paper, 50 mil snap and two mechanical definitions. Saved Bench to library and Save All. Reopened independently through MCP and read artwork, stack and job layers.

### Corrections

All four reviewer findings fixed and independently rechecked on ac843b052d5af63cd4f14b5d9e6fdab03f478772. Locked build, stale standalone and attached CLI writes rejected, fresh writes succeeded, maximum manifest returned AddFailed instead of panic. Separate population and pinned draft owner regression tests passed. Independently read the correct ActiveBOM and drawing records from the project. Architect also read all seven members of Septet from disk, including the two named sets, sheet artwork, both new libraries, layer selections and drawing content. Verified painted eye, divider and Asc label, and a changed-file error visibly adjacent to Refresh preview on 1280 × 800. Tested Ctrl+Z/Y on column changes.

First full workspace Rust suite passed but scripts/smoke_mcp.py rejected an apparent successful order response on an empty project with neither schematic nor BOM. Reopened E6/B2, kept the original check and added separate explicit membership coverage. The latter must offer settings without a usable CSV for the missing schematic.

Final revision 6d9d6ca4844408624d94f91b38360fa6b2229457 approved by r01d2g_review after independent CLI and MCP retest including 42 boards on bare member reopen and valid CSV on both Power IO controls. Pinned fmt, locked workspace build and tests (822 passed, 20 ignored), all-target Clippy with warnings denied, desktop and full MCP smoke, parity generation and Windows GNU compilation passed. Native Windows and macOS gestures unverified. See paired W01/W10 entry for alternate paths. No live Altium comparison.

# R02b3c · Free libraries and symbol placement

Baseline c04360b · [contract](../specs/retro-02-free-parts.md) · 2026-12-21 · W01 W02 W03.

## Baseline

Architect exercised the standalone desktop on Linux X11. Dropping the two authored library types and a library from hierarchical Power IO offered a read-only snapshot. Filtering *74* showed SN74LVC1G17DBVR and the imported 74HC02 styles and units. The active row offered Properties. Neither editor entry nor Place was available here. The project command in project_library.rs reused a closed sheet or created one in the current project.

Independent fixtures under target use symbol and footprint authoring outputs from R01 (WirePins, Latch, Probe and 36-pad BGA), the repository 74HC02 fixture imported to Power IO, loose copies of Wire and two-sheet Multi, and a divergent same-ID symbol library with an overlapping hidden VCC pin. The baseline library decodes to 26 definitions. Native inspection distinguishes normal B (dbb4e3c8), alternate B (dca355e3) and normal C (7291a205). No private material or licensed session.

## Design review

Requested on f1fa958a.

| Finding | Severity | Amendment b1c2004f |
| --- | --- | --- |
| E6b/c Separate power unit cannot test hidden or shared connections | Blocking | Constructed Part Zero and hidden net cases, exact physical pins independently verified against source library |
| E6b Vague origin, rotation and flip expectations | Major | Asymmetric geometry, transformed terminal checks and wire attachment |
| E6b Repeat test missing tutorial and preferences | Major | Q1, Tab selection, pause control, repeated value and mirrored Q2, explicit R05 increment scope |
| E5a/b Ambiguous deletion and modal ownership | Major | Named routes, all-or-none lock check, filtered rename, selection, savepoint, reservation transfer |
| E6a/c Unreachable second draft, unclear model lifetime | Major | Constructed second draft, blank save, last-instance undo and offline redo, display-only provenance |

Architect rechecked the public SCH Library actions and menu, PCB double-click and Edit, the schematic symbol chapter on Part Zero and Hidden Net Name, schematic preferences Primary, capture tutorial steps for Q1 and mirrored Q2, and the schematic shortcut table. Dated links in contract. Checked the actual fixture terminal numbers and multipart test definitions.

Independent design recheck approved b1c2004fcdc73730637d9f29cbee8413e70680c0 for implementation.

## Integrated desktop checks · Linux X11

- Double-clicked the non-first Duplicate row in Test, renamed to Custom, changed the first pin to Sense, returned to browser and saved. Separate decoder verified symbol ID 8d9ee99d and pin ID c13e037d with new name. Delete key on a disposable copy showed the name and ID. Confirmed deletion and used Undo. Added Boundary with two pins at −200 and 300 mil. Save As Fresh adopted the new tab and left the original file unchanged.
- Manual library → Edit Probe. Moved pad 2 on a 0.10 mm grid, saved, undid and redid. Decoded x=1614173 native from 944882. Same pad ID 842f9dfe, pad 1 unchanged. Added PCBCOMPONENT_1 and placed a pad. Independent decoder compared all fields of the adjacent 36-pad BGA and found no change.
- No project. Filtered *74*, chose B and clicked Place. A new free sheet became active. Escape, Ctrl+S, native chooser. Revision 1 had zero components and no definition cache. Retried, Tab, U41, Tab, Gates, Resume, clicked B and C, right-clicked out. Save, Undo twice, Save, Redo twice and Save produced two, zero and two definitions at revisions 2, 3 and 4. Same package ID and physical terminals 4/5/6 and 8/9/10 with no footprint. Removed the original library path, reopened a copy in a fresh process and inspected U41B and U41C. Fit initially missed component bounds. Retest on shared-pin B/C fit both gates. A triangular unfilled area inside the NOR artwork at high zoom is tracked for R04 import geometry review. The placement uses the common renderer.
- Repeated with shared pin 7, explicitly hidden 14 tied to VCC, invisible 5 and 8 both named UNRELATED. Separate decode and engine compile found a single VCC group, shared 7 group and six independent signal terminals, no inferred UNRELATED connection.
- Closed all sheets of a loaded Power IO, opened project SCH Library, selected B and used Place. A free Sheet1 appeared and saved independently with one unbound occurrence. No project changes.
- Derived capture tutorial with a local asymmetric symbol. Opened metric Wire then a 10 mil sheet. Used Tab, Q1, Tab, Scope and Resume, Space and Shift+Space, click, X, click, Escape. Decoded one definition and two occurrences with the repeated value Scope. Q1 at (750,1050) mil and mirrored Q2 at (2350,1550) mil landed their second terminals at (1000,1100) and (2100,1600) mil. Moved the library away, reopened beside Power IO, selected and dragged the vertical wire segment, undid and redid. Save Copy As retained the active dirty sheet. Independently read the copy, checked Archive/Note and decoded the embedded definition. Both terminals remained in the same two-pin wired net with the middle x changed from 1500 to 1600 mil. Undo and close left the original clean.
- With the previously reviewed decorative schematic default, cancelled the first Save chooser and retried. The free document decoded to the source size 78740157 × 62992126 native and three decorations. Only the one newly placed symbol and zero wires were present. The default source has 17 components and 28 wires. The free geometry view warns that page decoration is omitted.

## Implementation findings

Initial staged aeae50fc. Correction 0e97d7b4 restored the history checkpoint on Cancel Edits.

| ID | Finding | Disposition |
| --- | --- | --- |
| E5b architect | Undo resurrected a cancelled edit after Save As, status moved controls by a row | Fixed. Independent X11 and architect retest. Add, Save As, rename, Cancel, Undo, Redo restored the saved name clean. Controls stable at y=134. A rename out of a filter left no editable or placeable row. |
| E6b architect | Fit ignored symbol bounds and Resume contained missing glyph | Fixed. Shared library Fit and tutorial retest showed the transformed pair and Resume. |
| E5a major | Active free library wizard entry directed users to the project editor despite F4/F5 | Fixed. Independent wizard duplicate repair, undo, redo, save and external decode confirmed 36 pads and intact siblings. |
| E6b/c blocking | Named hidden NoConnect accepted, VCC silently absent during compilation | Fixed. Independent placement refused before sheet creation and old file opened inspection-only with reason. |

Architect retested Tools → Footprint Wizard with the reviewed Pilot default. Invalid omitted ball Z95 removed Finish and showed the error. Cancel kept the library clean. List context → Footprint Wizard, Finish and Ctrl+S appended BGA. Opened Power IO by drop, returned to the free library, Tools → Footprint Wizard. Duplicate BGA showed a unique-name error. Renamed Rework, finished and saved. Both new footprints independently decoded with 36 pads, different IDs, top #0C58F4, Assembly on 41 and Dimensions on 34. All fixture originals and the open Power IO project matched their initial hashes.

Independent pass on afbcb847 after corrections. Reviewer also exercised damaged payloads, stale source replacement, unresolved MRU and 21 free-document tests. Integrated Linux gates passed including fmt, locked build and workspace tests (887 passed, 20 ignored), all-target Clippy with warnings denied, MCP, desktop, parity and Windows GNU compile check. Windows and macOS interactions unverified.

Separate work tracked under [DC-018](../plans/deferred-capabilities.md) covers extraction and bulk library updates.

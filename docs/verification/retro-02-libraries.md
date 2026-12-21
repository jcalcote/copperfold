# R02b2 · Project libraries

Baseline 96b20ed · [contract](../specs/retro-02-libraries.md) · W01 W02 · PRJ-001 CMP-002 · 2026-12-21

## Independent design review

Requested on 7e042e678ec05d9c2c136fd12e711ea53ef92c64. Architect inspected both library panel images (including footprint primitives and counts, multipart rows and commands), chapter descriptions of filtering, selection and placement, Projects and document management. Member labels on main do not open the underlying libraries. Standalone library actions must not provide a second writer to active project files.

The independent reviewer requested changes. Recheck requested on a01f4100. Public chapter lines 343 and 377–379 support pin zoom and open-sheet targeting. PCB lines 241–243 and 301 give different detail about Dim. Use the explicit interaction restriction at 301. PCB shortcuts line 209 confirms no wrap.

| Finding | Severity | Design response |
| --- | --- | --- |
| L1/L5 individual save or discard can split the pair | Blocking | Refuse unsafe individual operations, exercise failed second save and retry with a dirty sheet |
| L2–5 ambiguous multi-selection | Major | Visible identity, active vs batch, mixed refusal and focused text checks |
| L2–4 list navigation | Major | Prefix, sorting, column movement, context and keyboard checks |
| L2/L3 passive preview insufficient | Major | Pin zoom, primitive properties, persistent filtering, magnifier and canvas guards |
| L1–3 panel access and adjacent editors | Major | Two restoration paths, closed-tab Components check, R04 detailed authoring |
| L5 independent blank vs paired starter | Major | Visible starter, copy permissions and explicit omitted commands in R04 |
| L6 no target and multipart | Major | Root, child, closed and empty destinations, next part, cancellation and transfer boundaries |

Independent review rechecked all seven findings and approved a01f410020ed7c4487ff425bbe67c437424a378f. Two small chapter details passed to implementation for L3 are exit Magnify with ordinary click and clear filtering on Ctrl-deselecting the only item. This check addresses recovery after a failed write, not process termination between writes.

## Architect baseline

At 96b20ed on Linux X11, double-clicking symbols.edaschlib in a v0.1.0 routed Power IO copy selected the word “symbols”. The active editor stayed on power_io.edasch with no library tab. The attached engine still reported revision sequence zero and no dirty documents. Historical inspection of v0.1.0 ui.rs at the Libraries header found inert labels.

For the integrated test, import fixtures/libraries/kicad-74hc02 into a disposable copy of fixtures/power_io_hierarchical. Two symbols already share the value 0.1uF 10V. The import adds four gates in two styles plus power, linked to DIP-14_W7.62mm. The starting ECO has no rows. Move the footprint library into a nested Models folder and adjust the copy's manifest before opening so the second library can be made unwritable independently.

## Integration findings before independent implementation review

- L6. First Linux build floated U3B on IO.edasch. Escape left revision zero. Retry placed unit 2 style 1 with the DIP-14 ID. U3C appeared at the cursor and right-click stopped placement.
- L1/L5 **blocking**. With IO.edasch dirty, Add → RetroProbe / RetroLand, edit pin and pad and Ctrl+S. Individual Save and Ctrl+F4 refused. Three documents dirty and all bytes unchanged. Making Models read-only prevented all writes. Restoring it but making Models/.eda/history read-only let symbols and IO reach revision 3 while the footprint stayed at 2. The journal remained. After restoring write permission Save All misidentified its own two replacements as external changes and refused retry. Returned to implementer. Require real retry and preservation of unrelated external edits.
- L2/L3. Pin selection and the primitive table expanded into the canvas on a 1280×800 desktop. Pad Properties showed Rust debug fields in internal units. Returned for a bounded panel and readable dimensions.

On the corrected desktop, selected 74HC02 B again, clicked to place and observed C, exited with right-click, then submitted a custom pair. Repeated the second-write failure with the nested history directory unwritable. The desktop now indicated incomplete save and retry. The child and symbol files changed and the footprint stayed original. Appending foreign bytes to the disposable board blocked retry. Restoring the exact original board and pressing Save All completed revision 2 with empty dirty list. After desktop exit a fresh process found U3 unit 2 style 1 on IO.edasch, DIP-14 ID b4ab19a0 and one matching addition. Pin mapping shows 4, 5 and 6. The library canvas retained room alongside the table.

A board-only copy opened through Project Documents with Ctrl+Alt+O and *lib. SCH Library Add created ModelOne. Selecting the first row (12V INPUT) then Place created Sheet1, floated J1 and committed J1 with its header footprint. Save All prompted for the new sheet and saved it with the pair. This fixture had no placed components but inherited stocked library entries.

To exercise truly empty libraries, clear the symbol, footprint and catalog vectors in fixture::empty_project before save_all. Verified both lists empty through MCP. Double-click the footprint library and Add. The editor opened on PCB Footprint with its paired starter explanation. Enter RetroPin and RetroPackage, set first pad to 2 mm, change first pin name to INPUT. Ctrl+S submitted both. Ctrl+Z emptied both lists, Ctrl+Y restored both. Save All, Delete, cancel the named confirmation, retry and confirm. Both lists emptied. Undo, Save All, exit. A fresh session found INPUT and the same linked footprint ID e6bb8968 with width 787402 native units. Empty ECO. Project with no PCB or sheet lacks libraries by design under R01c.

## Independent implementation review

Base 96b20ed. Initial diff 0798d41e, then 75baadd5 with pending-save guard. Workspace tests exposed a separate chooser count regression (four expected, six present). Extended that test to assert both library types, filtering and hidden selection. Reviewer raised L3 on an empty primitive mask. On the tagged four-pin header, disabling Pad in Mask left all four pads targetable. Returned to implementation, correction staged in 6843989d for independent retest.

Blocking L5/L6. The reviewer created a pair, placed U999 then saved only the sheet. Both fresh native load and session start rejected the resulting dangling symbol reference. Returned for dependency checks on selective save and discard, including the reverse case of deleting a definition.

Reviewer retested L3 on 6843989d. Mask with Pad disabled prevented inspection, Clear allowed inspecting the actual pad, Dim and Apply blocked it again. Reviewer independently exercised the stale revision, both individual saves, retry with an intervening edit refused and reopening the edited pair and sheet.

On original tagged Power IO, Libraries context Open All opened two tabs. Click first footprint then Alt+Right selected HDR_4P_2.54_THT and displayed four drilled lands. Hide and restore from bottom Panels, switch to SCH Library, hide and restore through View → Panels, then direct LED jump, Backspace and Escape. Ctrl+A and Delete in the mask cleared only text. Attached session reported sequence zero, no dirty members.

Reviewer independently repeated the orphan probe and reverse case on 936fc736. SaveDocument, ResolveDocuments and PrepareClose all refused a dependent sheet-only write. Reopen preserved 18 components, Save All reopened 19. Removing the definition and instance together then saving only libraries was refused, saving the removal on the sheet first and then Save All reopened 18. Repeated stale and failed-write probes passed. Reviewed alias checks cover hard and symbolic links versus independent copies. X11 tagged Add/cancel, dirty ×, Ctrl+F4, Ctrl+S, Undo and Redo exercised by reviewer.

Architect retest with the desktop on a copy of the restored RetroPin project. Add RetroTwo, place as U1, Escape, Ctrl+S. Status directed Save All and reported the exact offending reference. All six original files including the sheet and both libraries remained byte-identical. Save All, exit, reopen through a fresh session. U1 references the new symbol and footprint, value RetroTwo, no dirty documents, ECO proposes transfer.

## Limits

These fixtures exercise single-project ownership. No native Windows or macOS observation, live Altium comparison, cross-project placement, complete shortcut permutation, every primitive rendering case or power-loss test in this milestone. Library editing remains limited to supported project-owned pairs. R04 owns independent authoring, R10 direct PCB placement and R02c multi-project targeting. See the contract for the detailed command inventory. KiCad library import used as fixture input only. No board geometry or import policy changed.

Independent implementation approval on 219294f49040691962d528f501e99c1c27cbb054 includes the expanded SaveNamed and terminal-change tests. Both independent findings fixed and rechecked. The reviewer did not exercise the native chooser or full multipart ECO. The architect checked the project chooser and multipart placement separately as recorded above. Formatting, locked workspace build, all-target Clippy with warnings denied, workspace tests (864 passed, 20 ignored), MCP and desktop smoke, parity generator and Windows GNU compile check passed. No release or publication.

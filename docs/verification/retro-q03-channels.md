# Q03 · Explicit channel audit

[Acceptance contract](../specs/retro-q03-channels.md) · 2026-12-22 · Linux X11 · project-owned hierarchical Power IO

Design review returned 7ac5030b for physical name conflicts, recovery and synchronization, transfer boundaries, compiled navigation and placement report coverage. Approved e283e048 with C1–C4 amendments. Reference sources are linked there.

## Baseline 18abce2

- Design → Create Sheet Symbol From Sheet offered IO.edasch with four ports and IO2. Cancelled preview with Escape, used Sheet Actions on empty canvas and cancelled by right-click. Placed from Design, undid and redid creation and saved. Ctrl+click IO2 body and IO_IN entry opened IO2, Ctrl+click child port returned to the correct parent symbol. Navigator → Full Tree → IO_IN_IO2 listed TP4_IO2-1 and U2_IO2-2. Clicking the latter centered it. Individual IO listed both channels' nets but only logical component names. Compiled edits need separate checks.
- Project → Validate PCB Project returned zero ERC findings with four rules omitted. Design → Update PCB Document, Validate Changes, Execute Changes staged two additions and four nets. Move tool dragged TP4_IO2 onto board. Saved state changed that placement only. The staged U2_IO2 still needs placing. Empty next ECO.
- Separate MCP copy. Added Zone1–4 at (36 × index, 205) mm using schematic_place_sheet_instance. Each changed only the parent document and returned a distinct object. Missing revision gave InvalidArguments, obsolete revision StaleRevision, duplicate zONE1 Hierarchy. Wired parent power entries to labels on 500000-unit stubs. ECO validated and executed 18 rows. Reopened with 25 components, 15 nets, 59 pads. Each new IO_IN connected only its own U2 pin 2 and TP4 pin 1. +5V and GND had 12 and 15 pads. Empty ECO. Original placements, 35 tracks and eight vias unchanged on both controls.
- Enabled pick_place and bill_of_materials via MCP. Compared 19 and 25 distinct placement rows against native designator, side and both saved coordinates within 0.000001 mm, checked comments against expanded BOM. Five U2 and five TP4 packages grouped correctly. Staged placements are included, not manufacturing approval.

## Preliminary retest · executable 2d5d49db7c1b

On another copy changed only the shared IO_IN port direction to Input. Four ERC_SHEET_INTERFACE findings. Right-click IO2 → Sheet Symbol Actions → Synchronize Sheet Entries and Ports, select IO_IN on both sides, Apply Port to Entry. The IO2 entry alone became Input. Two findings remained on IO. Design → Synchronize Sheet Entries and Ports, select the unmatched terminals and Apply Port to All 2 Entries. Saved and verified zero interface findings, both entry IDs and coordinates unchanged, empty ECO.

Full Tree → IO2 displayed the four scoped nets and both physical parts. IO_IN_IO2 listed only the two expected pins. Delete, drag and attempts to apply page changes in the compiled tab left both 200 × 160 mm pages and the comparison unchanged. Prompt directed edits to Editor. Cross Probe Pins still displayed U2-2 despite the PCB Properties panel returning U2_IO2-2 on IO_IN_IO2. The back link did reach the correct occurrence. Returned the misleading source labels for correction.

## Review of c6c9974d · executable 5304bb62827e

- Navigator → IO2 → U2_IO2 now displayed read-only physical Properties. Cross Probe Pins → U2_IO2-2, PCB pad 2 and back showed the same IO_IN_IO2 pin and reference. TP4_IO2-1 reached the moved TP4_IO2. Flattened net and pin lists separated the two signal paths. Typed zone3 as a custom name in the chooser, clicked to place, saved the parent via Ctrl+S and navigated into zone3. Compiled Ctrl+Z explained read-only access. Editor then Ctrl+Z removed zone3, its tab and stale Navigator scope. Delete on saved IO2 refused and explained the Undo path. MCP transfer and refactor across the repeated boundary in both directions, moving the repeated symbol and a self-reference all returned Hierarchy with the same revision.
- Independent reviewer confirmed six-row transfer, stale revision and proposal refusal, selective transfer collision refusal, five revised values in both reports and failed DRC on the staged design. [Channel regressions](../../crates/eda-engine/tests/hierarchical_sheet.rs), [multipart](../../crates/eda-engine/tests/multipart.rs) and [imported Dual](../../crates/eda-engine/tests/kicad_project.rs) exercise independent names, directional sync, adding and removing a port, shared edits, nested paths, package boundaries, existing overrides and fresh placements on the same source.
- I1 blocking. On repeated Power IO change child U2 to U4, parent J1 to U2_IO2, save only the parent, discard other changes and reopen. ECO diagnosed two invalid rows. BOM export still succeeded with U2_IO2 on both gate and connector lines. Independently reproduced via CLI on the conflicting copy. Require an output guard while preserving independent saves and correction of stale files.
- I2 visibility. At 1280 × 800, right auto-hide Properties obscured U2_IO2 pad 2 in the staging area. [Cross-probing](https://www.altium.com/documentation/altium-designer/sch-pcb/cross-probing-selecting), checked 2026-12-22, supports locating corresponding objects. Visibility behind Copperfold panels requires an implementation decision. The selected pad should remain visible after the jump.

## Scope

[Deferred register](../plans/deferred-capabilities.md). DC-009 retarget and DC-025 physical Jump Component and wheel cycling were outside tagged W03-03. DC-120–123 track indexed expressions, configurable annotation, PCB replication and retirement. DC-104 covers channel-specific assembly substitution. The original nested and bus limitations have separate later coverage. Untested command alternatives, Windows and macOS desktop interactions remain unverified.

## Correction retest · 1d3e1a56 · ee7c41606505

I1 fixed. Reviewer and architect independently repeated publication against the parent-only snapshot. OutputFailed named U2_IO2 and advised changing the sheet designator or component annotation. No destination appeared. Restoring J1 via MCP and saving re-enabled export. Correct input connector row and separate U2 / U2_IO2 logic grouping. Reviewer compared the resulting BOM byte for byte after Save All and reopen.

I2 fixed. Repeated on X11 at 1280 × 800. Navigator → IO2 → U2_IO2, Properties → Cross Probe Pins → U2_IO2-2 centered the selected staged pad clear of the right overlay. Clicking the PCB link returned to IO2. Switching Navigator to the original IO showed IO_IN with J3-3, TP4-1, U2-2 versus two pins on IO_IN_IO2. Returned to Editor. Projects → right-click Power IO → Validate PCB Project returned zero ERC findings with four rules omitted. Independent desktop tests checked obscured and unobscured jumps and board return. DC-055's compiled focus and return passed.

Grouped gates q03A exposed one outdated Q02 fixture assumption. A manual duplicate D2 now fails at placement. Test-only amendment fe2008f3 independently approved. It checks early refusal without revision change and retains ECO coverage on a preexisting conflicting snapshot. Final q03B passed format, locked workspace build, Clippy all targets with warnings denied, 1,154 tests with 20 opt-in skips, desktop and MCP smoke, parity and Windows GNU compilation.

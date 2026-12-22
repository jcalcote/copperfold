# R03d · Select and inspect a design

2026-12-21 · baseline 3d8e72d · [contract and dated references](../specs/retro-03-selection.md). Independent design review of 4c16b8a8 requested corrections. Public selection controls, tutorial, both similarity dialogs, lists, query settings, editor shortcuts and Navigation settings inspected. Coverage excludes exhaustive vendor query fields, property-specific dialogs and animations.

| Finding | Risk | Decision in c77c71c4 |
| --- | --- | --- |
| D1 major SE1–2 | A broad rectangle can leave non-track objects editable after narrowing. | Separate global eligibility from local Properties filtering. Check toolbar, post-filter, S/X, handles and overlap cancellation. |
| D2 major SE3 | Matching names can hide differing references. | Test stable identity, transformed pads, GND via, wildcard values and independent selection and zoom. |
| D3 major SE4 | A selection change can lose filtered bounds. | Distinguish mask, dim, current filter and selection. Use shortcut tables for Shift+C. |
| D4 major SE4 | Tagged automation reads were missing. | Compare current snapshot and reject stale pagination across revisions. |
| D5 major SE5 | Editing a subset could change the entire result. | Test row gestures, selection scope and explicit edit targets. |
| D6 major SE6 | Continuous probe can switch focus and distribute IDs to the wrong sheet. | Resolve by sheet, keep target highlight separate and fail visibly. |

[DC-029 through DC-037](../plans/deferred-capabilities.md) preserve the independent tasks uncovered during design review.

Independent design recheck approved c77c71c4. Implementation review pending.

## SE4 automation baseline

On Linux, target/retro/sel-check/verify adapted the real stdio smoke harness. With a fresh copy of [probe-release.zip](power-io-test/probe-release.zip), CLI filter and MCP filter_objects returned the same revision and sorted object IDs. IsFabTestpoint matched the seven CSV object IDs and the schematic J* query returned three parts. object_get checked document ownership of all ten and rejected an unknown ID. object_find with kind track and limit 3 returned the same 35 distinct records in order as an unpaged call. Reads left revision unchanged. After a single track lock the previous cursor failed with StaleCursor.

## Architect exercise · Linux Xvfb and KWin

Disposable copy SelProbe from probe-release.zip, initial build. F12 on PCB, entered isfabtestpoint and pressed Enter. Seven pads highlighted. Added a favorite. List Matches showed seven rows. Click and Shift-click reduced the selection to four, Copy Table retained the displayed seven rows. Edit Selected (4) reported four pads without a shared editable property. On the sheet, F12 → Query Helper → Connectors → Apply zoomed to J1–J3. Mask prevented selecting C1. Initial mask also darkened matches excessively, returned to implementer.

After Shift+C, Shift+F then click C1 chose a template. Footprint Same with other fields Any, Apply then OK narrowed the set from 17 to C1, C2, C3. Properties showed mixed values. Applied 100n to all three at revision 1, Ctrl+Z returned mixed values, Ctrl+Y restored 100n and Ctrl+S saved the sheet. After close independent MCP object_find readback compared all 17 components by ID with the archive. Only the three value fields changed. PCB and manifest remained byte-identical. Images target/retro/panels/sel-{probe,list,sch,same,apply,undo,comparison}.png. Native readback in target/retro/sel-check/{orig,reopened}.

## Candidate 26aff88e · Linux

Implementer exercised S → Inside Area, X → All, favorite removal after restart, GND via selection and tenting, vertical split J3 1 then 3, Ctrl+Enter jump, closed peer, Shift+F and *v* wildcard Apply. Seventeen focused tests passed. Local evidence in target/retro/selection-build. Pending minor feedback correction A1. Inside Area prompt remained after completion.

Architect used tab context Split Horizontal, Ctrl+Shift+X, D1 and Shift R1 in SelPower. The board highlighted both (sel-pair.png). With cross select off, Ctrl+A selected 95 objects. F11 → Track narrowed to 35. **A2 minor** — typing 0.3 inserted Cancel edit exactly where Apply Width had been. Clicking that spot cancelled the edit. File comparison confirmed no changes. On retry I used the relocated Apply Width, cleared the type filter to recover 95 and saved. After close, independent object_find readback compared 103 PCB records. All IDs matched, the only changes were 35 widths to 118110 native units. See target/retro/sel-check/{a,b}. Keep Apply stationary when typing.

### Changes required

| Finding | Reproduction and disposition |
| --- | --- |
| A3 blocking SE1/4 | Architect checked the separate Edit → Break Wire path. On fresh SelBreak (routed Power IO), F12, Zoom off, IsPart, Enter. Edit → Break Wire hid the mask temporarily. Clicking IO_OUT between U2 and the junction cut it at revision 1. Undo and Escape restored the mask. Block actions on excluded targets through all edit routes. |
| IR1 blocking SE1/4 | Reviewer right-clicked masked IO_OUT and Delete Wire Segment changed geometry. Cover disabled wires, vertices and segment operations. |
| IR2 major SE1/3 | Click or Shift+F at TP1 branch overlapping VIN_FUSED failed to show schematic chooser. Prior D1 remained selected. |
| IR3 major SE3 | Fit, Shift+F, three tab zooms, click C1 fails while old D1 position on empty space still chooses D1. Use live geometry. |
| IR4 major SE6 | PCB IsVia mask, Jump to Corresponding Components from D1 reported success while Board Properties had no selection. Report actual eligible peer results. |
| IR5 minor SE1/4 | Ctrl+A after IsPart mask reported 73 selected instead of 17. Count after eligibility checks. |

## Correction batch · d3a9dd6e

The implementer ran 20 focused tests, focused Clippy and a shared desktop build. Rechecked rectangle completion, fixed Apply position, both choosers, current geometry, selection counts, masked actions and cross-target feedback. Local captures target/retro/selection-build/recheck-*.jpg.

Architect retried A3 on SelBreak. Break Wire retained visible masking and refused IO_OUT at revision 0 with a wire exclusion message. After Escape and Shift+C, the same Edit → Break Wire click reached revision 1. Undo and close left the original files byte-identical. Local images target/retro/panels/sel-guard{,-clear}.png.

Independent reviewer cleared IR1–5 and A1–3 on d3a9dd6e. IsPart Mask and disabled Wires each suppressed segment and vertex actions, refused Break Wire and left revision 0. Restoring eligibility allowed both Break and Delete with Undo. Both overlap choosers appeared. Esc preserved D1 and choosing Junction opened its own dialog. After three zooms the obsolete position was rejected and C1 selected correctly. Masked D1 transfer reported exclusion. Clearing the filter selected D1 at 11.00, 7.00 mm. Select All counted 17 masked parts. Inside Area reported four after completion. Apply Width stayed fixed while typing 0.3 and changed 35 tracks together. Undo succeeded. See target/retro/selection-review/retry*.png.

The independent exercise also covered continuous tabbed J3-1 then J3-3, Ctrl+Enter, PCB All Off, eight masked vias, mixed tenting, undo/redo, save and reopen. Reviewer inspected the additional singular and plural wording change on 0b5c1713. Windows and macOS, the full 32-entry UI limit, repeated-sheet desktop permutations, second-owner isolation and all alternate menu routes remain unverified. No credit for adjacent work DC-029–037.

Final 0b5c1713. Architect tested consecutive two-object and one-object rectangles, including the singular status (target/retro/panels/sel-single.png). The same-snapshot CLI and MCP exercise above passed again. Grouped acceptance passed fmt, locked workspace build and tests (1,043 passed, 20 ignored), all-target Clippy with warnings denied, MCP and desktop smoke, parity validation and Windows GNU compilation. See target/retro/selA.

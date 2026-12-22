# R14 · Session review

2026-12-21 · Linux X11, tagged fixture copies. [Contract](../specs/retro-14-session.md) · [register](../plans/deferred-capabilities.md).

## Design

Independent review returned 1cea193c. Blocking findings concerned dirty shutdown in multi-client use and stale owner identity. Major findings concerned schema and pagination, draft conflicts, history entry paths, CLI persistence and reference tutorial coverage. Amended D1–6 approved at 418c7688. Compare the Altium MCP Quick Start for overlapping tasks. DC-106–113 track separate capabilities. No licensed session or output used.

## Baseline and controls

- T2. Both standalone and attached stdio sessions listed the original 105 names among 187 and passed Draft 2020-12 schema checks. Empty arguments yielded 95 refusals and 10 successes in each mode without a revision change. Supplying a nonexistent manifest and requested attach mode to project_open silently returned the original owner. This is a defect.
- D6. Tagged hierarchical README predicts J3-3, TP4-1 and U2-2 on IO_IN and a clean comparison. Original PCB has 17 parts, 35 pads and seven nets. Launch, initialize (copperfold / Copperfold), discover tools, read the session, project and documents. Join pad membership through source IDs and library pins. Observed J3 POWER IO IN passive on parent, TP4 IO_IN TP passive and U2 SN74LVC1G17DBVR A input on child. This traces the synchronized base board. An unsaved schematic change requires fresh schematic checks, independent of PCB data. Agent highlight control remains DC-108.
- Removing child wire a8eb4845 produced a floating IO_IN label on IO.edasch and two required pin errors, from zero before. project_set_erc_mode no_report appears in extension.erc and left both pin errors. Undo restored three then zero findings. history_redo_tip, history_redo and history_get matched transaction IDs and restored all three. Final Undo cleared them.
- D4. Reproduced [retained board restore](power-io-editing/README.md#restore-a-retained-design-document-into-the-live-editor). Routed copy r46 clean with legacy rules. Applied 0.25 mm hole clearance through ECO, saved r47 with eight vias and four findings, deleted two duplicate vias (one finding), changed the neighboring pair to 0.25 mm drills and saved r49 with six vias and zero findings. PCB context → History & Version Control → Local History (Legacy) → r47 → Restore to Editor. Attached MCP saw r50, eight vias and four findings. Disk SHA-256 unchanged. Ctrl+Z restored six vias and clean attached CLI and MCP DRC at r51, disk still unchanged. Desktop Redo showed Restore board (Desktop) and MCP reported the original transaction ID on the redo side.
- D5. CLI trial cli02 created New in Constraint Manager mode (R01) and Example via fixture create. Project, schematic and PCB filters (17 parts and 35 pads), ERC, DRC, ECO, fabrication testpoints, Save and export succeeded on a disposable tagged routed board. Provider-only search and preview found BC817 in LibrePCB_Base. Standalone import returned success, reopened project readable. Standalone apply-eco on Example left no rows on fresh comparison. Explicit public catalog refresh returned 39 libraries. This observation is time-specific.
- R02 recovery control. Clean inspect returned null, prior-copy refused a missing journal. Injected the format test executable's after_replace interruption on Legacy. CLI inspect identified target schematic 2 and prior PCB 46. CLI prior-copy created a separate directory. Each native file compared byte-for-byte with the saved baseline. ERC on the recovered project was clean.

## Candidate 23350c6c · Linux

The implementer exercised seven attachment tests and four MCP tests, 303 single-key omissions per transport, alias and restart, stalled owner, failed recovery write and successful recovery on EOF and Ctrl+C. On X11, Quick Access, Edit and keyboard actions moved an attributed MCP transaction on PCB and schematic. Cancel, Save and Discard and reusing an already-visible owner were exercised.

Architect replay under target/retro/session-check. Direct-final1 and attach-final1 each used 14 isolated scenarios. Every original tool returned a successful response in both modes. This measures successful calls, not every legal combination. Inputs and domain expectations follow the [ownership table](../plans/retro-0.1.0.md#historical-command-cross-check).

| Cases | Fixture and operation |
| --- | --- |
| 0–1 | Local LibrePCB, file and multipart catalog discovery, import, invalid pin update and board reads |
| 2–4 | New schematic wiring and hierarchy, routed fixture validation and constraints |
| 5–7 | Two-gate swap transfer, board mutations and arrangement |
| 8–10 | Route, via, slide and recovery, probes, populations and fabrication |
| 11 | Two-sheet IO_IN trace, live ERC suppression and restoration, all five history calls |
| 12–13 | Imported 74HC02, component and package edits, transform, clipboard, annotation, library revision, document Save and restore, separate interchangeable pair |

No differences between the empty-input results. The invalid project_open override now fails InvalidArguments. CLI control cli03 repeated the interrupted recovery and catalog run. With J1 selected, an MCP value change preserved a disjoint draft designator and updated the untouched value. Edit Undo restored 12V INPUT and Ctrl+Y restored Sense. When the same field changed, the draft and warning survived, but focus moved. Pressing X opened Deselect. Ctrl+Z affected project history. Refocusing the text first avoided this. Independent reviewer reproduced the history error. Requires repair.

## Independent review of 23350c6c · changes required

- IR1 blocking, D1/T5. After a second participant edited J1, closing launcher stderr and stdin with an unwritable recovery directory terminated the owner with exit 101. Reporting a failed close must itself tolerate a closed pipe.
- IR2 major, D4. With a conflict visible, Ctrl+Z changed revision 4 to 5 and reversed the MCP change while leaving the human's abc draft intact. Preserve field identity through banner insertion.
- IR3 major, T2. A copied component with an array in place of position and an unknown lock_desginator property pasted successfully. Require strict handling for nested clipboard, ECO and library objects.
- Independent controls passed Linux handshake, visible attach, canvas shortcuts, nullable binding, stale save, 107 unique results at page size seven, cursor rejection after filter or mutation, dirty discard and normal recovery readback. D5 matching choices must block. Independent valid rows still execute when other rows are invalid and remain pending, consistent with [ECO execution](../specs/eco.md).

## Correction controls · d8244bf3

Architect repeated all 14 runs per transport on isolated copies. All 105 original tools returned a successful response at least once each in both modes. All successful inputs passed independent JSON Schema Draft 2020-12 checking with format validation (106 tools exercised including a later tool). Both transports retained the 95/10 empty-argument split, no revision drift. The 303 required-key omissions per mode were tested separately by the implementer. Counts do not imply exhaustive payload coverage.

J1 Value abc stayed focused after a second client's Line edit. X appended x and Ctrl+Z stayed local with revision 1 unchanged. After returning to the canvas, Ctrl+Z restored 12V INPUT. MCP renamed J1 to J44, Design → Update PCB Document opened the comparison, then MCP changed the same reference to J77. The dialog showed Project changed, disabled Validate and Execute and kept the old row visible. Refresh Comparison, Validate and Execute showed J1 to J77, Pass and Done. Save All and exit, fresh CLI session at sequence zero with no ECO rows.

No new PCB object. Windows runtime, macOS, cross-account isolation, every interrupted I/O point, arbitrary scheduling and exhaustive combinations of legacy and modern payloads unverified. No live product comparison. R15 reconciles remaining historical coverage.

Independent retest accepted d8244bf3. IR1 failed recovery with both launcher streams closed kept the owner alive. Restoring write permission and Ctrl+C produced an independently reopened copy with J1 Other. Original schematic byte-identical. IR2 Ctrl+Z reverted abcx to abc with the project's Line still at revision 4. IR3 local and portable clipboard rejected array positions and unknown keys separately and together. Valid paste at revisions 5 and 7 undid correctly. Extra ECO operation data failed validation and execution, a valid J75 proposal synchronized at revision 10.

## A1 · owner startup readiness

The first desktop smoke after 1,138 active tests passed on d8244bf3 caught a race. project_open returned visible before CLI DRC could run. The owner now separates initial authentication from readiness. Retry the readiness read only, keeping the original session. Eight attachment tests and five consecutive unchanged desktop smoke runs passed on 02ecf835. New visible and existing visible launches agreed with CLI DRC. Architect repeated the direct and attached calls, successful-input schema validation and empty-input comparisons on this revision.

Independent A1 retest passed eight further desktop smoke runs. Simultaneous visible and attached MCP starts shared one visible session with immediate CLI DRC. Closing the owner via Alt+F4 made project_open return OwnerUnavailable. The Windows GNU compiler then flagged unused mutability in recovery directory creation. Restricted the mutable binding to Unix.

Final a286e30d accepted after independent portability review. Linux formatting, locked workspace build, all-target Clippy with warnings denied, 1,139 tests passed and 20 ignored, MCP and desktop smoke, parity check and warning-free Windows GNU cross-check passed. Logs under target/retro/sessionC.

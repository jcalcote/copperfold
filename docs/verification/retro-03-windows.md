# R03b · Document regions and windows

2026-12-21 · W11 W14 ENV-002 · [Contract](../specs/retro-03-windows.md) · baseline f2e5312

Independent design comparison requested for 5a05bd94. Implementation was held through design recheck.

## Before changes

On Linux KWin/Xvfb the architect repeated the five-owner overflow test on a disposable BoardGroup copy at f2e5312. The lower click (957,285) left Copy1 active and (957,277) chose Multi. Right-clicking the inactive Copy1 tab offered Close All of Same Editor, Close, Save and Save All only. Shift+F4 followed by Alt+F5 left one drawing, banner and docks visible. Evidence in target/retro/panels/windows-f2e5312.png (context menu). R03a corrected panel overflow only.

## Design comparison

Independent reviewer requested changes. Architect checked the public chapter, preferences including multiline, shortcuts, Design Insight, PCB tutorial and cross-probing on 2026-12-21. See contract for links. Amended 7231e73a sent for recheck.

| ID | Risk and disposition proposed |
| --- | --- |
| D1 major DW1 | Multiline missing. Define precedence, overflow, standalone and grouped tests. |
| D2 major DW1–2,7 | Separate required R03b-I and R03b-S reviews for icon previews, tree options and stack editor. Users lack those entry points until then. Reserve identity and targets here. |
| D3 blocking DW2–5,7 | Wrong-owner close after swap. Require stable lifetime, exact review and mixed dirty-host fault tests. |
| D4 major DW2–5 | Specify placement, disabled states, minimum-size recovery and command scope from child. |
| D5 major DW2,6–7 | Test modifier conflicts, history, modal and caret across hosts. |
| D6 major DW3,7 | Preserve inactive free context and paired exercises across hosts. |

Independent design recheck approved 7231e73a against f2e5312. D1–6 resolved for design. R03b-I and R03b-S remain required before R03 closes. Implementation assigned, acceptance pending.

## First implementation review · c1c7e007

Architect on KWin 2200×1200. Early five-owner test fixed the missed click and tiled five sheets. A detached child oscillated between (0,28) and (120,138). After stable launch bounds all 14 samples were (120,138). Alt+F5 filled the display and returned. Merge All from child reunited the tabs and Ctrl+Tab and reverse switched from Copy1 to Multi and back. Implementer then fixed repeat full-screen drift and checked three cycles on tagged Power IO. See target/retro/panels/dw-{jitter,stability} and target/retro/windows-build.

On c1c7e007, a tagged routed Power IO copy opened with one document. Double-clicked PCB, Split Vertical, switched headers and Fit each camera. Tools → Cross Probe on J3 pin 1 centered and ringed pad 1 with source active. Reverse from PCB ringed schematic +5V. Detached PCB and arranged vertically from child. Repeated both probes using the main Tools menu. In Cross Select Mode, click D1 then Shift-click R1 highlighted both footprint outlines in child. See dw-j3.png, dw-pad.png, dw-child.png, dw-child-back.png and dw-detached-cross-select.png under target/retro/panels. The 42 tracked scratch files in dw-before stayed byte-identical. Repeat affected focus checks after correction.

Independent review requested changes. Linux KWin exercised lower overflow, inactive context detach, tile, paired reorientation, divider, Fit, both drag directions, cross-owner cycling, child full screen and Arrange, dirty Alt+F4, Cancel, Undo and clean exit. Focused windows and frozen-close tests passed including stale-client changes and retry after write failure.

| ID | Reproduction and consequence |
| --- | --- |
| IR1 blocking DW2,7 | Detach schematic, select R1. Raise a different owner by the main title. Delete removed R1 from the background child. Ctrl+F4 closed that child. Also reproduced between PCB and schematic of one project. See target/retro/windows-review/wrong-edit.png. |
| IR2 major DW5–7 | Alt+F5 then detach last tab. KWin main remained full screen without exit control. |
| IR3 major DW5,7 | Without RandR, deriving a monitor from a stale saved x of 2300 on a 1920-wide screen can leave the window inaccessible. Found by inspection. |

## Combined correction · b413e4a725f650b3e6e874024025e5e886bf1a3e

Independent retest approved. IR1 fixed on same-owner Power IO, separate owners and empty main. Clicking the main title blocked background Delete, Ctrl+F4 and Undo. Child title activation let Delete and Undo affect only its document. Ctrl+Tab returned to Multi. IR2 fixed. Last detach cleared KWin full screen and restored the main client to (460,214) at 1280×800. The tab dragged back. IR3 fixed by primary-origin fallback when no topology is available, with tests for missing displays left and right. Primary fallback cannot establish secondary display fidelity.

Independent eight focused tests passed, including mixed close with a manually supplied target set. Cancel retained all editors. Selective save and discard across a free document and two projects retained the dirty PCB and changed the loose-file bytes. Native mixed-scope collection and exact loose-file content remain unverified. Implementer exercised 16 focused checks. Architect repeated DW7 on tagged Power IO, arranging from the child and probing J3 in both directions, then selecting D1 and R1 together. Both detached footprint outlines highlighted. All 42 scratch files checked unchanged. See dw-ir1-{probe,pad,select}.png under target/retro/panels.

## Acceptance

All-target Clippy caught drawing_peer after zoom_tests. Moving the method above the test module produced 167d9d8407c80e2a8926176f4bcf6af33d3a2daa. Independent reviewer reconstructed the exact prior hash by reversing that move and approved. Combined gates under target/retro/windowsB passed fmt, locked workspace build, all-target Clippy with warnings denied, workspace tests (1,011 passed and 20 ignored), MCP and visible desktop smoke including DRC/save/reopen, parity and Windows GNU check. Accepted locally for the exercised Linux paths. See [matrix](../specs/workflow-matrix.md) for outstanding platform and gesture checks.

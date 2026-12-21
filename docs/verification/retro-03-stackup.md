# R03b-S · Stackup document

2026-12-21 · W11 W14 LAY-002 LAY-009 · [Contract](../specs/retro-03-stackup.md) · baseline 27302e6

Independent design review requested for e6e41ce1. Implementation awaits approval.

## Baseline and design

A disposable copy of fixtures/kicad_rules under target/retro/panels/StackSource includes added explicit physical layers. Original importer on 27302e6 reopened native StackBefore with copper 35/18/18/35 µm, gaps 200/1094/200 µm, CF-Outer/Core/Outer at 4.1/4.2/4.1 and one Top-to-inner-1 via definition via MCP. Two explicit 12 µm mask layers lost thickness. Existing import notes require separate mask review.

Tagged W11 and W14 cover paired editors, active layers and visibility. The manager requirement comes from tutorial and document workflow review. Independent comparison requested changes. Architect checked public layer-tab menu, grid, material selection, symmetry options, manager chapter and tutorial on 2026-12-21. Links in contract.

| ID | Issue and proposed correction in 5dc70017 |
| --- | --- |
| D1 major LS1 | Layer-tab route, owner and permission cases. |
| D2 major LS2–3 | Full tutorial with Properties, chooser, names, Thru and independent values. |
| D3 blocking LS3–4 | Separate durable role metadata. Protect implicit thickness, Z and outputs. |
| D4 major LS3 | Four mirror choices. Defer whole-stack replication with explicit impact and LAY-002 owner. Protect occupied identities. |
| D5 blocking LS4–5 | Parent lifecycle, stale drafts, partial writes, retries and close scope. |
| D6 major LS2,4 | Specify alternative commands and exact shortcut focus. |

Independent design recheck approved 5dc70017 against 27302e6. Implementation assigned. Whole-stack replication belongs to the 0.5 LAY-002 audit.

## Architect exercise · initial build

On Linux KWin/Xvfb added Multivibrator.edapcb to a disposable tutorial project. Supplied a 2300 µm mechanical override on the copy before opening. An independent native reader (target/retro/panels/inspect_stack.rs) confirmed 2.3 mm with no explicit stack. Opened the board from Projects, Design → Layer Stack Manager, F11, enabled Stack Symmetry and used grid Material ellipses and OK for SM-001, CF-004 and Core-043. Via Types showed Thru 1:2 with zero placed vias. File → Save to PCB cleaned the editor and dirtied only the PCB. Disk still contained the old data. Context Close Multivibrator.edapcb [Stackup] then Save All persisted both mask labels, both foil labels, single gap and symmetry. Independent reload retained implicit 2.3 mm and Dk 4.2.

Reimported StackSource to StackAfter and loaded its native project. Both 12 µm mask thicknesses survived, same four foils, three dielectric values, materials and 1.600 mm total excluding mask. Evidence under target/retro/panels including stack-reimport and stack-thru.png.

A1 major LS2. First build showed Dk 4200000 in the editor instead of 4.2. Stored data unchanged. Name and thickness fields clipped despite available space. See stack-dk.png. Requested numerical and display correction before review.

After the numerical correction, reopened StackZ1. Both foil names and full thickness fields were legible, with Dk 4.2 and 2.300 mm. Three Ctrl+Q steps reached mm (0.035/1.53/0.035 provisional). Changing Dk to 4.3 raised explicit review of replacing 2.300 mm with 1.600 mm. Ctrl+S without confirmation left the draft open and PCB clean. Undo through typed edits restored 2.300 mm. Closed Stackup by exact context name. Right-click Top Layer → Layer Stack Manager reopened a clean draft with Dk 4.2. See stack-reopened.png and stack-review-z.png.

## Independent review · 3438213b

A1 fixed on recheck, including native value 5670 for 5.67. Reviewer exercised both Dk surfaces, unit cycling, invalid transfer, close cancellation and detached editing. Seven desktop and three engine/import checks passed. Implementer exercised detached transfer, close cancellation, partial-write retry, both half mirrors and inactive Copy1 transfer with Linked active.

| ID | Risk and reproduction |
| --- | --- |
| IR1 blocking LS3–5 | Detached 4-layer editor, Add Layer, open L5 material, main title then Undo Stackup, CF-004 → OK panicked at draft.rs:55 after removal. See target/retro/stack-review/app-config.log. |
| IR2 major LS4–5 | Detached Select Material allowed Ctrl+S transfer and Ctrl+F4 review underneath it. |
| IR3 major LS3 | Applying a 4-layer preset silently dropped a saved through definition. Cover lands, planes and same-count presets. |

Returned together for correction. [DC-010–014](../plans/deferred-capabilities.md) cover separate construction capabilities only.

## Grouped correction · 152946f6

Implementer checked modal shortcuts and stale L5 scenario across main and child, and native 650 µm through land on eight-via board after preset. Thirteen focused tests passed. Architect detached StackZ1, opened foil Material and sent Ctrl+S and Ctrl+F4. Both left the dialog open. Escape followed by Ctrl+F4 closed the editor. Independent reload retained 2.300 mm, symmetry and tutorial labels. See target/retro/panels/stack-modal.png.

Independent retest of 152946f6 cleared IR1–IR3. Main-window Undo left detached L5 intact during material selection. OK assigned CF-004 without crashing. Ctrl+S, Ctrl+F4 and native child close respected the modal. Escape restored editing, undo, close review, cancellation and transfer. The Top-to-Bottom via definition survived the four-layer preset and transfer. All ten focused Stackup tests passed, including occupied through-via lands, planes and incompatible presets. Local screenshots are in target/retro/stack-review/ir{1,2,3}.jpg.

Combined acceptance on Linux passed formatting, locked workspace build and tests (1,031 passed, 20 ignored), all-target Clippy with warnings denied, MCP and desktop smoke, parity validation and Windows GNU cross-check. Logs are in target/retro/stackA. Windows and macOS interaction remain unverified.

# R02b1 · Project document activation

Baseline ebae891 · [contract](../specs/retro-02-documents.md) · W01 W11 · PRJ-001 PRJ-005 · 2026-12-21

Independent design review requested at 7ddfd700809c75780fd89fa01cebda26d7f0eb5a. Architect inspected the public Open Project Documents dialog (including mask, kind and Look in), opening chapter, environment walkthrough, System settings and shortcuts. The tagged Projects tree covered source schematic, PCB and settings. Current code also exposes BOM and drawings, separate constraint tabs and non-interactive library rows.

Design reviewer r02b1_design requested changes. Amended 9973b88b after [focus image](https://files.doc.altium.com/sites/default/files/wiki_attachments/323228/Pnl_Projects_FocusedDocument_AD25_0.webp), chooser, System screenshots, shortcuts and Design Insight review.

| ID | Finding | Required action |
| --- | --- | --- |
| D1 blocking N1/3–5 | Wrong owner risk when virtual constraints overlay PCB or drawing index reused | Distinguish document from view, test both draft owners and drawing replacement |
| D2 major N4 | Activation history missing | Alt+Left/Right and branch replay, Shift+F5 assigned to R03 |
| D3 major N1/2 | Hidden and collapsed category behavior unclear | Open full scope with failure retention |
| D4 major N1/4/5 | Right-click and split Save ambiguity | Target open row, retain closed focus, record paired split exception until R03 |
| D5 major N1/3 | Design Insight hover and free paths missing | Named coverage in R03 and R02b |
| D6 minor N3/4 | Incomplete chooser and preference cases | Mask with kind, ordered selection and fallback, disabled OK, direction and persistence |

D1–6 resolved for design by r02b1_design on 9973b88b6cd8db457b1184313f29f8c9c120820c. Installed Altium defaults unknown.

## Integrated scenarios

Linux X11 disposable profile. Created ten extra child sheets on Power IO hierarchical via attached tool schema and standalone MCP. Moved Unit8 and Unit9 in the scratch project and updated manifest references to Input/Sensor.edasch and Output/Sensor.edasch. Confirmed distinct paths through project_get. Original ebae891 displayed these as two identical filenames. Ctrl+Alt+O did not open Project Documents. Two Page Ups over the root then double-clicking IO and root restored the entire sheet instead of the prior zoom. Additional copies include tagged routed Power IO, R01 seven-default project Assembly and R01e managed Tutorial.

- **N1/2.** Filtered to Sensor, source context Open All Schematic Documents. Progress reached 12, included hidden sheets, preserved filter, left PCB unopened. Cleared search, collapsed Source Documents and used Open All. PCB joined the tabs. Window listed nine, More Windows for overflow. Early build had missing type glyphs and overlapped the last tab with zoom. Rechecked SCH, JOB, PCB, BOM, DWF and CST badges and two complete rows beside zoom on a 1280×800 window. Activated PCB in Split Vertical and chose Output/Sensor.edasch. Pair and focus followed the documented exception.
- **N3.** Tested Project → Project Documents and Ctrl+Alt+O, including from a PCB, constraints and after closing the last sheet. Ctrl and Shift non-contiguous selection, deselect, Enter activated IO last. Combined *Sensor* with PCB, no rows, disabled OK. Switched to schematic and double-clicked Output/Sensor. Tab path unambiguous. Escape returned to previous view.
- **N4.** Root Page Up twice, switch to IO then root retained prior visual framing. Sequential wrap with Ctrl+Tab. Set last-active and single-click open. Apply, changed setting then Cancel. Restart, single clicks opened three tabs, Ctrl+Tab toggled previous two, reverse sequential Ctrl+Shift+Tab. A→C→B, Alt+Left twice, Alt+Right, branch D, Alt+Right stayed D. Middle button closed D and returned to C. No change in sheet project bytes or attached revision (sequence 0, no dirty documents).
- **N5.** On routed tagged Power IO with edited J1 and PCB text stroke via attached MCP, right-click open schematic while PCB active, Escape, Ctrl+S. Only sheet bytes changed, PCB remained dirty. Right-click closed job left sheet active, Ctrl+S left board dirty. PCB context Save wrote PCB. Changed both again, cancelled Ctrl+F4, File → Close Document discarded PCB, Projects context Close discarded sheet. Reopened via MCP with first saved REVISED value, no dirty documents. Fresh CLI ERC, DRC and ECO empty.
- **Owner check.** Edited project clearance and PCB rule name simultaneously on Tutorial. Window → Project [Constraints], Ctrl+S wrote only manifest. Ctrl+Shift+Tab reached sheet. PCB [Constraints] Ctrl+F4 Cancel retained edit, Ctrl+S left only PCB dirty with unchanged disk bytes. Ctrl+F4 closed view. Activated PCB to save board. Chooser showed one Settings member. On separate two-drawing copy, replaced open drawing through MCP documentation_set. Sheet became active, old drawing no longer in Window, Alt+Left and Ctrl+S left replacement and manifest dirty. Save All, reopened and read replacement UUID and untouched other drawing UUID.

## Implementation challenge

Initial ec0a47da on ebae891. Reviewer requested changes. I1 minor N1/N4 Restore page defaults did not reset the controls. I2 major N1/N5 inactive peer close retained wrong schematic camera with PCB focused. Test external removal too.

Independent approval by r02b1_review on f2e3ad4087122fa1c74e9df2e8847fed4762a331. Five independent checks passed including I1 headless page defaults, I2 exact camera and history after Ctrl+F4, 14-view navigation and filtering, drawing identity and zoom, draft cancellation and stale save with disk checks. Regression coverage also includes external removal and inactive close. Architect reset both pages through actual Preferences and confirmed stored values. Repeated root custom zoom, IO → PCB, vertical split, IO Ctrl+F4. PCB active and root visible at prior zoom. MCP revision still zero. SHA-256 matched every original native file in Sheets.

Accepted 2026-12-21. Pinned fmt, locked workspace build, tests (856 passed, 20 ignored), all-target Clippy denying warnings, MCP and desktop smoke, parity and Windows GNU all-target compile passed. No native Windows or macOS. Automated coverage supplements the desktop routes listed above. Not every menu and shortcut combination, click mode and settings subgroup was manually repeated. No PCB interchange changes.

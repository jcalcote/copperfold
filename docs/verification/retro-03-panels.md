# R03a · Panel layout review

2026-12-21 · baseline a743ef2 · [contract](../specs/retro-03-panels.md) · W11 W14 ENV-001

## Design review

Draft e69e2d56. Independent public documentation inventory and coverage review requested. No implementation authorized before design acceptance.

Architect checked the public Working with Panels chapter, System View and Transparency, plus static frames for pop-out mode, tab insertion, tiling and layout controls. The static images alone do not show drag thresholds, transitions or operating-system behavior. The original W11 explicitly left native floating windows and tiling open. Tagged and current panel_groups.rs support two side groups. Current floating_panel uses one in-window tool. The startup defaults, shared window policy, Projects owner switches, free editor, Messages, library and Storage Manager hosts and settings migration all need coverage.

Independent reviewer requested changes on e69e2d56 after checking public panel and editor navigation, child shortcuts, QuickNav, preferences and the historical and present implementations. Architect rechecked linked sources including the editor-specific menu illustration and Transparency settings. References and test cases are in the corresponding [contract amendments](../specs/retro-03-panels.md). Recheck requested at 9573591f.

| Finding | Counterexample | Resolution |
| --- | --- | --- |
| D1 major | Other hosts such as Messages and library panels escaped the initial inventory. | Pin context, commands, defaults and reveal paths including shared tools. |
| D2 major | F11 only revealed Properties. Focus and sibling controls could capture document shortcuts. | Explicit toggle, focus, text field and modal cases and shortcut owners. |
| D3 major | Recalling a layout could recreate closed tabs. | R02 alone selects the startup set. Persist geometry independently. |
| D4 major | Automatic rearrangement could replace a named choice. | Independent snapshot types, migration, cancellation and damage tests. |
| D5 major | A nested branch had no defined pin, close or movement scope. | Define gesture targets, hosts, conflicting permissions and topology restoration. |
| D6 major | A hidden native child could intercept design gestures or reappear on application focus. | Explicit manual and automatic visibility, command pause and input tests. |
| D7 minor | Historical walkthroughs include unrelated PCB exercises. | Scope the historical tests and record tutorial and illustration references separately. |

Architect baseline failure at a743ef2. Isolated Linux X11 2200×1200 with KWin, tagged Power IO routed copy, clean profile. Projects and Navigator initially docked left, Components on right border. Clicking Projects Float caused an egui debug assertion in widget_rect.rs. The schematic member row changed from background to middle layer in one frame. Require a repeated Float → Dock test with project tree rows and preserved editor state. Log under target/retro/panels/baseline-crash.log.

Recheck of 9573591f resolved D2–7 but D1 still limited Navigator to schematics. Architect checked the linked Navigator chapter and PCB and schematic menus. Added PCB access through both menus and context switch coverage. Independent design approval 8589ba1533f2e43d648953a3d39ba39127d5d4df on 2026-12-21. Implementation in progress.

## Integrated testing before review

Initial shared build. On KWin Projects floated, moved outside the frame, hid and returned with F4. Repeated XTranslateCoordinates revealed the restored native window oscillating between (137,360) and (0,0) under the same XID. The Dock button could not reliably be clicked. Several glyphs were missing. Older preset with both sides collapsed opened on the correct document without adding a PCB tab. F11, F12 and Shift+F12 showed the right tools, but after a second F11 hid Properties, hovering Projects then leaving the edge sometimes kept Projects open. The menus checked inactive tabs. Returned all findings for correction. Retest required.

### Initial integration results

After the geometry correction, an independent desktop exercise under KWin repeated Projects Float, caption drag outside the editor, F4 twice, Dock. All twelve position samples after restoration were (115,381), the last placement. F11 twice followed by Projects hover and leave retracted it. Click and leave kept the popup open. Pinned it and used F12 and Shift+F12. Dragged Projects to split above SCH List and moved that tiled group via the caption to top then bottom. Floated Properties from the right popup, docked left and used Ctrl over the right edge to force a float. Clean exit.

At 49d44f50 the saved group and floating Properties reopened at (1669,437), 360×500. Caption double-click maximized to 2200×1200 and restored exactly. Shift+F5 alternated native focus between the document and Properties. Painted triangles appeared. View → Desktop Layouts → Save Layout As → bench, Restore Default and recall reproduced the group and float. The saved entries compared equal. With five owners, floating Projects survived switching owners. After Dock, opened a PCB via the inactive project's tree. Accessed Navigator via both panel menus in PCB and used F12 and Shift+F12 for PCB queries.

On a routed Power IO copy with a new profile, changed Autosave desktop, Animate popups and UI.DisableFractalMode in Preferences → System → View. Cancel and reopen restored initial settings. Followed the linked tutorial's panel steps with File → New → Project, local empty Multivibrator, right-click project → Add New to Project → Schematic. The original document kept focus until clicking the new sheet tab. F11 showed A4 landscape, visible grid and 0.50 mm snap. Ctrl+S then Return saved Sheet1.edasch and the manifest listed both libraries. Compared the original Power IO design files byte for byte. Physical monitor transitions and other platforms remain unverified.

With bench loaded and Properties outside the editor, opened Components from the status panel list. Reviewed the generic 0603 resistor, chose Place, pressed Space then Tab. The floating panel reported paused placement, R2 at 90 degrees. Set the value to 2k2, clicked Resume, placed on the sheet and pressed Esc. Independent MCP readback found R2 at 2k2 in revision 1. Ctrl+Z removed it and all dirty flags at revision 2.

### Implementation review · 49d44f50

Held pending combined corrections. Independent Xvfb/KWin runs covered legacy startup, native floats, tiling, shortcuts, cross-window cancellation and offscreen recovery. Existing Power IO files compared equal. Evidence in target/retro/panel-review.

| ID | Reproduction and action |
| --- | --- |
| I1 major PA1 | Create ActiveBOM, save and press F11. Properties was unavailable despite existing BOM controls. Restore availability. |
| I2 major PA1/6 | Type in Copy1 floating SCH Filter, switch to Multi and undo in the empty query. Copy1 text appeared. Separate widget edit buffers by owning session. |
| I3 major PA6 | Hide Storage Manager with F4, focus canvas. Storage retained F5 and blocked Net Color Override. Require actual keyboard ownership. |
| I4 minor PA5 | A future-version automatic snapshot masked a valid explicit bench preset. Fall back to the explicit preset and preserve original bytes. |
| A5 PA6 | Recheck dismissal of diagnostic markers on closing Messages after removal of its previous close control. |

### Correction batch · fe1c7f88

Independent KWin retest cleared I1–4 and A5. Implementer confirmed with the same copied project IDs that Undo in Multi left an empty query, then returning to Copy1 recovered abc. ActiveBOM Properties revealed, hid and reopened. Independent checks also exercised hidden Storage Manager F5, clearing markers and malformed autosave. On the architect's separate profile, injected a future-version automatic row into an otherwise valid tagged bench. Startup showed the explicit preset plus a repair warning. Closing reported the unsaved layout, and the damaged file remained byte-identical. Repeated outside-window drag and F4 with twelve stable post-restore samples.

A6 major PA3. F12 then Shift+F12 caused overflow on the left. The scrollbar painted across the label and took over lower-half clicks and drags. On 2200×1200 y974 missed where y969 worked. Independent 1440×900 run reproduced at y828 against y818. Require disjoint pointer targets including popup edges. Related document scrollbar work stays in R03b.

### Acceptance · 2026-12-21 · b35110cdb9faba2f499bd92db6d0d657e9a97f69

A6 fixed. On Linux KWin/Xvfb the architect clicked SCH Filter at y971 and dragged SCH List from that lower edge into a separate tile over SCH Filter. The scrollbar stayed clear. The implementer exercised a lower-edge drag into a floating window and 13 focused tests. Independent 1440×900 retest approved both axes, separate labels and scrollbar targets, hover dismissal, click persistence and nine focused tests. Current Power IO fixture bytes stayed unchanged.

Accepted locally against 8589ba15. One combined run passed formatting, locked workspace build, all-target Clippy with warnings denied, workspace tests (1,004 passed, 20 ignored), desktop and MCP smoke, parity generation and Windows GNU check. Logs under target/retro/panelsA, interaction evidence under target/retro/{panels-build,panel-review,panels}. Windows runtime, macOS and physical monitor changes remain unverified.

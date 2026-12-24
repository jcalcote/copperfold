# R03a · Arrange a working desktop

Draft for the [0.1.0 retrospective](../plans/retro-0.1.0.md), W11/W14, ENV-001. Prepared 2026-12-21 against a743ef2. Architect owns the [review record](../verification/retro-03-panels.md). Applies to the [design environment](design-environment.md), including panels added after the historical release.

## Starting point

The historical tasks Reclaim the canvas and Arrange and restore a desktop require a designer to rearrange tools around a live editor and retrieve that arrangement on a subsequent workday. Current panel_groups.rs keeps two side lists and a single in-canvas float. layouts.rs keeps named settings per user. Preserve old presets, context-specific tools, document splits and the native project session. A second float, mixed tiled and tabbed tools, and reloading the arrangement on a smaller screen must all work together.

## Reference inventory

Public guidance checked 2026-12-21. Interaction details beyond the sources below are provisional. No comparison with an installed product.

| ID | Source | Requirement and coverage |
| --- | --- | --- |
| PA1 | [Working with Panels, access and modes][panels] | Select or reveal a panel from the status bar or View menu. The active editor determines availability. Cloud-only data has no local counterpart. |
| PA2 | [Docked and popup modes][panels], [System, View][system] | Configure allowed axes, use all four borders, pin or temporarily reveal a panel and control animation. |
| PA3 | [Grouping, moving and closing][panels] | Distinguish tab, name and caption targets. Create tabbed and fractal groups, retile, close and restore. |
| PA4 | [Floating and maximizing][panels], [System, Transparency][system] | Independent desktop windows, attraction, Ctrl override, F4, activation and transparency. |
| PA5 | [Resetting, saving and loading][panels], [System, View][system] | Autosave and portable layouts. Copperfold writes its own versioned layout. Users cannot load proprietary TLT settings. |
| PA6 | [Environment][env] | Preserve the editor, commands and context while arranging tools. Document windows belong to R03b and shared preference controls to R03c. |

The tagged W11 [panel exercise](../verification/panel-workspace/README.md) and [paired editor exercise](../verification/paired-editors/README.md) establish tab movement, two docks and named layouts. Repeat those steps and close the explicit W11 native float and tiling gaps. Inspect the [popup illustration][pop], [tab grouping][tabs], [fractal grouping][tiles] and [System View layout controls][layout]. Static illustrations show orientation and control placement. They do not establish timing or defaults for undocumented tools.

## Requirements

- PA1. Keep a single identity per tool across all containers. Inventory every panel, including Messages, Storage Manager and Differences, with its eligible contexts and command routes. Keep task dialogs and editors out of the panel list. Both View → Panels and the lower-right Panels button check visible entries, bring an inactive tab or popup forward, and restore closed or hidden floats. View → Status Bar recovers a hidden button. Changing editor must preserve latent tab positions and active choices without displaying stale project content.
- PA2. Caption and tab context menus offer Allow Dock with independent horizontal and vertical settings. Disable the control for an already occupied axis. Respect restrictions during targeting. Dock above or below the editor inside the menu and status bounds or to either side. Inherit the occupied edge's mode. Show the changed pin and edge buttons. Hover reveals until leave, click opens immediately and latches until outside click. Child menus must remain usable. Provide System → View popup and hide delays, animation switch and speed with live effect after Apply. With animation off, use immediate transitions. Resize and reclaim space without covering command controls.
- PA3. Drag a tab, caption name or popup button to move one. Drag the caption background to move its group. Center targets shade the whole target and show an insertion marker. Allow precise tab reorder and selection through tabs and the header dropdown, including overflow. With UI.DisableFractalMode off, directional targets shade just the corresponding side. Support nested splits with draggable boundaries, active child selection, tabbing within tiles, extraction and collapsing empty nodes. With the option on, suppress creation without destroying an existing layout. Context Close from tab or caption and caption × close the group. Restoring its individual members recreates prior placement and order even after a partial reopen. Closing a panel never closes a document.
- PA4. Support simultaneous movable and resizable floating groups outside the editor. Install Projects and Navigator tabbed on the left and Components in popup mode on the right as documented under Accessing Panels. Preserve existing user configurations. A never-placed panel without a default opens floating. Snap to other floats and desktop edges. Ctrl suppresses snapping, docking and grouping during move. Maximize or Restore via caption or tab applies to the entire floating tree. Double-click the caption to toggle the same state. F4 hides and restores the floating set only. System → View can temporarily hide floats when another application takes focus. Switching between Copperfold windows must preserve them. System → Transparency supports interactive fading and proximity-based levels and distance. Document platform limitations explicitly. Avoid invisible input traps. Check actual visibility and hit targets.
- PA5. Under System → View → Desktop expose Autosave desktop, Load, Save and Reset. Preserve named layouts. Persist window geometry, open toolbar and panel states, order, active tabs, sizes, positions, popup modes, float bounds and dock permissions. Distinguish temporary hiding from explicit closure. Autosave at clean exit if enabled. Disabling it preserves the last persisted choice. Validate the entire candidate before switching. Reject invalid dimensions, duplicates, malformed or unsupported layouts with actionable errors. Migrate older presets, clamp inaccessible geometry to usable displays, keep other named layouts intact during concurrent saves and protect previous bytes on failure. Reset restores installed defaults without deleting presets. File cancellation changes nothing.
- PA6. Escape or interrupted dragging restores the prior arrangement. Never duplicate a panel, lose an editor command or mutate the project while arranging. Layout changes are user preferences outside design undo, CLI, MCP, fabrication and project history. Check dirty state, revision, selections, focus, shortcut ownership and independent session identity before and after.

## Derived exercises

Use disposable Power IO copies, isolated settings, a pre-change named preset and two simultaneous desktops. Record actual platforms, untested routes and each independent result. Match pointer targets to the public illustrations. Check alternate entry paths separately.

| IDs | Interaction | Result and recovery |
| --- | --- | --- |
| PA1, PA2 | Hide the status bar, reveal Projects from View, restore the bar, unpin, hover, click and move away, then click outside. Change delays and repeat. Try each border, block one axis and retry. | Assert canvas bounds, hit tests and menu checks. Switch schematic to board and back with contextual tabs hidden. |
| PA3 | Group Components with Projects. Reorder tabs, split Properties alongside and another tool beneath it, resize and activate via dropdown. Move a group, extract one member and cancel another drag. Repeat with fractal creation disabled. | Verify group topology and order. Close via each entry, reopen in reverse order and compare locations. |
| PA4 | Float two panels, move near each other with and without Ctrl, maximize a grouped child, restore, F4 twice and switch applications. Start and cancel placement near a float with transparency enabled. | Check native bounds, focus, opacity, inputs, docked visibility and recoverability. Include secondary display or mark outstanding. |
| PA5, PA6 | Save, reset, reload and restart with autosave on and off. Try older, truncated, duplicate and offscreen layouts. Interrupt a write. Repeat with two instances saving distinct presets. | Compare restored tree, previous bytes after failures, retained presets, active unsaved edit and subsequent undo. Reopen project and compare on-disk design separately. |

[panels]: https://www.altium.com/documentation/altium-designer/working-with-panels
[system]: https://www.altium.com/documentation/altium-designer/preferences/system
[env]: https://www.altium.com/documentation/altium-designer/design-environment
[pop]: https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/PopUp_Mode_static.webp
[tabs]: https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/Panels_TabbedGroupingEx_18_0_static.webp
[tiles]: https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/Panels_FractalGroupingEx_18_0_static.webp
[layout]: https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/SystemView_Layouts.webp

## Binding clarifications after independent review · 2026-12-21

These decisions take precedence over the summary above. Public sources read on this date. Initial locations beyond the documented three, timing, file conventions and details of recovery are engineering choices.

### D1 · PA1 and PA6 inventory

Use [QuickNav](https://www.altium.com/documentation/altium-designer/quicknav/panels), [Elements](https://www.altium.com/documentation/altium-designer/design-environment-elements) and the [PCB and schematic menus](https://files.doc.altium.com/sites/default/files/wiki_attachments/323289/Panels_PCBSCH_AD24_9.webp). Both panel menus use one catalog. An ordinary menu choice always brings the tool forward. A producer explicitly opening a panel must find the same instance even when hidden, tiled or floating. Merely updating passive data must not steal focus. Include these tools in layout round trips.

| Panels | Availability within an open owner | Initial placement and reveals |
| --- | --- | --- |
| Projects, Messages, Storage Manager, Differences | Global, including empty tab strip. Keep valid context or show an empty state. | Projects active left. Messages bottom on report. Storage and Differences initially closed, float on first access, including history or comparison. Legacy history is a Storage Manager mode. Show Physical Differences launches comparison. |
| Properties | Active editor with supported properties, document or selection. | Right popup. Double-click and explicit property requests reveal. |
| Components, Design Reuse | SCH and PCB menus per illustration. Maintain existing placement constraints, explain when the command needs a schematic. | Components right popup, Reuse initially closed in same stack. Reveal on existing placement or reuse commands. |
| [Navigator](https://www.altium.com/documentation/altium-designer/sch-pcb/navigator-panel) | Schematic and PCB. | Group left. Reveal for hierarchy. Verify both menus on PCB and switching editors with Navigator active. Require one current hierarchy without stale owners. R03d covers cross navigation. |
| SCH Filter, SCH List, Simulation Dashboard | Schematic. | Filters/lists closed there, simulation initially closed floating. Reveal on query or simulation command respectively. |
| PCB, PCB Filter, PCB List, PCB Rules and Violations, View Configuration | PCB. | PCB left, queries and violations closed there, View on right. Reveal requested panel on existing inspection, rule or configuration commands. |
| SCH Library, PCB Library | Corresponding project library editor only. | Left, visible on first use. Preserve library selection and authoring controls. |

Activation changes eligibility without altering stored order. A hidden schematic group must not supply PCB actions. Switch owners and back, including an inactive owner with dirty edits. In free document mode expose the existing free workspace's storage and comparison functions and only tools backed by that workspace. Do not attach to the previously focused project. The no-project launcher, dedicated task dialogs, separate Draftsman editor and restricted recovery view keep their own scopes. Hosted-only catalog entries and specialist panels absent from Copperfold stay with their features. R03d owns missing library queries and free editor selection capabilities. Preserve shared window policy in surface.rs.

### D2 · PA1, PA4 and PA6 keyboard checks

[General](https://www.altium.com/documentation/altium-designer/shortcut-keys), [schematic](https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors) and [PCB](https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors). Shift+F5 alternates document and last eligible panel focus, including a float. With no prior target choose a visible panel if possible. F11 Properties, F12 active Filter and Shift+F12 active List toggle individually. First press reveals a hidden, inactive or retracted tab. Repeat hides just that tool, picks an eligible sibling and returns focus to the document. Test pinned, latched, inactive and floating states. F4 alone toggles floats. Ctrl+F4 closes the document. Ctrl+Shift+F4 must not trigger either. Consume exact chords once, respect modal and text entry ownership. Exercise object double-click, Tab to edit during placement, field traversal, Resume and Esc. Preserve existing shortcuts. R03c audits F1 and message navigation, R03d covers library Filter/List and P,P, R10 covers L, Ctrl+D and O,D with routing L in R11.

### D3 and D4 · PA5 and PA6 persistence

System View distinguishes Autosave desktop from Restore open documents and window choice. R02 startup, explicit arguments and Ctrl bypass decide which documents exist. Layouts cannot open, close, replace, save or discard any of them. Keep split intent and fraction dormant until compatible visible peers exist. Test blank startup, restoration off, absent peer, another project and dirty free editor. R03b owns remembered window per document kind.

Use separate automatic, named and file snapshots. Automatic save defaults on. Restore the last enabled automatic snapshot if valid, otherwise the last explicitly chosen layout or installed default. Explicit recall or reset supersedes older automatic state. Disabling automatic saving preserves the explicit choice. Save Layout As saves a named copy and selects it. Confirm replacement. Rearranging and quitting never updates the saved copy. Preserve View → Desktop Layouts recall and Restore Default. System → View → Desktop Load, Save and Reset target a portable Copperfold layout, current snapshot and factory arrangement respectively. Preview changes in preferences must roll back on Cancel unless already applied. An explicit file export is immediate. Protect project files, the settings library, aliases and non-layout files. Confirm overwrite, validate before atomic replacement and preserve prior bytes on failure. Report malformed startup settings without overwriting the damaged library on exit. Test named bench, autosave on/off, reset, failed write and restart. Read tagged settings with absent groups, split or Reuse, old single float in its original group, Messages and status flags. Ensure exactly one membership and sensible defaults for newly added tools.

### D5 and D6 · PA2–4 and PA6 interaction boundaries

Each edge or native window hosts a tree of tab stacks. Bottom tabs, vertical side buttons, horizontal top/bottom buttons. Group close and pin affect the whole host including inactive tiled branches. Reopening individual tools restores their positions without reviving closed peers. Caption background drags the stack, including extraction from a tiled host. A grouped outer caption moves its subtree. A name, tab or popup button takes one tool. Retain Float and Dock as shortcuts for a single panel. Only allow docking where every moved member agrees. Center shows an insertion arrow, directional targets never do. Test close from an inactive branch, reopen in different order, extract and retab a stack, inherit popup mode, Ctrl over center and edge, native cross-window cancel and desktop-edge attraction. Update ownership between frames. On a fresh debug desktop click Projects Float with the source tree visible, interact, Dock and repeat. Require exactly one body per tool per frame and no widget-ID assertion, including reverse drag, menu and double-click paths.

[Transparency controls](https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/SystemTransparency_Options.webp). During an interactive command and when enabled, fade floats over the design according to configured levels and proximity. Fully faded surfaces cannot silently intercept placement. Preserve explicit F4 access and restore opaque controls for focused edits, Tab, pause, completion or cancellation. A gesture begun on a panel must never leak to the design. Manual F4 hiding survives switching apps. Reveal a single tool via Panels without reviving unrelated hidden windows. Native close affects its group only. Test child dialog focus, application switch, placement under a float, editing floating Properties, Resume, clipping, popup hover and high DPI on reduced bounds with four docks. Keep coordinates stable and release capture on cancellation. Record limitations of each window system separately.

### D7 · Exercise boundary

Follow the [project tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) through Projects access, creating a local schematic and revealing Properties for the sheet. Use the two linked historical exercises for panel access, tab arrangement, pinning, dimensions, layout restore and maintaining the paired view. Route geometry, probing and unrelated editor behavior stay with their owning tests. All additional arrangements above are derived exercises. A wider virtual display is not evidence of physical monitor transitions. Keep that check outstanding until exercised.

## PA3 and PA4 drag feedback correction · 2026-12-23

[Working with Panels][panels] describes shaded targets, directional icons, insertion arrows and Ctrl suspension. Retain the existing name, caption background and individual tab distinction. During a drag, show the available workspace edges, directional hints within a tile where there is room and a moving action label. The outer eight points and centered handles take priority over occupied docks. Inside that band, use the tile's outer quarters for splits, center to group and tab halves for precise insertion. Mark the insertion boundary. Preview the resulting tile after removing the source, including vacated docks and popup expansion. Float over empty canvas. Escape abandons the gesture. These thresholds and artwork are Copperfold choices.

On Linux without global window coordinates, float inside the main workspace by default. Keep the same pointer space for pickup, motion and release. The preview fits the frame to the workspace while the pointer can continue to the edge. To use another monitor, right-click the floating caption and choose **Move to Separate Window**. The compositor moves that whole window. Use **Float in Main Window** to regroup or rearrange tabs, or **Dock** for the selected panel. This is a platform substitution for continuous drag between native windows. Earlier layouts without the separate-window setting use the platform default. Native document windows keep their existing handoff. [Acceptance](../verification/visual.md#landing-feedback).

## Frame ownership · PA3 · 2026-12-23

[Grouping and moving panels][panels] describes tabbed groups and fractal groups of individual or tabbed panels. Copperfold represents each dock edge or floating host with a tree. A split has two children. A tab frame holds an ordered list of individual panels and an active member. A tab cannot contain a split or another tab frame. Projects, Navigator, PCB and Messages follow the same rules.

A destination panel ID locates the containing frame. Resolve it after extracting the source and collapsing empty branches. A center drop inserts peer tabs. A tab-strip drop sets their order. A directional drop replaces the target frame with a split whose children are the intact frame and the incoming group. Activating a different tab leaves adjacent frames visible. The preview names the frame for splits and the neighboring tab for insertion. Drag the caption background to move a group or its name or tab to extract one member. Preserve existing layout files.

Acceptance on routed Power IO under X11 and native Wayland: after batch DRC, add Projects as a peer in the bottom Messages frame, switch tabs, split that frame, then put Messages beside the left group and switch its tabs. Check all four split sides, latent tabs and JSON layout restoration in regression tests. [Results](../verification/visual.md#frame-ownership).

### Tab ownership by display mode

PA2–4 · 2026-12-23

[Working with Panels][panels] and the linked [popup](https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/PopUp_Mode.gif), [floating](https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/Floating.gif) and [docked](https://files.doc.altium.com/sites/default/files/wiki_attachments/323175/Verticallydocked_Horizontallydocked_panels1.webp) illustrations informed this correction. The duplicate was an expanded popup drawing an inner strip as well as its edge rail. There was no second persisted frame.

- A pinned application frame owns a bottom tab for every visible member, even when alone. This single-tab convention is an explicit project choice. In a split, each pinned tile retains its own strip.
- An unpinned frame owns a single edge rail. Expanded tiles reuse its buttons for switching, dragging and insertion feedback. They reserve no second tab row.
- A single detached panel has only its caption. It can dock into a frame but does not accept tabs or splits, including through its body to obscured targets. A detached group retains its frames across temporary visibility changes. Group tools before floating them together. The restriction on standalone receivers follows the author's decision. The reference does not establish a universal restriction on grouping floats.
- Existing serialized membership identifies detached groups. When upgrading an old layout with standalone Components, add the missing closed Manufacturer Part Search to the right dock instead of creating a group around Components.

Repeat the bottom Messages example pinned, auto-hidden, floating and re-docked. Check the insertion marker on the edge, hover retraction, click dismissal, rejected receiver and successful sibling insertion. [Results](../verification/visual.md#tab-ownership-by-display-mode).

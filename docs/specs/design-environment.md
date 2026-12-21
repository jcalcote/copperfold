# Desktop design environment

This is Copperfold’s interaction specification for the shared schematic and PCB desktop. On 2026-12-02 we reviewed the overview and all **22 direct topics** in Altium’s *Getting Familiar with the Altium Design Environment* chapter, following the subordinate selection, preferences, customization and project-management references where they affect local design work. The chapter defines how a designer finds a command, chooses its target, sees what it will do and returns to editing. Schematic wiring, PCB routing, ECO and fabrication each have additional editor-specific contracts in the [first-board workflow](ui.md). [Altium chapter and navigation tree][chapter]

## Everyday interaction contract

Each row describes a task a designer can try on a working copy of Power IO. “Observed” refers to a recorded Copperfold run. “Open” identifies an implementation or verification gap. The shell review used Copperfold revision `5a472d8`, the [desktop command handlers](../../apps/copperfold/src/desktop/ui.rs), the [panel groups](../../apps/copperfold/src/desktop/ui/panel_groups.rs) and the linked walkthroughs.

| Task | Documented target and acceptance check | Copperfold evidence or gap |
| --- | --- | --- |
| Find and repeat a placement tool | Switch between schematic and PCB. Menus and the Active Bar follow the editor. Hover a tool for its description. Hold a grouped tool for about one second, or right-click it, choose a sibling, then use the same button again. It should repeat the last choice. Quick Access provides document operations such as Open, Save, Save All, Undo and Redo. [Environment elements][elements] | The two editors show different Active Bar actions. Quick Access has Save, Save All, Undo and Redo. Open is in File. Wire/Junction/Net Label and Route/Un-Route have grouped icon faces. Both hold and right-click opened the schematic group, and a click repeated the last choice. [Paired editor evidence][paired] [Workspace walkthrough][walkthrough] |
| Reclaim the canvas | Unpin either dock. Hover an edge tab, move out, then click the same tab and move out again. The hover panel retracts on leaving. The clicked panel stays until a click away. Reopen an inactive group member from **Panels**. [Panel modes][panels] | Both edge groups and the two lifetimes were observed on Linux. Pinning both and then collapsing both recovered 432 px at 1280 × 800. Inspecting a pop-out preserved board coordinates. [Workspace walkthrough][walkthrough] |
| Arrange and restore a desktop | Drag a tab to move one panel, or the group caption to move the group. Drop in the center to tab together or at a supported edge to tile. Float a panel on another monitor. Save a desktop layout, change it, reload it, then restore the default. [Grouping][panels] · [Desktop layouts][custom] | Panel tabs can be moved between the two edge groups and reordered within them. Named layouts restore group membership, order, width, pinning and the drawing split across restarts. Whole-group dragging, additional tiled groups and separate native floating windows remain open. [Paired editor evidence][paired] [Layout evidence](../verification/power-io-workflows/README.md#save-and-recall-a-desktop-panel-layout) |
| Open the intended drawing | Create or browse for a local project from File. In Projects, select a document entry, then open it by double-click or context-menu Open. Each open document has a tab. Use **Ctrl+F4** to close the active drawing and confirm the file still belongs to the project. Open Project also has Local and Recent locations. [Create][create] · [Open and close][open] | Copperfold has a native project picker. By default a single click activates an open member and focuses a closed one. Double-click or context-menu Open activates its tab. Use Project → Project Documents or Alt+Ctrl+O for a subset, and Window for open views. See [R02b1](retro-02-documents.md) for the dated references, shortcut order and preference defaults. Ctrl+F4 closes the active document. Schematic and PCB tabs offer Split Vertical, Split Horizontal and Merge All. Both panes have their own camera. Recent remains open. See W01 in the [matrix][matrix]. |
| Change project membership | Add an existing source document from the project’s context menu. Look for modified status on the project. Choose **Exclude from Project** in the removal prompt. The disk file survives, and an open member remains available as a free document. **Delete File** is a distinct destructive choice. Where missing-file management is enabled, reopening with a missing member identifies it in Projects and Messages and offers a replacement path. [Project creation][create] · [Document management][manage] | Named source, settings and library groups exist. Dirty markers identify modified members. Tree membership editing and missing-file resolution remain open. |
| Save the intended scope | With edits in two documents, use **Ctrl+S** in the active one. The other stays dirty. Focus the project entry and save the project definition separately. Save All writes outstanding edits. Close with two modified local documents and exercise per-document save/discard choices and cancellation. [Local save and modified-document decisions][save] | Ctrl+S saved the active PCB while the schematic remained dirty. Cancel and Discard were exercised on the sheet. A multi-document project close saved only the checked PCB. [Linux evidence][selection-run] Preserve the accepted [native save and history contract](native-files.md). |
| Move around without losing the work area | Zoom at an off-center feature with Ctrl+wheel, pan by holding the right button and dragging, and use the View commands. Exercise Fit Document, Fit All Objects, Selected Objects and Zoom Last as distinct operations. Open the zoom menu with **Z** and the jump menu with **J**. Jump to a schematic designator or PCB coordinate. [Navigation][nav] | Cursor-anchored zoom via the controls, Fit and independent editor views were observed. A later Linux run verified plain and Shift wheel pan, Ctrl+wheel zoom and middle-button drag zoom. Z now fits a selection and restores the previous view. J finds a designator, pad or physical coordinate. Additional menu destinations remain open. [Sheet and mouse walkthrough](../verification/sheet-options/README.md) [Zoom walkthrough](../verification/desktop-zoom-2026-11-30.md) |
| Select exactly the intended objects | Click an object to see handles. Shift-click to add or remove one object. Start a drag in empty space. Left-to-right gives a blue enclosure and selects wholly enclosed objects. Right-to-left gives a green crossing rectangle and includes touched objects. Repeat with a type disabled in the selection filter. The filter alone must select nothing. [Selection][select] · [Selection filter][filter] | Single-object editing and choosing either copper track at a crossing were observed. Board Properties has type filters. Both editors implement Shift-click and directional boxes. Schematic filters cover components, wires, junctions and net labels. [Power IO evidence][selection-run] [Crossing walkthrough][walkthrough] |
| Inspect or edit a selection | With nothing selected, inspect document Properties. Select an object for its properties. Double-click it or use **F11** to open Properties. With multiple objects selected, change a common property and check which objects changed. For a larger set, choose a seed with Find Similar Objects, inspect the matched set, then edit. Keep masking and clearing a filter distinguishable from modifying design data. [Overview][chapter] · [Multiple-object editing][multi] · [Find Similar Objects][similar] · [Queries][queries] | Properties already changes with a board, track or live routing operation. Power IO exercises individual component edits. Double-click and F11 reveal Properties. Component sets share a value field and track sets share a width field. Mixed types show counts. Find Similar Objects now matches schematic components and PCB tracks by three attributes. List panels, child text selection and general query expressions remain open. |
| Stay oriented during a command | Begin schematic placement or PCB routing. Look for the crosshair and current prompt. Place a point, press Tab, change an applicable property, resume in the design space, then right-click to finish or back out at the documented stage. Check a right-button drag separately as pan. **Shift+F1** during a command lists valid actions for that stage. Escape dismisses that list and returns to the operation. **F1** targets help for the item under the pointer. [Placement][chapter] · [Status and Properties][elements] · [Shortcuts][keys] | Tab, an editable Properties panel and Resume have Linux evidence for supported tools. Schematic placement can resume at its paused canvas point. Wiring shows a snap marker and the last anchor. PCB routing and sliding display the net, layer, width and conflict mode. Shift+F1 opens help for the current gesture. [Paired editor evidence][paired] Check wire and route termination against their editor pages. [Workspace walkthrough][walkthrough] |
| Use keyboard commands in context | A chord such as Ctrl+W is a single action. A menu accelerator sequence is entered one key at a time. Resolve shortcuts in the active editor and current command stage. Check typing a designator in Properties, then returning focus to the canvas. Ctrl-clicking a command in Altium opens its shortcut editor. [Shortcut conventions][keys] · [Schematic keys][schkeys] · [PCB keys][pcbkeys] | Copperfold has individual editor shortcuts, including Ctrl+W and PCB layer controls. Menu accelerators, editable bindings and comprehensive stage-by-stage shortcut coverage are open. |
| Return from a finding to its cause | Validate or run DRC, open Messages, then double-click a located finding. Check the active document, view center and implicated object. Distinguish report rows from interactive help and status prompts. [Messages][elements] · [Panel directory][directory] | The first-board walkthrough located a finding and reported a clean rerun. Precise highlighting across finding types is still tracked under W04 and W09. [Workflow matrix][matrix] |
| Set a preference at the right scope | Open Preferences from the upper-right control, choose an editor category and change a setting across projects. Open Project Options separately for project-specific settings. Check that a sheet grid saved with the document survives changing unrelated user preferences. [Preferences][prefs] · [Project options][options] | The Preferences gear opens persistent wheel bindings and new-sheet defaults. The current schematic has its own Document Options. Named desktop layouts are stored per user. A general Project Options dialog remains open. [Preferences walkthrough](../verification/sheet-options/README.md) The documented defaults and customization options should be checked for each implemented gesture. |

## Coverage beyond the local board

The following topics also belong to this chapter. They define later workflows and give us a place to look when those workflows enter scope.

| Topic family | What a later specification should cover |
| --- | --- |
| Identity, Workspace and project history | The signed-in user and active Workspace have distinct controls. Opening a Workspace project yields a local working copy. The Project History timeline presents project events such as commits and releases. Copperfold’s local document backups and session undo history have separate purposes. [Sign-in][signin] · [Workspace access][workspace] · [Project history][history] |
| Reviews and collaboration | Sharing a live design and sharing a point-in-time snapshot grant different access. Comments can attach a discussion to a location, support replies and resolution, and appear as tasks. Requirements can be placed and verified. Collaborator indicators expose editing status and conflict prevention under documented prerequisites. [Sharing][share] · [Comments][comments] · [Requirements][requirements] · [Collaborators][collab] |
| Variants | On a common base design, distinguish fitted parts, parameter variations, unfitted parts and alternate components. Follow the active variant into the drawing and outputs. The dialog and document-based Variant Manager have configuration-dependent entry points. [Design variants][variants] · [Variant Manager][variantmgr] |
| Managed processes and solutions | Tasklist presents assigned workflow activities, including part requests, reviews and project creation. Opening a Renesas 365 solution and pulling system-design data into hardware requires the corresponding connected environment. [Process workflows][process] · [Renesas solutions][renesas] |
| Advanced environment and specialist panels | The advanced branch covers preferences, project options, templates, Design Insight, query language, external VCS, packaging, tool interchange, customization, path support and scripting. QuickNav indexes panels by editor and purpose. Use the relevant panel page and editor shortcut table when specifying a supported tool. [Advanced topics][advanced] · [Panel directory][directory] · [Shortcut index][keys] |

## Document focus, selection and Properties acceptance

The Power IO walkthrough on 2026-12-03 exercised the following interaction contract. [Linux results][selection-run]

1. Open Power IO, focus the PCB entry while the schematic is active, then double-click to open the PCB. Verify the command target at each step, including after closing and reopening a tab.
2. In the schematic, put one part wholly inside a box and let the box clip a second. Reverse the drag direction, then Shift-click to remove one member. Repeat on the PCB with tracks excluded. Record the selected identities, visible handles and Properties target.
3. With Properties closed, double-click a single part to edit it. Modify one schematic property and one PCB object, save the active document, then close the project. Verify the dirty markers, close choices and resulting files on reopen.

Record the observed results in W01, W02, W07, W11 and W14 as appropriate. Route geometry, connectivity, ECO execution and output correctness have their own [workflow checks][matrix].

[chapter]: https://www.altium.com/documentation/altium-designer/design-environment
[elements]: https://www.altium.com/documentation/altium-designer/design-environment-elements
[panels]: https://www.altium.com/documentation/altium-designer/working-with-panels
[custom]: https://www.altium.com/documentation/altium-designer/configuration-customization
[create]: https://www.altium.com/documentation/altium-designer/creating-projects-documents
[open]: https://www.altium.com/documentation/altium-designer/opening-projects-documents
[manage]: https://www.altium.com/documentation/altium-designer/managing-project-documents
[save]: https://www.altium.com/documentation/altium-designer/saving-projects-documents
[nav]: https://www.altium.com/documentation/altium-designer/navigating-document
[select]: https://www.altium.com/documentation/altium-designer/design-object-selection
[filter]: https://www.altium.com/documentation/altium-designer/selection-filter
[multi]: https://www.altium.com/documentation/altium-designer/editing-multiple-design-objects
[similar]: https://www.altium.com/documentation/altium-designer/find-similar-objects-tools
[queries]: https://www.altium.com/documentation/altium-designer/using-queries
[keys]: https://www.altium.com/documentation/altium-designer/shortcut-keys
[directory]: https://www.altium.com/documentation/altium-designer/quicknav/panels
[prefs]: https://www.altium.com/documentation/altium-designer/preferences
[options]: https://www.altium.com/documentation/altium-designer/accessing-defining-managing-project-options
[signin]: https://www.altium.com/documentation/altium-designer/signing-in-altium-account
[workspace]: https://www.altium.com/documentation/altium-designer/workspace-access
[history]: https://www.altium.com/documentation/altium-designer/project-history
[share]: https://www.altium.com/documentation/altium-designer/sharing-design
[comments]: https://www.altium.com/documentation/altium-designer/document-commenting
[requirements]: https://www.altium.com/documentation/altium-designer/requirements
[collab]: https://www.altium.com/documentation/altium-designer/collaborators-visualization-conflict-prevention
[variants]: https://www.altium.com/documentation/altium-designer/design-variants
[variantmgr]: https://www.altium.com/documentation/altium-designer/variant-manager
[process]: https://www.altium.com/documentation/altium-designer/interactive-process-workflows
[renesas]: https://www.altium.com/documentation/altium-designer/working-renesas-365-solutions
[advanced]: https://www.altium.com/documentation/altium-designer/advanced-design-environment-topics
[walkthrough]: ../verification/panel-workspace/README.md
[matrix]: workflow-matrix.md
[schkeys]: https://www.altium.com/documentation/altium-designer/shortcut-keys/schematic-editors
[pcbkeys]: https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors

[selection-run]: ../verification/document-selection/README.md

## Expression filters

PCB Filter and SCH Filter are dockable editor panels. Apply replaces the selection with matching editable objects. List Matches opens the corresponding list scoped to the selection. Zoom to matches, Query Helper examples, net and component pickers, a 32-entry expression history and personal favorites support repeated inspections. Entering an invalid expression retains the previous selection and shows the diagnostic. Histories and favorites are separate for each editor domain. These commands evaluate the current document snapshot through the shared engine. The MCP tool `eda.filter_objects` returns sorted IDs and the host revision.

The supported grammar includes parentheses, Not, And, Or, object-type and testpoint predicates, net/component membership, layer ownership and layer existence, quoted text comparisons, Like with * and ?, and AsMM/AsMils comparisons of track Width and drill HoleDiameter. SCH object kinds include Part, Wire, Junction and Net Label. Geometry masking, expression-based rule scoping, libraries and additional Altium query functions remain open.

References checked 2026-12-03. [Working with the Query Language](https://www.altium.com/documentation/altium-designer/query-language), [PCB Query Fields](https://www.altium.com/documentation/altium-designer/pcb/query-functions/fields), [PCB Attribute Checks](https://www.altium.com/documentation/altium-designer/pcb/query-functions/attribute-checks) and [Schematic Query Fields](https://www.altium.com/documentation/altium-designer/schematic/query-functions/fields).

## Component alignment

Edit → Align operates on a component-only selection in the current schematic or PCB. The dialog previews final reference coordinates and both displacements. Each axis can align the near or far body edge, align body centers to a selected reference, distribute at equal edge-to-edge intervals, snap origins to the active grid, or remain fixed. Distribution requires three components and keeps the two outer objects anchored. PCB bounds include transformed pads and footprint legend geometry. Schematic bounds follow the symbol body used by the editor. Top follows each editor’s screen orientation. Applying creates one undo transaction. Schematic alignment invokes connectivity-preserving moves. The PCB checkbox controls connected-track dragging. Any blocked move cancels the whole edit.

The checkpoint uses a reference designator chooser and a coordinate preview. Mixed primitives and clearance-constrained edge alignment remain open. Reference checked 2026-12-03. [PCB placement and editing](https://www.altium.com/documentation/altium-designer/pcb/placement-editing-techniques) and [schematic placement and editing](https://www.altium.com/documentation/altium-designer/schematic/placement-editing-techniques).

[paired]: ../verification/paired-editors/README.md

## Window policy

Reviewed 2026-12-19. [Main UI elements](https://www.altium.com/documentation/altium-designer/design-environment#main-ui-elements) identifies the active design space and contextual panels. [Elements of the environment](https://www.altium.com/documentation/altium-designer/design-environment-elements) describes panel modes. [Printed data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) describes the print dialog. [Draftsman](https://www.altium.com/documentation/altium-designer/draftsman) treats drawings as documents. Screenshots can establish placement and grouping. They cannot by themselves establish modality or dismissal. The following defaults are Copperfold decisions under [ADR 0073](../adr/0073-desktop-windows.md).

| Need | Reuse | Interaction |
| --- | --- | --- |
| Edit a persistent project document | Main document tabs | Switch editors, preserve selection, use document save and close. |
| Inspect or control the active design | Existing panel groups | Dock, collapse, pop out or float through the same panel controls. |
| Continue a task while inspecting or picking on the canvas | Modeless tool | Keep the canvas accessible. Use a movable constrained window with title and close control. |
| Configure or confirm one operation | Modal dialog | Center over a dimmed owner. Use the Form or Review size and shared heading. Close and Escape use cancellation. Preserve dirty-state prompts and let a nested popup handle Escape first. |

Use [surface.rs](../../apps/copperfold/src/desktop/surface.rs) for all floating windows and dialogs. Its construction test catches direct constructors. Use the shared native workspace host for detached design work. Avoid feature-specific window frameworks and title strips. In-canvas affordances and platform file choosers have separate roles. Slow previews must leave controls responsive and visibly report work in progress.

Draftsman opens in document tabs with docked Properties. New Document uses a modal dialog. Print uses the shared native workspace host. See [ADR 0074](../adr/0074-draftsman-editor.md).

[Opening projects and documents](https://www.altium.com/documentation/altium-designer/opening-projects-documents) and [System preferences](https://www.altium.com/documentation/altium-designer/preferences/system), reviewed 2026-12-19, establish independent design windows and multi-monitor placement. The Print screenshot does not establish modality. Copperfold uses one movable modeless Print window. Ctrl+P targets the active document. Pending output and unapplied job settings prevent replacement. Changing the project invalidates the snapshot. Reload resets settings and previews the active source. Finish output or resolve pending job configuration before leaving the project.

## Project document navigation · 2026-12-21

[Managing project documents](https://www.altium.com/documentation/altium-designer/managing-project-documents), [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys) and [System preferences](https://www.altium.com/documentation/altium-designer/preferences/system) inform [N1–5](retro-02-documents.md). Search Projects by relative path or type. A filled dot means open, the highlight marks the active editor, the outline identifies the focused member and an asterisk indicates changes. Right-clicking an open member activates it before showing its menu. A closed member can receive focus while Save on the main toolbar still addresses the active editor.

Source Documents and Settings offer Open All, including items hidden by search. In Open Project Documents, combine the filename mask with a type. Use Ctrl and Shift to select multiple rows. OK activates the last selected remaining member. Ctrl+Tab and Ctrl+Shift+Tab follow opening order by default. Alt+Left and Alt+Right retrace activations. System → View changes forward cycling, close behavior and middle-click closing. System → Projects Panel changes single-click behavior.

Each sheet retains its camera. A split still pairs a schematic with the PCB. Opening a different sheet from the PCB pane changes the schematic pane and transfers focus there. Project and PCB constraint tabs have separate drafts and save targets. The saved source appears once under Settings. Dialog views stay outside tab order. Library editors and project groups remain follow-on work under R02b and R02c.

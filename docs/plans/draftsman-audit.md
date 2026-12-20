# Draftsman reference audit

Reviewed 2026-12-19 for 0.9.0. This is an inventory of the current public Altium Designer Draftsman chapter, its view subpages, object index, shortcuts, preferences, linked project types and related workflow references. The links below record the scope. Historical versions, training videos, release notes and every incidental mention elsewhere are outside it. No licensed installation or output was used. A documented behavior is a target. Only the [workflow matrix](../specs/workflow-matrix.md#technical-documentation) records tested Copperfold behavior.

## Start with the user's task

Follow [Creating the PCB Drawing](https://www.altium.com/documentation/altium-designer/tutorial/pcb-drawing) as the walkthrough. Create a blank drawing from the project, check the source, select paper, place an assembly view, add fabrication and isometric views, dimensions, callouts, stack and BOM. Save, reopen, change the PCB and refresh. Print the current drawing and independently configure the release package using [the output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release). Compare the resulting pages, references, scale, sheet order and revision. The combined editor and print preview failed at the first step of this walkthrough.

| Public reference | Expected task | Copperfold 0.9 development and remaining differences |
|---|---|---|
| [Draftsman overview](https://www.altium.com/documentation/altium-designer/draftsman) | Work in the active document. Use File for Print and PDF export. | A tab per drawing, separate preview and active-document PDF. All drawings share one native job save and history boundary. Independent files, Save As, rename on disk and independent discard remain open. |
| [Document setup](https://www.altium.com/documentation/altium-designer/draftsman/setting-up) | Choose template, project and PCB. Edit General, Parameters and Page Options. Insert after the current sheet. Refresh from the named PCB. | Default blank A4, standard set or local template. One source per project. Title fields, variant, paper, insert/remove and explicit refresh exist. Missing layer-driven template expansion, grid/snap preferences, inherited sheet templates, full parameters, contiguous multi-sheet canvas and bookmarks. Properties uses sections and a sheet list. |
| [Placement and editing](https://www.altium.com/documentation/altium-designer/draftsman/placement-editing-techniques) | Place from the menu, Active Bar or context menu, position, click or Enter, repeat non-views, cancel. Edit a selected object. | The three paths share a command list. A frame previews the extent. Objects drag and support numeric edits. Missing true floating geometry, Tab before placement, rotation, copy/paste, multi-object edits, Format Painter and text search. |
| [Shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/draftsman-editor) | Select, modify, navigate and cancel with the editor focused. | Selection, Properties, Delete, undo/redo, Esc, PgUp/PgDn, Ctrl+wheel, right-drag and fit exist. Fit is one sheet. Full selection, grid, find, move, popup and interactive shortcuts remain open. Verify cursor anchoring and scrolling across platforms. |
| [Panel inventory](https://www.altium.com/documentation/altium-designer/quicknav/panels) and [preferences](https://www.altium.com/documentation/altium-designer/preferences/draftsman) | Use contextual panels and persistent per-primitive defaults. | Projects and Properties use the existing dock system. No Draftsman Bookmarks tree, Workspace comments or user-editable primitive default database. |
| [Document and sheet templates](https://www.altium.com/documentation/altium-designer/draftsman/creating-templates) | Reuse a document layout separately from sheet formatting. | Local document template only. No separate sheet library, managed revisions or Altium template reader. |
| [Print dialog and OutJob](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) | Direct Print uses separate defaults, General printer and range controls, paper, scale and preview. OutJob has Page Setup and destination mapping. | Inline CUPS queue/copies, All Pages or inclusive drawing range, independent preview. Windows uses a PDF viewer. Drawing prints use actual sheet sizes. No driver properties, printer management, EMF, project Default Prints, per-drawing job routing, print-region overlay, print grid or independent drawing paper/scale override. |
| [DXF interchange](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/autocad-dxf-import-export) | Import and export drawing geometry. | Open. PCB interchange does not establish drawing interchange. |

## Object coverage

Cross-check [QuickNav](https://www.altium.com/documentation/altium-designer/quicknav/draftsman-design-objects) against both the renderer and Place menu. A rendered primitive alone does not establish placement, editing or refresh parity.

| Public reference | Supported subset | Outstanding |
|---|---|---|
| [Views](https://www.altium.com/documentation/altium-designer/draftsman/views) | Linked PCB views, scale and captions | Full title controls and embedded arrays |
| [Board assembly](https://www.altium.com/documentation/altium-designer/draftsman/views/board-assembly) | Top and bottom, fitted variant data | Component-specific graphic sources, caption rules, hatching, display overrides and mechanical layer detail |
| [Board fabrication](https://www.altium.com/documentation/altium-designer/draftsman/views/board-fabrication) | Planar fabrication and profile | Full layer selection, styles and per-layer view generation |
| [Additional views](https://www.altium.com/documentation/altium-designer/draftsman/views/additional) | Section, detail, drill, isometric and stack | Arbitrary section planes, detail boundaries, component, region, realistic, counter-hole and via-type views. Verify stack and drill styling. |
| [Dimensions](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances) | Horizontal, vertical, aligned, radial, diametral, angular and ordinate with feature references | Replace default bounds and subsequent feature picking with the tutorial's highlighted geometry and sequential clicks. Add axis scales, precision, tolerance and formatting controls. |
| [Annotation](https://www.altium.com/documentation/altium-designer/draftsman/drawing-annotation) | Notes, leaders, balloons, center marks | General text, richer linked callouts, surface finish, datums, feature control frames and GD&T |
| [Tables](https://www.altium.com/documentation/altium-designer/draftsman/tables) | BOM, drill, custom, revision and variant tables, row ranges | Transmission line tables, interactive cell structure, linked splits and complete special strings |
| [Graphical tools](https://www.altium.com/documentation/altium-designer/draftsman/graphical-tools) | Generated artwork only | User-placed lines, rectangles, circles, arcs, regions and graphics |
| [Multi-board](https://www.altium.com/documentation/altium-designer/multi-board-design/manufacturing-drawing) and [harness](https://www.altium.com/documentation/altium-designer/harness-design/manufacturing-drawing) | PCB source only | Separate source documents, multi-board assembly and section views, harness wiring and layout views, wiring lists and connection tables |

## Follow-up order

1. Give drawings persistent identities, independent native documents and Save As with migration of existing books. Store output references separately. Verify save, discard, delete, undo and external edits with two open drawings.
2. Finish the tutorial's placement loop, including feature-first dimensions, grid and snapping, selection, rotation, sheet navigation and drawing primitives. Test both menu and pointer paths before adding more view types.
3. Expand display controls, templates, schedules and annotation coverage, then validate printed geometry and per-document output routing independently. Treat other project types as separate workflows.

## Small-window preview

DOC-001 · 2026-12-19 · Deferred beyond 0.9.0. At Fit, thin vertical lines can fade or disappear as the preview shrinks. On Linux X11, all four paper edges stayed visible on Power IO at 740 × 520, 740 × 700, 1080 × 720 and 1280 × 800. Zoom in or inspect the exported vector PDF when checking fine detail. Preview zoom does not change print scale.

To close this issue, compare horizontal and vertical line visibility at intermediate sizes and after resizing from full screen to minimum size. Verify the border, title block and fine wiring against the same PDF at high zoom. Preserve page dimensions and responsive background rendering.

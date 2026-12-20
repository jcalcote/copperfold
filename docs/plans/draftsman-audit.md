# Draftsman reference audit

Reviewed 2026-12-19 for 0.9.0. This is an inventory of the current public Altium Designer Draftsman chapter, its view subpages, object index, shortcuts, preferences, linked project types and related workflow references. The links below record the scope. Historical versions, training videos, release notes and every incidental mention elsewhere are outside it. No licensed installation or output was used. A documented behavior is a target. Only the [workflow matrix](../specs/workflow-matrix.md#technical-documentation) records tested Copperfold behavior.

**2026-12-20 update.** The chapter inventory and original dispositions below describe the pre-D12 build. For current coverage see the [D12–D17 results](../specs/workflow-matrix.md#draftsman-d12d17), [review](../verification/0.9.0-draftsman.md#d12d17-follow-up) and [remaining differences](../parity/documentation.md). DOC-004, 004a, 005, 007, 008, 010 and 013 are now partial. DOC-009 appearance controls beyond the existing captions and scale, and DOC-014 DXF, carry forward to D19.

## Start with the user's task

Follow [Creating the PCB Drawing](https://www.altium.com/documentation/altium-designer/tutorial/pcb-drawing) as the walkthrough. Create a blank drawing from the project, check the source, select paper, place an assembly view, add fabrication and isometric views, dimensions, callouts, stack and BOM. Save, reopen, change the PCB and refresh. Print the current drawing and independently configure the release package using [the output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release). Compare the resulting pages, references, scale, sheet order and revision. The combined editor and print preview failed at the first step of this walkthrough.

| Public reference | Expected task | Copperfold 0.9 development and remaining differences |
|---|---|---|
| [Draftsman overview](https://www.altium.com/documentation/altium-designer/draftsman) | Work in the active document. Use File for Print and PDF export. | A tab per drawing, separate preview and active-document PDF. All drawings share one native job save and history boundary. Independent files, Save As, rename on disk and independent discard remain open. |
| [Document setup](https://www.altium.com/documentation/altium-designer/draftsman/setting-up) | Choose template, project and PCB. Edit General, Parameters and Page Options. Insert after the current sheet. Refresh from the named PCB. | Default blank A4, standard set or local template. One source per project. Title fields, variant, paper, insert/remove and explicit refresh exist. Missing layer-driven template expansion, grid/snap preferences, inherited sheet templates, full parameters, contiguous multi-sheet canvas and bookmarks. Properties uses sections and a sheet list. |
| [Placement and editing](https://www.altium.com/documentation/altium-designer/draftsman/placement-editing-techniques) | Place from the menu, Active Bar or context menu, position, click or Enter, repeat non-views, cancel. Edit a selected object. | The three paths share a command list. A frame previews the extent. Objects drag and support numeric edits. Missing true floating geometry, Tab before placement, rotation, copy/paste, multi-object edits, Format Painter and text search. |
| [Shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/draftsman-editor) | Select, modify, navigate and cancel with the editor focused. | Selection, Properties, Delete, undo/redo, Esc, PgUp/PgDn, Ctrl+wheel, right-drag and fit exist. Fit is one sheet. Full selection, grid, find, move, popup and interactive shortcuts remain open. Middle-drag zoom exercised on Linux. Verify Ctrl+right drag and cross-platform scrolling. |
| [Panel inventory](https://www.altium.com/documentation/altium-designer/quicknav/panels) and [preferences](https://www.altium.com/documentation/altium-designer/preferences/draftsman) | Use contextual panels and persistent per-primitive defaults. | Projects and Properties use the existing dock system. No Draftsman Bookmarks tree, Workspace comments or user-editable primitive default database. |
| [Document and sheet templates](https://www.altium.com/documentation/altium-designer/draftsman/creating-templates) | Reuse a document layout separately from sheet formatting. | Local document template only. No separate sheet library, managed revisions or Altium template reader. |
| [Print dialog and OutJob](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) | Direct Print uses separate defaults, General printer and range controls, paper, scale and preview. OutJob has Page Setup and destination mapping. | Inline CUPS queue/copies, All Pages or inclusive drawing range, independent preview. Windows uses a PDF viewer. Drawing prints use actual sheet sizes. No driver properties, printer management, EMF, project Default Prints, per-drawing job routing, print-region overlay, print grid or independent drawing paper/scale override. |
| [DXF interchange](https://www.altium.com/documentation/altium-designer/design-tools-interfacing/autocad-dxf-import-export) | Import and export drawing geometry. | Open. PCB interchange does not establish drawing interchange. |

## Object coverage

Cross-check [QuickNav](https://www.altium.com/documentation/altium-designer/quicknav/draftsman-design-objects) against both the renderer and Place menu. A rendered primitive alone does not establish placement, editing or refresh parity.

| Public reference | Supported subset | Outstanding |
|---|---|---|
| [Views](https://www.altium.com/documentation/altium-designer/draftsman/views) | Linked PCB views, scale and captions | Additional special strings, system fonts and embedded arrays |
| [Board assembly](https://www.altium.com/documentation/altium-designer/draftsman/views/board-assembly) | Top and bottom, fitted variant data | Component-specific graphic sources, advanced font and caption sizing rules, hatching, display overrides and mechanical layer detail |
| [Board fabrication](https://www.altium.com/documentation/altium-designer/draftsman/views/board-fabrication) | Planar fabrication and profile | Full layer selection, styles and per-layer view generation |
| [Additional views](https://www.altium.com/documentation/altium-designer/draftsman/views/additional) | Section, detail, drill, isometric and stack | Arbitrary section planes, detail boundaries, component, region, realistic, counter-hole and via-type views. Verify stack and drill styling. |
| [Dimensions](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances) | Horizontal, vertical, aligned, radial, diametral, angular and ordinate with feature references | Replace default bounds and subsequent feature picking with the tutorial's highlighted geometry and sequential clicks. Add axis scales, precision, tolerance and formatting controls. |
| [Annotation](https://www.altium.com/documentation/altium-designer/draftsman/drawing-annotation) | Notes, leaders, balloons, center marks | General text, richer linked callouts, surface finish, datums, feature control frames and GD&T |
| [Tables](https://www.altium.com/documentation/altium-designer/draftsman/tables) | BOM, drill, custom, revision and variant tables, row ranges | Transmission line tables, interactive cell structure, linked splits and complete special strings |
| [Graphical tools](https://www.altium.com/documentation/altium-designer/draftsman/graphical-tools) | Generated artwork only | User-placed lines, rectangles, circles, arcs, regions and graphics |
| [Multi-board](https://www.altium.com/documentation/altium-designer/multi-board-design/manufacturing-drawing) and [harness](https://www.altium.com/documentation/altium-designer/harness-design/manufacturing-drawing) | PCB source only | Separate source documents, multi-board assembly and section views, harness wiring and layout views, wiring lists and connection tables |

## Follow-up order after the conformance hold

See the [release review](0.9.0.md#conformance-review) for the corrected cases. The sequence below covers remaining depth.

1. Give drawings persistent identities, independent native documents and Save As with migration of existing books. Store output references separately. Verify save, discard, delete, undo and external edits with two open drawings.
2. Finish the tutorial's placement loop, including single-edge dimensions, grid and snapping, selection, rotation, sheet navigation and drawing primitives. Test both menu and pointer paths before adding more view types.
3. Expand display controls, templates, schedules and annotation coverage, then validate printed geometry and per-document output routing independently. Treat other project types as separate workflows.

## Small-window preview

DOC-001 · 2026-12-19 · Deferred beyond 0.9.0. At Fit, thin vertical lines can fade or disappear as the preview shrinks. On Linux X11, all four paper edges stayed visible on Power IO at 740 × 520, 740 × 700, 1080 × 720 and 1280 × 800. Zoom in or inspect the exported vector PDF when checking fine detail. Preview zoom does not change print scale.

To close this issue, compare horizontal and vertical line visibility at intermediate sizes and after resizing from full screen to minimum size. Verify the border, title block and fine wiring against the same PDF at high zoom. Preserve page dimensions and responsive background rendering.

## Capability decisions

Retrospective 2026-12-19 · [Walkthrough, lifecycle evidence and independent findings](../verification/0.9.0-draftsman.md). The IDs below cover the preceding reference rows. D12–D18 are proposed milestones. Guarded rows record specific publication checks. All broader claims still require workflow evidence.

| ID | Disposition | Capability and user effect |
|---|---|---|
| DOC-001/002 | Substitute | Local PDF and CUPS or viewer handoff for direct print. Keep separate defaults and range browsing. Physical driver behavior remains platform-specific. |
| DOC-001a | Investigate | Verify real printers, supported operating systems, print margins, preview line visibility and device-specific settings. Retest before claiming platform coverage. |
| DOC-002a | Defer to D18 | Project print profiles, paper overrides, preview grid, region, copy and print-to-file options, per-document routing, naming and containers. |
| DOC-003 | Substitute | Local document templates for vendor-managed storage. Keep project and model references independent. |
| DOC-003a | Defer to D18 | Sheet templates, per-layer expansion, separate formatting and parameter sets, revision and library selection. |
| DOC-003b | Guarded | Final template destination is create-only. Linux collision test passed. Native chooser behavior remains unverified. |
| DOC-004 | Partial | D14. Feature-first picking, repeat, cancellation and missing references checked. Single-edge placement remains open. |
| DOC-004a | Defer to D16 | Axis scales, tolerances, precision and dimension styling. |
| DOC-005 | Investigate | Rehearse a real desktop ECO, validate stale-state feedback, explicit import, broken references, recovery and republished geometry. |
| DOC-006 | Guarded | NC programs drive keyed spans and slot schedules. Sections with slots block publication. |
| DOC-007 | Defer to D12 | Independent drawing identity, source selection, files and Save As, rename, history, migration and individual discard. Existing shared storage is a temporary limitation. |
| DOC-008 | Defer to D13 | Interactive geometry previews, common selection, transformations, clipboard, grid, snapping, search, formatting, defaults, keyboard paths, panels, sheet navigation and bookmarks. |
| DOC-009 | Defer to D17 | Assembly and fabrication appearance including exact caption fit and mechanical text, component graphic overrides, mechanical and layer controls, arrays, further title parameters, variants and scale. |
| DOC-010 | Defer to D17 | Parent-linked sections and details, isometric orientation, component, region, realistic, counter-hole and via-type views. |
| DOC-011 | Partial | Assembly and BOM identity checked. Pick sources, text and optional same-item projections before completion. |
| DOC-011a | Defer to D16 | Broader source and projection controls, text styles, surface finish, datums, frames and geometric tolerances. |
| DOC-012 | Guarded | Check shaped content, validate continued ranges and mark explicit extracts. |
| DOC-012a | Defer to D18 | Automatic table reflow, transmission line tables, cell structures, special strings and richer schedule styling. |
| DOC-013 | Defer to D15 | Place and edit lines, rectangles, circles, arcs, regions and images. |
| DOC-014 | Defer to D15 | Drawing DXF import/export and round-trip checks. |
| DOC-015 | Investigate | Separate multi-board and harness drawing scope, dependent source models and release priority. No equivalence inferred from PCB work. |
| DOC-016 | Substitute | Local project save and Git for the tutorial's server step. Managed comments, shared libraries and server workflows are unresolved under the collaboration roadmap. |

## D12–D17 implementation pass, 2026-12-19

Use the references above and repeat T01–14 from the verification script. Before implementation the following subtasks are in scope.

- DOC-007 · New document on the project's single PCB, independent identity, source file, Save As, rename, history and discard. Substitute project-local .edadwf and shared project undo. Migrate embedded drawings on edit. Additional PCB sources depend on multi-board work.
- DOC-008 · Exercise marquee, additive selection, translation, alignment, duplication, clipboard between sheets, grid and object snap, transformations of supported shapes, cancel, undo, redo. Defer Format Painter, bookmarks, search and full preferences to D19.
- DOC-004 · Check single-edge length, angle from two edges, circle dimensions, tolerance and precision edits, text and strokes against PDF. Defer GD&T and axis scales to D19.
- DOC-013 · Create, select, modify and export lines, rectangles, circles, arcs, regions and images. DOC-014 stays deferred to D19.
- DOC-010 · Pick a parent then place detail or section. Move, change and remove the parent. Check update, failed reference, undo, reopen and PDF. Defer other special views and arbitrary cuts to D19.
- DOC-005 · Change the board after publication, check stale feedback, import changes, check anchors and regenerate output. Repeat on a missing reference and recover.

## D18 and D19 acceptance plan, 2026-12-20

Rechecked the chapter links above, [sheet settings](https://www.altium.com/documentation/altium-designer/draftsman/setting-up), [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/draftsman-editor) and [output tutorial](https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release). Continue T03 and T14 on Power IO. The following representative scenarios supplement the tutorial.

1. DOC-003a · Save sheet formatting locally. Change size and title block, apply to current or all sheets and check objects remain. Use local snapshots in place of managed revisions. DOC-012a · Reflow a BOM after changes, check schedule coverage and special strings.
2. DOC-002a · Configure Draftsman PDF in OutJob. Select drawings by identity, combine or separate files, choose paper, fit and margins. Check preview, clipping refusal, direct print isolation, cancellation, reopen, file names and manifest. Substitute local PDF destinations for managed containers.
3. DOC-008 · Navigate and reorder via Bookmarks, search and transfer formatting. DOC-011a · Place datum, feature control frame and surface finish on picked geometry. Check association, properties, cancel, move, save, reopen, PDF and lost references. DOC-004a · Improve measurement defaults and styles.
4. DOC-014 · Exchange supported drawing graphics as ASCII DXF and verify round trip. The public interchange overview primarily covers PCB and schematic editors. Treat drawing commands as an independent subset.

D20 retains print driver controls, managed revision selection, per-signal-layer template expansion, transmission line tables, advanced cell merges and arbitrary drafting references. D21 retains specialized views, arbitrary section planes, comprehensive mechanical layer appearance, full standards symbol libraries and remaining preferences. No manufacturing certification is implied.

## D18–D19 status, 2026-12-20

See [retest and review](../verification/0.9.0-draftsman.md#d18d19-follow-up) and [interaction matrix](../specs/workflow-matrix.md#draftsman-d18-and-d19). DOC-002a, 003a, 004a, 008, 011a, 012a and 014 have partial implementations. Local snapshots, internal project clipboard and separate indexed PDFs substitute for managed or broader workflows. The [placement and editing chapter](https://www.altium.com/documentation/altium-designer/draftsman/placement-editing-techniques) explicitly covers DXF import. Graphics-only export is an independent extension.

D20 also tracks true axis scales, document-wide live style propagation, table cell editing, print destinations and printer tests. D21 retains full typography, arbitrary rotations, compound regions and hatching, surface texture variants, standalone symbols, multirow frames, unrestricted search and bulk editing, advanced mechanical views and broader DXF interchange. These remain open even where the basic workflow passes.

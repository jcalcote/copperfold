# Print and Draftsman

0.9.0 development · 2026-12-19 · [Draftsman audit](../plans/draftsman-audit.md) · [Public reference ledger](../plans/0.9.0.md) · [Storage decision](../adr/0072-technical-drawing.md) · [Acceptance](workflow-matrix.md#technical-documentation)

## Conformance limits

[2026-12-19 release review](../verification/0.9.0-draftsman.md#independent-review-and-disposition) found misleading or incomplete drawing outputs. A successful export alone is insufficient evidence of drawing correctness. Compare dimensions, linked features, hole spans, slot geometry, text and schedules with the source before relying on a drawing. See the [corrected candidate](../verification/0.9.0-draftsman.md#corrected-candidate) for checks and limitations.

- A sequence of reference picks must create one measurement of the chosen geometry in the intended view. Show pending references and cancel without creating objects. Never silently substitute the first view or default corners. Validate annotation targets against visible geometry on publication.
- Show openings only on intersected faces. Compare slots and drill spans against the generated NC programs. Fail explicitly when drawing output cannot represent the source faithfully.
- Measure expanded text and report overflow before publication. Distinguish a deliberate subset of rows from an incomplete linked table.

## Print

**File → Print…** or **Ctrl+P** opens a movable Print dialog for the active schematic, PCB or drawing. Direct print uses temporary defaults independent of job profiles. Drawing previews start on the current sheet. Choose All Pages or an inclusive Pages From range. The drawing prints at its actual paper size. Use Output Job → Configure to edit persistent schematic or PCB settings and Apply to Job to accept them. Direct schematic print starts with **All Pages** and previews the active sheet. **Current Page** selects the sheet from which Print was opened. **Pages From** sets an inclusive interval. Click a sheet name or use the arrows below the preview to browse the project. Only checkboxes and range controls change inclusion. Excluded previews are marked. The project order is root first. Edited checklists follow this order, while existing custom job order survives browsing. Each source sheet appears once even when instantiated repeatedly. Embedded fonts, page bookmarks and links to included child sheets provide navigation. Preview, PDF and the print handoff use the same vector page geometry. Fit, 1:1 and custom multipliers act inside equal margins. The schematic can inherit each sheet's physical size. The board uses explicit paper. Reject clipping at a fixed scale. Preview zoom does not change output.

**PCB** composes selected Gerber layers in list selection order, with independent drill and horizontal reflection controls. The initial job uses A4 landscape at 1:1 and 8 mm margins. Colors, gray and monochrome apply to plotted artwork. A composite print is a review aid. Inspect the CAM files separately for fabrication.

**Export PDF…** publishes the selected print set or current drawing document to a new file. Use another name if a file exists. Printer and copies appear on General in the preview. **Print** submits directly. On CUPS systems discover accepting queues in the background and offer Refresh. Preselect the default only if available. Otherwise require an explicit choice. Submit only on Print, with the selected destination, 1–999 copies and additional scaling disabled. Show the spooler response or failure. Cancel, Escape and the dialog close control return to the source editor. Queue and copies stay local to this operation. Windows offers Save and Open PDF for printing through the registered viewer. Paper stock, imageable area and driver settings remain the operator's responsibility. Use Export PDF if no queue is available.

## Editable drawings

Choose **File → New → Draftsman Document…** or the project's **Add New to Project** menu. Select **[Default]** for blank A4, **Board documentation** for the linked standard set or a local template. Confirm the source and click OK. The drawing opens in a main document tab under **Source Documents**. Double-click its project entry to reopen it. Each completed edit enters normal project history. Ctrl+S and Save All write the shared job file including other drawings. The dirty indicator and close decisions cover that entire file. Right-click a project drawing entry to remove it. Undo restores it to the tree. Invalid edits must be corrected or discarded before leaving. A conflicting project revision blocks applying the edit.

* Use **Properties** for the drawing, current sheet and selected object. **Tools** or the page context menu adds a sheet after the current one with the same paper size, removes a sheet or imports PCB changes. Keep at least one sheet.
* Use the main **Place** menu, canvas toolbar or page context menu. Position the frame, click or press Enter. Non-view commands repeat until right-click or Escape. Select, drag, double-click for Properties or press Delete. Choose overlapping items by list. Coordinates are in mm from the top left. Ctrl+wheel and PgUp/PgDn zoom. Right-drag pans. Ctrl+PgDn fits the current sheet.
* Profile, drill, fabrication, assembly and detail views support top and bottom. Fit or set scale. Detail clips at the frame and uses an offset from board center. Isometric projects the mechanical scene, including available models and approximations. Section cuts horizontally at center plus the Y offset. It exaggerates the nominal stack and shows intersecting bores. Neither view is a manufacturing cross-section.
* **Place → Linear Dimension** starts with two highlighted features on the same view. Click the two features, then click the text location. The dominant projected separation selects horizontal or vertical. The command repeats. Right-click to stop or Escape to discard pending picks. Explicit Vertical uses Y. Angular uses three points. Edge picks bind to the midpoint of the identified outline segment. Changing its endpoints requires repair. Other dimensions and text leaders follow the same pick-first sequence. Center marks complete at the first pick.
* **Place → Annotations → Callout** picks an assembly component, then the text position. Click additional components of the same variant BOM item and right-click to finish. Right-click again to exit. Escape discards the unfinished callout. The document BOM includes marked DNP rows matching crossed-out assembly projections. Source identity and designator must agree across PCB and schematic. **Text Leader** provides a separate text annotation.
* Repair dimensions in Properties. Use **Pick feature** and click a highlighted target, or select it from the list. Right-click cancels picking. Bounds are bounding-box corners. Component origins, pads, vias and holes use persistent IDs. Horizontal, vertical, aligned, ordinate and angular values derive from model geometry. Diameter and radius require round drilled targets visible on the selected face. Profile has no holes or components. Drill shows every program. Assembly uses same-side component projections and mounting holes. Center marks, leaders and BOM balloons retain their references. User-entered suffixes are text. There is no geometric tolerance solver.
* **Tools → Import Changes From PCB** accepts a changed design. Preview shows current geometry with a warning until accepted. Changing a variant also recomputes its views. Missing targets require reattachment or deletion. Missing views, stale sources, unresolved variants, out-of-view anchors and density warnings prevent PDF publication. Refresh cannot resolve deleted IDs by proximity.
* The standard set includes profile dimensions, drill key and hits, layer stack, both assembly faces and variant BOM. It splits dense schedules at creation. Tables expose logical row skip and count (zero count means through the end). Give continuations of one kind the same positive Table ID. Zero groups legacy ranged tables of a kind while unrestricted zero-ID tables stand alone. Manual continuations also need identical source text. Gaps, overlaps and empty continuations block output. Mark a deliberate extract **Intentional subset** to print a visible subset label. Checks cover the entire drawing even if direct printing selects fewer sheets. Review ranges after changes to source row counts.
* Drill keys group NC program, tool and round or slot length. Length includes the cutter. Fabrication faces show only openings reaching that side. Slot sections are unsupported and block publishing. Notes and table cells must fit after expansion. Annotation geometry must fit the paper. These checks do not find all collisions. Revision and custom rows use pipe-separated columns. Custom tables take the header from the first line. Variants show fitted quantities.
* Set title, author, number, revision and custom fields under **Document and title block**. Notes and table cells accept `{Project}`, `{Title}`, `{Author}`, `{Number}`, `{Revision}`, `{Page}`, `{Pages}` and user parameters. **Tools → Save as Template** writes a local JSON layout (`.edadtemplate`). **Local template** in New Document creates another drawing. Literal notes, manual tables, leaders, page names and geometry travel with the template. The normalized destination must be new. Review literal text before sharing. Title resets to Drawing. Author, number, revision history, field values, source stamp, variant and individual PCB anchors are cleared. Fill referenced custom fields before publishing. Bounds stay linked. Reattach device-specific targets.

## Automation and output

The optional `extension.documentation` section of the native job carries `book`, a quoted JSON string. Version 1 includes print profiles, three independent PDF enables and ordered documents. Existing jobs default to all three off. Enabling them includes Schematics.pdf, PCB.pdf and Drawings.pdf respectively in the output manifest. Drawings.pdf in a job combines all documents. A PDF failure aborts the staged output package. Legacy assembly SVGs remain available.

```sh
copperfold cli power_io.edaproj pdf schematics schematic.pdf
copperfold cli power_io.edaproj pdf pcb back.pdf '{"paper":[297,210],"scale":1,"mirror":true,"layers":["bottom_copper","board_outline"]}'
copperfold cli power_io.edaproj pdf drawings drawings.pdf
```

Without a profile the CLI and MCP use job settings. An explicit JSON profile replaces the print settings for that call. Use `eda.documentation_get` to obtain the book, proposed standard drawing, features, kinds, stale flags and revision. Append or edit documents in the complete book and pass it with `expected_revision` to `eda.documentation_set`. Only pass `refresh: true` after reviewing changes to all documents. Use normal project save and undo. `eda.documentation_pdf` takes the same revision guard, a new PDF destination, source and optional print profile. Drawing output uses document settings.

## Limits and verification

Native one-board drawings use main editor tabs and [detached print preview](design-environment.md#window-policy). Independent drawing files, managed template libraries, per-channel compiled prints, unconstrained view rotations, full GD&T, arbitrary section planes, collision-free annotation layout, full font coverage and driver-specific page setup remain open. Review text spacing and graphics in the PDF, particularly imported symbols and dense drill maps. Reproduce the independent page and reflection checks with `python3 scripts/verify_prints.py` after a debug build with Poppler tools and Pillow installed.

## Background rendering

Reviewed [Printed Data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) on 2026-12-19. The [General tab screenshot](https://files.doc.altium.com/sites/default/files/wiki_attachments/324261/Dlg_Print_SCH_General_AD22_5.webp?VersionId=B_6XVODO.wrdHX8F7TayYMvlX9BV5zAr) shows All Pages, Current Page, Pages From and a separate preview pager. The default and named checklist are Copperfold choices. Scheduling and the cache are Copperfold choices. Direct print opens on the active sheet. All sheets displays every check mark. Keep at least one selected and retain selection order.

Show page number, total and a spinner on a cache miss. All three modes use an immutable project snapshot, one in-flight preview and up to four cached pages. Latest settings win. After an in-flight page finishes, service the current page before its neighbors. An obsolete completion cannot replace it. During a drag retain the last preview, then regenerate on release. Page-specific schematic rendering preserves the full print set's title block numbering. Stage layout creation and source refresh off the UI thread. An explicit export or confirmed print runs separately with its own settings snapshot. Later edits cannot silently alter that output.

### Dimension selection

[Altium linear dimension editing](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances), reviewed 2026-12-19. Select the dimension by clicking the number, dimension line, extension lines or end marks. Drag the number to reposition it. Copperfold highlights the strokes and frames the shaped label with two screen pixels of padding. The frame follows text rotation and suffixes. The three-pixel line tolerance and text-first hit priority are Copperfold choices. Direct reference-handle dragging remains open.

### Drawing view selection and zoom

2026-12-19 · [Draftsman shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys/draftsman-editor) and [graphical editing](https://www.altium.com/documentation/altium-designer/draftsman/placement-editing-techniques). Hold the mouse wheel and drag up to zoom in or down to zoom out. Ctrl+right drag also zooms. Plain right drag pans. The page zoom range remains Fit through 4×. Navigation changes no printed geometry.

Copperfold uses the visible board bounds with two screen pixels of padding for selection of assembly, fabrication, profile and drill views. Properties retains the layout frame size and position for centering and Fit calculations. Detail uses its visible crop frame. Selection geometry and padding are Copperfold choices.

### Live linear dimension movement

DOC-004 · 2026-12-19 · [Altium linear dimension editing](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances). Drag the number to reposition a horizontal, vertical or aligned dimension. The two reference points remain fixed. Each extension follows the dimension line to its tick mark as the pointer moves. Motion along the dimension line shifts only the number. Escape restores the previous position. Release retains the previewed position.

The editor renders the sheet background and shaped labels on the worker, then projects the five strokes from the original references at each pointer position. The editor and final vector output share that projection. The background alone is for editor compositing only. Print preview and PDF always use the complete vector page. Releasing an edit still refreshes the page in the background.

### Same-sheet refresh

DOC-004/008 · 2026-12-19 · [Linear dimension editing](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances). Copperfold keeps the displayed Draftsman sheet visible while a replacement renders. The footer reports the pending update. For linear dimension moves, immediately shift the label hit area and recompute the strokes so another drag can start before the render finishes. For changes to static sheet content, keep the previous image available for navigation and suspend canvas edits until matching geometry arrives. Discard obsolete completions. A render error must be visible.

Undo and redo retain the displayed sheet across editor snapshot changes. Invalidate cached pages and pending results even if the drawing settings match, since source geometry can change independently. Re-enable editing once fresh feature geometry arrives.

This presentation policy is a Copperfold choice. Never substitute the previous sheet when navigating to an uncached page, inserting or removing sheets, or opening another document. Initial loads and separate print previews retain their loading indicators. Export always uses the requested document snapshot.

### Dimension grid

DOC-004, 2026-12-19. Altium documents [Draftsman grid settings](https://www.altium.com/documentation/altium-designer/draftsman/setting-up) and [linear dimension movement](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances). Exact third-click rounding is a Copperfold decision. Both feature picks retain geometry references. The third click and text drag round the absolute label origin in paper millimetres, so horizontal dimensions share a Y coordinate and vertical ones share X regardless of grab offset. The preview uses the same strokes as the finished dimension. Grid spacing defaults to 1 mm per drawing. G sets spacing, Shift+E toggles grid snapping, hiding the grid suspends it. Feature picks remain active. At low zoom only major divisions may be visible. The grid is editor-only and never printed.

### View titles

DOC-009, 2026-12-19. [Working with Views](https://www.altium.com/documentation/altium-designer/draftsman/views) documents dynamic titles, Location, font, visibility and drag-to-Manual. Its example shows Left-Above. Copperfold uses that position for new and legacy views relative to the visible board where available. Select the view or title and open Properties → Title. Choose left, center or right above or below, or drag the title by itself. Manual offsets follow the view frame in sheet mm. The title baseline snaps to the drawing grid. Escape cancels a drag. Delete with the title selected hides it. Default restores the generated title and position.

Use =ViewSide, =ViewScale, =ViewType and existing brace-delimited document fields. Non-scale illustrations report NTS. Title size, color, bold, italic, underline and strikeout use bundled Ubuntu or Hack for portability. The shared font setting currently covers view titles only. Blank visible titles or titles outside the page flag publication issues. System fonts and arbitrary Altium special strings are deferred.

### Assembly component captions

DOC-009, 2026-12-19. Public reference [Board Assembly View – Configuring Component Caption](https://www.altium.com/documentation/altium-designer/draftsman/views/board-assembly). These captions belong to a drawing view. Changing them leaves the PCB, physical legend, assembly SVG and BOM source alone.

* Click a component or caption. Shift-click to add or remove components of that view. Under Properties → Component Display Properties choose visibility, color, position and size. Select an empty part of the board for view defaults. Use view defaults removes selected overrides.
* Ctrl-drag a caption to set Manual. Space during the drag rotates in 90° increments. Esc cancels. The baseline snaps to the sheet grid. Position is stored in paper millimetres relative to the projected placement origin and keyed by PCB component ID. Delete on a selected component caption hides it. Select the body to show it again.
* Click overlapping labels and use View → Select Overlapped or Shift+Tab repeatedly. Ctrl-drag picks up the selected caption under the pointer.
* Select designators or BOM positions per view. BOM positions follow the active drawing variant's BOM order. Components absent from that BOM have no numbered caption. Automatic positions use projected footprint bounds. Center/Fit estimates available text space. Silkscreen follows source visibility, anchor, rotation and height with drawing lettering. Assembly Drawing recognizes F.Fab reference placeholders and warns if absent. Templates keep defaults and strip component-specific IDs.
* Remaining differences include arbitrary mechanical layer pairs, exact silkscreen glyph metrics, configurable min/max fit sizes, caption typefaces and full component display overrides. These controls apply to Draftsman assembly views only.

### Moving a dimensioned view

DOC-004/008, 2026-12-19. Altium describes [feature-linked dimensions](https://www.altium.com/documentation/altium-designer/draftsman/dimensioning-tolerances) and [object movement](https://www.altium.com/documentation/altium-designer/draftsman/placement-editing-techniques). The exact translation rule below is Copperfold's interpretation.

Dragging a planar board view or editing its Position translates each linked annotation by the same sheet displacement. Snap the view once and preserve off-grid offsets, extension lengths, feature references and text placement. Page notes and other views stay put. The moving outline previews linear dimensions and the title. The rendered board and other linked graphics refresh on drop. Escape cancels the drag and a completed drag is one undo step. Existing drawings keep their stored layout until edited.

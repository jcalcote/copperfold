# Print and Draftsman

0.9.0 development · 2026-12-19 · [Public reference ledger](../plans/0.9.0.md) · [Storage decision](../adr/0072-technical-drawing.md) · [Acceptance](workflow-matrix.md#technical-documentation)

## Print

**File → Print…** or **Ctrl+P** opens the active schematic or PCB in a staged workspace. Direct schematic print starts with **All Pages** and previews the active sheet. **Current Page** selects the sheet from which Print was opened. **Pages From** sets an inclusive interval. Click a sheet name or use the arrows below the preview to browse the project. Only checkboxes and range controls change inclusion. Excluded previews are marked. The project order is root first. Edited checklists follow this order, while existing custom job order survives browsing. Each source sheet appears once even when instantiated repeatedly. Embedded fonts, page bookmarks and links to included child sheets provide navigation. Preview, PDF and the print handoff use the same vector page geometry. Fit, 1:1 and custom multipliers act inside equal margins. The schematic can inherit each sheet's physical size. The board uses explicit paper. Reject clipping at a fixed scale. Preview zoom does not change output.

**PCB** composes selected Gerber layers in list selection order, with independent drill and horizontal reflection controls. The initial job uses A4 landscape at 1:1 and 8 mm margins. Colors, gray and monochrome apply to plotted artwork. A composite print is a review aid. Inspect the CAM files separately for fabrication.

**Export PDF…** publishes the selected print set or current drawing document to a new file. Use another name if a file exists. **Print…** requires confirmation. Unix uses the default CUPS queue with print scaling disabled. Windows hands a saved PDF to the registered viewer. Paper stock, imageable area and driver settings remain the operator's responsibility. Use Export PDF if no queue is available.

## Editable drawings

Choose **File → New → Draftsman Document…** or the project's **Add New to Project** menu. Start with the linked standard set or add a blank document. **Documentation** in Projects lists applied documents. Double-click to reopen. Drawings belong to the Output Job. Changes stay local to the editor until **Apply to Job**. Save All writes the job. Closing a changed draft asks before discard. If another client changes the revision, reload or close the draft before applying or publishing.

* Choose a sheet, edit its name and paper, or add or remove a sheet. Choose **Place** to add an object. Drag the object on paper or select its row to edit position and size in mm from the top left. A new item starts at a default position. Select overlapping items from the list.
* Profile, drill, fabrication, assembly and detail views support top and bottom. Fit or set scale. Detail clips at the frame and uses an offset from board center. Isometric projects the mechanical scene, including available models and approximations. Section cuts horizontally at center plus the Y offset. It exaggerates the nominal stack and shows intersecting bores. Neither view is a manufacturing cross-section.
* Link dimensions to a planar view. Use **Pick feature** and click a highlighted target, or select it from the list. Right-click cancels picking. Bounds are bounding-box corners. Component origins, pads, vias and holes use persistent IDs. Horizontal, vertical, aligned, ordinate and angular values derive from model geometry. Diameter and radius use drilled targets. Center marks, leaders and BOM balloons retain their references. User-entered suffixes are text. There is no geometric tolerance solver.
* **Tools → Import Changes From PCB** accepts a changed design. Preview shows current geometry with a warning until accepted. Changing a variant also recomputes its views. Missing targets require reattachment or deletion. Missing views, stale sources, unresolved variants, out-of-view anchors and density warnings prevent PDF publication. Refresh cannot resolve deleted IDs by proximity.
* The standard set includes profile dimensions, drill key and hits, layer stack, both assembly faces and variant BOM. It splits dense schedules at creation. Tables expose logical row skip and count (zero count means through the end). Check ranges after changes to source row counts. Revision and custom rows use pipe-separated columns. Custom tables take the header from the first line. Variants show fitted quantities.
* Set title, author, number, revision and custom fields under **Document and title block**. Notes and table cells accept `{Project}`, `{Title}`, `{Author}`, `{Number}`, `{Revision}`, `{Page}`, `{Pages}` and user parameters. **Tools → Save as Template** writes a local JSON layout (`.edadtemplate`). **New from Template** creates another drawing. Title, literal note/table content, page names and geometry travel with the template. Review literal text before sharing. Author, number, revision, field values, source stamp, variant and individual PCB anchors are cleared. Bounds stay linked. Reattach device-specific targets.

## Automation and output

The optional `extension.documentation` section of the native job carries `book`, a quoted JSON string. Version 1 includes print profiles, three independent PDF enables and ordered documents. Existing jobs default to all three off. Enabling them includes Schematics.pdf, PCB.pdf and Drawings.pdf respectively in the output manifest. Drawings.pdf in a job combines all documents. A PDF failure aborts the staged output package. Legacy assembly SVGs remain available.

```sh
copperfold cli power_io.edaproj pdf schematics schematic.pdf
copperfold cli power_io.edaproj pdf pcb back.pdf '{"paper":[297,210],"scale":1,"mirror":true,"layers":["bottom_copper","board_outline"]}'
copperfold cli power_io.edaproj pdf drawings drawings.pdf
```

Without a profile the CLI and MCP use job settings. An explicit JSON profile replaces the print settings for that call. Use `eda.documentation_get` to obtain the book, proposed standard drawing, features, kinds, stale flags and revision. Append or edit documents in the complete book and pass it with `expected_revision` to `eda.documentation_set`. Only pass `refresh: true` after reviewing changes to all documents. Use normal project save and undo. `eda.documentation_pdf` takes the same revision guard, a new PDF destination, source and optional print profile. Drawing output uses document settings.

## Limits and verification

Native one-board drawing documents share a [detached workspace](design-environment.md#window-policy) with print preview. Independent drawing files, managed template libraries, per-channel compiled prints, unconstrained view rotations, full GD&T, arbitrary section planes, collision-free annotation layout, full font coverage and driver-specific page setup remain open. Review text spacing and graphics in the PDF, particularly imported symbols and dense drill maps. Reproduce the independent page and reflection checks with `python3 scripts/verify_prints.py` after a debug build with Poppler tools and Pillow installed.

## Background rendering

Reviewed [Printed Data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data) on 2026-12-19. The [General tab screenshot](https://files.doc.altium.com/sites/default/files/wiki_attachments/324261/Dlg_Print_SCH_General_AD22_5.webp?VersionId=B_6XVODO.wrdHX8F7TayYMvlX9BV5zAr) shows All Pages, Current Page, Pages From and a separate preview pager. The default and named checklist are Copperfold choices. Scheduling and the cache are Copperfold choices. Direct print opens on the active sheet. All sheets displays every check mark. Keep at least one selected and retain selection order.

Show page number, total and a spinner on a cache miss. All three modes use an immutable project snapshot, one in-flight preview and up to four cached pages. Latest settings win. After an in-flight page finishes, service the current page before its neighbors. An obsolete completion cannot replace it. During a drag retain the last preview, then regenerate on release. Page-specific schematic rendering preserves the full print set's title block numbering. Stage layout creation and source refresh off the UI thread. An explicit export or confirmed print runs separately with its own settings snapshot. Later edits cannot silently alter that output.

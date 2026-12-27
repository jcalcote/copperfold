# Single-board qualification discovery, 2026-12-27

Public Altium Designer documentation accessed 2026-12-27. Static screenshots, no video timestamps or live observations. Numbering joins tutorial segments and reference-derived follow-up checks into a representative revision scenario. No claim that the tutorial covers this entire sequence or that any capability is implemented.

1. Open and revise. File » Open Project, Local Projects, confirm name and path. Use Projects tree to open the intended design documents. File » Save (Ctrl+S) saves the active document, its context menu also offers Save As. File » Save All covers the other modified documents. Check a known revision after closing and reopening from disk, including unchanged neighboring geometry and project relationships (derived test). [1,2]
2. For a source-driven revision, schematic Design » Update PCB Document with saved PCB target. Review ECO rows and inclusion, Validate Changes, inspect Check and failure Message, close to fix missing references. Execute Changes applies valid changes, inspect Done before closing. Check actual pad connectivity and placement, save and compare again. Do not infer execution from successful validation. [3]
3. PCB Tools » Design Rule Check. Enable Create Report File in Report Options. Rules to Check grid context menu offers Batch DRC - Used On. Tutorial disables four Testpoint batch checks for its example only. AD26_9 screenshot shows dark modal, left category tree, rule/category grid with separate Online and Batch boxes, highlighted row and popup, Run Design Rule Check at lower left, OK and Cancel opposite. Run closes dialog, opens report and Messages. Follow linked rule counts to individual violations, click one or double-click Messages to locate it. Tutorial encounters mask sliver and clearance issues. Diagnose, revise, rerun and inspect fresh report and enabled checks. Counts and rule changes depend on fixture. [4]
4. Mechanical fit. In PCB 3D mode Reports » Measure 3D Objects changes cursor to crosshair. Green object hover, Ctrl for face, click or Enter to choose, inspect board-relative feedback then second object, 3D Distance dialog and yellow direct versus light blue projected lines. Messages double-click recalls measurements, right-click or Esc exits. Distinguish transient measurement from exported geometry. File » Export » STEP 3D or STEP export in OutJob, review component scope, bodies and pad holes. Independently inspect dimensions, clearances and omitted geometry after revision (derived check). [5,6]
5. Handoff. Projects project context menu Add New to Project » Output Job File. Tutorial AD25_4 screenshot shows top menus and document tab, Projects panel highlighting job under Settings / Output Job Files, Variant Choice above categorized Outputs and right Output Containers over Hard Copy. Add fabrication outputs targeting PCB, double-click Gerber setup, select used layers and Apply, match drill units and format (tutorial mm 4:3). Add DRC validation. Separate assembly job includes BOM, Draftsman and Pick & Place. Save jobs. Check regenerated layers, hole locations, assembly references and placements against reopened design (derived check). [7]
6. Release. Project context menu Project Releaser opens dedicated tab. Tutorial Workspace path differs from local reference. Options » Release Options offers Unmanaged - Folder or Unmanaged - Zip, Output Path sets destination. AD21 offline still shows six stages at left, checked source and optional fabrication/assembly data rows with Details and target folders, Options lower left, Prepare split button lower right. Prepare checks saves, VCS where applicable and targets, snapshots sources, runs configured validation before generation. Failed validation stops release. Review Data View links inspect results. Cancel to edit and prepare again. Combined commands can bypass review. ZIP uses Pack Data before Execution Report. Same names risk overwriting files. Inspect actual package in a fresh location (derived check). [7,8]
7. Unknowns. No established counterpart for Copperfold local preview packaging, installer, validation policy or guarantees about stale results and cancellation cleanup. Distinguish these independent checks from Altium design-data release. Exact revision gesture depends on selected object. Alternate shortcuts, Linux appearance, focus, timing, scaled layout, undo across reopen and unpictured intermediate states remain unverified. Screenshots are cropped desktop states across versions, with tutorial annotations.

[1] https://www.altium.com/documentation/altium-designer/opening-projects-documents

[2] https://www.altium.com/documentation/altium-designer/saving-projects-documents

[3] https://www.altium.com/documentation/altium-designer/sch-pcb

[4] https://www.altium.com/documentation/altium-designer/tutorial/verifying-board-design

[5] https://www.altium.com/documentation/altium-designer/pcb/measuring-distances

[6] https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export

[7] https://www.altium.com/documentation/altium-designer/tutorial/output-documentation-project-release

[8] https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local

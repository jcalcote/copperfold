# First-pass discovery, 2026-12-27

Public Altium Designer documentation accessed 2026-12-27. S numbers index URLs below. All observations are documented targets or inspected stills, no live observations or video timestamps. Screenshot filenames identify states on the corresponding pages. Mixed versions and Workspace examples limit inferences about local defaults.

1. S16–17, S1. AD_Environment_AD21_7 shows a charcoal desktop with compact light text, upper-left quick actions, menu row, search and account controls above, pinned Projects left, tabbed schematic and 3D PCB side by side, floating Active Bar near canvas top, floating Properties, Components edge tab right, Messages and coordinate/grid status below, Panels bottom right. View > Panels or Panels opens dockable, grouped, popup or floating panels. Pnl_Projects_AD25 shows blue title with dropdown and X, small toolbar then Search, disclosure triangles, indented colored type icons, blue focus row and right status column. Local Project Group 1.DsnWrk sits separately below cloud content. Green ticks there represent VCS state. Schematic and PCB share Source Documents. Settings, Libraries and generated output are distinct groups. Arrow keys navigate/expand, drag reorders within group without redefining electrical hierarchy.
2. S18, S11, S2. File > New > Project, choose local storage/type/template and name, then Create. File > Open Project > Local Projects, recent projects or File > Open (Ctrl+O) for project or free file. Double-click tree document or context Open, Project > Project Documents (Ctrl+Alt+O) for multi-open. Tabs or Ctrl+Tab and reverse cycle. Optional startup restore, Ctrl at launch suppresses. Published tutorial uses Workspace. Its reusable sequence adds a schematic via project context, document Save As, then project Save. Tutorial_SCH_SaveAs_AD25_04 shows tree menu, Windows filename/type dialog with Save/Cancel, then named child.
3. S18, S1. Project menu targets active project, tree context targets chosen project. Add New to Project by type or Add Existing to Project via chooser. Add free document via context or drag. Relative links inside project tree, absolute outside with arrow overlay. Shared links expose edits across projects. Remove from Project or Project > Exclude from Project prompts Delete File versus Exclude. Excluding keeps disk file and open editor as free document. Rename via tree context supports case changes, unchanged OK acts like Cancel. Reopen missing link with WSM.ManageMissingFiles enabled gives Messages and gray tree item. Pnl_Projects_MissingFiles_RC_AD22_11 shows red X, Remove File from Project, Update File Path, Remove All Missing Files and VCS-only revert. Readding identical path prompts replacement.
4. S0, S1. File > Save, Ctrl+S, Quick Access, editor toolbar target active document. Open tree item context Save or panel save targets focus. Modified tab context Save except grouped same-type tabs. Dirty * and status distinguish file from project structure/options. Saving project or group alone leaves children dirty. File > Save All, Quick Access or group context saves modified projects/documents, category context scopes to open descendants. Save As via File/tree writes new file, switches active tab and replaces membership while preserving original. Save Copy As leaves membership and active file alone. Format downgrades may lose data.
5. S2, S0. File > Close (Ctrl+F4), tab or tree context. Close peers by editor, folder, Project > Close Project Documents or Window > Close Documents. Project > Close Project or project context closes membership session. Window > Close All includes projects. Closing project with multiple modified files or application exit can show ConfirmSave_Documents_AD21, a grouped dark table with counts in title, name/path/decision columns, blue selected row, per-row dropdown Save or Don't Save for local, bulk Save All/Save None lower left, OK/Cancel lower right. Server actions in still are conditional.
6. S0, S4. Preferences > Data Management > Backup configures interval, path and rotating copies (up to ten). Only changed dirty open documents since prior event, keep * and original. Identify latest by timestamp as .~(n) indices recycle. Local History separately captures previous saved version before overwrite, ZIP under History or global repository, days retained, optional autosave inclusion. Optional File Locking indicates ownership and red lock prevents another instance saving.
7. S3. View > Panels, Panels or document context History & Version Control > Storage Manager. Pnl_StorageManager shows path and project-only toggle above folders left, file table right, VCS below left, Local History labels and times below right. Combined timeline alternate. Distinguish Open Document, Last Saved Contents and prior versions. Show Autobackups if included. Double-click/open one, select two and Compare in split view with Differences, Apply Label protects version, Revert to backs up and labels last save then displays historical choice as current. Purge dialog offers age, date, minimum retained and protection for labels. S15 Project > Project Packager or project context provides timestamped ZIP wizard with path, external, linked, generated and history choices. S18 Make a copy describes Workspace.
8. S14. After schematic revision Design > Update PCB, or Update Schematic reverse, review differences and enabled ECO rows. Match by unique IDs, resolve unlinked parts. Validate Changes shows Check failures such as missing footprint/pad. Execute Changes shows Done for executable rows. Revisit geometry, save and recheck after correcting source.
9. S12, S10, S13. Tutorial after placement/routing uses View > 3D Layout Mode (3), Ctrl+wheel zoom, right-drag pan, Shift then right-drag about cursor sphere, then verification. Sphere center free, horizontal/vertical arrows Y/X, ring Z. 2 returns to layout, Ctrl+Alt+2/3 preserves location/orientation. Menu_3dViewControl shows checked mode, cascading View > 3D View Control keypad views, rotations, moves, isometric, left collapsed tabs, gray canvas with populated green board and axis marker, floating tools and bottom layer tabs/status. Ctrl+F flips. L or Panels > View Configuration, Pnl_ViewConfiguration_3D_AD23 shows Search, Layers & Colors, View Options, Section View, projection, 3D switch, body visibility (Shift+Z), thickness, realistic/layer colors and material transparency sliders. View > Toggle Section View or Active Bar or panel cycles Edit/On/Off.
10. S5–6. Place > 3D Body or Active Bar, choose model, floating preview, Tab pauses for Properties, click, repeat, right-click exits. Generic embedded STEP/Parasolid/SolidWorks in footprint or board, PCB-only external link via Models search directories with update warning on reopen, Workspace revision alternative. Extruded, sphere and cylinder alternatives. Reposition by reference/snap points, numerical rotation and standoff. Tools > 3D Body Placement > Align Face With Board selects model, transparent preview, choose planar face by click/Enter. Pcb3d_Case shows translucent case over populated board in oblique view. Recheck connector fit after enclosure or footprint changes.
11. S7. Reports > Measure 3D Objects crosshair, green hover, Ctrl face, click/Enter, initial board surface/edge feedback, second pick. PCB-Measure1-3d shows close side view, colored dimensions, dark 3D Distance dialog with body identities, direct, axes and board-surface values in mm/mil. Ctrl+C copies, Q changes overlay units, Messages double-click returns, repeat or Esc/right-click, Shift+C clears. Tools > 3D Body Placement > Measure Distances separately picks model then vertex/snap via blue six-point cursor, same or second model, reports XYZ and direct.
12. S6, S8. Component Clearance rules check actual model contours, horizontal and specified or infinite vertical gap, optional violation distance lines. Boundary mode and missing-model box/Height fallback or exclusion change coverage. Body through board surface is outside this check. Reposition, rerun and remeasure. S9 File > Export > STEP 3D or OutJob Export STEP, STEP_ExportOptions_AD25 shows options left, external MCAD examples right. Select holes, components, simple/generic/both, skip free/hidden bodies, single part and suffix. Verify exported populations independently.
13. Unknown from inspected material: exact local-only dialog defaults, single-dirty close and partial write failures, collision handling on disk, crash startup prompts, unsaved-buffer conflicts during revert, retention across rename, broken model recovery, measurement invalidation after edits, archive dependency completeness and exact geometry tolerances. No evidence here establishes cross-platform rendering, live timing or behavior of independent infrastructure.

S0 https://www.altium.com/documentation/altium-designer/saving-projects-documents

S1 https://www.altium.com/documentation/altium-designer/managing-project-documents

S2 https://www.altium.com/documentation/altium-designer/opening-projects-documents

S3 https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel

S4 https://www.altium.com/documentation/altium-designer/preferences/data-management

S5 https://www.altium.com/documentation/altium-designer/pcb/3d-bodies

S6 https://www.altium.com/documentation/altium-designer/pcb/3d-bodies/additional-tools

S7 https://www.altium.com/documentation/altium-designer/pcb/measuring-distances

S8 https://www.altium.com/documentation/altium-designer/pcb/design-rule-types/placement

S9 https://www.altium.com/documentation/altium-designer/design-tools-interfacing/mechanical-data-import-export

S10 https://www.altium.com/documentation/altium-designer/shortcut-keys/pcb-editors

S11 https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document

S12 https://www.altium.com/documentation/altium-designer/pcb/3d-view

S13 https://www.altium.com/documentation/altium-designer/tutorial/component-placement-routing-board

S14 https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized

S15 https://www.altium.com/documentation/altium-designer/project-packager

S16 https://www.altium.com/documentation/altium-designer/design-environment-elements

S17 https://www.altium.com/documentation/altium-designer/working-with-panels

S18 https://www.altium.com/documentation/altium-designer/creating-projects-documents

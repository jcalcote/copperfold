# Desktop visual review

2026-12-22 · [plan](../plans/visual.md) · [reference boundary](../specs/reference-provenance.md). [Public tutorial](https://www.youtube.com/watch?v=mbP7m_QsJWI) by TechEdKirsch. Six user-supplied desktop captures near chapter starts, 1906–1920 pixels wide. 2:13 shows Extensions and an empty group, 2:39 a project without documents, 3:13 unsaved libraries, 4:32 manufacturer search, 10:38 placement and 18:19 sheet options. The first capture precedes the Create Project dialog. No claim of live interaction or exact version. No reference pixels redistributed.

## V1

Baseline 65f9caf. Independent design reviewer visual1design returned fb4c242a. Major V1c finding on independent visible pitch confirmed in panes.rs and Schematic preferences. Major traceability finding resolved by distinct visual matrix checks. Minor visibility finding separates sheet persistence from user preferences. Amended 643839e4 accepted on recheck. [Sheet setup](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document) and [schematic preferences](https://www.altium.com/documentation/altium-designer/preferences/schematic) checked 2026-12-22. No fixed physical graph-paper spacing inferred.

Implementation visual1build, independent review visual1review passed 819abebe. Nine focused tests. Reviewer exercised X11 1280×800 cancel and apply, inspected both themes and verified unchanged project bytes. Architect exercised 1920×1080 isolated KWin X11 and Wayland, temporary hierarchical Power IO, default scale. Local captures target/retro/visual/{x,w}. Compared v1, zoomed, off, restored, same and follow against tutorial. Charcoal, compact text and selection and pale grid match intended hierarchy. V2–5 still own panel and toolbar differences. X11 explicit 1000 µm Dots produced identical crops across G and Shift+G, persisted after restart. Split Vertical with 0.5 and 2.54 mm snaps showed identical explicit Lines pitch, then distinct pitches at zero, cycling changed only active sheet. Wayland View menu hid lines, Properties restored them, Ctrl+Shift+G hid them through save and relaunch, IO remained visible. Light UI inspected via tests only, custom paper and physical mixed-scale monitors unverified.

Locked workspace, fmt, Clippy warnings denied, 1,436 tests passed, 33 ignored, MCP, X11 smoke, Windows GNU check, 142 workflows and 86 rule pairs passed. Virtual KWin twice timed out on replacement. Observed the separate nested test compositor showing a lock screen. Retesting with --no-lockscreen only on temporary KWin passed including replacement. No host session change. Cause of timeout unproven.

## V2

Baseline 4bdee91. [Working with Panels](https://www.altium.com/documentation/altium-designer/working-with-panels) and 3:13, 4:32 video frames inspected 2026-12-22. Caption and label are separate drag targets. Copperfold retains direct Float and Dock shortcuts.

Independent design review v2d returned f0d5e204. Major focus and drag checks and minor search/attribution checks accepted after amendment 10d4abf2. Selected bottom tabs retain emphasis when their panel loses focus.

V2 implementation v2i. Isolated KWin Wayland and X11 at 1920×1080. On candidate before final tests, Projects → Navigator and back via arrow, search pcb then pcbxxx and clear, caption context Float, double-click maximize and restore, Dock, hold bottom tab for insertion marker, Esc preserved order, retry reordered. Close and View → Panels → Projects restored access. On 0929f77e repeated search and clear on both, observed blue move to Properties and distinct remaining selected Projects tab. Wayland unpinned Projects kept popup open during Allow Dock submenu, escaped and repinned. Local frames target/retro/visual, finalv2, focus2, popupmenu. Fixture files unchanged outside .eda. No physical monitor crossing tested.

Independent review v2r passed 0929f77e, 12 panel tests and 1280×800 X11 selective search, no-match, clear, editor focus, reorder marker, cancel/retry, popup, child-menu and pin checks. Inspected both backend captures. Architect also hid the schematic grid, closed and recovered Projects via View → Panels with the dirty marker intact, then undid. Keyboard-only panel traversal and native light theme not exercised.

Locked workspace build, fmt, Clippy with warnings denied, 1438 tests passed, 33 ignored. MCP, Linux desktop X11 and KWin (test compositor without lock screen), Windows GNU check, 142 workflows and 86 rule pairs passed.

## V3

Baseline 54e8aee. [Project documents](https://www.altium.com/documentation/altium-designer/managing-project-documents) and [System](https://www.altium.com/documentation/altium-designer/preferences/system) read 2026-12-22. Supplemental enlarged hierarchy (161940) and Preferences (162052) provided for local review. The latter shows System → General and category selection. Neither image establishes pointer behavior. Tree reference distinguishes the type symbol, filename, open sheet glyph and status column.

Independent design review v3d requested D1–4 in b6b63428. Confirmed dirty project marker, structure controls, variant order, toolbar focus and shared icon requirements. Rechecked 1736596c including V3e against File and New references (163020, larger 163120). Match document imagery across supported contexts. No extra commands inferred.

V3i original 9548351d. V3r X11 challenge reproduced V3e issue with Print and Save offset by one icon gutter and duplicated Library/Component and CAM/PCB art. Returned together. Parent disclosure before child search was restored after clear. Keyboard arrows, End and Return worked when a closed row had keyboard focus. Opening a document transfers focus to the editor, so subsequent keys there do not traverse the tree. Preserve existing focus model. V3 predates the new independent first-return rule.

Architect at 1920×1080, KWin both backends. Full-size captures in target/retro/visual. X11 tree, types4 and wide show hierarchical Power IO, separate sheet, PCB and two library symbols on both tabs and rows, collapse, search and clear, 220 and 430 pt panels. Ctrl+Shift+G produced red outline and asterisk alongside a clean disk check. Ctrl+S changed only power_io.edasch plus history and showed a modified disk marker, retained after reopen with grid hidden. Wayland empty, sub and added show No Documents Added, context creation of Sheet1 and dirty project, both library nodes and schematic. Group with two power_io.edasch basenames, selecting inactive Multi then Options showed Multi.edaproj in the window title. No original or private project involved.

Corrected 14d34d9f app diff (SHA256 eb1aaa6d). Independent X11 retest v3r verified aligned File menu, distinct art, shared Add New to Project icons, Project… and Escape. Architect matched X11 finalmenu, finalsheet and Wayland fstartup, finalcancel against references. 17 focused original and seven correction tests. Free-editor menus, all alternate click-mode combinations, exact 440 pt width, independent physical folder toggles, variant editing, offscreen drag and disabled VCS combinations have no full desktop comparison. No live AD session. The underlying first-parent index for repeated sheet instances remains in use.

Locked workspace build, fmt, Clippy with warnings denied, 1443 tests passed, 33 ignored. MCP, Linux desktop X11 and KWin (test compositor without lock screen), Windows GNU check, 142 workflows and 86 rule pairs passed.

## V4

Baseline 6456cd2 · 2026-12-22. V4d discovery assignment: Start without any project, create a local PCB project, add and save first schematic. Also enter creation with another project already open. Provided only repository instructions and raw user frames 163225, 160404 and 160506. No inherited conversation. Spec and index withheld.

### V4 independent first return before disclosure

V4 discovery inventory, checked 2026-12-22. Sources include the three supplied `~/Downloads/AD screenshots/Screenshot_20261222_*.png` frames and the linked public documentation.

1. **Empty workspace.** Frame 160404, *How to Make a Schematic in Altium Designer (Step by Step) Part 1*, 02:13. Dark desktop with compact title and quick-access strip, main menu, upper-right search and account controls, docked left Projects panel occupying about 23% of the width, panel header controls, toolbar, Search field, Workspace and outlined `Project Group 1.DsnWrk` rows. No project or design sheet. The central Extensions tab remains open with Installed/Available controls and extension cards. Video overlays obscure some chrome. This is one possible empty-project state, not proof of a mandatory startup page.
2. **Entry and coexistence.** [Creating Projects and Documents](https://www.altium.com/documentation/altium-designer/creating-projects-documents) documents File → New → Project and a connected Workspace row’s context menu → Create Project. [Opening Projects and Documents](https://www.altium.com/documentation/altium-designer/opening-projects-documents) supports simultaneous projects in one group. Check entry with an existing dirty project and preserve it through cancellation or creation. Exact selection, focus, activation and ordering with a second project remain unobserved. No verified default creation shortcut or local group context command.
3. **Create Project dialog.** Frame 163225, still without video time, shows a wide charcoal dialog, centered title, red close button, three columns, blue row selections, and lower-right outlined Create beside Cancel. Locations lists Company Workspace, Version Control and Local Projects with icons. Project Type has expandable PCB, Multiboard and Harness groups containing `<Empty>` and versioned templates. The right column has Project Name, Description, Version Control, Constraint Management, Advanced expanded with two browse fields, and collapsed Parameters. Colored annotation outlines are external. **Company Workspace is selected.** Local Projects is visible but its selected form, defaults and browse behavior are unverified.
4. **Local destination.** [Creation chapter](https://www.altium.com/documentation/altium-designer/creating-projects-documents) confirms local folder support. Choose Local Projects, PCB → `<Empty>`, name and local destination, then Create. The [tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) shows automatic same-name subfolder creation for Workspace working copies. Local folder derivation, local applicability of Workspace naming restrictions, collision response, permissions errors, button enablement, Escape and default focus need evidence. Cancel and close are visible. Check cancellation and failed creation preserve prior work and permit correction.
5. **Empty project result.** Frame 160506, same tutorial, timestamp hidden. Project filename now appears in title bar, File/View/Project/Window/Help and Share are visible, Projects header is blue, group row remains outlined, expanded green project row under pointer contains an indented red folder `No Documents Added`. Extensions remains visible and Panels sits lower right. This shows a shell without a placeholder schematic. Storage mode is not evident.
6. **Add first sheet.** [Tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) and [creation chapter](https://www.altium.com/documentation/altium-designer/creating-projects-documents) show project-row right-click → Add New to Project → Schematic or Project → Add New to Project → Schematic for the active project. An unsaved blank `Sheet1.SchDoc` opens in the design area and appears under Source Documents. Configured default templates may apply. Check targeted project versus active project when two are open.
7. **Save and feedback.** Tutorial uses document-row Save As, project directory, basename, Save, automatic `.SchDoc`, then project-row Save to persist membership. [Projects panel](https://www.altium.com/documentation/altium-designer/projects-panel) marks modified files and projects with asterisks and modified document tabs likewise. [Saving Projects and Documents](https://www.altium.com/documentation/altium-designer/saving-projects-documents) distinguishes File → Save As, active document Ctrl+S, toolbar, tab and panel Save, focused panel item Save and File → Save All. Saving the project alone does not save its sheets. Check each dirty marker independently and reopen to verify linkage.
8. **Recovery and revision.** [Saving chapter](https://www.altium.com/documentation/altium-designer/saving-projects-documents) documents grouped save/discard decisions for closing with multiple modified documents. Subsequent Save As replaces the project link and preserves the prior file. [Creation chapter](https://www.altium.com/documentation/altium-designer/creating-projects-documents) distinguishes excluding a link from deleting the file. Tutorial continues with sheet properties, template and grids. Verify cancellation of first Save As leaves the unsaved sheet recoverable, then retry, reopen, revise and save. Exact first-save cancellation, error visuals, single-item close prompts and editor appearance are unobserved in these frames.

### V4 comparison after disclosure

Inventory 1 maps to V4e, 2 to V4a/d, 3–4 to V4a–c, 5 to V4d/e, 6–8 to V4d and prior R01/R02 checks. REF-02 supplied local form independently of the initial Workspace frame. Discovery returned before draft e0cf4793 was disclosed. Minor D1 initial keyboard focus and D2 visual states including the empty-project icon added and accepted in 8250d33e. Empty default, welcome substitution and adaptive sizing are local.

### V4 implementation and desktop replay

Linux KWin, isolated 1920 × 1080 displays at 1×. X11 startup New Project, empty default and selected Power template, occupied folder rejected with sentinel preserved. Escape and retry as multi, red folder under the new project, context Add New to Project → Schematic, Ctrl+S cancel then retry as logic. Restart on multi.edaproj showed logic.edasch under Source Documents and active. Native Wayland dirty sheet, File → New → Project, typing replaced the default. Escape retained unsaved grid edit. Retry starter created Sheet1 and PCB1 alongside the original session. Frames under target/retro/visual/{x,w}/v4*.png. Checked against 160404/0506/0529 and 163225 plus Local reference. Local choice and path replace hosted controls. No presenter highlights.

Independent review of e79c1b64 passed normal sizes, validation and recovery. At 420 × 320 in both hosts keyboard focus moved below the scroll viewport. Empty-project caption also clipped in narrow Projects. See v4r/tab.png, tab2.png and created.png.

d1b4445f corrected Tab scrolling but still lost initial typing in welcome and justified the short first line. Final c8b12851 (diff SHA256 faf35e79) passed independent X11 retest on both welcome paths and editor at 420 × 320 plus standard 1180 × 750 welcome. Clean wrap, immediate typing, Tab, Escape and expected directories, see v4r/final. Architect repeated native Wayland welcome button, typing test replaced the placeholder, Tab showed Folder and Escape cancelled (w/v4typed). X11 missing recent path error recovered when the temporary directory returned (x/v4missing and v4recover). No fresh OS picker, drop or remote coverage.

Locked workspace build, fmt, Clippy with warnings denied, 1447 tests passed, 33 ignored. MCP, Linux desktop X11 and KWin (test compositor without lock screen), Windows GNU check, 142 workflows and 86 rule pairs passed.

## V5 · independent discovery before disclosure

### V5 independent discovery · 2026-12-22

All sources inspected this date. [Tutorial](https://www.youtube.com/watch?v=mbP7m_QsJWI) identifiers below are local capture times. Playback timestamps unknown.

1. **16:05:29, SchLib.** Dark desktop, compact sans text. Top title centered, Search and window controls right. Menus below with workspace controls right. Projects left, blue header and selected file. Tabs start above white gridded canvas beside Projects. Extensions, numbered SchDoc, PCB, PcbLib and active SchLib have colored type icons, small gaps and no persistent close crosses visible. Crosshairs, lower Models/preview area, status and Panels below.
2. **16:05:49, schematic.** Medium-gray active tab with trailing asterisk against charcoal neighbors. Manufacturer Part Search docked right with blue header. Rounded dark Active Bar centered just inside remaining canvas top, wider than library version, tightly spaced colored symbols. [Editor tools](https://www.altium.com/documentation/altium-designer/design-environment-elements) show hover descriptions, click to execute, tiny white lower-right triangles for alternatives via one-second hold or right-click. Last choice becomes default.
3. **Quick Access.** Upper left above menus, gold application mark, single and stacked disk, two folder variants, curved undo/redo arrows. White Save All Documents tooltip at 16:05:29. Undo brighter at 16:05:49. **16:31:20** cropped File > New > Project cascade with blue hover rows, one muted disk visible, both arrows muted. Editor tools document exit, Save, Save All, Open Project and history-dependent arrows. Exact configuration varies.
4. [Activation](https://www.altium.com/documentation/altium-designer/opening-projects-documents) via Projects, tab, Window list (nine), Ctrl+Tab or reverse with Shift in opening order, [history](https://www.altium.com/documentation/altium-designer/shortcut-keys) Alt+Left/Right. [Preferences](https://www.altium.com/documentation/altium-designer/preferences/system) include last-active switching, grouping, multiline and remembering windows by kind. Projects follows focus.
5. **Arrangement** per Activation. Right-click tab for Split Vertical/Horizontal or Tile All (Shift+F4). Window offers horizontal/vertical tiling. Drag between regions. Each displays one active document, one globally focused receives subsequent opens. Merge All reunites regions. Drag outside or Open In New Window detaches. Window can arrange separate windows horizontally/vertically.
6. [Santos §§6–7](https://plopcon.org/proceedings/plop/2006/Connection_to_the_Earth/a25-santos.pdf) independently describes tab handles, four side splits or center stack, pointer/area feedback, release revalidation before removal, collapse empty source. Infer invalid drop preserves layout. Altium preview geometry, Escape, within-strip reorder, floating return and last-window closure remain unverified.
7. **Derived recovery check.** Move dirty sheet beside PCB, refocus, place wire, undo/redo, merge, [save via tab](https://www.altium.com/documentation/altium-designer/saving-projects-documents), reopen and verify intended sheet changed alone. Challenge canceled drag and dirty close separately.

### V5 comparison

Inventory 1–3 mapped to V5a, 4–5 to DW1–5,7 and DC-253 G1–3, 6 to V5b/c, 7 to V5d. Reviewer compared 5bc39cf4 after discovery. Major D1 projected size after removal, D2 grouped alternatives and minor D3 explicit chrome comparison, D4 real subsequent edit added in 6af8fdee and independently approved. Directional document guides and fallback are proposals.

### V5 live desktop

Linux KWin Wayland and X11, private 1920 × 1080 displays 1×, f36cd52a. Disposable Power IO hierarchical, target/retro/visual/{x,w}/v5. Open IO after toggling visible grid. Drag inactive dirty main tab, Escape preserved IO focus. Held, left, projected and undo show guide anchored to right sibling with preview occupying the projected left half and actual result aligned. Right, top and bottom drops, center reunite, insertion cue and Escape, outside drop and return over exposed editor and over blank main passed. Named dual layout restored top and bottom panes after Window → Merge All. Fresh launch opened saved sheet.

After split Quick Access Undo cleared dirty mark, Redo restored it. Save, toggle grid in moved pane, undo/redo and save. Reopened with visible grid off. sha256sum against v5/before showed only power_io.edasch changed among sheets. Quick Open Project chooser cancelled. Hover Save All Documents. Compared active gray/blue accent against dark tabs, asterisk, disk, folders, dim and enabled arrows with public captures. Active Bar secondary and one-second hold showed Wire/Junction/Net Label, last choice highlighted after selecting Junction. PCB secondary offered Route/Un-Route, selected Un-Route and cancelled, repeated click then Escape. Added approach retained local persistent close and native title.

Review finding from architect: x/v5/returning.png has contradictory simultaneous Stack and New window cues at cross-window handoff. Native Wayland held the grab and displayed only the edge cue. Both correctly rejoined on release.

Independent Xvfb v5r at 1× confirmed visible states including narrow toolbar overflow, guide eligibility, secondary cancel, Active Bar rejection and a wire edit after transfer with Undo, Redo, Save and explicit reopen. Focused tests cover nested and stale targets. Automatic startup restore with preference enabled, physical display crossings, mixed owners and disabled close not freshly observed. Earlier DW and DC-253 checks remain applicable to unchanged routes.

Final 2b29571f KWin replay (return2, join2, panels) showed just Stack on X11, source-edge cue alone on native Wayland, one successful return each. Pinning Components centered the bar between docks on both.

Independent X11 retest of 2b29571f passed moving back and forth across windows, outside and over arrow and body with one cue. Ten drag tests passed.

Locked workspace build, fmt, Clippy with warnings denied, 1451 tests passed, 33 ignored. MCP, Linux desktop X11 and KWin (test compositor without lock screen), Windows GNU check, 142 workflows and 86 rule pairs passed.

## V6 · discovery before disclosure

### V6 independent discovery, 2026-12-22

1. [Preferences](https://www.altium.com/documentation/altium-designer/preferences) applies across projects. Use the upper-right gear near Home and Workspace, distinct from global Search. In schematic or PCB, [T then P](https://www.altium.com/documentation/altium-designer/shortcut-keys) opens that editor’s General page or its previously visited page.
2. Supplied documentation capture 16:20:52 (1156×903) isolates the dark Preferences dialog, centered title, red close X. Magnifier Search sits above a quarter-width tree. Click category name or disclosure to expand, then an indented page for details. System expanded, General selected blue, other categories including Data Management, Schematic and PCB Editor collapsed. Orange outline appears editorial. Right icon and System – General banner precede stacked section bars, startup checks, selection behavior, reload radios and dimmed localization dependencies. Advanced sits lower right.
3. Changed page becomes bold with trailing asterisk. Footer split actions Set To Defaults (page, selected parent branch, all), Save, Load and disabled Import From sit opposite outlined OK, Cancel and disabled Apply in this state. Search matching, no-results recovery, gear landing, close/Esc and post-Apply cancellation semantics unverified.
4. [Properties](https://www.altium.com/documentation/altium-designer/design-environment-elements) via bottom-right Panels or F11 follows selection. Double-click object for its properties. Clear selection on blank SchDoc space for [Document Options](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document), also reachable by double-clicking sheet border.
5. [Supplied tutorial](https://www.youtube.com/watch?v=mbP7m_QsJWI) capture 16:06:42 (1919×1080, playback time unknown) shows menus, document tabs, floating tools above populated gridded LDO circuit, coordinate/grid status below. Right quarter dock has pin/close, filter, own Search, General/Parameters tabs, Nothing selected and panel tabs below. Selection Filter and General folded, Page Options expanded. Template / blue Standard / Custom, A 9500×7500 mil, Landscape, checked Standard title block, zones enabled 4×4 Upper Left. Zone origin governs border numbering.
6. [Setup tutorial](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) chooses Workspace ANSI B Landscape template, limits update to current document and new parameters, confirms twice, sets visible/snap grids to 100mil, View » Fit Document, Projects sheet right-click Save. Switching to Standard or Custom removes template use. Reopen and revise size, check border, zone labels and circuit placement as proposed follow-up. Invalid inputs, undo and output unverified.

### V6 comparison

Discovery 1–3 to V6a/b, 4–5 to V6c, 6 to V6c/d with a local template. After comparison with 24489e22 the reviewer required major R1 separate provider and ordinary saves, R2 visible hidden validation, minor R3 keyboard and alternate entries. Added and approved at ad25d64e. System General by gear and filter semantics are provisional.

### V6 live evidence

Linux KWin X11 and Wayland 1× 1920 × 1080, fresh profiles and independent hierarchical Power IO copies. See target/retro/visual/{x,w}/v6. Draft gear showed missing glyphs and centered captions, corrected before review. a9658a77 gear2 matched tree, search icon, selection and section bands of 162052. Checked General reopen group and Navigation cross select (two stars), scoped reset, zzz no matches, clear, Apply, another edit and Cancel. Gear showed saved General option. T P opened schematic General but forgot a Colors visit on repeat.

F11, pin, Standard/Custom strip, Portrait and Parameters title demo, Apply Page Options, Undo restored landscape, Redo and Save retained portrait. IO.edasch hash unchanged. Explicit restart restored portrait page with border, top-left zones and title. Border double click reopened page controls, selected J1 showed component header, blank click restored document controls. Compared with 160642. Shrinking page leaves existing circuit coordinates untouched, including items extending off the smaller page. No live provider operations.

Independent isolated X11 confirmed startup, editor and orientation flow. R2 real invalid PCB rotation reason overflowed at 420 × 320 (v6r/bad3). R3 last visited page lost. Final e5e75448 on both KWin hosts, Colors → Escape → T P returned to Colors, first PCB T P to PCB General. See colorsagain and tpPCB. Gear close control is themed, trees reflect supported pages, Properties uses segmented orientation. Alternate menu/context routes not all replayed. Broader settings coverage retains branch/all reset and additional AD pages outside this redesign.

Independent final Xvfb :155 retest passed real error, Show and scoped reset at 420 × 320. T P returned to Colors and PCB Interactive Routing independently (v6r/fix*). A preliminary launch inherited a display, received no input or project, and was stopped. Reviewer found no profile changes. Only isolated runs count.

Locked workspace build, fmt, Clippy with warnings denied, 1455 tests passed, 33 ignored. MCP, Linux desktop X11 and KWin (test compositor without lock screen), Windows GNU check, 142 workflows and 86 rule pairs passed.

## V7 · discovery before disclosure

### V7 independent discovery, 2026-12-22

1. [Tutorial](https://www.youtube.com/watch?v=mbP7m_QsJWI), supplied Screenshot_20261222_160549.png, capture 16:05:49, playback timestamp unknown. Observed 1920×1078 dark desktop, title/quick actions/search, menus and Workspace controls, left Projects tree with modified SchDoc selected, document tabs above pale gridded blank schematic, floating centered Active Bar, Editor/project tabs, coordinate/grid status and bottom-right Panels.
2. Same frame, right quarter dock, blue Manufacturer Part Search title with menu/pin/close, bottom Components and active search tabs. Funnel, Connectors dropdown, split Save and pane icon above Search/history and gear. Removable “terminal” and “Number of Contacts: 2” below, pointer on second ×. Scrollable Manufacturer Part/Description grid, leading icons, white thumbnail tiles, blue part links above makers, thin colored stripes, wrapped descriptions, full blue selected row. Results count above collapsed Details.
3. Documented [Components](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components) and [Manufacturer Part Search](https://www.altium.com/documentation/altium-designer/components-libraries/searching-manufacturer-parts) open via View » Panels or bottom Panels. Components also via schematic main/context Place » Part, P then P or Active Bar Part. Components adapts to compact category/filter menus. Manufacturer search offers manual layout toggle.
4. Components lists placeable library sources. Choose category/library, search including * wildcard, click active query to revise, sort by header, refresh retaining selection. Parametric filters specific to Workspace. Inspect selected Details parameters, models, part choices and datasheet where available.
5. Manufacturer search combines Enter query, category and contextual Filters. Uncheck or remove individual criteria, click query to edit, retry Enter if stale. Distinguish model quality/absence icons from lifecycle stripe hover. Details exposes models and supply information. Context or button menu Place uses Content Vault directly. Workspace Save creates a component separately.
6. Components row Enter, double-click, context Place or Details Place starts floating placement. Click to commit, repeat, Esc/right-click ends. Drag-drop places once. Floating panel fades during context placement. [Placed components](https://www.altium.com/documentation/altium-designer/schematic/placed-components) support Space rotation, X/Y reflection and Tab editing before placement, then double-click Properties to revise designator.
7. Unknown exact empty/error appearance, focus timing, model-less action feedback and narrow breakpoints. Frame shows neither expanded review nor placement. Provider content and service behavior cannot be inferred for local data.

### V7 comparison

Discovery 1–2 correspond to V7b/c/d, 3–4 to V7a/b, 5 to V7c and 6 to V7a/d, 7 bounds claims. Reviewer compared 0b6f138a and raised major D1 resistor resolution ownership, D2 deterministic public catalog coverage and minor D3 preview and detail hierarchy. Revised 59276855 approved. REF-04 marks a chapter, precise frame time unknown.

### V7 desktop

KWin native Wayland and X11, separate project copies at 1920 × 1080 1×, target/retro/visual/{x,w}/v7. View → Panels → Manufacturer Part Search, pin, Project + examples (offline), 20k Enter. Initial run surface mount narrowed two to one, removing the chip and resubmitting restored two. Components no match and Clear returned the generic list. Initial build had missing Details and pin glyphs and reverted to public source after placement. Ctrl+S presented a coupled document list that the trial did not confirm. Restart confirmed those trial edits were unsaved.

On ec44ff7e repeated offline search and selection. Chosen showed 0603 versus axial and corresponding models, two rows, blue selection, count above Details. Pinned panel kept source and selected result during placement. R2 via supplier Place, R3 via single project-row drag, R4 and R5 via double click and two placements then Escape. Quick Access Save All, restart on explicit path retained all four and 20 kΩ labels on both backends (multi2, persist). These are isolated placement gestures, no electrical or overlap check implied. Compared to 160549. Narrow dock has scrolling tabs, identities and package information in lieu of photos and global stock. Synthetic tests cover focused Enter behavior, narrow public results and provider state without account access.

Independent Xvfb :167 at 1600 × 960 reproduced ordinary flow and verified search reset on owner change, close, reopen and removal. Minor horizontal overflow at minimum dock width in verification text and package input (v7r/hover and filters). 0108c2cd KWin on both backends replayed pinned offline 20k then dragged edge to minimum, confirmed stacked rows and fully visible filter fields (min3 and minfilter). No hosted comparison or live provider testing. Floating placement of this new panel not manually replayed.

Independent 0108c2cd retest revealed overlapping details below the scroll boundary with Filters expanded (v7r/retestRepeat). Corrected height allocation in 66c166d8, with a 144 × 810 rendered bounds regression. KWin repeated minimum width expanded filters, scroll to bottom, inspection of pin mappings and verification (bottomfinal). Independent Xvfb 1600 × 960 and 1600 × 720 both passed at minimum width with placement and Escape (v7r/final*).

Locked workspace build, fmt, Clippy with warnings denied, 1459 tests passed, 33 ignored. MCP, Linux desktop X11 and KWin (test compositor without lock screen), Windows GNU check, 142 workflows and 86 rule pairs passed.

## V8 · discovery before disclosure

### V8 independent discovery, 2026-12-22

Read linked Altium pages and supplied `~/Downloads/AD screenshots/Screenshot_20261222_HHMMSS.png` on this date. Times identify files. Playback positions unknown.

1. [Create](https://www.altium.com/documentation/altium-designer/tutorial/creating-project-schematic-document) via File → New → Project. 163225 shows locations, PCB → Empty selection and populated name/details columns, Advanced expanded, Create/Cancel below. Company Workspace selected. Local Projects fields uncertain. Exclude presenter outlines. Exercise Cancel and retry.
2. 160549 shows dark [workspace](https://www.altium.com/documentation/altium-designer/design-environment), top utilities/search, menus, icon-bearing document tabs, floating Active Bar and bottom editor/status/grid/Panels strip. Left Projects toolbar and search precede indented expanded Source Documents with blue selected row. Project context → Add New to Project → Schematic or [File → New → Schematic](https://www.altium.com/documentation/altium-designer/schematic/setting-up-document). Check renamed saved sheet in tree and active tab.
3. Compare empty pale graph paper (160549) with populated sheet (160642), faint minor and stronger major lines behind blue wires, junctions and labels. Ctrl+wheel zoom, right-drag pan. Exact scale unknown.
4. [Panels](https://www.altium.com/documentation/altium-designer/working-with-panels) via View → Panels or bottom Panels. Close and reopen. Switch bottom tabs. Drag name/tab individually versus group caption. Capture blue center preview, edge arrows, reorder insertion arrow, released grouping and Ctrl suppression. Document-tab drag and Escape behavior unresolved.
5. 162052 Preferences shows searchable category tree, highlighted System → General, grouped checkbox/radio controls and disabled options, defaults/save/load opposite OK/Cancel/Apply. Check edits then Cancel and reopen.
6. 160642 right Properties shows Document Options, General/Parameters, Standard sizing, zones and nothing selected. [Double-click component](https://www.altium.com/documentation/altium-designer/tutorial/capturing-schematic), edit designator, deselect and verify sheet mode returns.
7. 160549 Manufacturer Part Search shows filters, thumbnail rows, blue selection and Details. Distinguish [Components](https://www.altium.com/documentation/altium-designer/schematic/searching-placing-components) compact filters. Exercise clear/search and placement cancellation.

Local proposal: repeat fixed fixture captures on X11 and native Wayland, including narrow/scaled states. Record dimensions, scale and build. Reject missing states and inspect visible differences independently.

### V8 comparison

1 maps to V4 and REF-02, 2 to V2–5 REF-01 and 03, 3 to V1 REF-05, 4 to V2,5 REF-07, 5–6 to V6 REF-06 and 05, 7 to V7 REF-04. Review of d5c19575 flagged major D1 distinct state cues and negative body control, D2 explicit dirty transition and failure integrity. Added in 73ab0ad5 and approved. Harness is a local engineering check. Completed creation, provider rows, placement, persistence and native Wayland remain separately exercised.

### V8 manual counterpart

On a0a652c, native Wayland KWin 1920 × 1080 at 1× fresh profile and no shared desktop bus. See target/retro/visual/w/v8/{start,create,welcome,root,guide,back,prefs,prop,comp,mfg,offline}.png. Welcome → New Project → Escape. Explicit hierarchical Power IO copy, visible grid and selected source, hide grid, open IO, hold dirty main over left arrow, Escape restored IO and retained asterisk. Return to main, Ctrl+Z restored grid, preferences tree and cancel, F11 Document Options, Components tab then Manufacturer Part Search with blank query, switch offline. All seven disposable design files compared byte-identical to before. Source frames remain external.

Initial X11 run 0ea7a836 with 16 captures at target/visual-hnzbvjz8 and independent visual-zf_3v8vt matched the three columns, adaptive footer, visible tree, grid, guide and sidebar roles. Three findings remained. The unsubmitted default public provider was still selected, copying the dirty canvas over the sibling and cancelled state passed incorrectly, and a supervisor SIGTERM left child processes behind. Reviewer cleaned up the interrupted trial. All three require retest.

Final harness d48f0370 on a0a652c. Architect run target/visual-uowu18ua produced 17 PNGs plus manifest at 1280 × 800 and narrow Create 740 × 540, 1×. Checked explicit Project + examples (offline), exact option and filter disclosure. Same script, additional SIGTERM handling on test entry. Independent Xvfb target/visual-x3jcqn4r passed all nine tests. Stale sibling, erased content and wrong-panel substitutions fail as expected. Both entry points exited with cleanup on SIGTERM, including interrupted test manifest target/visual-tc5lt1vg. Reference comparison supports the visible hierarchy. No claim of hosted workspace or live provider behavior. All capture paths are local ignored artifacts.

The initial workspace run reported contention on a .retry file in publication_roundtrip_and_local_history. Three isolated repeats and the complete unchanged suite passed. See target/retro/visual8/{initial,focused,tests}. Cause unconfirmed. If repeated, investigate file lock lifetime in the next free-document history verification. No changes to history behavior or tests.

Locked workspace build, fmt, Clippy with warnings denied, 1459 tests passed, 33 ignored. MCP, Linux desktop X11 and KWin (test compositor without lock screen), Windows GNU check, 142 workflows and 86 rule pairs passed.

## Landing feedback

2026-12-23 · W11, ENV-001 and ENV-002 · [PA3–4](../specs/retro-03-panels.md) and [V5b–c](../specs/visual-v5.md). Derived from the public chapters linked there. No installed Altium comparison. Use two private copies of routed Power IO under KWin X11 and native KWin Wayland, each on an isolated 1920 × 1080 display.

1. Open the PCB, run batch DRC, hold Messages over the board, then over Projects and its lower quarter. Expect a float frame, grouping marker, then a lower tile. Release. Compare the new tile to its outline including space vacated by the bottom dock. Extract the tab and rejoin the upper group.
2. Drag the schematic by its document tab over the PCB tab, outside the window and back onto the right guide. Check the insertion line, new-window cue and resulting right pane. Cancel a subsequent panel drag with Escape.
3. Float Projects by dragging its name over the sheet. Grab the floating caption, visit the four edges, return to the sidebar and release. Expect the indicated edge to track the pointer independently of the original float position.
4. On Wayland, check the alternate native window entry from the caption menu.

The baseline lacked panel feedback over empty canvas. Moving a detached caption to the left edge on Wayland could select an unrelated target near the original panel. The renderer subtracted one window's local origin from a point in another. The independent review also found partial target enumeration, pre-collapse shading, popup bounds, overlap ordering, faded-panel focus and editor drops behind floats. The implementation uses the last complete geometry pass for immediate native previews and current geometry at release. Local floating panels follow egui layer order. No design command or document write is involved.

### Results

- X11 and native Wayland passed the held Messages preview, lower-half release, schematic insert cue, right split, Escape and four-edge sweep. Projects joined Navigator on release on both. The exposed workspace edges show handles. A panel body offers directional splits where the tile has room. The source stays in place during preview.
- Native KWin Wayland also passed **Move to Separate Window** and **Float in Main Window** from the caption menus. Native X11 keeps its existing independent windows. Physical second monitors, mixed scaling, Windows, macOS, and continuous motion between separate Wayland windows remain unverified. Separate Wayland panel windows require the menu to return to in-workspace drag.
- Independent static recheck cleared the blocking findings. A final snap correction uses visible frames and excludes separate windows of unknown position. Locked workspace gates passed with 1,685 tests and 33 ignored. Rebuilt the debug executable, repeated 13 panel tests, formatting, warnings-denied Clippy and desktop gestures after the snap correction. MCP and both Linux desktop smoke tests passed. Local captures under target/retro/visual/{x,w}/dock6 and w/dock7.

## Frame ownership

2026-12-23 · [PA3](../specs/retro-03-panels.md#frame-ownership--pa3--2026-12-23) · ENV-001 · W11. Reviewed [Working with Panels](https://www.altium.com/documentation/altium-designer/working-with-panels), grouping and moving. This is a public-documentation comparison. Independent static review found no blockers.

The existing layout already stored only panel IDs as tabs. The old split badge named the first eligible panel, which could be inactive. The revised cue identifies the frame and direction. Frame operations now handle splitting and tab insertion separately. The preliminary Messages exception was withdrawn. The panel ID used to find a target cannot become a parent.

| Routed Power IO exercise | KWin X11 | Native KWin Wayland |
| --- | --- | --- |
| Run batch DRC, drag Projects by name onto the middle of the bottom frame, click Messages | Peer tabs, Messages activated | Peer tabs, Messages activated |
| Drag the Projects tab to the right split, then return Projects to the left group | Both visible, then bottom frame collapsed to Messages | Both visible, then bottom frame collapsed to Messages |
| Drag Messages below the left group, switch Navigator, PCB and Projects | Split frame cue, Messages stays visible | Split frame cue, Messages stays visible |
| Close, reopen, switch from schematic to PCB | Split restored, PCB tab returned | Split restored, PCB tab returned |

Disposable copies and isolated profiles only. Evidence under target/retro/visual/{x,w}/frame1. Regression tests cover all four sides, tab order, retained hidden members, reverse insertion and layout serialization. Existing caption-group, floating and popup paths use the same receiving code. Their alternate gestures, Windows and macOS were not repeated here.

## Tab ownership by display mode

2026-12-23 · ENV-001 · W11 · [PA2–4 and public examples](../specs/retro-03-panels.md#tab-ownership-by-display-mode). The prior frame audit verified group membership, but did not check whether both the rail and expanded tile painted tabs. The author's two screenshots identified that gap. Expected outcomes below were exercised with separate Power IO copies and isolated KWin profiles.

| Gesture and expected result | X11 | Native Wayland |
| --- | --- | --- |
| Run batch DRC. Pinned bottom frame shows one Messages tab. Unpin and hover. Only the edge button remains below the expanded content. | Passed | Passed |
| Move away, then click the button, leave and click in the editor. Hover retracts, click holds until dismissal. | Passed | Passed |
| Float Messages from its edge button. Drag Projects over its center and side, then Escape. No tab strip or grouping or split target on Messages. | Passed | Passed |
| Redock by the caption. Drop Projects on the bottom rail. Check the insertion marker and switch to Messages. One rail with two peers. | Passed | Passed |
| Drag the caption background of the group into the workspace. One floating frame with both tabs. | Passed | Passed |

Regression tests exercise tab-row height, rail marker anchoring, blocking an obscured frame, rejected direct joins and splits, restoring a group and upgrading a legacy standalone Components layout. Independent static review prompted fixes for legacy membership and marker clipping. Physical multi-monitor, macOS, Windows and alternate context-menu paths were not repeated. Local captures under target/retro/visual/{x,w}/owner1.

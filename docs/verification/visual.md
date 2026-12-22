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

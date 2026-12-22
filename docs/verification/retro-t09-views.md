# T09 · PCB navigation checks

2026-12-22 · [Contract](../specs/retro-t09-views.md) · [Plan](../plans/retro-0.3.0.md). Linux x86-64 X11.

Independent design review returned a78805af. D1 panel paths, D2 preference steps and sphere capture, D3 mode orientation and recovery, D4 dense rendering and fallback, D5 projection controls. Rechecked and approved at 027ae311. DC-163–167 cover separate tasks. 2D currently displays only the top orientation.

Baseline Power IO copy at 2ff370b. With Num Lock off keypad views did not change the image. Enabled Num Lock. Num7 showed edge view, Num0 isometric, Num9 matched row 9, Ctrl+Num1 bottom differed from Num1 top. Both top shortcuts produced the same viewport image.

Generated an 8 × 8 array of cylinders (radius 0.21 mm, pitch 0.55 mm and three different heights), attached it to C1–3. OpenCascade readback counted 195 solids including two headers and the board. Moved J2 to bottom at (43,22) with 90° rotation on the disposable fixture. Reopened Z limits −6.73 to −4.73. This is a rendering stressor, not an electrically routed design for manufacture. Baseline Shift+right orbit, 30 increments of 40 ms plus capture time. All 30 viewport hashes distinct, unchanged between 350 and 750 ms after release. Selected C2 after rotation. Layers showed a software Vulkan adapter.

## Candidate desktop

- Dense fixture, diagnostic `COPPERFOLD_3D_TRACE=1` on software Vulkan. One 99,573-vertex upload and target allocation at 998 × 625. Top and Num1 matched, Ctrl+Num1 bottom then Ctrl+F returned top. At 778 px per 50 mm, Ctrl+Num4 shifted content left 198 px. At 519 px per 50 mm it moved 132 px. Ctrl+Num6 restored both images. Ctrl+Num8 and Ctrl+Num2 likewise restored the first. Ctrl+PgDn restored fit. Shift showed the circle before drag. Center Shift+right drag yielded 30 distinct samples, stable after release. C2 reselected after isometric reset. No new allocation after these camera changes, selection and Shift+Z twice.
- Forced `COPPERFOLD_3D_SOFTWARE=1` on same desktop. Layers reported software rasterizer, no upload trace, same C2 pick. L opened Layers & Colors, Ctrl+D switched to View Options. Changed projection and Show 3D Bodies and saw toolbar and canvas change. General Settings switched to 2D and back. Ctrl+Alt+2 reported top orientation at transfer. Ctrl+Alt+3 returned with corresponding horizontal board extent. PCB Editor → General default 30 and 500. Zero and −5 disabled Apply and OK with feedback, Cancel and reopen restored defaults. Set 45° and 250 mil. At 806 px per 50 mm the step moved 102–103 px, and two Num6 presses went from top to edge-on.

- At cec916e3 restarted and saw 45 and 250 in Preferences. Restored defaults. With Num Lock on, keypad 1/3/7/0 and Ctrl counterparts each produced distinct images. Num9, row 9 and then 8 matched. Row 0 matched Num1. View → Panels → View Configuration opened Layers & Colors. Viewport width change 1034 → 998 caused a new allocation and closing the panel restored width. Horizontal handle, vertical handle and ring gave 29, 30 and 29 distinct frames of 30 respectively, each stable after release.
- Independent reviewer returned cec916e3, I1 major. Same-frame pointer move with press or release dropped part of the orbit, including zero rotation for a 15 px sweep that normally rotates 7.5°. I2 major X11 View → Zoom In did not change the 3D view. Inspection found the menu queued 2D state.

## Retest 5ff5994b

Independent reviewer repeated both event order probes and the zoom routing check. Batched gestures matched separate frames, all ten reviewer checks passed. Implementer ran 15 focused tests. On the dense X11 copy, View → Zoom In enlarged the board and Fit All Objects recovered. Center Shift+right drag 29 distinct images and stable after release. Selected C2, 2 then 3 preserved rotated view, only one allocation so far. Window resize 1280 × 800 → 1170 × 710 → original rebuilt targets 1034 × 625 → 924 × 535 → 1034 × 625. Moving C3 via attached MCP to (35,20) produced a new 99,681 vertex upload. Selected C3 at the new location and Ctrl+Z returned the highlighted array to its original location. Closed without saving.

Formatting, locked workspace build and tests (1,232 passed and 33 ignored), Clippy all targets with warnings denied, MCP and desktop smoke, parity and Windows GNU cross-check passed. No physical GPU speed or FPS claim. No multi-DPI display transition, native Windows or macOS session, or exhaustive focus and shortcut combinations. Home and alternate mouse gestures outside the documented 3D table remain unverified.

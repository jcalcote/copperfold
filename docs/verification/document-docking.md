# DC-253 · Native tab return

2026-12-22 · [Contract](../specs/document-docking.md) · [Earlier failures](linux-desktop.md) · ENV-002. Baseline 78b7395. Independent design review returned aaf2925f. Approved 4b6c116f after G1–3 on drop priority, focus and the unified hit surface.

## Reproduction and controls

Power IO preview on independent 1920 × 1080 Xvfb servers. X11 client under KWin X11 and native Wayland client under nested KWin 6.7.5. The outer server feeds the nested compositor input. No user project. Baseline with DISPLAY absent on the Wayland client reproduced a missed return. The client trace recorded pointer release at 22:32:20.149839 UTC, leave at .149847 and enter on main at .149850 with local (455,196). A new detached surface then took the pointer instead. The entry belongs to the main editor at screen position (775,350).

## Auxiliary compositor test

Headless Weston 15.0.2, kiosk shell and Pixman. The replacement owner failed to appear within 15 seconds with Mesa Vulkan FIFO. A debug capture stopped receiving surface frame callbacks after initial presentation. Changing only Mesa presentation to mailbox restored startup and replacement three times on identical binaries. This isolates a working test configuration. The specific cause inside the graphics stack remains unproven. The optional test wrapper confines that setting to the Weston smoke process and its children. The KWin gate still exercises normal presentation. No change to installed desktop defaults.

## Independent native session handoff

Run independently on Windows and macOS in an interactive graphical login. Each session needs a separate checkout of the same reviewed commit and permission to operate the desktop. Do not share a mutable checkout or fixtures. Return evidence to the coordinating session. Never push a branch or upload screenshots as part of this check.

1. Record `git rev-parse HEAD`, working tree, OS build, display scale, monitor arrangement and input device. Build `cargo build --locked -p copperfold` with the pinned toolchain and run `cargo test --locked -p copperfold desktop::ui::windows`. Run `python scripts/smoke_desktop.py` with the platform's Python 3. Record these results separately from the gestures.
2. Copy `fixtures/power_io_preview` to writable temporary storage. Launch the debug executable on the copied power_io.edaproj. Drag by filename outside, capture before release, cancel, then repeat by glyph and release. Move the child using native chrome. Drag the tab back onto three widely separated exposed points. Require one view in the main window after each return.
3. Move TP1 on the schematic, then open the PCB. Start dragging the inactive dirty schematic. Cancel by Esc and by secondary press, then drop onto itself. The PCB must remain active. Reorder, detach and return over an occupied editor. Undo must restore TP1 in the intended sheet. Check Open In New Window, Merge All, icon preview and disabled middle-close. Repeat over a split and rapidly cross its divider just after releasing. The release position decides.
4. Where available repeat across different scales and displays, including negative screen coordinates. Check focus on return and view recovery after disconnect. Keep unsupported hardware cases unverified. Close without saving any remaining changes. Compare the original fixture hashes.
5. Return a row per scenario with commit, platform, action, observed outcome, expected outcome and evidence location. Separate passes, failures and untested paths. Include the shortest repeatable sequence and captured held/released frames for any failure. Keep screenshots local and free of private content.

## Linux review

Initial build under both backends returned from (775,350) and (1424,285) after detach. The held frame showed the document name and outside-release cue. Candidate d74e1345 used unified schematic resistor and PCB glyphs. TP1 moved on a disposable sheet, PCB opened, Esc and secondary cancel on the inactive dirty tab preserved the active PCB. Transferring the dirty schematic back and using Ctrl+Z restored TP1 on both backends. Open In New Window and Merge All exercised on native Wayland. A drop before the same inactive tab incorrectly activated it. Independent review also reproduced post-release motion changing the chosen pane in a single batch, both on the source and on receiver entry. Returned G1–2 together.

Independent retest accepted c307f572. Fourteen reviewer probes and 27 focused tests passed. Replayed self-drop, Escape and secondary cancellation on the inactive dirty tab with the PCB active. On both backends the PCB stayed selected and the asterisk stayed on the sheet. Detached and returned to the occupied editor at (1424,285), then undid the component edit. The four tab-strip captures matched across backends. Dropping on the exposed blank editor at (775,350) from the glyph produced a pixel-identical restored work area. Also exercised lower return at (965,756) on Wayland and (910,756) on X11. X11's offset child covered (965,756) with its edge and correctly stayed separate there. Split Vertical, visible region cue, release and same-strip reorder passed on both. Compared the source and test project files excluding transient .eda. No differences.

Enabled document previews and disabled middle close in temporary profiles. Middle click preserved the sheet. On Wayland the glyph showed a preview, the filename showed the path, and starting a drag removed the preview. With equal width grouping and five project owners, chose power_io.edasch from Multi rather than its Copy1 namesake. The moving cue, detached title and active project after return identified Multi. Prior [DW2, DW5 and DW7](retro-03-windows.md) and focused tests cover remembered placements and close review. Physical mixed-DPI and native Windows/macOS gestures remain unverified.

## Final replay · 2026-12-22

The group marker in ac555ac5 still rendered as a missing glyph. Code and scripts diff 32fd24df draws the dropdown triangles. Independent review passed all four control widths and 14 drag probes. On KWin Wayland and X11 the five-sheet dropdown displayed the triangle, the held cue identified Multi, and the detached sheet returned to the exposed main editor at (775,350). Both native KWin and auxiliary Weston smoke runs passed with no new core dump observed.

Formatting, locked workspace build, Clippy with warnings denied, workspace tests (1,433 passed, 33 ignored), desktop and MCP smoke, 142-workflow parity check, 86 rule pairs and Windows GNU target check passed. Native gestures on Windows and macOS remain open.

The [cross-probing tutorial chapter at 1:45](https://www.youtube.com/watch?v=A1ND2yq6bq0&t=105s) is indexed for single-screen split view. No verified footage of detached tab return or its held feedback. Keep the drag cue classified as a Copperfold design choice.

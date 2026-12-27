# Linux desktop acceptance

Run both backends on the same build for Linux desktop changes. Keep the two results separate. A Wayland login running Copperfold through XWayland counts as X11. A missing backend is unverified. Neither smoke result certifies mouse behavior.

Use a disposable profile for each test process group, including focused Rust tests and CLI checks. Saving even a temporary project can update the current profile’s History Index. On Linux, set `XDG_CONFIG_HOME` to a private temporary directory **before** running Cargo tests. For desktop exercises also isolate the home, data, cache and state directories. Use the same temporary profile for restarts within a scenario.

## Grouped smoke

Build with the pinned toolchain. The Linux CI job installs Xvfb, xauth, KWin Wayland, dbus-daemon and Mesa Vulkan. Use a virtual X server and a private KWin compositor. The Wayland wrapper removes inherited displays, supplies no X11 display and runs its own temporary D-Bus session without service activation. Do not start desktop portal services in this session.

```sh
cargo build --locked -p copperfold
xvfb-run -a env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u WINIT_UNIX_BACKEND XDG_SESSION_TYPE=x11 WGPU_BACKEND=vulkan python3 scripts/smoke_desktop.py
WGPU_BACKEND=vulkan python3 scripts/smoke_wayland.py
```

Both exercise visible ownership, attachment, routed Power IO DRC, save, restart during lock handoff and fresh reopen. Run once per accepted code batch. Use fresh copies for changed gestures on each backend.

## Interaction checks

Record compositor, scale, backend, fixture and build. Confirm the actual client backend. Check feedback **before release**, resulting state, cancellation, persistence and recovery. For windowing changes repeat [DW5](../specs/retro-03-windows.md) and the following cases.

1. Open a disposable Power IO preview. With just the schematic open drag the filename beyond the frame. Pause while held, observe the tab and target, then cancel. Repeat and release. Verify one view, one owner and intact pending edits.
2. Offset the detached window. Drop its tab onto the exposed main editor near each edge and in the center, repeating after moving the windows. Also try an occupied region, the type badge and the context menu. Check hover, cancellation and Merge All independently. Record any missed region or unintended new window.
3. Repeat affected focus, split, full-screen and close cases. Report physical multi-monitor and mixed-DPI coverage separately. For in-canvas drags check an intermediate frame, final location, connectivity and Undo.

## DW5 baseline investigation · 2026-12-22

Baseline e9f54c8, Fedora 44, KWin 6.7.5, 1920 × 1080 virtual screen at scale 1. Used separate copies of power_io_preview, one X11 client and one native Wayland client under nested KWin. [Altium document management](https://www.altium.com/documentation/altium-designer/opening-projects-documents) documents dragging out and Merge All. The proposed moving tab and target cues are local UX goals.

- X11 release outside detached. Drag back to exposed editor at (775,350) reunited the view. Native Wayland held tab showed no moving preview, then detached on release. After moving the child, dropping at (775,350) missed, (1424,285) recreated the child and (965,756) returned it. The user confirmed Merge All on their own Wayland session. No physical multi-monitor retest. See [DC-253 correction](document-docking.md).
- In desktop/ui/windows/render.rs, origin falls back to zero when the native position is absent. release_position queries X11 even for a Wayland client. Drop matching prefers the source when regions overlap. The drag paints only an insertion line inside a matching target. In bar.rs the type button selects the document but only the filename handles dragging.
- egui/eframe 0.37.0 and [winit 0.30.13](https://docs.rs/winit/0.30.13/winit/window/struct.Window.html#method.drag_window). The Wayland backend returns unsupported for inner_position. The public window move API moves an existing window. It does not expose a native tab drag source with the input serial, data offers and destination events. Raw handles alone do not supply this lifecycle.
- Original proposal, superseded by [ADR 0147](../adr/0147-document-drop.md). Use [Wayland data-device events](https://wayland.freedesktop.org/docs/book/Protocol.html) and destination-local coordinates for tab transfers. Keep move, cancel and drop semantics in the shared document host. Prototype a small backend adapter with the existing connection and event dispatch before considering a winit patch. Prefer upstream integration. Reject stale or foreign drag offers. Negotiate [xdg-toplevel-drag-v1](https://wayland.app/protocols/xdg-toplevel-drag-v1) for moving a detached surface during the drag where supported. The host advertises version 1. Retain explicit detach and merge commands without it. No global pointer query on native Wayland.
- [KiCad Cairo fix](https://github.com/KiCad/kicad-source-mirror/commit/85231a32808859af1d30bc6632211cf19d7f7894) retained rendered frames and presented them during GTK paint. A [separate input fix](https://github.com/KiCad/kicad-source-mirror/commit/473905d292dfd6def900031a939c7bf3759c390c) addressed pointer grabs. Neither establishes the cause of the earlier Fedora symptom. Copperfold needs explicit feedback and cross-surface targeting.

KWin virtual Wayland passed three isolated ownership runs including two with invalid inherited display settings. X11 passed on a separate Xvfb display. An earlier test bus activated KDE portal helpers without a display and caused aborts. Removed service activation and verified no further dumps. An exploratory Weston 15 headless kiosk run stalled during the replacement-owner check. Cause unresolved. Hosted CI unverified.

## Additional compositor check

On a machine with Weston 15 and Mesa Vulkan, run the optional headless check after the two standard gates.

```sh
WGPU_BACKEND=vulkan python3 scripts/smoke_wayland.py --backend weston
```

See [DC-253](document-docking.md) for the reproduced FIFO stall. Only this headless run requests [Mesa mailbox presentation](https://docs.mesa3d.org/envvars.html). Keep the default KWin run independent of that workaround.

## Opt-in desktop appearance replay

Run from repository root on Linux with Python 3.11 or later, Pillow with XCB support, Xvfb on PATH, libX11, libXtst, libseccomp, a kernel with pidfd support and the Mesa Vulkan software driver installed. Use the pinned toolchain. The existing desktop and Wayland smoke checks remain separate.

```sh
cargo build --locked -p copperfold
python3 scripts/smoke_visual.py
python3 scripts/test_smoke_visual.py -v
```

The first Python command prints a new directory under target containing the desktop log, PNGs and manifest. The second runs a replay plus negative checks. The harness uses an isolated display, temporary home, local sockets and a disposable hierarchical Power IO fixture. Do not point it at an existing display or relax the checks when a prerequisite is missing.

Compare wide and narrow Create to REF-02, Projects and tabs to REF-03, grid and toolbar to REF-05, Preferences to REF-06 and panel roles to REF-04/05 in the [reference index](visual-references.md). Inspect held.png before looking at drag-cancel.png. Expect one floating tab, a directional guide and a shaded preview. Cancellation must leave the sibling active and the unsaved marker on the original tab. Check Undo restores visible graph lines. On a mismatch inspect the named region and adjacent states at 1×. Check for a real regression before adjusting coordinates or tolerance. Repeat the [manual Wayland journey](visual.md#v8-manual-counterpart) for behavior affected by compositor input.

The scripted desktop is a fixed-size, dark-theme sample. Appearance checks use spatial features and changes between frames. They cannot certify every label, alternate theme, scaling factor, provider result, keyboard route or display server.

Source is the crates.io egui-winit 0.37.0 distribution (MIT OR Apache-2.0).
License files come from the corresponding egui 0.37.0 tag.

Copperfold changes the keyboard event translation in src/lib.rs. Upstream
maps Digit0 and Numpad0 to the same logical and physical key. For keypad
digits, omit the misleading physical row key while preserving the logical
key, modifier state and text input. PCB 3D mode uses this distinction for
orientation shortcuts with Num Lock on. Revisit when egui exposes key location.

## Linux URI drops · 2026-12-26

Copperfold's [M6](../../docs/specs/014-m06.md) adds an opt-in receiver in
`src/linux_drop.rs`. The crate manifest directly names dependencies already
locked for the Linux desktop. The implementation is project-authored against
the local winit 0.30.13 platform sources, x11rb 0.13.2 and wayland-client
0.31.15 bindings. Winit's `platform_impl/linux/x11/dnd.rs` resolves every URI
before emitting events, losing a whole list on one missing path. Its Wayland
backend does not emit dropped files. Revisit this integration when winit
delivers ordered unresolved paths and positions for both protocols.

- The main window registers an XdndProxy for its own XID. A separate X11
  connection owns the unmapped requestor. Selection conversion starts only
  on a copy drop. Closing removes the proxy property and drops the connection.
- Wayland uses one data device on the first seat with version 3 data offers.
  The private queue dispatches already-read events on a worker. It
  accepts URI offers only on the retained main surface. Selection offers are
  discarded on this device, leaving clipboard handling to smithay-clipboard.
  The sole unsafe operation borrows the display like the clipboard adapter.
  The receiver lives inside the desktop app, within the winit event loop.
  It retains an Arc to the window until after its state and queue have dropped.
  The worker creates and drops all proxies locally. No raw pointers cross
  threads. The desktop signals shutdown and joins it before teardown.
  Teardown releases the seat and device, destroys pending offers and closes
  the read pipe. Winit remains the owner of the display connection.
- A dedicated worker inspects the guest queue or proxy without redrawing
  the desktop. It waits up to 50 ms between checks, 10 ms during a drag.
  The stop channel interrupts that wait. Only actual drag events or errors
  wake winit. A bounded channel never waits on a UI read. Both Linux feature
  selections enable winit's raw window handle 0.6 API.
- Both paths limit the selection to 256 KiB with a five-second transfer
  deadline and request copy only. The app resolves the receiving view,
  validates local URIs and routes the result. Separate hosts, multi-seat
  switching, X11 INCR and older Wayland data devices are outside this adapter.
  File → Open and Add Files remain available.

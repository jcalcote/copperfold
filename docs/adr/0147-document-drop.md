# 0147 · Resolve document drops in the receiving editor

Accepted 2026-12-22 · [DC-253](../specs/document-docking.md) · [Trace and verification](../verification/document-docking.md)

The [Wayland input model](https://wayland.freedesktop.org/docs/book/Protocol.html) supplies local coordinates. The compositor can retain the pointer grab on the source until release. A native window's desktop origin may be unknown. Combining X11 root pointer coordinates and an assumed zero origin could detach a tab over an exposed destination.

Keep document transfer inside the existing shared editor host. Register target rectangles in each viewport's local space on every pass. Separate feedback while moving from the release event. Use fresh receiving-window entry and its first point, allowing one more rendering pass for an outside release without desktop coordinates. Discard the pending state on cancellation or completion. Use known desktop coordinates when available. Reserve the X11 release query for missing event coordinates on positioned Linux windows.

This works with the pinned safe APIs. It avoids another display connection on Wayland, exchanging document data externally or maintaining a toolkit fork. A compositor holding the grab can prevent a live destination highlight. The moving cue then stays at the source edge until the destination receives input. An outside drop with no eligible arrival detaches. An explicit Merge All stays available. Revisit compositor-managed live window dragging if upstream exposes suitable drag sources.

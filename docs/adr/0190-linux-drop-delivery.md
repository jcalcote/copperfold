# 0190 · Preserve complete native file drops on Linux

Accepted 2026-12-26 · [Workspace contract](../specs/014-m06.md) · [Review](../verification/014-m06.md)

## Context

The window backend resolves every dropped X11 path before delivery. A single missing document prevents the app from reporting the error or opening valid neighbors. Native Wayland delivery is absent in the pinned version. Editor documents and atomic CSV batches need different recovery policies.

## Decision

Keep native events in the existing [window adapter](../../vendor/egui-winit/COPPERFOLD.md). Receive bounded copy requests for the main window and retain order, position and delivery failures. Resolve editor or dialog ownership and local path policy in Copperfold. Reject a changed target, keep CSV validation atomic and report a missing editor document without skipping independent peers. Keep explicit Add Files and Open available. No engine or session protocol change.

Bind synchronous file choosers to their initiating host where supported. Do not retain borrowed chooser handles after the frame. Test fallback separately from portal ownership.

## Consequences

The vendor delta now includes X11 and Wayland transport. Keep lifetime, cancellation, size, timing and multi-window tests with backend upgrades. Check platform feature gates on changes. Reconsider the adapter once upstream provides complete ordered URI drops at the intended location. Limit claims to measured compositor, seat, target and source combinations.

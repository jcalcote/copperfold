# 0056 · Separate batch planning from reviewed application

Accepted 2026-12-17

Routing can take minutes and can fail partway through an otherwise useful job. Rerunning a search at commit would double that cost and could choose different geometry.

Use a revision-bound snapshot, explicit original connection list and removable speculative passes. Keep pre-existing routes immutable. Retain the best pass, including residual connections, for explicit application. Replay the actual additive proposals through the shared engine. Compare the final physical groups and findings to the initial board before publishing a single undoable edit. Keep job controls and strategies transient.

This uses memory for working copies and performs synchronous final validation. It permits useful partial results without leaving a cancelled run in the project. [Batch routing](../specs/batch-routing.md) records the search limits and public reference.

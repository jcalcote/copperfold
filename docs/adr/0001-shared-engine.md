# ADR 0001: One owner and shared engine

**Date:** 2026-11-28  
**Status:** Accepted direction; protocol details proposed in linked specifications

## Decision

One application process owns each open project. Its Rust engine is the sole authority for design mutations. Visible desktop, CLI, and MCP clients submit the same typed commands and read the same revisioned snapshots. The owner can run with or without a window. An existing visible session displays agent commits. Concurrent edits use expected-revision rejection; humans remain free to edit while an agent works. A project-wide undo transaction can reverse a committed agent change. [Commands](../specs/commands.md) and [session](../specs/session.md) define the first-slice protocol.

## Reason and consequences

This makes UI and agent behavior share one validation path and prevents competing writable copies. It adds local locking, IPC, stale-command handling, and visible revision refresh to the implementation. It does not settle the later presentation of in-flight human/agent interactions. A background owner is closed and reopened to become visible in the first slice; live promotion is deferred. The visible editor still follows the [Altium workflow reference](../specs/ui.md).

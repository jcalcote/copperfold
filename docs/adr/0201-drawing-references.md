# 0201 · Refresh each drawing independently and retain unresolved references

2026-12-27 · Accepted · [M8](../specs/016-m08.md) · [Review](../verification/016-m08.md)

## Context

Replacing a hole at the same coordinates with the same diameter can reproduce every printed number while invalidating a dimension. A second drawing of the same PCB may have a different variant or be awaiting separate review.

## Decision

Bind measurements and annotation branches to their original parent and source identities. Require an explicit choice to replace a lost reference. Last good geometry can guide repair on the canvas. It never establishes a current value or permission to publish. A legacy drawing without that geometry still identifies the unresolved reference.

Compare the current design inputs, including library and assembly data, with each drawing’s reviewed source. Refresh only the requested drawing from a coherent snapshot. Reject stale work and preserve sibling documents. Keep the legacy explicit whole-book refresh for automation. Editing an annotation cannot clear the need for import.

## Consequences

Older drawings can require an initial refresh. Preview and repair remain available while output preflights every sheet of every selected drawing. A clean drawing can print on its own. A combined delivery must wait for all its included drawings. A page range cannot conceal a broken reference elsewhere in a selected drawing.

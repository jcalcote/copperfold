# 0191 · Scope location marks to the owning document

2026-12-26 · [Navigation contract](../specs/014-m07.md) · [Review](../verification/014-m07.md)

## Context

A designer can return to a board location after reopening the board. Schematic navigation is transient. Camera history alone cannot identify a chosen point after intervening jumps, zoom changes or user origin changes.

## Decision

Store ten optional world points on the board through the ordinary revision-checked command and undo path. Use optional field 29 on Board/Data record 40. Absence means no marks and needs no rewrite. Each slot stores a point independent of the current origin and zoom. Keep schematic marks in the open document session. Recall changes only navigation state. Use a visible editor cursor without moving the operating system pointer.

## Consequences

Setting a PCB mark can dirty the document and produce a version control change. The mark carries no connectivity, rule, fabrication or assembly semantics. Compare exported manufacturing files independently of session and revision metadata. Existing KiCad imports start without numbered marks.

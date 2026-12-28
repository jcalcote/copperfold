# 0197 · Separate local library publication from consumer approval

2026-12-27 · [M4](../specs/016-m04.md) · [Independent libraries](0067-independent-component-infrastructure.md)

## Context

An author can revise a reusable part in one design and use it in others. A model name need not identify the physical recipe. A matching terminal designator need not indicate the same electrical function.

## Decision

Publish an explicitly reviewed set of immutable local successors or independent copies. Derive each from its own parent and validate the actual generated model. Source directory conflicts and changed inputs invalidate the pending save. Do not seed portable revisions from a coincident project purchasing group.

A second transaction in Item Manager applies selected revisions to a single project. Use the reviewed snapshot. A change of terminal functions requires explicit confirmation for each affected logical component, bound to the project revision and exact replacement. Both desktop and MCP pass through the engine check. Keep the board ECO separate.

## Consequences

Project undo has no authority over shared files. Report any incomplete cleanup following a write failure. A directory of independent files has no general crash-atomic multi-file commit. Inspect the directory after interruption. Locked devices and unresolved mappings require attention before application. Approval records an engineering choice for this operation and conveys no general equivalence between parts.

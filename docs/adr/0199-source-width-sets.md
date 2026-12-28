# 0199 · Preserve the origin of each transferred routing width

2026-12-27 · [Design](../specs/016-m06.md) · [Review](../verification/016-m06.md) · [Layer precedence](0149-layer-width-inheritance.md)

## Context

Two nets may both require 0.40 mm on Top. If one follows a shared value and the other has an explicit override, revising the shared value should change only the first. A snapshot of numbers alone loses this distinction.

## Decision

Resolve each bound separately. Net precedes class, then project. Inside each scope a local layer value wins, followed by local aggregate, shared layer and shared aggregate. Store missing entries distinctly from explicit equal values. Refuse contradictory peers. Validate the linked stack and every source interval before transfer. The stronger local PCB minimum policy in ADR 0149 still applies.

Keep set definitions and membership in the source. Through ECO publish the applied links, affected definitions, explicit values and scope comments needed to inspect or reproduce the current board. A change of ownership alone requires synchronization. Never let a disabled dependent change create an inconsistent board snapshot. Keep untouched copper at its actual width and report newly invalid geometry.

## Consequences

Changing a used set may affect hidden subscribers. Show impact before saving and preserve existing overrides. Detaching can retain the set's contributions as local values. Removing the width rule reveals the parent instead. A changed stack requires a reviewed mapping before saved layers can be reused. Legacy aggregate values remain usable. Source width sets are independent of PCB rule sets used for batch checking.

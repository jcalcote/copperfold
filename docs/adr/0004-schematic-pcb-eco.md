# ADR 0004: Schematic authority and reviewed Update PCB

**Date:** 2026-11-28  
**Status:** Accepted direction; row details proposed in linked specification

## Decision

The schematic owns logical component and pin connectivity. The PCB owns physical placement and routing. Stable IDs link them. Update PCB compares the two, offers an inspectable Engineering Change Order, validates enabled rows and dependencies, and applies executable rows in one undoable transaction. Invalid independent rows remain pending. See [domain](../specs/domain.md) and [ECO](../specs/eco.md).

## Reason and consequences

This follows Altium's documented schematic-to-PCB workflow and keeps changes to routes and placement visible before execution. The first slice does not claim unrestricted reverse synchronization. Component renames preserve stable links, while ambiguous relinks require explicit action. [Altium synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

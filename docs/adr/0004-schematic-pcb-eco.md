# ADR 0004: Schematic authority and reviewed Update PCB

**Date:** 2026-11-28  
**Status:** Accepted direction; row details proposed in linked specification

## Decision

The schematic owns logical component and pin connectivity. The PCB owns physical placement and routing. Stable IDs link them. Update PCB compares the two, offers an inspectable Engineering Change Order, validates enabled rows and dependencies, and applies executable rows in one undoable transaction. Invalid independent rows remain pending. See [domain](../specs/domain.md) and [ECO](../specs/eco.md).

## Reason and consequences

This follows Altium's documented schematic-to-PCB workflow and keeps changes to routes and placement visible before execution. The first slice does not claim unrestricted reverse synchronization. Component renames preserve stable links, while ambiguous relinks require explicit action. [Altium synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized)

### December 4, 2026 · Net splits and merges on a routed board

Treat the related membership and copper assignments as one ECO row. Removing an old net as a separate operation can delete routed copper while another row is moving its pads. Match by pad membership first and use a surviving name to suggest which PCB net identity to keep. Show the choice before execution. A connected copper island that touches pads of exactly one destination follows them. A bridge spanning both sides of a split retains its original assignment and geometry for review and repair. This decision preserves an undoable physical board across logical updates and uses the existing native records. Altium documents member and name matching plus manual pairing. The grouped row and island policy are Copperfold's implementation. [ECO contract](../specs/eco.md#review-a-net-split-or-merge) · [Linux walkthrough](../verification/net-split-merge/README.md)

# 0138 · Preserve occupied drill pairs when publishing a stack

Accepted 2026-12-22 for [V08](../specs/retro-v08-stack.md). Revises the propagation rule in [0045](0045-layer-stack.md). Retain the explicit per-hole technology from [0062](0062-portable-kicad-import.md).

A four-foil project had an L1–2 laser hole. Removing its definition left the same layer mask but changed the drill program to mechanical. Comparing only the mask missed both this change and the loss of a smaller L2 land.

Before publishing a replacement, compare each existing via's effective process, physical endpoints, reached layers and diameters. A through barrel traverses new layers by construction. Retained lands keep their dimensions. Reject a change that quietly alters an occupied drill or strands a used type. Identify the affected vias for repair. The desktop and an agent must both revise the affected objects explicitly before trying again. Keep old unmatched vias readable. Recovery by deriving definitions must preserve the holes and any imported process overrides.

The comparison is a manufacturing safeguard. A geometrically unchanged drill can still require a different build order. Keep [lamination advisories](0046-lamination-review.md) separate from this guard. Neither proves manufacturability.

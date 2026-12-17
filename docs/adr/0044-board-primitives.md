# 0044. Keep free board geometry independent of the library

Accepted 2026-12-16.

Store directly placed vias as ordinary vias. Store other individual [board primitives](../specs/pcb-primitives.md) with stable IDs in required field 9 of Board/Data record 40 when present. Old readers must detect unfamiliar geometry. Use the PCB net identifier directly and participate in geometric connectivity. Leave component membership, BOM and schematic ECO identities alone. Adapt each kind to the shared geometry consumers so placement and output agree. Each completed command is a board edit with revision checks and undo.

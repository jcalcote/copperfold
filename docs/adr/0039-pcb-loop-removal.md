# 0039. Protect intentional copper when rejoining a routed net

Accepted 2026-12-16.

Use the same interval graph as Un-Route Connection to identify a single bypassed span. Insert the two picked points as temporary boundaries. Keep existing parallel paths, branches and pads. Split remaining runs in their original order. Preview by identity because a split or removal changes track indices. Apply removal and routing in one revision so cancellation and undo preserve the old path.

Desktop routing removes unambiguous track loops by default. Existing command callers keep their additive semantics until they opt in. Deleting via-bearing spans requires explicit selection. A PCB-owned per-net setting overrides both. Store a true value as optional field 4 of PCB net record 43. Absence preserves legacy decoding and byte output. Keep protection through ECO pad membership changes. See the [public references and implementation limits](../specs/pcb-routing.md#reroute-and-remove-loops).

2026-12-16 amendment. Let routing optionally trim free-ended arms at the same contacts using the same graph, preview and undo transaction. Keep stubs ending at vias, protected copper and possible pour connections. Start with trimming disabled so uncompleted work remains visible until a designer opts in.

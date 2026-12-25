# 0175 · Separate internal connections from board metal

2026-12-25 · [Contract](../specs/013-m08n2.md) · [Checks](../verification/013-m08n2.md)

A physical component can connect pins inside the package. Copper on the bare PCB will still be discontinuous. [Altium wire jumpers](https://www.altium.com/documentation/altium-designer/components-libraries/working-with-jumper-components) can also be placed as BOM hardware and assigned a net on the board. [KiCad internal connections](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#fp-jumper-pads) can belong to an ordinary connector or switch. Model these separately.

- A discrete Jumper requires the parent role and matching nonzero pad IDs within the same package. Component changes participate in synchronization. Its board pad assignment stays on the board.
- Internal pin groups contribute to schematic connectivity. Pad groups contribute to physical routing completion. Keep ordinary pin mappings and the distinction between number declarations, repeated lands and actual bridge groups. Group identities never span package instances.
- Preserve discrepancies. Reading an existing board is not an instruction to transfer symbol defaults. The three-pin control has the same net membership across all sources, but whether pad 1 or pad 3 still needs copper depends on the actual pad declaration. Do not combine the declarations to satisfy both.
- Neither operation creates copper, changes a drill file, authorizes a short across nets, provides a known signal path length or relaxes clearance. Visibility changes never switch an electrical effect on or off.

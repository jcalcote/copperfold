# 0061 · Compile buses through their individual members

Accepted 2026-12-17

Altium's public [bus and harness reference](https://www.altium.com/documentation/altium-designer/schematic/buses-signal-harnesses), reviewed 2026-12-17, permits two signals to leave the same point using separate diagonal entries. A single wire graph would short the signals there.

Keep trunks and entries on the owning schematic sheet. Resolve trunk junctions, range labels and hierarchical boundaries separately. Look up the scalar island at each wire end or entry, then join only the matching member labels within the resolved bus. Ordinary wire crossings, labels, power and pin rules still apply. Report incomplete or ambiguous connections during validation. Do not synthesize a member from geometry or from PCB assignments.

This adds a physical-island pass for drawings with buses. Existing ECO, board routing and simulation consume ordinary compiled nets. The format requires support for the new field when present so an older editor cannot silently discard connectivity. Signal harnesses and repeat-index expansion require separate semantics.

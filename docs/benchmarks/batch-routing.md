# PCB batch routing measurement

2026-12-17 · Linux · One local release run. Times are observations on this fixture, with no performance guarantee for larger designs.

```sh
dest=$(mktemp -d)
cargo run --release --locked -p eda-engine --example batch_reference -- "$dest/maze"
```

The generator places three alternating locked copper barriers across six connections on a four-layer board. Search is restricted to Top. The initial board had six opens, six DRC findings and no tracks or vias. The guided baseline stopped at fixed copper clearance.

| Batch result | Observed |
| --- | ---: |
| Original connections joined | 6/6 |
| Passes | 2 |
| Search | 217 ms |
| Replay and validation | 0.49 ms |
| New tracks | 6 |
| Length | 390.404 mm |
| Bends | 64 |
| Vias | 0 |
| Remaining opens | 0 |
| Final DRC findings | 0 |

The example applies the result in memory and checks that pre-existing copper is unchanged. The generated project stays unrouted for the [desktop reproduction](../specs/workflow-matrix.md#w08-50). Append `--via` for a separate barrier requiring layer changes. Run `scripts/verify_planning.py` with Gerbonara installed to check drill hits against exported copper. See the [batch specification](../specs/batch-routing.md) for limits and external project measurement options.

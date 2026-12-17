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

## Global strategy comparison

2026-12-17 · Linux · Release build, two fresh copies of the same generated six-lane geometry. Search used Top only, 500 µm pitch, a 25000-node limit per search and cleanup. Each run stopped once all endpoints were joined.

```sh
dest=$(mktemp -d)
cargo run --release --locked -p eda-engine --example batch_reference -- "$dest/fast"
cargo run --release --locked -p eda-engine --example batch_reference -- "$dest/global" --global
cargo test --locked -p eda-engine --test batch
```

| Strategy | Completed | Passes used | Length | Bends | Vias | Time | Findings after replay |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Default | 6/6 | 2 | 390.404 mm | 64 | 0 | 220 ms | 0 |
| Globally Optimized Main | 6/6 | 1 | 345.839 mm | 60 | 0 | 170 ms | 0 |

The global run sampled 240 cells, estimated 24 bottlenecks and optimized six paths. Its first ordering happened to fit the bank without displacement. The separate two-lane choke test forces competition for a single passage. With a second layer available, one earlier connection moves to that layer. With only Top enabled, the branch rolls back and leaves the first connection unchanged. The density sweep checks 2, 3, 4 and 6 lanes. These results do not establish a general speed or completion advantage.

For a private external comparison, pass the same disposable manifest to the example with `--board` and then `--global 3 8000`. The first runs one fast pass and the second permits three passes at the same per-search limit. Use `--global 3 25000` to test the desktop search limit. Compare original connections joined, regenerated opens, DRC, total length and vias. Treat a stopped run as partial. These commands replay in memory without saving the external project.

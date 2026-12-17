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

## Electrical and recovery suite

2026-12-17 · Linux · Run `cargo test --locked -p eda-engine --test batch` for the regression set. The two-, four- and six-layer escape cases generate two 3×3 ball grids on 1.5 mm pitch, isolate the center ball, and force two transitions around a Top barrier. Each completed the selected connection with two vias and no findings other than the deliberately unselected opens. This measures a center escape, not complete fanout of a high-density package.

The timed coupon routes two 40 mm lanes, tunes to 42 mm with a 10 µm matching tolerance and checks a supplied 350 µm profile. A missing reference rejects the route. The pair, power, width fallback, pressure, limited-displacement and impossible-channel tests exercise acceptance and rollback. `scripts/verify_planning.py` checks the analysis-only and reviewed batch jobs through MCP and verifies the drill and copper outputs externally.

For a design under investigation, build the release example once, use an unchanged disposable copy, and compare original endpoint identities as well as totals. Use a private working directory. The optional reports contain project data.

```sh
cargo build --locked --release -p eda-engine --example batch_reference
router=target/release/examples/batch_reference
work=$(mktemp -d)
COPPERFOLD_ROUTE_DIAGNOSTICS=1 "$router" "$copy" --global 3 8000 500 > "$work/base"
"$router" "$copy" --global 3 25000 500
"$router" "$copy" --global 3 8000 350
"$router" "$copy" --global 3 8000 500 reverse
"$router" "$copy" --probe "$work/base" > "$work/probes"
```

Set `copy` to the copied project manifest. To supply the same ordered retries as MCP, append `normal retries.json` after the grid argument, using a JSON array of retry records. Use `reverse` in place of `normal` for reversed ties. The explicit list supersedes the automatic retry count.

The probe replays the reviewed batch in memory. For each original remaining connection it prints the item and three independent results. The first two use the replayed board with 500 µm / 25000 nodes and 250 µm / 50000 nodes. The third uses the original board with 500 µm / 25000 nodes. The probes do not accumulate copper. A successful isolated route shows feasibility in that snapshot only. A different result after a budget increase can reflect different earlier geometry, via use, contention or final DRC. No source project, report or private layout belongs in this repository.

## Placement comparison

Linux X11 and engine tests, 2026-12-17. On the disposable six-lane maze with all signal layers enabled, J1 was the only movable component. The global strategy connected 6/6 before and after moving J1 1 mm toward J2. The original used 240 mm of track. The selected trial used 234 mm, no vias and no bends. Reopening the saved result gave six tracks and zero findings. Selecting Apply placement alone instead left six airwires spanning 234 mm, with no tracks or vias.

Run the following against a disposable fixture. The example only writes a generated project when its destination does not exist. For an existing manifest it exercises the command in memory and verifies the pre-routed tracks, vias and fixed copper.

```sh
cargo build --release --locked -p eda-engine --example batch_reference
router=target/release/examples/batch_reference
work=$(mktemp -d)
"$router" "$work/maze"
export COPPERFOLD_MOVABLE=J1 COPPERFOLD_PROPAGATE=1
COPPERFOLD_ANALYZE=1 "$router" "$work/maze/sample.edaproj" --global 2 25000
"$router" "$work/maze/sample.edaproj" --global 2 25000
```

The example uses 500 µm steps, so the analogous single step saves 3 mm. For the 1 mm desktop trial use **Optimize placement** in the global strategy's All scope. Use a comma-separated list of explicit designators for independent moves on another disposable board. Compare the trials within a run. Changing pass count, grid, layer scope, fallback widths or route priorities invalidates a direct comparison. The command has a forty-minute cutoff for placement work. Diagnostic probes use the accepted placement when separating placement effects from competition for space.

`cargo test -p eda-engine --test batch` covers isolated motion, combined replay, stale rejection, preservation of pre-routes, crossing reduction by rotation, room limits, protected group members, proximity validation, candidate recovery after a fixed copper conflict, a blocked board that retains its original placement after refinement, and escape rescans. The via barrier in `scripts/verify_planning.py` also exercises placement and route application over MCP, including independent Gerber and drill readback. Keep customer boards, names, coordinates and routing logs outside this repository.

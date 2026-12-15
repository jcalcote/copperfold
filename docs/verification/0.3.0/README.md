# Copperfold 0.3.0 candidate verification

2026-12-14 · Linux x86-64 · Rust 1.98.0 · local rehearsal

## Design and workflow checks

- The frozen 0.1.0 and 0.2.0 examples preserved R1's new value and the original bindings, wires, nets, tracks and vias across two saves and reopens. See `released_projects_retain_edits_and_routing_after_two_saves`. This covers those examples only.
- Two archived private KiCad inputs each matched 160 independently tabulated connected groups. The checks confirmed 39 changed pads, 18 controller pins and 15 channel calls. Original A had four interface findings and no board errors. Original B had 18 unrouted nets and no schematic findings. Both comparisons were empty. The five simulated coil peaks were about 1.81 mA on A and 68.49 mA on B. These are results of the archived models. Hardware suitability remains unverified.
- On disposable copies, routed one B connection, compared commits, restored an earlier revision and undid the restore. Release correctly refused B. After synchronizing A's sheet interfaces, the tagged test export reproduced all nine earlier Gerbers byte for byte. Gerbonara and Shapely verified 833 terminals across 160 nets. No changes to the hardware repository.
- The component lifecycle test created and revised a custom part with symbol, footprint, generated STEP solid, body geometry and mapped SPICE model. It placed the part, applied an ECO, reopened and compared the part, checked protected edits and copied it to another project. The mechanical tests exercised rotation, bottom placement, invalid imports, variants, overlap reporting and STEP export.
- All 19 simulation tests ran with the bundled ngspice executable, including normally ignored cases. All five Git integration tests passed with local repositories. These checks use engine commands. Full manual editor and Git dialog coverage remains open.
- See the [desktop matrix](../../specs/workflow-matrix.md#030-candidate-rehearsal--2026-12-14) for the F9, projection, move, undo, close and output checks. Native desktop attach and MCP stdio smoke tests passed. The latter listed 114 tools and verified mutation, stale rejection, save and reopen.
- Independent CAM checks passed for Power IO, two assembly variants, routed edits and the catalog example. The reviewed probe example regenerated 43 electrical records, 20 drill hits and 14 coverage rows.

## Performance and limits

On this Linux host, the release mixed-save benchmark with 500,000 primitives produced a 67,977,216-byte PCB. A warm save took 1.232 s with a 0.308 s reopen. A second run after verified file eviction on the checkout volume took 1.348 s with a 0.304 s warm reopen. An earlier temporary-volume eviction attempt retained pages and was excluded. These are single observations, with the edited model already in memory.

Five cycles of 3D orbit and returning to layout on a 208-component board completed on X11 with software Vulkan. Sampled resident memory stayed near 328 MiB. The fresh import lacked component bodies. This measures neither populated-board frame rate nor hardware GPU performance. The routing rehearsal checked completion and recovery without timing pointer latency.

## Reproduction

Run the locked workspace build, tests, formatting and Clippy with warnings denied. Run `python3 scripts/verify_rule_coverage.py` and repeat `cargo test --locked -p eda-engine --test simulation -- --include-ignored` with COPPERFOLD_NGSPICE pointing at the package solver. See [CI](../../../.github/workflows/ci.yml) for platform packaging and the [benchmark procedure](../../benchmarks/reference-machine.md). The private inputs are excluded from the repository.

## RC1 package results · 8c348c5

Formatting, locked build, rule inventory, workspace tests and Clippy with warnings denied passed. The default run passed 275 tests and skipped 15. Twelve additional ngspice cases passed in the solver run. The public Datasheets.md STM32 search, PDF and preview test also passed. Both optional DigiKey tests were left out because they require account credentials.

| Target | Evidence | Remaining check |
| --- | --- | --- |
| Linux x86-64 | Extracted archive, verified SHA-256, saved and reopened both examples with clean ERC, DRC and ECO. Started the packaged GUI in an isolated home with empty PATH and no solver override. F9 reproduced 0.846733 V at 1 kHz. | Tested on this host with X11 software Vulkan only. |
| Windows x86-64 GNU | Cross-built the GUI executable. Verified ZIP and executable integrity, GUI subsystem and bundled files. Reused the unchanged Windows ngspice runtime and corresponding source from the SHA-256 verified 0.2.0 Windows package. | Native launch, simulation and save/reopen on Windows. Hosted builds use MSVC. |
| Apple silicon | Cross-check stopped in ring at missing TargetConditionals.h. No macOS package was built. | Native SDK build, package smoke test and desktop launch. |

No hosted workflow or publication was initiated. The native platform checks remain release gates.

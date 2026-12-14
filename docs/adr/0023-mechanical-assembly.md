# 0023. Mechanical assembly and exchange

Accepted 2026-12-14

Use one millimetre scene for placement, inspection, approximate checks, reports and STEP exchange. The board top is Z = 0. Use footprint identity to bind manufacturer geometry and the existing component transform to place it. Store the original STEP data in a native library document so a checkout can reopen offline. Mesh data is disposable.

We evaluated the pure Rust stepmesh and step_link APIs and the native Open Cascade dependency of cadrum. We selected [stepmesh 0.1.0](https://crates.io/crates/stepmesh/0.1.0) (MIT or Apache-2.0) for its placed, unit-normalized solid meshes, validation and explicit triangle budget. Fifteen of sixteen distinct KiCad files passed at 0.04 mm and 0.5 radians. Retrying a non-watertight relay at 0.01 mm and 0.2 radians recovered the remaining file. Bound the process cache by SHA-256 of source bytes, 32 entries and 500,000 triangles. Limit each input to 16 MiB and 200,000 triangles. The cache excludes placement. Build the desktop scene on a worker and use a cached software depth buffer for selection, measurements and hidden surfaces.

Export an AP214 assembly with a polygonal board solid, referenced product occurrences for eligible single-product STEP files, and planar facets for other supported bodies. Preserve the original source separately in the project. A failed decode stays visible in coverage. Report approximations on export. Open Cascade independently verified the Linux trial. No native CAD runtime ships with Copperfold. See [mechanical integration](../specs/mechanical.md) for limitations.

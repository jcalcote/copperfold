# Requalifying 0.3.0

[Review policy](retrospective.md) · [Original workflows](../releases/0.3.0.md) · [Historical evidence](../verification/0.3.0/README.md) · [Previous exit](../verification/retro-q09-exit.md)

Compare 60d24fd → eebd17e, 19 commits and 138 changed paths. Work serially from a27c39a on current main. Disposable public or synthetic fixtures. No publication. Recheck affected 0.1 and 0.2 controls. Review historical products against the tagged workflow where later features have replaced entry paths. Record deferred adjacent workflows in the [register](deferred-capabilities.md).

| ID | Original tasks, controls and source | Stage |
| --- | --- | --- |
| T01 | 4715a7b. Acquire, review, assign and retain SPICE assets. Diode fit and operating-point reference. DC-133. | Accepted locally |
| T02 | 9c7e721. Generic and hierarchical analog devices, repeated drivers, switched loads and instance parameters, terminal semantics. | Accepted locally |
| T03 | cc9bd3b. Parameter and temperature sweeps, tolerance passes, waveform comparison and operating limits. | Accepted locally |
| T04 | 5e4d054. Digital stimuli, synchronized buses and mixed-signal behavior. Recheck DC-136 on original bus editor. | Accepted locally |
| T05 | 01c90d9, 5b61766. Local Git initiation, project scope, state, compare, restore, branch and tagged manufacturing. | Accepted locally |
| T06 | 3cae5d5. Diagonal thermal and engineering readiness, native and source-control round trips. | Accepted locally |
| T07 | 6b1db37, db2e0ea. Author and edit a symbol, footprint, body and SPICE model, reuse, links and ECO. DC-015, 016, 018, 051. | Accepted locally |
| T08 | 76f5030. Inspect, associate, align and export mechanical assembly. DC-041 and 080. | Accepted locally |
| T09 | e09ead7, 3e32312. 3D navigation, rendering, orbit performance, views and projections. | Accepted locally |
| T10 | 3956f4e, 43a1c54, eafc268. KiCad reference orientation, polygon import, editable board artwork, mask and copper output. | Accepted locally |
| T11 | 9b8410f, c9db2a3. ERC/DRC coverage, rule inventory, batch verification and preview fixture. | Accepted locally |
| T12 | 8c348c5, eebd17e. Reconcile delta, compatibility, linked models and extracted package rehearsal. | Accepted locally |

## T01 · Model acquisition and verification

Baseline a27c39a. [Contract](../specs/retro-t01-assets.md) · SIM-001–003. Design approved at 4f141776. [Evidence](../verification/retro-t01-assets.md). Accepted 9f97397d after independent retest. Continue to T02.

## T02 · Repeated driver and switched load

Baseline a1b1f24. [Contract](../specs/retro-t02-drivers.md) · [Evidence](../verification/retro-t02-drivers.md). Design approved at 2efff1c9. Accepted a4edd8d3 after independent retest. Continue to T03.

## T03 · Sweeps, limits and waveform comparison

Baseline c6811e0. [Contract](../specs/retro-t03-sweeps.md) · [Evidence](../verification/retro-t03-sweeps.md). Design approved at a059891c. Accepted f90ba041 after independent retest. Continue to T04.

## T04 · Mixed-signal experiments

Baseline 4400843. [Contract](../specs/retro-t04-logic.md) · [Evidence](../verification/retro-t04-logic.md). Design approved at a9db248e. Accepted f1208b08 after independent retest. Continue to T05.

## T05 · Project version control

Baseline 44f774e. [Contract](../specs/retro-t05-git.md) · [Evidence](../verification/retro-t05-git.md). Design approved at d8d5a7a4. Accepted 2aea80b8 after independent retest. Continue to T06.

## T06 · Engineering readiness

Baseline 4fd1843. [Contract](../specs/retro-t06-readiness.md) · [Evidence](../verification/retro-t06-readiness.md). Design 04b79e39 approved. Accepted 71f5789a after independent retest. Continue to T07.

## T07 · Component authoring

Baseline 3247163. [Contract](../specs/retro-t07-authoring.md) · [Evidence](../verification/retro-t07-authoring.md). Design approved at f2426b15. Accepted 080ffabd after independent retest. Continue to T08.

## T08 · Mechanical assembly

Baseline 2f95ebc. [Contract](../specs/retro-t08-mechanical.md) · [Evidence](../verification/retro-t08-mechanical.md). Design returned at 3ca946ac, approved at 76669fdf after D1–4. Accepted 57f6e5ac after independent retest. Continue to T09.

## T09 · 3D navigation

Baseline 2ff370b. [Contract](../specs/retro-t09-views.md) · [Evidence](../verification/retro-t09-views.md). Design returned at a78805af and approved at 027ae311. Accepted 5ff5994b after independent retest. Continue to T10.

## T10 · PCB graphics and imported legends

Baseline ccc16c1. [Contract](../specs/retro-t10-artwork.md) · [Evidence](../verification/retro-t10-artwork.md). Design returned at 2524ca2b and approved at bcad4478. Accepted 59350858 after grouped corrections and independent retest.

## T11 · Rule coverage

Baseline 04abc77. [Contract](../specs/retro-t11-coverage.md) · [Evidence](../verification/retro-t11-coverage.md). Independent design review required more specific fault, repair and attribution controls and approved 2a5cda0c. Independent review returned 5349fde3. Corrected matrix suppression and four control scenarios. Independent retest approved 6bdf886d. Accepted locally. Continue to T12.

## T12 · Compatibility and package rehearsal

Baseline e9a2c2f. [Contract](../specs/retro-t12-exit.md) 21b74445 · [Evidence](../verification/retro-t12-exit.md). Copperfold-specific review returned E3 missing vendored dependency notices. Independent retest approved 267b341a. All twelve milestones accepted locally. Continue to 0.4.0.

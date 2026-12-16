# Copperfold 0.4.0 candidate checks

Linux x86-64, 2026-12-16. [Two acceptance checks per workflow](../../specs/workflow-matrix.md#040-candidate-verification--2026-12-16--linux-x11).

## Generic components

[Visual atlas](generic-atlas.pdf) · [Mechanical review](footprints.md) · [Desktop example](nand.png)

The 20-page contact sheet covers 97 families, including 30 with alternate drawings. Review led to separate phototransistor and photodiode drawings, clearer diode variants, rounder marks and a corrected oscillator footprint. A 2D template review cannot establish device-specific fit, polarity or standards certification. In particular compare the actual lead order and mounting side before ordering. No vendor symbol library is included.

[Footprint Wizard](array.png) shows the desktop header example. The [guided header](guided-header.png) shows the same 2 × 5 choice with an explicit body. The HTML atlas adds an offline simulator. Run `python scripts/verify_array_wizard.py` to check all 61 presets, equal and unequal oval dimensions, pitch recovery, missing sites, stagger, rings, two banks and 10 guided examples in Chromium. The guide checks compare every pad and drill and all assembly, courtyard and silk vertices against native geometry.

## Reproduction

1. From the checkout, run `python scripts/generic_catalog.py catalog.html` and open it locally. Search for a family or click a package. The PDF is a print of the unfiltered catalog.
2. Copy [Generic RC](../../../fixtures/generic_rc) and open rc.edaproj. The measured [AC response](rc-ac.png) at sample 30 is 0.846733 V. With 1 V AC, 1 kΩ and 100 nF, the expected magnitude is 1 / √(1 + (2πfRC)²). V1 represents the bench source attached through a two-contact board connection.
3. Run `cargo test --locked -p eda-engine --test reference_board --test generic --test simulation -- --include-ignored` with ngspice available. Test fixtures cover five additional operating circuits. The RC file example uses drawn wires. The routed engine integration test separately uses labels on pin anchors.
4. Use `python scripts/package_preview.py --candidate rc4 --smoke` after building the release executable and bundled solver. The check extracts the archive and runs its own binaries with an empty PATH.

## Compatibility and scope

The SHA256-verified 0.3.0 Linux release's native Power IO documents matched power_io_preview byte for byte. Edited copies of the 0.1, 0.2 and 0.3 fixtures passed two saves and reloads. A separate private routed-design regression on a disposable snapshot retained clean ERC, empty ECO and 104 existing unrouted findings across two saves. Its simulation returned 28 traces. The private files are excluded.

Local checks covered formatting, workspace build, 349 ordinary tests, Clippy with warnings denied, 13 additional ngspice tests, MCP, desktop ownership and reopen, rule coverage and independent CAM and variant checks. Six optional local corpus, external service and restoration checks were skipped. Linux and Windows GNU release builds completed. The macOS cross-check failed compiling ring with a non-Apple C compiler. Native Windows and macOS package runs and hosted CI remain pending. No live Altium comparison.

## Preset compatibility

[Stock fingerprints](stock-patterns.sha256) record each preset at commit `2184e79`. Keys are catalog names. Each digest covers the compact Rust serde_json serialization of the tuple (complete stock footprint, editable array list). This includes footprint, pad and mark IDs as well as coordinates. Run `cargo test --locked -p eda-engine --test generic stock` to verify them. Preserve this historical baseline when adding new presets. The complete catalog geometry example also matched RC3 byte for byte after consolidation.

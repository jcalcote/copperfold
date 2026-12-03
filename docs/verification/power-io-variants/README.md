# Release two assemblies of one Power IO PCB

December 3, 2026. The Linux desktop opened a disposable copy of the routed Power IO board and released two populations. The economy build omits the indicator LED D2 and series resistor R1. The dim build fits both and uses a 4.7 kΩ resistor in place of the base 1 kΩ. Both assemblies use the same routed PCB.

| Verified output | Economy | Dim |
| --- | ---: | ---: |
| Components placed by machine | 15 | 17 |
| Top stencil openings | 20 | 24 |
| Plated drill hits | 19 | 19 |
| Top / bottom copper objects | 101 / 30 | 101 / 30 |
| Batch DRC findings | 0 | 0 |
| Files in the generated package, including manifest | 18 | 18 |

The [two desktop releases](desktop-releases.zip) each contain a project you can open and its generated outputs. Open either project, expand **Projects → Variants**, and switch between **economy**, **dim** and **[No Variations]**. To inspect the manufacturing job, open **fabrication.edaoutjob**. Its saved population is independent of the view. [Economy assembly drawing](economy-top.svg)

## Twenty milestones

| # | User workflow | What was exercised |
| --- | --- | --- |
| 1 | Define and maintain named build populations. | The desktop created economy with a name and description. Engine tests covered renaming a bound population, duplicate names and protected deletion. |
| 2 | Derive another assembly from an existing build. | The desktop copied economy to dim, restored both parts and saved the independent result. A regression verifies copied stencil policies and independent edits. |
| 3 | Fit or omit a group in one undo transaction. | R1 and D2 were selected together and marked Not Fitted. The shared engine rejected a group containing a missing source without partially changing the others. |
| 4 | Specify a value for one population and recover the base value. | Dim’s R1 became 4.7k. Native round-trip and undo tests distinguish explicit blank, inherited comment and full reset. [Varied R1](varied-r1.png) |
| 5 | Edit a selection directly from the drawing. | Selecting R1 on the schematic opened a one-component manager scope with its current 1k comment. **Show all components** releases that scope. [Selected component](selected-r1.png) |
| 6 | Compare two populations and extract their differences. | The desktop narrowed economy versus base to the two unfitted rows. Copy Comparison uses the rows displayed by this filter. [Comparison](economy-pair.png) |
| 7 | Inspect schematic loading and cross-probe a footprint. | Both omitted symbols showed crosses in the economy schematic. Locating R1 from the manager opened and focused its PCB footprint. |
| 8 | Inspect the assembled PCB while retaining physical copper. | Selecting economy kept every footprint on screen. The desktop enabled a separate 2D unfitted overlay in View Configuration. [PCB inspection](board-economy.png) |
| 9 | Pin a manufacturing job to a build independently of the editor. | With economy selected in Projects, the desktop generated dim by selecting it in the OutJob. Reopening the saved project retained the job’s population. |
| 10 | Produce a fitted purchase list or an explicitly annotated BOM. | Regression checks covered omission by default. Archived CSV readback found both the expected DNP rows and all 15 fitted rows in the annotated economy BOM. |
| 11 | Compare purchasing quantities across builds. | The consolidated BOM resolves 17 base, 17 dim and 15 economy fitted components. It distinguishes the two R1 values and identifies their contributing designators. |
| 12 | Generate a human-readable component variation report. | Independent HTML parsing checked each designator’s effective comment and fitted state against its BOM row. A regression checks markup escaping. |
| 13 | Prepare and inspect a population-specific machine placement table. | The desktop preview listed 15 economy placements. The archived placement CSVs were compared to every fitted physical footprint. [Placement setup](placement-mils.png) |
| 14 | Supply footprint origin, center of outer pads and pad 1 coordinates. | The verifier independently transformed local pad centers into board coordinates and checked the three reference pairs in both output sets. |
| 15 | Configure machine units and bottom-side Y convention. | The desktop enabled mils and bottom Y-flip. An asymmetric rotated bottom footprint regression checked signed Ref/Pad Y and unchanged Center Y, then checked metric conversion. |
| 16 | Produce printable top and bottom assembly views. | The desktop generated side-specific SVGs. XML readback tied each component group to its PCB UUID and verified crosses, drill bores and pad 1 markers. The top SVG was also rendered in Inkscape. Bottom-side placement is covered by a transformed-footprint regression. |
| 17 | Manufacture a population-specific stencil. | Economy opted in to omitting paste on unfitted parts. Independent CAM found the exact four suppressed openings, with no difference in either copper or solder-mask layer. [Stencil policy](vary-paste-policy.png) |
| 18 | Inspect stencil changes on the appropriate board face. | The board showed Top Paste with the active population. A two-face regression moved D2 to the bottom, suppressed both of its apertures and restored it in a copy while retaining the source stencil. |
| 19 | Detect a missing release population or a stale physical placement. | Regressions blocked export to a new folder on missing variant or missing R1 placement, preserving the destination. The MCP smoke exercised protected deletion of the job’s variant. |
| 20 | Reopen and reproduce both complete assembly packages. | The final desktop ran both jobs after a fresh open. CLI and MCP regenerated all 18 files for each at the same session revision. The archived verifier reopened both saved projects and regenerated their manufacturing data in fresh sessions. [Desktop output list](release-files.png) |

## Reproduction

Run the following command from the repository root in the Gerbonara 1.6.3 verification environment. It unpacks the saved projects into a temporary directory, checks Gerber and Excellon geometry at 0.001 mm, compares both population tables and their drawings, and regenerates both releases. A fresh session has a new revision identity in its DRC report and output manifest.

```sh
python scripts/verify_variant_release.py
```

The final same-session comparison used the existing `verify_output_adapters.py` verifier. The dim release at sequence 0 had manifest SHA-256 `7419b3ba4385ac914b7b69bb612c8d5ec6f3308698da6e83436df76eb5be87e4`. Economy at sequence 1 had manifest SHA-256 `61075edd08b6f4973098bc6b976b7058ded7cbb231be1aa079e9c3001df7df01`.

Verification covers the Linux desktop, shared Rust engine and independently decoded files. The Power IO fixture has no bottom-mounted components. Automated tests cover transformed bottom-side components. Physical assembly, native Windows/macOS interaction, alternate library-part substitution and footprint-changing ECOs remain open. [Assembly specification and Altium references](../../specs/assembly-variants.md)

Formatting, locked Linux debug and release builds, all 124 workspace tests, and all-target Clippy with warnings denied passed. The visible desktop, 77-tool MCP smoke, existing CAM regressions and both archived assembly checks passed. Windows x64 cross-target Clippy and the packaged release build passed locally. The private GitHub runners were idle for this batch.

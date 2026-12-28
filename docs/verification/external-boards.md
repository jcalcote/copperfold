# External board regression inventory

[Design interoperability · IO-001 and IO-002](../parity/interoperability.md) · [KiCad import](../specs/kicad-project-import.md) · [Reference policy](../specs/reference-provenance.md)

Use these independently designed boards to catch errors that small owned fixtures miss. Keep upstream designs, converted projects, plots and vendor assets outside Git. Use original, reduced test cases in the automated suite. This is a manual regression inventory. No board here has been cleared for inclusion in downloads.

## Pinned sources and results

2026-12-20 · Linux · Copperfold 5f188f3. Each GitHub link pins the source directory at a full commit. Counts are copper layers, board footprint records and vias, including non-component footprints. The component column counts readable parts over checks attempted. A successful part check says nothing about project conversion or editable fidelity.

| Source | Project file | Layers / footprints / vias | Component checks | Full conversion and next test |
| --- | --- | --- | --- | --- |
| [Raspberry Pi CM5 IO Board Rev 2](../specs/cm5-import.md) | `CM5IO.kicad_pro` | 4 / 79 / 705 | 78/78 plus a padless logo | [Converted and reopened](cm5-import.md). Four sheets, 210 pin groups match, empty ECO, zero opens, ten clearance findings. Recheck schematic presentation below. |
| [Glasgow Rev D1](https://github.com/GlasgowEmbedded/glasgow/tree/76e5126d7bb65115d2ec3dcfcb306d7d2d37acec/hardware/boards/glasgow/revD1) | `glasgow.kicad_pro` | 6 / 782 / 1532 | 740/782 | Blocked on grouped bus. Trace FPGA and RAM members through hierarchy, check net ties and stencil output. |
| [Antmicro Jetson Orin Baseboard](https://github.com/antmicro/jetson-orin-baseboard/tree/34f0e7f5fbca441191e20ed55d93cf8614e12bed) | `jetson-orin-baseboard.kicad_pro` | 8 / 681 / 1345 | 645/669 | H3 footprint `solder_paste_ratio` rejected. Include In4.Cu marked jumper when comparing stack, pairs and connectors. |
| [HackRF One](https://github.com/greatscottgadgets/hackrf/tree/6166455ade2685559d2472e8ec8e178f5279bd14/hardware/hackrf-one) | `hackrf-one.kicad_pro` | 4 / 437 / 498 | Inspection blocked | Missing `Sheetfile`. Source uses `Sheet file`. Verify sheet links before comparing RF routes and pours. |
| [Olimex A64-OLinuXino Rev H](https://github.com/OLIMEX/OLINUXINO/tree/85eee9c17ee13af65617d73bdd94de7ec49cfb42/HARDWARE/A64-OLinuXino/1.%20Latest%20hardware%20revision/A64-OLinuXino%20hardware%20revision%20H) | `A64-OlinuXino_Rev_H.pro` | 6 / 459 / 1130 | Inspection blocked | Reader requires `.kicad_pro`. Track legacy `.pro` and `.sch` separately from a KiCad resave. Compare DDR3L connections. |
| [LibreVNA](https://github.com/jankae/LibreVNA/tree/b282c4cd4013e26d8566828a3c194f533ce7b878/Hardware/Kicad) | `VNA.kicad_pro` | 6 / 592 / 2932 | 581/592 | N1 aperture polygon has no matching pad center. Compare RF geometry, apertures and stitching vias. |

CM5 is the carrier board, distinct from the processor module. Use archive RP-008099-DD-1 with the [pinned SHA-256](../specs/cm5-import.md). For the other five probes we verified Git blob IDs for project, sheet, board and available local symbol and rule files in the indicated directories. No separate vendor model installation. Both CLI commands ran on each design. All five failed before writing a native project. Errors above are the first blockers observed. Capture subsequent failures separately.

Glasgow has 42 blocked component checks. Thirty-six involve stencil pad `solder_paste_margin`. The six individual failures involve a filled symbol outline, custom copper pad, shield pad property, paste arc, net tie group and non-logic pin. Distinguish grouped buses from overbar and subscript text when parsing braces.

## Repeat a check

1. Work in a disposable directory with the pinned source. Record date, platform, build, KiCad version, dependencies and any preprocessing. Keep prior pins and results when testing a new revision.
2. Run `copperfold project inspect-kicad <project>` and `copperfold project import-kicad <project> <new-directory>` independently. Verify failures leave sources and existing destinations intact. Reproduce the desktop wizard and record its interaction separately.
3. Compare against KiCad's netlist, ERC, DRC and plotted outputs. Check sheet instances, physical packages, pin and pad identities, NCs, classes, stack, outline, drills, copper, repours and omissions. Separate source findings from conversion regressions. Save and reopen without the upstream tree, test edits, undo and ECO. Record what remains untested.
4. Recheck affected designs when import, schematic, PCB, rules or output behavior changes. Update results with the build and evidence link. Preserve failure evidence until retested. Successful conversion does not establish fabrication readiness.

## CM5 visual comparison

Keep `CM5IO-Rev2-schematic-comparison.pdf` beside the local example. For importer changes use a fresh conversion. Export the pinned KiCad schematic with `kicad-cli sch export pdf` and the native copy with `copperfold cli <project> pdf schematics <new.pdf>`. Pair by sheet identity, since print order differs. Alternate KiCad then Copperfold for top level, HighSpeed, GPIO and PCIe-M2. Check all eight rendered pages against the separate exports before updating the local copy and its review notes.

The 5f188f3 comparison with KiCad CLI 10.0.6 uses native pages 1, 4, 3, 2 respectively. Recheck pin names inside the module, overlapping labels and sheet entries, DNP marks, connector artwork, reference text, dashed lines and title blocks. Compare desktop and print independently. HighSpeed module pin names are missing in both, while some connector graphics visible on screen disappear in print.

## Separate review before redistribution

Track permission independently for each design and its embedded libraries, artwork, marks, fonts and 3D models. Record scope, notices, attribution, dated modifications, omitted assets and any source obligations. Verify the actual proposed distribution, including commercial use and extraction into a clean writable directory. No packaging change follows automatically from a passing test.

- CM5 — [Raspberry Pi terms](https://www.raspberrypi.com/licensing/). Review the archive notices and third-party assets.
- Glasgow — [design-file license options](https://github.com/GlasgowEmbedded/glasgow/blob/76e5126d7bb65115d2ec3dcfcb306d7d2d37acec/docs/manual/src/license.rst). Evaluate [0BSD](https://github.com/GlasgowEmbedded/glasgow/blob/76e5126d7bb65115d2ec3dcfcb306d7d2d37acec/LICENSE-0BSD.txt) and retain credits.
- Jetson — [Apache 2.0](https://github.com/antmicro/jetson-orin-baseboard/blob/34f0e7f5fbca441191e20ed55d93cf8614e12bed/LICENSE). Check applicable notices and modified files.
- HackRF — [board-specific CERN-OHL-P](https://github.com/greatscottgadgets/hackrf/blob/6166455ade2685559d2472e8ec8e178f5279bd14/hardware/hackrf-one/LICENSE). Review project notices and conversion record.
- Olimex — [manufacturer instructions](https://github.com/OLIMEX/OLINUXINO/blob/85eee9c17ee13af65617d73bdd94de7ec49cfb42/README.md). Check attribution, share-alike terms and silkscreen requirements.
- LibreVNA — [root GPLv3](https://github.com/jankae/LibreVNA/blob/b282c4cd4013e26d8566828a3c194f533ce7b878/LICENSE). Hardware coverage remains unresolved.

### 2026-12-20 · M10 repeat

[Q4 results](0.10.0-m10.md#q4--independent-external-controls) separate the CM5 electrical baseline from a **blocked full archive**. Module1 STEP shell #57467 stops full import. IO-001, 0.13.0 migration follow-up should isolate the model topology in a redistributable test, compare with an independent STEP reader and retest the unmodified archive. Preserve explicit failure until resolved. The electrical copy excludes vendor models and cannot attest to assembly geometry.

## Repeated placement retest

2026-12-23 · [IO-001](../specs/kicad-project-import.md#repeated-placement-corrections--io-001--2026-12-23) · Linux debug CLI, disposable external directories. No external source assets in the repository.

- A private repeated-sheet design failed on absolute footprint rule areas, then on assembly placeholders. Reimport after correction produced 160 matching multi-pin groups out of 160 on each side, empty ECO, no DRC findings and the four existing sheet-interface ERC findings. Independently reproduced by the owning session. Repeated after the STEP correction with unchanged import report.
- CM5 IO Rev 2 with project-local models exposed a surface-only connector STEP used twice. Imported four sheets, 79 board footprints and 705 vias. Retired the input directory before save and reopen. Project data matched, 160 multi-pin groups matched, ECO was empty, DRC showed ten clearance findings and no opens. The previous independent 210-group comparison also included 50 singletons. This run did not repeat the XML comparison. One ERC warning for Module1B corresponds to the source anchor at (−71.12, 86.36) mm. The connector mesh remains unavailable. Both transforms and the original asset are retained, with a notice.
- Independent static review found no blocker. Added the requested bottom copper test at −90° alongside the positive 90° case. Both use asymmetric keepouts. Additional tests distinguish fixed text from reference placeholders, verify rejection of changed geometry and restrictions, and check that an open-shell asset reopens with both placements and no fabricated solids.

Follow-up [DC-384 and DC-385](../plans/deferred-capabilities.md) cover individual assembly reference layouts and surface-only model display. Neither prevents electrical import. Workspace build, formatting, all-target warnings-denied Clippy and 1,682 tests passed with 33 ignored. The added bottom-side check also passed its focused rerun and Clippy.

### HackRF One reference candidate

2026-12-27 · [Rev 10 project](https://github.com/greatscottgadgets/hackrf/blob/6166455ade2685559d2472e8ec8e178f5279bd14/hardware/hackrf-one/hackrf-one.kicad_pro) · Copyright 2012-2023 Great Scott Gadgets. The [board license](https://github.com/greatscottgadgets/hackrf/blob/6166455ade2685559d2472e8ec8e178f5279bd14/hardware/hackrf-one/LICENSE) is CERN-OHL-P v2. For a future native example keep applicable notices including those expanded by project variables and include the license. Add a dated modification notice describing conversion and any additional edits per §§3.2–3.3. Review separate asset licenses, record the exact upstream pin, compare RF paths and reference planes, check all three child sheets, plots and drills, and label any differences. Candidate only. No upstream design or converted package distributed here.

# Q09 · Reconcile 0.2.0

[Plan](../plans/retro-0.2.0.md) · [Contract](../specs/retro-q09-exit.md) · [Historical evidence](0.2.0/README.md) · 2026-12-22. Local Linux x86-64. Copperfold distribution and upgrade review. No Altium counterpart for the archive or announcement.

## Delta inventory

Compared d6f1e5f to 60d24fd. The [plan](../plans/retro-0.2.0.md) assigns all 18 commits, including post-0.1 Windows notes. Reviewed 104 changed paths (20 application, 49 crates, 22 docs, seven scripts, one fixture and five workflow or root files). Checked the 13 new workflow headings, release notes, ADRs 0012 and 0014–0018, both new commands and PolygonNet, five MCP additions and eight CLI actions. Here are the original surfaces and their controls.

| Owner | Tagged scope and check |
| --- | --- |
| [Q01](retro-q01-wizard.md) | Inspect, choose and retry. project inspect-kicad, import-kicad and import-kicad-schematic. Dual source with spaces. No overwrite. |
| [Q02](retro-q02-translation.md) | Occurrences, saved annotation, board links, placed library import, physical geometry, slots, aperture and legend persistence, artwork, paper and routing. Recheck custom copper and multipart, library adapters, model codec and reopen. |
| [Q03](retro-q03-channels.md) | W03-03. PlaceSheetInstance, eda.schematic_place_sheet_instance (expected_revision, parent, child, name, position), channel identity, logical connectivity, navigator, undo, ECO and assembly. |
| [Q04](retro-q04-pours.md) | SetPolygons and PolygonNet, eda.pcb_set_polygons (expected_revision, polygons), import-kicad-pours. Derived clipping, thermal relief, island and priority, via and keepout change, checks, cutout, shelf, undo, variant and CAM. |
| [Q05](retro-q05-fabrication.md) | import-kicad-masks, face overrides, slots, stencil, clipping and fabrication outputs. Valid front, both, neither and back processed six vias and one mounting hole. Duplicate front and missing setup rejected. |
| [Q06](retro-q06-zoom.md) | PCB zoom and both editors’ per-press modifiers. |
| [Q07](retro-q07-simulation.md) | sim-parts, sim-verify and simulate. eda.simulation_parts (no fields), eda.simulation_fit_diode (fit), eda.simulation_run (setup). Typed model inputs and ratings, results, identity, compiled pins, solver limits. |
| [Q08](retro-q08-probes.md) | Physical probe identity, signed results, graph and schematic navigation, package solver and runtime selection. |
| Q09 | Public download guidance, runtime linking, platform launch, package and announcements. |

## Upgrade controls

Used git archive of 60d24fd, then writable copies in paths with spaces. Read project, ERC, DRC and ECO in separate CLI processes before, between and after two saves. Fourteen distinct session IDs per copy. Compared diagnostics and enabled ECO operation types, designators and dependency counts, ignoring ephemeral proposal IDs. Verified source native hashes unchanged.

- Catalog, hierarchical and routed examples remained clear on all three checks.
- Unrouted Power IO intentionally starts with an empty PCB. Its 24 proposed operations match 17 parts and seven nets, no ERC or DRC errors.
- The [compatibility capture](../specs/native-files.md) is post-ECO, before placement. No ERC or ECO rows. Its 35 staged pads and seven unrouted nets explain all 42 DRC findings across opens. The board-edge diagnostic uses unsigned distance even outside the outline, so a large distance can appear beside a clearance minimum.

## Reference boundary and original data

On 2026-12-22 searched public [Altium installation documentation](https://www.altium.com/documentation/altium-designer/installation-management/installing) for an offline distribution counterpart. Its product installer does not specify this project's portable archives, GitHub Actions, Discord notifications or migration between native Copperfold versions. Applied independent implementation review to these tasks. Q01–Q08 cover comparable editor behavior with independent design review.

Fetched public Linux archives from the original GitHub releases. Verified against the GitHub asset SHA-256 before extracting just native example files. No historical executable ran.

- 0.1.0 · 129e354b468a7fd56d66e09f5dd6708e8f76573320e8b6c0efd080a39a019784
- 0.2.0 · e07f7b07f6054bde3b3b856cc20ca6a4730bdf1b3350051c161b5dba16090a5f

Current README retains the unsigned Windows Smart App Control warning, writable extraction, bundled solver and permanent Discord invitation. Inspected main-branch CI, native Windows MSYS2 UCRT64 solver build, all-static runtime linker flag and solver startup with empty PATH in package smoke. The Windows GNU Rust check covers compilation only. No native Windows, macOS, actual OS policy, public CI, notification delivery or release claim.

Follow-up register. [DC-114–119](../plans/deferred-capabilities.md) cover additional migration and reporting choices, DC-120–123 channel authoring, DC-124–127 polygon coverage, DC-128–130 manufacturing choices, DC-131–138 simulation scope, editing and presentation, DC-139 outside-board diagnostic wording. DC-055 closed on the Q03 fixture. Original private design and lab measurements stay historical. Synthetic placed parts, repeated channel and numerical controls are reported in their respective rows.

## Optimized rehearsal

Locked optimized Linux executable built on 755078b. Ran package_preview with native ngspice and smoke. Extracted to a writable directory outside the checkout with spaces in the path. Compared the solver directory byte for byte. Used separate original copies in the same upgrade controls. Both Power IO and Catalog Power IO in each historical archive and the new rehearsal stayed clear on ERC, DRC and ECO across both saves. Eleven independent projects including the five tagged fixtures above. Verified the 0.2.0 bypass sidecar on the current packaged solver with no override and empty PATH.

- X11 desktop with the same environment. Opened extracted Power IO, pressed F9 and entered 30 in Sample. Read 0.846733 V at 1 kHz. Clicked Phase for −32.141908°, Show on schematic highlighted R1 and the voltage tag returned to the same Phase and sample. Temporarily moving the private solver away and rerunning removed results and showed the install remedy. Restoring it and rerunning recovered the plot.
- Exercised all eight CLI verbs on disposable Dual, plane, tenting and simulation fixture copies. Missing board setup rejected by masks as expected. Occupied file destination rejected by full project import and package creation without changing sentinel contents. Package script reported NotADirectoryError.

## Independent implementation review

Returned cf3cd435. E1 minor. Four IDs missing from the Q09 plan row. Added f9b4846, 2fee3f8, 2b13499 and 5f09492, then compared git log to the table, all 18 present. E2 passed nine copies, archive smoke and solver removal independently. E3 major. In a single PowerShell step a successful later command could hide an earlier native solver failure. Also reproduced Bash failure on line 4 with a CRLF build recipe. Split native checks and pin LF for shell scripts. DC-009 and DC-025 remain with their named workflows after [Q03](retro-q03-channels.md).

The test archive SHA-256 was 8f9abdcff7e00bae27e85fd197fb699204f44d310255e227760748bf147aec2a, executable ce8d5b12236995ef81004059e9b98275feaaa4f32c39090c67bd78f4a0842f1e. Its BUILD record identifies the committed Rust base. Packaging includes the pending Python changes. Subsequent changes only touched CI step boundaries, line-ending policy and documentation.

Ran scripts/verify_preview.py normally and with python3 -O. Partial archives and incorrect checksum filenames rejected. Tested preview formatting, published tag and URL matching, failed announcement inputs and wrong destination with synthetic data only. Confirmed default send unchecked. Native solver mode passed with the Q08 recipe and rejected malformed solver artifacts. No network delivery or secrets used.

Independent approval 59123cac. A disposable autocrlf checkout retained LF and passed Bash syntax validation. Full grouped gates target/retro/q09A passed formatting, locked workspace build, all-target Clippy denying warnings, 1,179 tests with 22 ignored, MCP and desktop smoke, parity validation and Windows GNU compile check. Q01–Q09 accepted locally. No tag or publish.

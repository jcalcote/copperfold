# R15 · First-release reconciliation

[Contract](../specs/retro-15-reconciliation.md) · [audit](../plans/retro-0.1.0.md) · [original release](https://github.com/jcalcote/copperfold/tree/v0.1.0) d6f1e5f. Baseline 57d94ea. Linux x86-64, isolated X11, 2026-12-21. No production projects, licensed reference installation or historical binary certification.

## Design review

35a36a6b returned for D1 traceable task and evidence inventory, D2 archive and retry, D3 actual TP6 and density edits, D4 disconnected part acquisition readback, D5 precise tutorial and separate fault controls and D6 electrical CAM verification. Independent design reviewer approved ea768f54. Related separate capabilities DC-038, DC-041, DC-101, DC-102 and DC-105 remain assigned in the [register](../plans/deferred-capabilities.md).

## D2 · Linux package and independent controls

Built locked release and ran scripts/package_preview.py --smoke using the local bundled solver. Candidate 0.10.0-retro-57d94ea, target x86_64-unknown-linux-gnu, BUILD commit 57d94eab5cdd945cb8aea8ffa58e7809a2d06c2d. SHA-256 of archive 863c0271a2106ec165eac477758ab231a3d0a94964c835037fab8db4930bf671 and executable b7b9b66175e8392216bf1abecc3ee85a74cb906c2c7ff65f2d26eb8c7a32ecce verified. Both licenses, LibrePCB and dependency notices present. Fresh writable extraction outside the checkout. No publish.

- From independent pristine copies, packaged CLI in isolated network namespace, separate processes for ERC, DRC, ECO, save, project, ERC, DRC, ECO. All four copies (both packaged boards and both tag originals) clean with zero ECO rows before and after. Every native file hash unchanged. Package smoke also exercised the bundled solver and later demos.
- Interactive. No-argument Projects screen, Open Project → Browse for Power IO/power_io.edaproj and Catalog Power IO/design.edaproj. Projects tree selected each schematic, PCB and job. Separate tagged copies opened from explicit paths. See D3 for edit and retry.
- Linux only. Historical Windows console correction and laptop observation remain [historical evidence](0.1.0-rc1.md). No present native Windows, macOS, unsigned launch policy or universal Linux compatibility claims. The GNU compile check cannot exercise desktop input.

## D3 · Catalog Power IO

R1 Properties → Footprint, change density A to B, Apply Properties, Design → Update PCB Document. Two pads identified, zero routes at risk. Validate, Execute, Save All. Return to A via the same interaction. Ran on both packaged and independent v0.1.0 copies. All four tracks and four two-pad nets compared identical throughout. Pads changed in B and returned exactly to A. Each follow-up ECO was empty. Offline fresh readback matched final schematic, libraries and PCB.

Opened the job in Projects and used F9. Same-session desktop, CLI and MCP produced nine identical files including manifest at sequence 4 in both trials. Gerbonara matched native geometry to 0.001 mm (12/6 copper, 8/6 mask, four outline, 164 legend, six drill hits). Independent catalog expectations confirmed pad shapes and positions, J1/J2 and LED polarity. Packaged adapters used the extracted binary. Tagged trial used packaged GUI and debug clients at the same source revision.

## D3 · TP6 on IO_IN

- Components → IO_IN → Place, Space to face down, click and Escape. Ctrl+W, cancel at first pin then repeat, landing inside TP4–U2. Junction dot appeared, ERC clean. Removed directory write permission on the disposable package. Save All reported permission denied, retained dirty sheet and offered retry. Native files unchanged and live model identical to pre-failure. Restored write permission and retried Save All successfully.
- Design → Update PCB Document → Validate → Execute. Pass/Done for TP6 and IO_IN fourth member. Dragged staged TP6 onto the board at displayed (44,15) mm. Tools → Design Rule Check → Run Design Rule Check. Double-clicked the only DRC_UNROUTED message. View centered TP6 and highlighted target copper. Ctrl+W, click pad then existing trace. Undo restored one violation, Redo cleared it. Save All and fresh offline readback agreed. Reopened desktop job generation agreed byte-for-byte with packaged CLI and MCP on all nine files. Independent CAM matched at 0.001 mm with 101 top copper primitives and 17 plated hits.
- Repeated on historical routed copy. A first click short of the trace exposed antenna and disconnected copper findings. Undid the stub and landed on the trace. Undo, Redo, Save All, clean DRC and empty ECO. Independent CAM matched 103 top copper primitives and 19 plated hits. Drill file byte-identical to original. Offline reopened model identical. Both boards retained all 17 prior components, 35 pads and 35 tracks exactly and all prior vias (six packaged, eight tagged). Of seven nets only IO_IN membership changed. The package uses revised via geometry and rules, so its drill count differs from the old exercise.

## D4 · Public part acquisition

Fresh settings, no arguments, New Project → Copperfold starter → Preview. Components → STM32F103C8T6 → Enter, one STMicroelectronics result on Datasheets.md. Download PDF → native save, 1,965,230 bytes, 114 pages. The isolated KDE portal reported a tags-worker socket problem. Dismissing it allowed the file chooser and save to complete. Inspect symbol and footprint → Place on schematic, click and Escape. Design → Update PCB Document, Add U1, Validate and Execute showed Pass and Done. Close, footprint staged beyond right edge, Save All.

Restarted extracted app under unshare -Urn with fresh cache. Projects → PCB1 showed all four sides. Packaged readback found STM32F103C8T6 with 48 pins and LQFP-48 7 × 7 mm, 0.5 mm pitch, 48 distinct pads numbered 1–48. Fresh offline CLI ECO empty. The offline trials had no provider cache. This checks embedding, not supplier accuracy or fabrication suitability. The two shipped fixture controls work without provider access.

## Opt-in checks

Separately ran the ignored generic and simulation targets with bundled ngspice (13 passed) and ignored exchange reader with the qualification script's digest-matched Rev A schema (one passed). Live and other input-dependent opt-ins remain separate. No supplier credentials used.

## M335 · Series resistor

On a separate tagged routed Power IO copy, extended the J3 stub and repositioned the label through MCP. In Components double-clicked 1k, rotated with Space and placed with both green insertion indicators. An earlier miss placed a separate resistor and was undone. Undid and redid the insertion, edited the resulting R3 to R2 in Properties. Saw validation reject the unnamed split. Named the J3 side IO_IN_RAW via MCP. Refreshed comparison, executed two changes and inspected the bridge warning. Route → Un-route → Connection removed the two old tracks individually. Rotated twice and set R2 at (43.50, 13.08) mm. Ctrl+W connected J3.3 to R2.1 and R2.2 to TP4.1. Undid a partial route. Direct approach from U2.2 showed a U2.3 clearance warning. Placed a corner below U2.2 and finished at R2.2. Save All, close, offline reopen. ERC, DRC and ECO empty. 18 components, eight nets, 37 pads and 37 tracks (one extra routing commit compared with the historical walkthrough). Compared to the tagged snapshot all 17 prior placement records, eight vias and 33 unaffected tracks matched exactly. This mixed replay does not establish GUI label entry.

## D5–6 · Logic Light

[Packaged Linux runs, provider control and limits](logic-light/README.md#r15-linux-rerun--2026-12-21). See [D1 inventory](retro-15-inventory.md) for evidence ownership.

## Independent review corrections

First review of fa320d53 returned major omissions in D1, D4 and D5. Reviewer independently verified both digests, four packaged and tagged pristine controls, both TP6 and both Catalog outcomes, series preservation and the acquired pin map. On a separate offline Logic Light copy, Open → Browse → PCB1, deleted LED_A copper, cancelled dirty close, undid, redid, restored, saved, checked clean offline ERC, DRC and ECO and independently compared CAM and manifest results. No new engineering failure observed.

- D1 M295. Disposable v0.1.0 routed Power IO with 57d94ea packaged Linux. Attached MCP set MASK_EXPANSION_TOP and DRC_MASK_SLIVER each to 0.10 mm and executed ECO. Tools → Design Rule Check → Run. CLI and desktop agreed on fourteen findings, ten top and four bottom. Double-clicking the first top row focused C2 pad 2 and the GND via with measured 0 versus required 0.1 mm. Three Undo commands invalidated the prior results and restored clean CLI DRC.
- D1 M179. Reopened with WINIT_X11_SCALE_FACTOR=1.5. Dragged Projects splitter, typed gnd into the tree filter and cleared it. Ctrl+W on J1 previewed GND and Escape cancelled. Dragged F1 and undid, saw Redo Drag PCB component. Open invoked native picker, cancelled. Attached CLI DRC and save succeeded. For the interrupted writer and reconstruction use save_crash_tests::interrupted_replacements_preserve_readable_versions and [R14](retro-14-session.md), run separately from scaling.
- D1 M109. Same 150% session. Dragged J2–U2 vertical left and R1–U2 diagonal up-left. Default left one short joining leg on each. Selected track → pinned Properties → Allow 90° slide corners. Repeated both. The two diagonals met at (36.45,15.95) mm and the vertical met the horizontal at (29,14.35) mm respectively. For both orientations and settings, attached readback showed only one track changed. Undo matched the original, Redo reproduced the result, Undo then reverse during drag restored all 35 original track records. DRC empty after each step.
- D4. The offline STM32 symbol's source notice contained only STMicroelectronics, STM32F103C8T6 and [the public record](https://app.datasheets.md/public/uuid/f94c4eb9-2ff8-4d76-a776-036103df0dfb). No license grant in that notice. Source metadata inspected on readback, no claim of clicking its disclosure. No model or PDF redistributed. Deterministic control is the local four-terminal inverter file in D5, imported from disk through actual placement and disconnected reopen, independent of catalog responses. Staged STM32 alone is deliberately unwired and unplaced. Empty ECO does not imply clean ERC or DRC.
- D1/D5. See the linked Logic Light supplemental checks for second ECO, individual placement and the four paused gestures.

Independent recheck approved 02a714db. At 150% the reviewer repeated the mask counts and recovery, both directions of slide and reversal, and vertical Undo/Redo. Checked STM32 source metadata and the local control. Reopened the second transfer offline, verifying all six original components and 17 original pads plus two individual SOICs and an empty comparison. Reviewed 90° geometry, pause gestures and separate SOIC placement evidence without repeating those gestures. Physical timing, non-Linux runtime and credentialed calls remain outside this run.

## Acceptance · 2026-12-22

Linux candidate 02a714db on 57d94ea. One combined run under target/retro/exitA passed cargo fmt --all -- --check, locked workspace build, locked all-target workspace Clippy with -D warnings, locked workspace tests --no-fail-fast (1,139 passed and 20 ignored), smoke_mcp.py, smoke_desktop.py, parity.py (121 workflows and seven snapshots) and Windows GNU cross-check. Documentation and local links checked after final annotations. No release or historical binary changes. See the case index for outstanding environment checks.

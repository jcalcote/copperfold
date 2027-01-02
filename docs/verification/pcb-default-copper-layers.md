# P1-A / Z02-DL Default PCB copper layers — Review and acceptance

0.14.0 follow-up (upstream contribution P1-A) · date 2026-12-27 · architect/implementer: Diego's InfoCore collaboration agent (root session) · plan/backlog: external `docs/CONTRIBUTION-BACKLOG.md` item P1-A · spec: [retro-z02-board.md](../specs/retro-z02-board.md#default-copper-layer-amendment-z02-dl), [technical-documentation.md](../specs/technical-documentation.md) · base commit `52c0587ac663b91ec8c9468869d97fe1979f5b31` (`main`) · branch `pr/pcb-print-default-copper-layers` · current stage: implementation independently reviewed (`ACCEPT`, zero findings), ready for local commit · next action: full workspace pre-push gates (build/test/clippy/smoke_mcp.py) and maintainer visibility on explicit-push authorization

## Independent inventory before disclosure

Review process for this bounded defect fix follows the maintainer's user-requested two independent gates: a fresh independent specification reviewer before implementation, and a separate fresh implementation reviewer after implementation and focused tests (roles do not overlap; the author/implementer is not the sole reviewer). Full two-pass blind milestone protocol of ADR 0081 is not claimed; disclosure order and findings are recorded below.

Public Altium sources examined by architect on 2026-12-27 (no licensed Altium installation or generated output used, per [reference-provenance](../specs/reference-provenance.md)):

| Source | URL | Accessed | Key observation (D documented, V public still) |
| --- | --- | --- | --- |
| Preparing Printed Data | https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data | 2026-12-27 | D: direct File » Print vs OutJob settings separate; Create Composite creates predefined multilayer composite. V (`Smart_PDF_Wizard15_AD18.webp`): `Multilayer Composite Print` rows `Top Overlay`, `Top Layer`, `Mid-Layer 1`, `Mid-Layer 2`, `Bottom Layer`, `Multi-Layer`. |
| CircuitMaker Print (altium.com domain) | https://www.altium.com/documentation/altium-circuitmaker/print | 2026-12-27 | D: bottom of layer list drawn first, layers above drawn on top. V (`PCBPrintoutProperties_CM.webp`): `Top Overlay`, `Top`, `Bottom`, `Multi-Layer`, `Bottom Overlay`, `Keep-Out Layer`, `Mechanical 1`. Also notes print preference for automatic mechanical layer inclusion. |
| Default Prints (Project Options) | https://www.altium.com/documentation/altium-designer/accessing-defining-managing-project-options#default_prints | 2026-12-27 | D: per-project default print configurations used by File » Print / Print Preview / Projects Print (Copperfold's temporary session defaults remain a documented difference). |

Reference screenshots inspected at original resolution in `/private/tmp/altium-print-ref/` (outside repository; never committed). Local SHA-256 observed during review: `Smart_PDF_Wizard15_AD18.webp` `5fe91b03f9e0a3383738fd5c09b858902a8f394c97a2e582cbbf455f2b07824d`, `PCBPrintoutProperties_CM.webp` `015ba2a5392f6b56549a04d41cc5ad4e32191f8f087b08d0c9c8af42a0026d0c`.

## Toolchain and baseline environment finding

- Pinned toolchain verified inside `upstream/`: `rustc 1.98.0 (88d9e12ae 2026-08-18)`, `cargo 1.98.0 (797e8a9bc 2026-08-05)` via `rust-toolchain.toml` / rustup. macOS host (Apple Silicon); linker and system dependencies built successfully in 1m 36s (only benign `ld: __eh_frame section too large` linker message warning).
- `cargo test --locked -p eda-engine` without overrides failed 26 of 158 lib unit tests with `"Output Job: Choose a directory without symbolic links"` and `"Link in recovery path: /var"` (plus scan tests resolving canonical temp paths). Root cause: macOS default `TMPDIR=/var/folders/...` where `/var` is a symlink to `/private/var`, tripping Copperfold's symlink-safety guards in file/release/attachment tests. No global system settings changed.
- Re-running the exact suite with per-process `TMPDIR=/private/tmp cargo test --locked -p eda-engine` (real path, no symlink components): **passed, exit code 0** (all unit and integration test binaries green). All subsequent baseline and regression runs use `TMPDIR=/private/tmp` only on the command environment.

## Design review

**Reviewer:** `spec-reviewer-p1a` (fresh `subagent` context, design-review role only; verified working tree and spec hashes unchanged before/after review).
**Draft reviewed:** `retro-z02-board.md` hash `e56baec56f4ab4394c74e916b8ff29cd5a46d43c`, `technical-documentation.md` hash `2d28de3a772e1d31fb81a0b2e770b3ae69797007` (baseline `52c0587a`).
**First verdict:** `ACCEPT WITH CHANGES` — no blocking finding; 1 major (`DR-1`) and 3 minor (`DR-2`, `DR-3`, `DR-4`).
**Sources independently fetched and checked by reviewer (all HTTP 200, accessed 2026-12-27):**
- https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/printed-data (updated 2026-10-13; verified Create Composite text, direct File » Print vs OutJob separation, Default Prints `UI.ProjectOptions.DefaultPrints` gate)
- https://files.doc.altium.com/sites/default/files/wiki_attachments/324261/Smart_PDF_Wizard15_AD18.webp (SHA-256 matched)
- https://www.altium.com/documentation/altium-circuitmaker/print (updated 2022-02-09; verified layer render order quote and mechanical layer preference text)
- https://files.doc.altium.com/sites/default/files/wiki_attachments/301706/PCBPrintoutProperties_CM.webp (SHA-256 matched)
- https://www.altium.com/documentation/altium-designer/accessing-defining-managing-project-options#default_prints (verified Default Prints commands and also that `Dlg_ProjectOptions_DefaultPrints_AD22_5.webp` has no Default Print checkbox ticked, so public text does not state out-of-box factory default preset — provisional labeling required)
- https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs (verified OutJob default `PCB Prints` / `Composite Drawing` belong to explicit job outputs)
**Uncovered/unverified by design reviewer:** did not run binaries or GUI windows; Linux X11/Wayland and physical printer unverified.

| Finding ID and severity | Capability or requirement | Public/code evidence and counterexample | Architect decision and rationale | Revised spec / disposition |
| --- | --- | --- | --- | --- |
| DR-1 (`major`) | Z02-DL4/5, S1/S6/S7/S8 | Caller edits in `cli.rs`, `mcp.rs`, `publishing.rs` were not exercised by engine-only tests; mis-wiring `profile: null` (`Some(Value::Null)`), explicit `{}` or desktop `open_target` would pass all engine tests. MCP `profile: null` currently errors in `serde_json::from_value`. | Accepted. Added explicit `profile: null` contract in Z02-DL4, real CLI binary + stdio JSON-RPC MCP test target `apps/copperfold/tests/pdf_pcb_default.rs` in S6, and real `open_target` unit test in S7. | **Fixed in amended spec** (pending reviewer recheck) |
| DR-2 (`minor`) | Z02-DL1/6, S4 | `valid_stack` allows non-contiguous/reordered `Inner(n)` rows; S4 `preset(4)` alone cannot distinguish physical `stackup()` reversal from numeric inner sorting. Fallback branch in step 3 unreachable since `stackup()` and `mask()` are never empty of outer bits. | Accepted. Removed dead fallback branch, specified `bit() != 0` filter and no numeric sorting, added swapped-inner stack S4 case `[TopCopper, Inner(2), Inner(1), BottomCopper]` expecting `inner_1_copper` before `inner_2_copper`. | **Fixed in amended spec** (pending reviewer recheck) |
| DR-3 (`minor`) | Z02-DL7 docs/parity, S7/S8 | `scripts/parity.py` requires `source` URLs to start with `https://www.altium.com/documentation/` and final token ISO date; updating Z02 without dating matrix row could attach 2026-12-23 Linux GUI evidence to new defaults. | Accepted. Added explicit Z02-DL7 documentation/parity rules for `DOC-017` (source URL + `2026-12-27` final token, `Partial` kept, `--check-readme`) and new dated `Z02-DL` workflow-matrix row with platform/unverified distinctions. | **Fixed in amended spec** (pending reviewer recheck) |
| DR-4 (`minor`) | Z02-CAP3, Z02-DL6, S3 | CM still has `Bottom Overlay` *below* `Bottom` (so "overlays paint above copper" overgeneralized); top color is `[176,45,41]`, bottom `[38,88,145]`; hole at crossing would make center white/rim. | Accepted. Corrected Z02-CAP3 wording for `Top Overlay` vs `Bottom Overlay`, wrote exact RGB constants, specified via-free crossing sample point plus explicit reversed-profile countercheck. | **Fixed in amended spec** (pending reviewer recheck) |

**Independent design recheck by `spec-reviewer-p1a` (2026-12-27):**
- Final verdict: **`ACCEPT`**.
- Verified pinned contract hashes via `git hash-object`: `docs/specs/retro-z02-board.md` = `7ffa00f7e6d2d3823e45d267288a40d09bc398b3`, `docs/specs/technical-documentation.md` = `2d28de3a772e1d31fb81a0b2e770b3ae69797007` (unchanged).
- Recheck per finding: `DR-1` Fixed, `DR-2` Fixed, `DR-3` Fixed, `DR-4` Fixed (all four verified against their original counterexamples). Spec status line and housekeeping column label `Required for 1.0` noted as non-normative bookkeeping; normative contract text unchanged after hash `7ffa00f7...`.
- Reviewer confirmed maintainer-awareness items are documented local choices/inferences, not product departures requiring maintainer decision before coding: (1) `book.board.layers == Print::default().layers` uncustomized heuristic (disclosed with verbatim workarounds in Z02-DL7(a)); (2) pre-existing non-layer settings difference between unprofiled CLI/MCP (`book.board` non-layer fields) and Desktop direct print (`default_board_print` non-layer defaults), coherence scoped to copper layer composition (Z02-DL7(b)); and OutJob `PcbPrints` / `PCB.pdf` remaining on job profiles (Z02-DL7(c)).

**Accepted contract revision and date:** 2026-12-27, hashes `7ffa00f7e6d2d3823e45d267288a40d09bc398b3` and `2d28de3a772e1d31fb81a0b2e770b3ae69797007`. Required scenarios: S1–S8. Remaining exclusions: OutJob `PcbPrints` and legacy OutJob `PCB.pdf` profiles, `Multi-Layer` plot ID (`DC-332–343`), `bottom_silkscreen` default, interactive GUI window sessions on Linux X11/Wayland and native macOS, and physical printers.

## Implementation review

Implementer: root session architect (sole implementation owner for code). Independent implementation reviewer: **`impl-reviewer-p1a`** (fresh `subagent` context, separate from both implementer and design reviewer; reviewed tracked files read-only and verified `git status` unchanged before/after its pass; scratch/adversarial work kept under `/private/tmp/impl-review-p1a/`).

**Verdict: `ACCEPT` — zero findings (blocking: 0, major: 0, minor: 0).**

**Contract verified by reviewer:**
- Current `retro-z02-board.md` hash `570f5ef502bc5fada219df246326d21d80a6dfc0`; reviewer cryptographically reconstructed pinned `7ffa00f7e6d2d3823e45d267288a40d09bc398b3` by substituting only line 33, proving all normative text unchanged. `technical-documentation.md` = `2d28de3a772e1d31fb81a0b2e770b3ae69797007` (exact match). No existing tests modified or weakened.

**Commands independently executed by implementation reviewer (all `TMPDIR=/private/tmp`, `--locked`, Rust 1.98.0):**
- `cargo test --locked -p eda-engine --test board_print_default --test composite --test publishing` → exit 0 (`board_print_default` 6 passed, `composite` 6 passed, `publishing` 51 passed; 0 failed).
- `cargo test --locked -p copperfold --test pdf_pcb_default` → exit 0 (2 passed).
- `cargo test --locked -p copperfold --bin copperfold default_board_layers_tests` → exit 0 (1 passed).
- `cargo clippy --locked -p eda-engine -p copperfold --all-targets -- -D warnings` → exit 0 (0 warnings).
- `cargo fmt --all -- --check` → exit 0.
- `python3 scripts/parity.py --check-readme` and `python3 -m unittest scripts.test_parity` → exit 0.
- Extra regressions: `cargo test --locked -p eda-engine --test output_containers --test cam` (17 + 11 = 28 passed, 0 failed) and `cargo test --locked -p eda-engine --test kicad_layers` (15 passed, 0 failed).
- External adversarial reproductions (outside repo in `/private/tmp/impl-review-p1a/`, full transcripts preserved):
  - `adv_cli_mcp.py` driving real `target/debug/copperfold` CLI and stdio MCP on disposable copies of `fixtures/power_io_routed`: **17/17 checks passed** — stale `expected_revision` fails before generating file; `profile` values `null`, string, number, unknown field, `layers:[]`, `scale:0` all error with no file written; CLI invalid JSON profiles likewise; customized order `["top_copper","bottom_copper"]` preserved verbatim; extra `layer_colors` key (`bottom_silkscreen`) preserved and applied; stale removed-from-stack `layer_colors` key `inner_62_copper` fails identically before/after with `Missing layer inner_62_copper. Remove it in Pages.`
  - Scratch Rust bin `engine-adv`: **11 adversarial assertions passed** — reordered 4-layer stack with inner `plane` set renders inner track ink and exact physical copper order; degenerate in-memory stack (duplicate `Inner(3)`, `TopSilkscreen`, `Inner(0)`, `Inner(63)`) filtered by `bit() != 0` and deduped cleanly; all non-layer fields (`mirror:true`, `holes:false`, `scale:Some(0.5)`, `margin:17`, `color:Mono`) preserved; unconfigured `print_settings(PcbPrints)` and OutJob paths unchanged; blank `top_copper` explicit profile with `holes:false` still errors with exact blank message.
- Code-inspected paths reported by reviewer: revision guard runs before `documentation_pdf` PDF branch (`mcp.rs:1840–1842`); all desktop close/leave/apply guards remain gated on `e.job` (`publishing.rs:260`, `372–373`, `644`), `print_active` and `print_document` delegate to `open_target(..., false, ...)`; `original` and project `Book` unmodified by direct print.

**Review record disposition:** No code changes were needed after `impl-reviewer-p1a`'s review (code and test files identical to the reviewed diff). Non-blocking housekeeping in this document's stage/pending labels applied only. Unverified interactive GUI window sessions and physical printer handoff remain explicitly disclosed as allowed by S7/Z02-DL7.

Changed/added files (branch `pr/pcb-print-default-copper-layers`, baseline `52c0587ac663b91ec8c9468869d97fe1979f5b31`):
- `crates/eda-engine/src/publishing/board.rs`: private `default_board_layers`, public `default_board_print(s: &ProjectState) -> Print`, and `Book::effective_board_print(&self, s: &ProjectState) -> Print`.
- `crates/eda-engine/src/publishing/mod.rs`: re-export `default_board_print` alongside `layer_color`.
- `apps/copperfold/src/cli.rs`: `[] if source == "pcb"` uses `book.effective_board_print(&s)`.
- `apps/copperfold/src/mcp.rs`: `eda.documentation_pdf` without `profile` and `source == "pcb"` uses `book.effective_board_print(&s)` (condition `args.get("profile")` untouched so `null` stays `Some(Value::Null)`).
- `apps/copperfold/src/desktop/ui/publishing.rs`: `open_target` `!job` assigns `pubdoc::default_board_print(&e.source)` for `Mode::Board` (other modes keep `Book::default().board`); new unit test `default_board_layers_tests::board_direct_open_uses_stack_copper_while_job_open_keeps_saved_profile`.
- Tests: new `crates/eda-engine/tests/board_print_default.rs` (6 tests) and `apps/copperfold/tests/pdf_pcb_default.rs` (2 tests).
- Docs/parity: `retro-z02-board.md` (post-acceptance status-line bookkeeping only; normative text unchanged since pinned `7ffa00f7...`), `technical-documentation.md`, `workflow-matrix.md` (`Z02-DL` row), `docs/parity/documentation.md` (`DOC-017` source date and links, status `Partial` unchanged).

## Verification batches

| Candidate revision and finding IDs | Focused tests and shared build | Independent retests and remaining failures |
| --- | --- | --- |
| Baseline `52c0587a` before code changes | `TMPDIR=/private/tmp cargo test --locked -p eda-engine` → **exit 0, green** (all unit and integration targets). | — |
| Working tree candidate after implementation (design findings DR-1–4 already fixed in spec) | All on macOS arm64 with Rust 1.98.0 and `TMPDIR=/private/tmp` where cargo ran:<br>1. `cargo test --locked -p eda-engine --test board_print_default` → 6 passed, 0 failed.<br>2. Full `TMPDIR=/private/tmp cargo test --locked -p eda-engine` → exit 0; 100 test binaries reported `test result: ok`, zero non-zero failure counts (log `/private/tmp/p1a-engine_full_test.log`).<br>3. `TMPDIR=/private/tmp cargo test --locked -p copperfold --test pdf_pcb_default` → 2 passed, 0 failed (real CLI and real stdio MCP).<br>4. `TMPDIR=/private/tmp cargo test --locked -p copperfold --bin copperfold` → 767 passed, 0 failed, 4 ignored (includes new `board_direct_open_uses_stack_copper_while_job_open_keeps_saved_profile`; log `/private/tmp/p1a-copperfold_bin_test.log`).<br>5. `TMPDIR=/private/tmp cargo test --locked -p copperfold --test local_release --test active_bom_cli` → 2 passed and 1 passed, 0 failed.<br>6. `TMPDIR=/private/tmp cargo clippy --locked -p eda-engine -p copperfold --all-targets -- -D warnings` → exit 0 (only macOS linker `__eh_frame` note on earlier test link, no clippy/rustc warnings).<br>7. `cargo fmt --all -- --check` → exit 0.<br>8. `python3 scripts/parity.py --check-readme` and `python3 -m unittest scripts.test_parity` → exit 0 (3 tests OK; counts unchanged: 143 workflows, 12 snapshots, 359 open findings).<br>9. Bench empirical A/B on **disposable copies** in `bench/runs-p1a-default-pdf/` (outside `upstream/`, gitignored via `/bench/runs-*/`, originals and `runtimes/` untouched): official v0.14.0 unprofiled `pdf pcb` produced 16,797-byte PDF (16,797/14,804-byte PNG) showing only top pads and silkscreen; patched debug `target/debug/copperfold` unprofiled `pdf pcb` produced 60,729-byte PDF showing full bottom copper GND pour, tracks/clearances, drill openings, top pads, silkscreen and outline. Explicit `'{}'`, top-only and bottom-only profiles still produced their own distinct expected outputs. All 5 PDFs 1 page A4 landscape (841.89 × 595.276 pts). SHA-256: `old-default.pdf` `f8ca12c50ab9f67ffde597cc1a9aa196d4959123272d1997ec1cab90dbfc1a28`; `new-default.pdf` `62d442cd349a7570ec5715336aa97373e2a845b51a920724e199e85efa0ba97d`. | Independent implementation reviewer retest: pending. |

## Integration and acceptance (implementer results, pre-reviewer sign-off)

| Scenario | Platform and fixture | Design result and output evidence | Interaction, feedback and recovery evidence | Exceptions and links |
| --- | --- | --- | --- | --- |
| S1, S2, S3, S4, S5, S6 (engine) | macOS arm64; project-owned synthetic fixtures in `tests/board_print_default.rs` | Bottom-only default composite contains bottom track pixels and `#265891` ink and produces valid PDF; top-only non-regression; via-free two-sided crossing paints top `[176,45,41]` after bottom and flips under explicit reversed profile; 4-layer and swapped-inner physical order exact; job profiles with custom layers or custom non-layer/`layer_colors` survive `SetDocumentation` + `save_all`/`load_project`; `Book::read` and `Print::default()` and `{}` unchanged; explicit `layers:[]` errors. | N/A (engine profiles; no GUI controls changed). | Linux/Windows/macOS native interactive window sessions not run. |
| S6 caller E2E | Real `copperfold cli` and `copperfold mcp` stdio processes on synthetic bottom+top-track project | Omitted profile PDF bytes == `pdf(&pages(..., effective_board_print))`; explicit `{}` PDF == legacy default render; explicit `bottom_copper` PDF == bottom-only render; explicit `layers:[]` and MCP `profile: null` fail with NO destination file written. | MCP real JSON-RPC initialize, `documentation_get`, revision-guarded `eda.documentation_pdf` calls. | — |
| S7 Desktop direct vs job open | Headless `DesktopApp` (`Host::start`, `Client::attach`) in `publishing.rs` unit test on synthetic bottom-track project with saved job profile `layers=["top_copper"]`, `mirror=true`, `margin=13` | `open_target(job=false, Mode::Board)` starts with `default_board_print` (bottom copper included, mirror false, margin 8) and leaves `Book::read` unchanged; `can_leave_publication()` true (no false dirty prompt); `open_target(job=true, Mode::Board)` keeps saved `book.board` verbatim. | Entry methods `print_active` (File/Ctrl+P) and `print_document` (Projects context) both delegate to `open_target(..., job=false, ...)` (verified in code; interactive mouse/key window session unverified on Linux X11/Wayland and native macOS). | OutJob `PcbPrints` and legacy OutJob `PCB.pdf` intentionally unchanged (Z02-DL7(c)). |

## Visual conformance

Nonvisual layout/control change. Initial layer checkboxes in Pages and resulting artwork change per Z02-DL; desktop GUI windows on macOS/Linux remain unverified unless explicitly recorded after exercise.

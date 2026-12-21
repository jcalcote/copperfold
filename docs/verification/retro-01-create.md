# R01 · Local starter review

[Plan](../plans/retro-0.1.0.md) · [contract](../specs/retro-01-create.md) · 2026-12-20 · architect · 59bb19c

## Design review

Independent r01_design reviewed draft 2f15955 against Create Project, Multivibrator tutorial, opening and saving references linked in the contract on 2026-12-20. Revise before approval. No OS, separate shortcut table or implementation checks at this stage.

| Finding | Decision | Recheck |
| --- | --- | --- |
| D1 major R01.3–4 ambiguous dirty switch and failed save | Fixed contract. Current documents.rs supports selective close review, overriding the obsolete save-only description. Specify cancellation, errors and recovery. | Approved |
| D2 major C1–3 missing parameters, descriptions, default location and naming boundary | Fixed inventory. Separate Workspace rules and local policy and assign two follow-ups. | Approved |
| D3 minor R01.1–4 tutorial and cleanup coverage | Added ordered tutorial, two hover checks and foreign-file failure case. | Approved |

r01_design rechecked and approved fc5cffbf8c0e961fcae971afd5077a9ea53d39c1 on 2026-12-20. All R01 scenarios including amendment required. No live Altium comparison.

## Implementation review

r01_implement working against accepted contract.

### Reopened design review · local capability discovery

Owner requested particular attention to missed features. The initial approval only addressed the declared starter. Rechecked public sources independently with r01_design on 2026-12-20. Examined the [local screenshot](https://files.doc.altium.com/sites/default/files/wiki_attachments/322143/Dlg_CreateProject_LocalPCBTemplate_AD23_7.webp), Filter tutorial, project template guide, System and Data Management preferences, Projects and [shortcuts](https://www.altium.com/documentation/altium-designer/shortcut-keys), and Constraint Manager. No dedicated creation shortcut or equivalent local Workspace-root command established.

| Finding | Decision and impact | Recheck |
| --- | --- | --- |
| D4 major C4–7 Start from an empty PCB or saved template, supply parameters, set location | Reopened. The populated starter fails the Filter tutorial and cannot instantiate reusable projects. Required R01b–d replace deferral. | Inventory accepted a150ac9, implementation open |
| D5 major C9 Choice changes the available PCB rules interface | Current Constraint Manager text outweighs the older screenshot. Require R01e, including downstream consequences. | Inventory accepted 7ec9969, implementation open |
| D6 minor C7 Template visibility and field removal | Test both source preservation and per-instance overrides. | Inventory accepted 7ec9969, implementation open |

R01a alone approved for implementation at 7ec9969cf4887c30b2203fc5c2f9c7e0ac58922f. Implementation paused for recheck, then resumed. No acceptance of R01 as a whole.

### First implementation challenge

Linux · 59bb19c working tree · r01_implement and independent r01_review.

- I1 major R01.1. Architect reproduced Escape after entering CON.txt followed by File → New → Project and saw the obsolete name warning. Repeating after creating Rev.A also produced an occupied-folder warning. Start new requests with fresh defaults and choose an available suggestion. Retain drafts only within a pending attempt. Independent reviewer inspected all three paths and passed the eight startup tests. Architect repeated Escape, Browse cancellation, choosing an alternate parent and Cancel. Reopening restored a valid default and no folder was created.
- I2 blocking R01.3. Independent reviewer injected an unrelated PCB1.edapcb into staging then failed first save. Cleanup by expected filename lost the file twice. Require identity and content checks plus independent retest before acceptance.
- Independent reviewer exercised routed Power IO dirty label → save and switch to Rev.A 50% β → reopen original with edit intact. No reviewer native desktop or Windows/macOS run.

### Independent retest · 2026-12-20

r01_review accepted the corrected R01a on Linux. Implementation diff hash 42f5ac0a3ec1af8a60a65d190d776ffa5407dbc1 from git diff -- apps crates Cargo.lock against 59bb19c. All nine startup cases plus three additional disposable probes passed. I2 fixed. Overwriting in place and removing then recreating a staged file retained foreign data. Racing creation, injected failure, retry and dirty routed switch passed. Windows and macOS inspection only. If Windows cannot move the folder after closing handles the app reports the retained staging path.

## Architect integration · Linux X11 on isolated Xvfb

| Scenario | Design result | Interaction and recovery |
| --- | --- | --- |
| R01.1 | No Filter project after cancelled folder selection and form cancellation. | New Project, both File → New → Project menus, hover Parent and Browse, GTK Browse Escape retained Filter, selection of Home updated preview. Cancel, Escape and × dismissed the form. Ctrl+P over the name did not open Print. |
| R01.2 | Old dialog enabled CON.txt. New dialog disabled Create with reserved-device feedback. Existing Multivibrator folder remained intact. | Corrected the name to Rev.A and created it. Repeated New after successful switch now begins with an available name and no stale warning. |
| R01.3–4 | Created Multivibrator then Filter in a disposable home, each with manifest, Sheet1, PCB1, two libraries and fabrication job. CLI ERC, DRC and ECO on each fresh reopen gave zero results. | Tutorial File → New → Project, name Multivibrator, local default path preview, Create, blank Sheet1 and PCB1 in Projects. Created Filter from editor and switched back via File → Recent Projects. This is the populated starter only. The separate empty Filter task remains open. |
| Faults | Focused tests include save failure and retry, preservation of foreign data, max filename, Git success/failure, current dirty save and host failure. | Automated only for injected faults. No native Windows/macOS exercise. |

Baseline check using git archive v0.1.0 fixtures/power_io_routed fixtures/catalog_power_io on disposable copies. Both examples opened in 59bb19c with clean ERC and DRC and no ECO rows. CLI save and fresh recheck returned the same. Wider historical qualification remains open.

Architect accepts R01a only · 2026-12-20. Pinned cargo fmt --all -- --check, cargo build --workspace --locked, cargo clippy --workspace --all-targets --locked -- -D warnings, cargo test --workspace --locked --no-fail-fast (750 passed, 20 ignored), scripts/smoke_mcp.py, scripts/smoke_desktop.py and scripts/parity.py passed. Repeated workspace tests after a transient missing build artifact during concurrent builds and desktop smoke with a fresh X server after the previous display exited. Windows GNU workspace all-target cargo check passed using the local MinGW sysroot. macOS staging logic cross-checked in isolation by implementer only. No PCB representation changed. R01 remains open.

## Parent reconciliation · 2026-12-21

D4 fixed by [options](retro-01-options.md), [empty creation](retro-01-empty.md) and [template reuse](retro-01-templates.md). D6 fixed and exercised with Designer and Info on independent copies. T5 covered across the seven local default types including the [combined test](retro-01-bom-default.md). Harness and multi-board defaults depend on their editors, ADV-002/003. D5 fixed by [project constraint choice](retro-01-constraint-mode.md), including transfer and one-way migration. The [plan](../plans/retro-0.1.0.md) links the individual contracts, independent reviews and retests. Accept the local PCB creation path only. Document management starts in R02.

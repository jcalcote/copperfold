# T12 · 0.3.0 reconciliation and package rehearsal

[Plan](../plans/retro-0.3.0.md) · [Contract](../specs/retro-t12-exit.md) · [Original record](0.3.0/README.md). Local Linux x86-64. Distribution, compatibility and release history are Copperfold-specific.

## Inventory

60d24fd through eebd17e. All 19 commits assigned in the plan. 138 paths (22 app, 55 crates, 31 documentation, 12 fixtures, 11 vendored, three scripts, CI and three root files). Reviewed 15 added matrix sections and ADRs 0019–0025 alongside the original release walkthrough. Four new engine commands, five new CLI actions, four added MCP names. All historical tool names still present.

| Tagged surfaces | Acceptance controls |
| --- | --- |
| Providers, library import, operating point and simulation tools | T01 acquisition and estimates. T02 repeated circuits and linked models. T03 sweeps, limits and comparison. T04 mixed logic and digital controls. |
| Git history and release, diagonal thermals and revisions | T05 status, compare, commits and restore. T06 readiness and repour. |
| SaveCustomPart, SetStepModel, MechanicalRules and mechanical export | T07 authoring, library reuse and ECO. T08 placement, linking, missing bodies and measurements. |
| PCB rendering, view navigation and vendored egui-winit | T09 physical versus logical keypad on Linux. Vendor note and MIT and Apache notices retained. |
| SetBoardGraphic, import, fabrication and validation | T10 interactive artwork, source comparisons and output. T11 inventory, diagnostics and separate clean example. |
| CI, examples, two packaging scripts, guide and announcement | T12 local archive checks. Historical announcement is a draft for that release. No live delivery. |

Downloaded the public 0.3.0 Linux archive. SHA-256 897209cb1a2633dfa6c617a59157ca1f52ccabeddc58fd86082ef2383f670ce3 matched the GitHub release asset digest. Extracted only the project files for upgrades. Historical executables were not run.

E2 clarification from independent review. The deliberately retained routed regression produces twelve silk violations only when the 0.05 mm rule is applied. With the fixture’s original settings it is clean. The staged 0.1.0 compatibility example has the [known 42 findings](retro-q09-exit.md). Neither result describes the packaged Power IO board.

## Rehearsal

- Release binary at e9a2c2f, SHA-256 d4607214ba148526888fd593f780115b3dd89f4a633e3758b657869a8759b6ca. The initial archive had SHA-256 680d5b65a2a36f76d69cf8b67e12d3b673469aed86d4f58cfa35fc372f888672. Ten disposable projects with spaces in the paths. Six from the tag, both original download examples and both reassembled examples. Two saves with fresh sessions. Stable ERC, DRC and ECO summaries. The pre-transfer power_io fixture retained 24 proposed changes. Originals unchanged. Independent R1 change from 1k to 22k, stale edit rejection, two saves and fresh reads retained PCB data. Staged, routed and bundled boards had 0/0, 35/8 and 35/6 tracks/vias respectively.
- Checked all five CLI verbs and seven MCP calls listed in the contract. Local Git comparison with the full commit ID succeeded. Independent negative control rejected an alias. D1 had no linked model as shipped. Fitted a synthetic diode with the unreviewed flag retained. Simulation, part queries and mechanical reports preserved project revision. CLI attached the T08 STEP solid through U1. Removing the source left one fitted body after reopen, also exported in STEP. Replacing an existing export was refused without changing its digest. Attaching via C1 also updated C2 and C3, which share the footprint. Missing and modified simulation inputs rejected independently.
- Isolated Linux X11, software Vulkan. Extracted under Offline copy with empty PATH and no solver override. F9 → Results → +5V plot sample 30 displayed 0.846733 V at 1 kHz. CLI with bundled solver on the original deck returned 0.846733015965 V and −32.141908°. PCB 3, 17 missing bodies, orbit by left drag, Perspective, Isometric, zoom and 2. Reuse [T07](retro-t07-authoring.md) and [T05](retro-t05-git.md) for editor and Git interaction. The empty-PATH test excludes external Git.
- Double-click fabrication.edaoutjob, scroll to Output Container, Generate content. Same saved revision, ten files including manifest matched CLI and MCP byte for byte. Different owner sessions have distinct session metadata. Page Up twice over TP3, drag pad down, request close, Cancel, Ctrl+Z restored location, drag again and confirm save at close. Fresh native read showed Y from 7 to 5 mm, same two track IDs ending at TP3 and identical pad and net records. DRC empty.

## Independent review and correction

E3 major. Vendored egui-winit was absent from Third-party notices because Cargo reports null source for both local dependencies and workspace crates. Exclude actual workspace members, include the keyboard patch note and both license files, require that section in package smoke. Scripts 267b341a approved after independent retest on archive SHA-256 22ed6089a469ba9c5df64e5f1711feb83d4ba54198c0491ed1fc57ec7e824e57. The original and three individually corrupted notices failed verification. Same executable, solver and example contents. Repeated package smoke and independent solver checks, including explicit failure on missing solver. No Windows or macOS runtime, private boards, performance rerun, publication or announcement. Historical downloads remain unchanged.

The [register](../plans/deferred-capabilities.md) now contains 173 records. DC-080 and 136 verified this cycle, DC-055 previously verified. DC-015, 016, 018, 041, 051 and 133 remain open for the broader tasks described there. T01–T11 record the dispositions of adjacent work DC-140–173.

Grouped Linux checks in target/retro/t12A passed. Formatting, locked build, 1,237 tests with 33 ignored, all-target Clippy with warnings denied, MCP and desktop smoke, parity generation, Windows GNU compile, package verification under normal and optimized Python and audit guard regressions. T11 instrumented checks unchanged.

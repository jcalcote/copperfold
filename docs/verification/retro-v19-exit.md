# V19 · 0.5.0 reconciliation

2026-12-22 · [Plan](../plans/retro-0.5.0.md) · [Contract](../specs/retro-v19-exit.md) · [Tutorial](../releases/0.5.0.md).

Compared 13a3817..5176e61. Each of the 58 commit prefixes occurs exactly once in the milestone table. Of 297 changed paths, 48 were in apps, 157 crates, 68 docs, 5 fixtures, 14 scripts, one workflow and four root files. Compared Command variants and literal eda tool names in mcp.rs across both tags and main. All 21 added variants and 33 added names remain present. This checks inventory only.

| Entry points | Verification owners |
| --- | --- |
| Segment target, labels and bus operations | V01–02 |
| Interactive settings, cleanup, object edits and fixed copper | V03–07 |
| Stack, scope, rules, route size and wizard | V08–11 |
| Signals, tuning, planes and stitching | V12–13 |
| Trial, guided and automatic route, reviewed placement and swaps | V14–16 |
| Import, artwork and package handoff | V17–18 |

## Walkthrough on the extracted Linux release executable

Built at fcd3800 with cargo build --locked --release -p copperfold. Binary SHA256 c325095c5704d126ac7e7648a62524669a3a9053b9a27c6ed9261e3839cfc2ee. Writable Offline copy directory, isolated X11 and desktop configuration, empty process PATH and no solver override. No vendor installation. Design review returned e0995395 and approved 935578c6 with G1–5.

- G1. Power IO, 17 parts, seven nets. Split Vertical disabled with a single tab. Opened PCB from Projects, split via schematic tab, activated schematic, Tools → Cross Probe on J3.1. Status +5V and centered matching pad, Esc. PCB 3, Shift plus right drag visibly orbited bare board, 2 restored layout. Opened fabrication.edaoutjob, Merge All, closed Messages and used Generate content. Panel reported nine outputs and validation passed. Independently parsed six Gerbers and 17 plated hits with Gerbonara. Four outline segments, 50 × 30 mm centerline with 0.10 mm stroke. See [R03](retro-03-windows.md) for earlier copy and editor acceptance.
- G2. Opened Hierarchical Bus first. Zoomed Sheet1 and inspected D0–D3 and D[0..3] at Receiver. Double-clicked Receiver in Projects. Confirmed matching child port and J2. Closed and explicitly opened Bus Demo. Both connectors on Sheet1, matching A1 through D1 on both sides. Read both boards' net memberships independently of the drawing. After the local route test a fresh read of both hierarchical sheets and PCB matched the original.
- G3. Opened PCB1. Design → Layer Stack Manager showed 1.600 mm, Top Layer, Mid-Layer 1, Mid-Layer 2, Bottom Layer. Closed stack tab. Route → Auto Route → All… showed four eligible opens and four board findings. Continued to setup. Default Multi Layer, 500 µm grid, two vias per path, two passes, 25000 nodes, cleanup on. Route All in Scope showed 4/4, 160 mm, zero vias and bends. Esc restored four airwires with Undo disabled. Reran, applied, Ctrl+Z restored four airwires, Ctrl+Y restored four traces. Save All. Tools → Design Rule Check → Run returned zero findings, 21 disabled or unavailable, zero truncated. Reopened via CLI and MCP. ERC, DRC and ECO empty. Independently compared each two-point top track and both pad numbers with fixture locations. D0–D3 use A1–D1 respectively, x 1968504 to 17716535 at y 7086615 minus 787402 per index, width 98425 native units. Four distinct parallel spans, no contact between lanes. Explicit preview and Apply remain a local difference.
- Separate source fixtures/power_io copy in the packaged CLI produced 24 ECO rows, applied, saved and reopened with zero. This is the empty-board control. The routed example above uses the preview project.

## Package and implementation review

Original archive lacked specs/component-authoring.md referenced by the offline guide. The smoke check now rejects that guide and missing images. Embedded concise instructions in the guide. Corrected both walkthroughs for the two-tab prerequisite and the source preflight. Independent review returned bf7ae276 for version-specific instructions and stale README counts. Approved 85a72e11 after separating released setup from the optional preflight, qualifying footprint defaults, correcting Power IO pane instructions and regenerating 142 workflows, 119 required. Five preview tests, guide path negatives, both dashboards and README check passed. All 58 changes mapped. The tagged and current README local paths resolved, including six and fourteen images respectively. Tagged capture inventory distinguishes four routes from the subsequent 32-connection preview. Announcement, workflow and manifest inspection only. Historical CI was not rerun.

- Regenerated 0.10.0-retro-fcd3800-b with revised guide and smoke scripts on the same release binary. Archive SHA256 6135473eb794dd9139d740dcc7473082eec981681ff9e88254e255d142e2a261 verified against its sidecar. Executable compared byte for byte, solver folder matched. Sixty files, no symlinks. Reviewed license, notices, images and demo inventory. No local home or temp paths or private key headers found in scanned text. No project credentials included by staging. This is local verification only.
- Package smoke passed including isolated ngspice AC and RC export. BUILD and Atlas base version 0.10.0. Offline Chrome ran input events and followed diagram links in an instrumented copy of the extracted HTML. TRIAC → TO220, Optocoupler → DIP4 and Tri-state buffer → SOT23-5 displayed. Tagged 97 families are distinct from the current 128 articles including pattern groups.
- Compared complete schematic and PCB JSON from first read through two saves with fresh processes on every tagged native fixture and all six extracted projects. Checked complete ERC and DRC, normalized ECO operation, component, dependencies count and enabled state. Source file hashes stable for the copy tests. Five tagged examples clean, older compatibility project retained 42 DRC findings, empty Power IO retained 24 pending ECO rows. Three packaged routed designs clean. Both bus projects four intentional opens each, clean ERC and ECO. Later Channel Demo retained 42 ECO rows. Desktop replay above used the first archive. The second included documentation and test corrections only.
- Implementer executed verify_layout.py and verify_signals.py using Gerbonara 1.6.3. Reviewer also checked regenerated coupon results. Reuse V18 locked Rust gates on unchanged application code. Windows GNU compilation only, no native Windows or macOS run. No release operations.

## Retrospective accounting

19 workflows. Each produced design review amendments and each first implementation review returned corrections, counted once per workflow per stage regardless of retest count. Design omissions included wider route protection, drill ownership and exact bus mappings. Implementation defects included alias reuse and guide packaging. Prior controls for split views, ECO and generic symbols remain applicable. V01–02 extend earlier lead and hierarchy checks, V03–16 cover later stack and routing work, V17–18 qualify transfer and reuse. See the [plan](../plans/retro-0.5.0.md) for each review record. About seven hours from the 08:05 prior exit to 15:04 local, roughly 22 minutes per workflow including builds and verification. No separate agent time measurement.

[Register](../plans/deferred-capabilities.md) DC-001 through DC-252. Added 52 entries. Verified DC-048, 085, 087, 088, 091, 122, 126 and 216 this pass. 239 remain open, 13 verified. No verification credit for open work.

# R13 · Local fabrication and assembly outputs

2026-12-21 · [Contract and sources](../specs/retro-13-outputs.md) · f638fef

## Design review

Changes requested on 83a1f760. Independent recheck approved 9b4e1025.

- B1 blocking. Compare physical registration independently across output families and settings.
- B2 blocking. Preserve population identity across inactive jobs and detect bad mappings.
- B3 blocking. Agree on validation status, contents and publication failure.
- D1 major. Add, configure, bind, generate and remove. Use Assembly for placement as in the public chapter and tutorial image.
- D2 major. Population entry, navigation, comparison and commit boundaries.
- D3 major. Purchasing identity, BOM sources and bottom placement transformations.
- D4 major. Tool usage, preview and electrical-test data.

[DC-101–105](../plans/deferred-capabilities.md) retain independent goals. [R12](retro-12-checks.md#probe-release-control) covers the 19-file adapter comparison.

## Baseline

Real stdio MCP on a disposable tagged routed copy. Created economy, omitted D2/R1 and enabled paste variation. Cloned the population, renamed it dim, restored both components and deleted a third unused population. Configured fabrication and assembly and selected each variant. Each generation kept the revision and refused to reuse an occupied destination. Recomputed all 18 sizes and digests per manifest. Gerbonara read 20 and 24 Top Paste flashes respectively. Placement CSVs contained 15 and 17 rows. Only Top Paste changed among Gerbers. The separate archived output and variant checks also passed before corrections.

## Candidate 603b815f

Repeated ten real MCP tools including both generations. Counts and paste isolation as above. Rebuilt cam_reference and ran the independent output and variant checks against the shared binary. Gerbonara 1.6.3 compared routed geometry at 0.001 mm, including two-sided stencil (22 Top and two Bottom flashes), mirrored legend, NC report, 19 plated and one mechanical hit on the two-sided control. Archived economy and dim also passed.

Linux X11. On a fresh saved copy pressed C, V, chose economy and Differences only. Copy Comparison on the isolated X11 clipboard contained exactly two data rows, D2 and R1 Not Fitted vs Fitted. Both appeared crossed on the sheet. The independent dim job opened from Projects still listed dim. F9 produced 17 placements at revision zero. All 18 outputs and normalized manifest matched CLI and stdio MCP with the same owner. DRC passed, ERC not checked. BOM notices were separate.

Opened the generated 913-byte placement CSV. Recheck File reported a mismatch after replacing C1 with X1 without changing length and reported an unavailable file after moving it. Restoring the original returned a matching SHA-256. F9 in the same document generated another revision-zero folder with a byte-identical placement CSV.

Independent registration script decoded 36 combinations of board, format and zero handling. All ten negative controls were detected. The implementer exercised Gerber Remove Output → F9 (three files) → Undo, restored 4:3 settings, used relative (2.3,−1.7) mm and observed outline (−2.3,1.7) mm. Folder context Run and F9 agreed apart from destination. On restart retained NC settings and matching non-report bytes. Verified 52 file entries across six generations. The pre-rename interruption was injected at engine level.

MFG-001a/b. Configuration and rerun. MFG-002a/b. Plot geometry and holes. MFG-003a. Assembly files and variant identity. MFG-005. Independent parse only. MFG-006a. Population without copper changes. No claim of managed publication or physical manufacturing.

## Independent review · changes required

- IR1 major. Comment duplicated a metadata column. Names =123 and '=123 led to identical escaped consolidated headings for different D2 quantities.
- IR2 major. The child IO.edasch revision advanced 2 to 3 after deleting TP4. BOM content changed but the output document vector omitted the child. Validation JSON shared that omission.
- Reviewer exercised Linux variant edits and save. Real stdio confirmed inactive-job deletion refusal, separate output populations, row removal and undo, invalid layer and overflow refusal, stale revision rejection, missing source refusal and stale placement refusal. With D2 omitted, 16 placements and 22 openings vs 17 and 24. All 19 drills followed the asymmetric offset. Both tool travel totals matched. Ten file sets met size and digest checks. Clean ERC alone stayed not_checked.

## Independent retest · 8f88f5a6

IR1 and IR2 closed via real stdio. Unique headings and correct zero D2 quantity, including prefixed conflicts, mixed-case metadata and CSV punctuation. IO.edasch advanced from revision 2 to 3 to 4 after TP4 deletion and undo. BOM membership followed. Restored manifest revision vector matched both DRC and ERC JSON. All five size and digest sets passed. Architect repeated ten MCP commands, the two independent output and archive checks, and the drill/probe release control including 43 electrical records, 20 drills and 14 coverage rows.

Unverified in this batch: complete tutorial with multiple files and all direct alternate paths, warning-only UI, manual interruption, full Catalog and Logic Light repetitions, combination of every job and mirrored population, and other desktop platforms. Reconcile at R15. No new PCB object introduced. See R10 and R11 for isolated KiCad construction and routed-arc controls. Original Dual zone equivalence remains unverified.

Grouped gates on Linux for e68320fd passed after a reviewer-confirmed equivalent conditional simplification for Clippy. Formatting, locked workspace build, all-target Clippy with warnings denied, 1,132 tests passed and 20 ignored, MCP and desktop smoke checks, parity validation and Windows GNU compile check. Logs in target/retro/outB.

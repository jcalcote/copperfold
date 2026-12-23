# Z09 · Power IO and retrospective exit

2026-12-23 · [Contract](../specs/retro-z09-exit.md) · [Reconciliation](../plans/retro-0.9.0.md) · [Retrospective](../plans/retrospective.md)

## Scope

The release archive, public claims and historical ledger belong to Copperfold. The product interactions were independently compared with the public references in Z01 through Z08. No new Altium interaction proposed here. Independent implementation comparison against the local contract and 0.9.0 release instructions.

Compared 0eedfc6..28e802f. All 32 commits mapped to at least one row. Shared work 90f9cb6d, ce65dc00 and 2deb885d crosses multiple rows. Of 158 changed paths, 80 application, 38 crate, 31 documentation, five scripts and four root. The three new MCP tools documentation_get, documentation_set and documentation_pdf and SetDocumentation remain. Current sources tested at 9b62c0ad. No historical tag or snapshot rewrite.

## Remaining coverage

The [deferred register](../plans/deferred-capabilities.md#discovered-during-the-090-review) has 376 unique entries across nine reviews. 354 remain open and 22 verified. The 0.9.0 review recorded DC-322–376, 54 open and the narrow pager DC-349 verified at Z05. These include separate future workflows. They are not a count of defects or a measure of percent parity.

For example, repeated-datum ordinate sets, a full spreadsheet editor, extended DXF and arbitrary mechanical sections remain open. Physical printer output, native Windows and macOS gestures and live Altium comparisons were not established by the Linux tests. The Windows check is a cross-target compile. Z08's grouped gates cover the unchanged Rust code used for this exit.

## Archive checks

Linux x86_64, local candidate 0.10.0-retro-9b62c0ad, tar SHA-256 e22f2bd733d1e738b0e22f9eab3611adae2f8b2b83d9f218caed1edb375cdc96. Bundled ngspice sweep, Channel Demo, both bus samples and three routed sample smoke checks passed. No publication.

Private X11 and native Wayland, separate writable Power IO folders, installed executable, 1280 × 800 clients. File → New → Draftsman Document → Board documentation → OK. Fabrication, parts, then Assembly from Properties. F11, Place → Linear Dimension. Left edge then right on Top Assembly, positioned below. Preview 50.000. The published order did not move the line. Placement repeats. Even after Escape a drag on the stroke selected it and left (85,140) unchanged. Dragging the number instead showed moving extensions and shifted to (85,160). Corrected the [instructions](../releases/0.9.0.md) and guide, retaining the tagged behavior.

File → Save All, exit, reopen, double-click the new drawing in Projects and File → Export to PDF. Both produced c634b6c2, three A4 landscape pages. Inspected with Poppler. 50 × 30 mm profile, plated drill groups 2 + 4 + 11, top and bottom captions at 2.407:1, 50.000 mm width, 17 rows and 17 parts. Independent assembly raster inspection. The placed offset is user controlled and overlaps are possible.

On both packaged copies attached the packaged MCP client and moved J1 to (3,13) at 90 degrees. Fixture exercise only, no routing approval. The stale warning appeared and File → Export to PDF refused to write. Tools → Import Changes From, Save All. Fresh packaged MCP sessions reported current sources. Reopened three-page PDFs matched (7f049a31), J1 caption y changed from 212.038 to 205.214 pt. Measurement and its position stayed identical. See [Z08](retro-z08-publication.md) for independent profile versus direct checks.

## Audit counts

[New snapshot](../parity/history/2026-12-23-retrospective.json) versus the 0.10 candidate adds 22 required rows (SCH-017–020, LAY-021–034, CMP-011–013 and DOC-017). Existing SCH-002 and DOC-002 moved to Verified, and SCH-017 is new and Verified. The current inventory has 143 entries. The generated README summary lagged by one entry and failed the site check until regenerated. The historical snapshots remain unchanged.

## Independent review and correction

Z09a–c approved against a95fdc7d, public documentation and inventory diff bcf015d1. The reviewer checked the ledger and counts, inspected captures from both desktops and rasterized output, reproduced both refreshed PDFs byte for byte through packaged MCP, reopened a renamed drawing and independently confirmed refusal without PDF creation after replacing the board with its original. The reviewer used captures for gestures. The left extension crosses the Power IO caption at the chosen offset.

Z09b initially failed because the first archive still shipped the old drag instruction. Rebuilt 0.10.0-retro-9b62c0ad-b, Linux tar SHA-256 af8fe0513248b188bc821d113951ba00266fe5da756ef7d3711f7fe99ea459b3. All package smoke checks passed again. The reviewer confirmed the bundled guide matches the corrected source byte for byte, the executable is unchanged (66dfb12d) and the Wayland fixture PDF reproduced exactly with the new package.

Local site checks passed for 25 pages, sitemap, home and atlas browser navigation, dashboard history and filters, 62 native presets and 10 guided packages. No deployment.

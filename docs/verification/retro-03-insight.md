# R03b-I · Preview and locate project documents

2026-12-21 · W11 W14 ENV-002 · [Contract](../specs/retro-03-insight.md) · baseline fac6142

Independent design review requested for 26e3e344. Implementation awaits design approval.

## Design findings

Independent review requested changes to 26e3e344. Public chapter and preferences checked 2026-12-21, including linked automatic numbering and searching for components and nets. The original v0.1.0 scope covers tree, tab, validation and navigation. Preview is a gap found through the public reference rather than a documented original capability.

| ID | Issue and proposed resolution in 918fdf8e |
| --- | --- |
| D1 major IN1,3,4 | Separate native insertion order, manual order and sorted display. Include skipped tiles in position tests. |
| D2 major IN1–3 | Allow unseen grid previews. Exercise previous-open gating independently and map unsupported types. |
| D3 major IN4 | Add File View modes. R07 owns project automatic numbering. Until then no automatic numbers. |
| D4 major IN4 | Define grouping, status mapping, bulk scope, expansion and gestures. |
| D5 major IN5 | Include all matches and clear. R03c/d own navigation options and graph extension. |
| D6 minor IN1–5 | Distinguish preference screenshots from factory defaults and test migration. |

Independent recheck resolved D2–6. D1 remained major. Manifest sections sort by key and only restore special drawing order, so positions from decoded sequence could change on reopen. Amended a139b29e to require independent membership chronology, nonmonotonic IDs, old-project fallback and mutation cases. Independent recheck approved that design against fac6142. Implementation assigned.

## Initial implementation · e1b67169

Linux X11/KWin, 2200×1200. Enabled both previews, number display, components and nets on a disposable five-owner group. Apply then Cancel retained applied settings across restart. Hover on Copy1's project icon drew PCB and schematic tiles. Hover on unopened PCB icon still requested opening. Clicking the prompt opened the right PCB. Bar icon gave a routed thumbnail. Validate showed 17 components and 7 nets. Double-clicking IO_IN highlighted connections in the schematic. Context Clear Filter removed that highlight. After correcting row spacing, engineering text and unsupported glyphs, restarted and checked project grid, file positions, attachment spacing and toggles. SHA-256 comparison of 36 native files showed no change. See target/retro/panels/in-{grid,unopened,bar,net,after}.png and in-before.

A1 major IN4. In an isolated Git repository with staged symbols, clean design documents, untracked job and ignored footprints, Git reported !! footprints.edapcblib. Projects called it Clean. The other three badges matched. See in-ignored.png. Distinguish ignored or unverified membership from known tracked-clean paths without feeding ignored files to Commit.

Independent reviewer reproduced A1. Additional correction batch:

- A2 major IN4/R02. On Bundle with one drawing and Notes.txt, Class → Documentation → Open All silently skipped Notes.txt and reported one success. Exercise mixed Open Selected too. Preserve explicit external launch only.
- A3 IN3. Preview preparation synchronously inspected even off-page files each frame and repeatedly searched member sequences. Found by inspection, no measured latency claim.
- A4 IN4. Architect identified missing descending status sorts and lack of combined open/modified ordering.

Independent KWin checks exercised grouped and inactive-owner previews, unseen board activation, Escape, Multi child opening, source-only expansion, PCB before schematic manual reorder with persisted independent sequences, missing-source takeover, 17 components and 7 nets, cross-sheet IO_IN and inactive-owner +5V. Focused preview and order tests passed. See target/retro/insight-review. Changes requested.

## Combined correction · ee318d0a

On the earlier build, the architect used Add New to Project three times in a tagged routed Power IO copy. Grid page one included positions 2, 4, 6 and 7. Page two offered Sheet4 at 8. Returned to page one, opened the original schematic and saved through exit review. On the corrected build the same pages and positions survived reopening. Clicking Sheet4 activated that document. In the isolated Git fixture, verified Clean on the tracked drawings, Staged on symbols, Untracked on the job and Unknown on ignored footprints. See in-p1.png, in-p2.png, in-reopen1.png, in-reopen2.png and in-ignored-fixed.png under target/retro/panels.

The implementer's nested ignored-file test, 15 focused desktop tests and test-target Clippy passed. Availability checks now inspect at most four visible paths on entry, at 750 ms intervals and on release. Slow storage remains unmeasured.

Independent retest approved ee318d0a. A1 and A4 passed for four Git states and both VCS sort directions with stable ties. A2 passed for mixed Open All and Ctrl-selected Open Selected, refusing before activation and naming Notes.txt. A3 passed on the visible-page index. In a 360×500 floating Projects panel, the reviewer paged both directions, confirmed disabled boundaries and opened Channel.edasch on page two despite reverse VCS sorting. Five focused tests passed. See target/retro/insight-review/{second.log,sortasc.png,sortdesc.png,newresult.png,selectedresult.png,float1.png,float2.png,float3.png,pageactivated.png}.

Accepted locally at ee318d0a3d940288d1f6c70ee992803f20db1b56. One combined run under target/retro/insightA passed formatting, locked workspace build, all-target Clippy with warnings denied, workspace tests (1,018 passed and 20 ignored), desktop and MCP smoke, parity and Windows GNU check. Unverified paths remain in the matrix.

Separate work tracked under [DC-004 through DC-008](../plans/deferred-capabilities.md) covers auxiliary previews, connectivity and link inspection, graph controls and automatic sheet numbering.

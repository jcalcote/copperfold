# R01b · Local creation options and parameters

2026-12-20 · architect · dcb40dc · [plan](../plans/retro-0.1.0.md) · [contract](../specs/retro-01-options.md)

## Design review

r01b_design challenged 71951a8 against the public sources cited in B1–4 and amendment on 2026-12-20. Revise before implementation. No live Altium use, exhaustive alternate-editor shortcuts or hosted service review.

| Finding | Decision |
| --- | --- |
| D1 major B2–4 missing limits | Adopt documented 255 per field and extend to every adapter. |
| D2 major B1 first launch has no preferences | Require first-use entry and subsequent setup paths, feedback, persistence and reset. |
| D3 major B3 ERC can invalidate a pending parameter draft | Preserve immediate ERC when clean and prevent accidental mixing. Explicit all-row Refresh scope. |
| D4 major B4 indirection collisions and stale rendering | Define resolution and removal behavior and require canvas, PDF and history checks. Assign other consumers explicitly. |
| D5 minor B1/B3 panel settings and O popup | Distinguish focused project controls from panel preferences, document provisional popup and local origin indicator. |

r01b_design rechecked and approved e4aabd63bfb016aef707e8929820ce09bdf36be3 on 2026-12-20. D1–5 resolved for design. Threaded consumers remain assigned under B4. No implementation acceptance implied.

## Implementation review

r01b_implement assigned dcb40dc and contract e4aabd6.

### Desktop and output probes · Linux X11 · 2026-12-20

- B1–2. Isolated first launch, top-right Preferences, Document Path set to an existing disposable parent. Startup New Project preview honored it. Created Multivibrator2 with Designer and Version rows, verified both in native manifest. Editor and startup File → New → Project retained the preference across restart. Page reset showed modified indicator. Escape left the saved parent intact. Nonexistent absolute folder gave feedback, Cancel followed by New confirmed previous value. GTK path picker tested on R01a, not the new preference itself.
- B3. O menu, Project → Project Options, right-click and focused project button opened Options. First right-click initially moved the project beneath the pointer. Corrected by reserving the button position and confirmed first click after restart. Pasted two spreadsheet rows over Designer and added Team. Pending edits blocked ERC mutation. OK and Save All yielded Designer=Jules, Version=B, Team=Layout. Edited Designer via Parameter Properties and Version inline. Refresh restored both. Multiline field paste rejected.
- B4. Disposable fixtures/power_io_hierarchical. Set Drawn by on each sheet to =dESigner through MCP. With no matching parameter the PDF displayed the expression twice. Added Designer=Wren and a value containing Unicode, equals signs, quotes and spaces. Only the manifest became dirty. Rename to Owner, undo and redo alternated literal and resolved output on both PDF pages. Verified by pdftotext -layout after each export and fresh reopen. Duplicate names, stale revision and 256-scalar fields rejected. 255 accepted. Desktop Projects showed Wren on Power IO and IO. Edited to Marigold on IO, verified canvas update and Ctrl+Z restoration. Live tools/list included all 105 historical names.

### Independent implementation findings

- I1 major B4. r01b_review found a 255-character title and designer field overlapping other values and disappearing beyond the page. Reproduced 61 of 255 Z characters per page in Drawn by, with repeated spaces collapsed. The new geometry wraps within a field. Architect repeated on both pages and counted all 255 via pdftotext. Compared John and Smith word bounds with pdftotext -bbox. Gap was 1.551118 points with one space, 7.755590 with five on both pages. Plain text extraction itself estimates spaces.
- I2 major B3. Reviewer found Ctrl+Z could restore text after Refresh, including stale session edits and an edit belonging to a different row after removal. Stale changes otherwise retained drafts and disabled OK. Context Copy, Remove, Paste and properties Escape exercised. Require isolated input state on draft and row replacement.
- I3 minor B1–3. Startup breadcrumb lacked a glyph, first project right-click displaced the target and single-line controls suggested a row paste command unavailable on creation. Use a supported separator, reserve the focused button's position and give applicable feedback. First click verified after restart.

### Final challenge and acceptance · 2026-12-21

r01b_review independently accepted after corrections. Code/test diff 196d876e336012512e5cc1497e78258a116d755b against dcb40dc. I1 fixed, 1,020 Z characters extracted after reopen across two fields on two sheets with whitespace bounds confirmed. I2 fixed on Linux X11 at 1024 × 640. Refresh, row removal and stale draft refresh followed by Ctrl+Z retained the correct values. Reviewer also exercised no-op, stale rejection, 255/256 limits, context clipboard, removal and property cancellation. I3 corrected, breadcrumb and first click retested. Reviewer did not rerun Cargo after corrections.

Architect accepts R01b. Pinned workspace fmt check, locked build and tests (757 passed, 20 ignored), all-target workspace Clippy with warnings denied, desktop and MCP smoke, parity checks and all-target Windows GNU cross-check passed after corrections. No native Windows/macOS test. Native preference folder picker and every ERC order not independently exercised. No PCB representation change. Next R01c.

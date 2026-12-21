# R02e · Backup, history and recovery

2026-12-21 · [Workflow contract](../specs/retro-02-recovery.md) · [plan](../plans/retro-0.1.0.md#r02e--backup-history-and-recovery)

## A · Backup and history retention

Baseline 5539c77. Draft d28f9bdb. Linux Power IO baseline retained ten of fourteen previous versions after rapid alternating individual and project saves. The first four pre-save byte hashes were absent. Existing local archive paths use native bytes. The Altium screenshots show different controls for rolling backup copies and local history. Both need recovery exercises.

Independent design review rejected d28f9bdb. Rechecked public Backup and Local History images and Storage Manager, Saving and Preferences text on 2026-12-21. Amended to 129374bb.

- Blocking D1. Distinguish preservation failure from committed save with a secondary error. Require separate disk, editor and API results.
- Blocking D2. Define slot replacement and interrupted single-slot writes, restart ownership and retry behavior.
- Major D3–5. Specify sequence and folder layout, timer eligibility and Preference controls. Shared preference administration goes to R03. The two pictured pages remain in A.
- Major D6–8. Added Storage Manager operations and comparison checks for B, temp-file recovery for C and missing-document setting and VCS behavior for D. Recheck against each baseline.

Independent recheck approved 129374bb on 5539c77 for A. D3 governs ZIP names. B–D inventory amended, acceptance outstanding.

Linux X11 on 62e340fa. Independently repeated the fourteen-save check. All fourteen native hashes and all fourteen ZIP payloads matched the correct pre-save versions (Python zipfile, including CRC verification). Via editor Preferences → Data Management inspected disabled backup with 30 minutes and five slots, seven-day history and optional settings off. Set one minute, enabled autosaved history, Apply, restored page defaults then Cancel. Applied one-minute settings persisted. Edited J1 and PCB stroke on two same-name Power IO projects with identical member IDs via attached MCP. Left the editor idle. Both owners remained at revision 2 with both documents dirty. Four backups and four matching autosave ZIPs appeared with all original working bytes unchanged. Used Show recovery copies → Extract copy on B's PCB and selected a separate path.

Second interval after changing only B J1 added only B schematic. All five autosave ZIP payloads matched recovery slot contents. Stopped the scratch desktop, moved both originals offline, opened a new desktop and used File → Open on the extracted PCB. It opened in Free Documents with an inspection-only warning for missing footprints, as expected for the isolated file. Direct command-line launch with a loose PCB path did not open it. Use File → Open for this test.

Independent implementation review of 62e340fa on 5539c77 required changes. Batched before full acceptance.
1. Blocking A-I1. Index failure after replacing the only slot left no valid readable entry.
2. Major A-I2. A bad slot blocked retry and a malformed writer index suppressed unrelated sessions.
3. Major A-I3. Contended history lock dropped the second ZIP out of fifteen with no durable retry.
4. Major A-I4. Extraction could recreate a missing original in place.
5. Major A-I5. Archive processing ran within replacement and delayed subsequent saves.
6. Major A-I6. Inaccurate or missing companion guidance for free and project backups.
7. Minor A-I7. Preference publication omitted Unix directory sync.

Independent review of 7f20d0f8 on 8d3ddff (skill-only commit, same source baseline). A-I1, A-I2 and A-I4 fixed in isolated reproductions. A-I5–7 fixed by inspection, group processing follows replacement and the caller still waits for project ZIP processing. Free-file history uses a worker. A-I3 recovered all fifteen versions after lock contention. Follow-ons revealed an earlier retry could be stranded after wall clock reversal and a renamed source could lose the historical leaf name. Both remain part of A-I3.

Architect repeated fourteen native and ZIP comparisons successfully. Startup Preferences → Data Management → Backup showed the saved policy. With original projects moved offline the prior five copies remained discoverable. The UI reported individual missing paths and the difference between availability and compatibility. Extracted B's second schematic, byte-compared the slot and opened with Ctrl+O. The editor correctly reported unbound symbol definitions and inspection-only mode.

After restart another MCP edit on the inactive B owner added a fresh session slot without changing the original 19 source files. B's autosaved sheet used sequence 3 and the subsequent close with Save used sequence 4. Independent A-I3 recheck approved 61c3f25f with tests for reversed clock, rename, and nested rename plus reversal and follow-on save. All seven ZIPs matched predecessor hashes with no duplicates or outstanding retries. Pre-review retry records without the required information are preserved with a warning. Native power loss and every individual document kind through the live timer remain unverified.

One combined acceptance run at 61c3f25f. Pinned fmt, locked build, workspace tests (969 passed, 20 ignored), all-target Clippy with warnings denied, MCP smoke and final fourteen-save byte exercise passed. The disposable X server expired before desktop smoke. Restarted Xvfb and ran only that check and the remaining parity and Windows GNU compilation checks, all passed. Logs under target/retro/recoveryA. No native Windows or macOS run.

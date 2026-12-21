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

## B · Storage Manager and comparison

Baseline 72e1295. Independent review of 911493d8 against Storage Manager and comparison documentation required six amendments. Recheck approved befa95d2. B-D1–3 blocking covered local deletion and clipboard scope, unique archive event and retry ownership, and safe Revert with current dependencies. B-D4–6 major covered status, selection, Basic versus Advanced comparison, linked highlighting and text navigation. Final clarifications for H6 and Kind column in c38f8341. H6 retests both folder and member deletion before parent acceptance.

Linux X11 architect exercise on fbd372ce. Prepared Primary and Peer with duplicate document IDs, four previous schematic values, four PCB stroke versions, Git text changes and staged unrelated.txt. Opened View → Panels → Storage Manager. Ctrl-selected Document and #1, Compare identified changed J1 value. Selected J1. Two highlighted dots lacked old/new values and symbol context. Folder and path glyphs also missing. Git comparison of Details 1 and 2 showed exactly two added, two changed and one removed. Next Difference scrolled the panes together. Labeled #1 BeforeJ1 then Revert to with confirmation. Returned to 12V INPUT on disk and attached MCP with advanced session revision. New version #5 identified the source reverted to. Copied Primary/Sub into Peer via context menu with path preview and renamed it via F2 then confirmation. Extra.txt compared byte-identical. Unrelated staging, original folder and both project manifests unchanged.

Independent review rejected fbd372ce. Correction batch before full gates.

| ID | Impact | Counterexample |
| --- | --- | --- |
| B-I1 | Blocking | Ancestor project shared native PCB history. Delete removed its predecessor. |
| B-I2 | Blocking | Revert published an incomplete drawing containing only identity. |
| B-I3 | Major | Native file claiming revision 999 contained revision 1 and generated false provenance. |
| B-I4 | Major | Replaced nonmember with preserved timestamp opened as previously reviewed bytes. |
| B-I5 | Major | Job inputs lacked nonmember protection. Recursive partial results missed children. |
| B-I6 | Major | Schematic captured F5 before focused Storage Manager could refresh. |
| B-I7 | Major | Point-only comparison omitted symbol bodies, pin and library binding locations, effective pad geometry and changed values. |
| B-I8 | Major | Folder history omitted Git nonmembers and multiple folders. |
| B-I9 | Major | Folder rename failed after first normal nested member save. |

Linux architect retest on bb082a40. Reopened Storage/Pair. Compared current sheet with #5 via Ctrl-selection. Choosing the component difference showed J1 in both panes with 12V INPUT and Supply3 respectively, body, numbered pins and surrounding dimmed wires. With Details.txt selected created AAA.txt externally. F5 now showed it and preserved Details selection. Confirmed folder expand/collapse glyphs. Git staging still contained only unrelated.txt.

Independent retest approved bb082a40. B-I1–9 fixed. Shared PCB backup survived Delete, malformed drawing left current bytes intact, false revision and same-time replacement refused. Reviewer confirmed F5 and graphical Open. Nine focused tests passed with isolated fixtures, including dependencies, folder lists and history through a nested rename and save. Previews depend on current libraries or embedded free symbols. A malformed entry suppresses its document's list with an error. Carry valid candidate access into required C recovery. All seven native kinds through interactive Revert, every alternate menu and native macOS and Windows remain unverified.

Full locked acceptance run bb082a40 passed build, formatting, Clippy with warnings denied and 977 workspace tests with 20 ignored. One existing fixture incorrectly advertised r42, r314 and r77 without encoding them in the PCB files. The new metadata check refused it. Corrected only that fixture at 620ce93d. All 14 tests in the affected partial target passed with original assertions, plus fmt and targeted Clippy. MCP passed. Desktop smoke passed after restarting expired Xvfb. Parity and Windows GNU compile check passed. Evidence in target/retro/storageB and target/retro/storage-build/partial.
Independent recheck approved the fixture-only adjustment on 620ce93d.

## C · Interrupted saves and salvage

Baseline 7cb4939. Independent review required four amendments to a63f6b1a. Blocking C-D1 and C-D2 cover validation of save intent across all callers and keeping reconstructed originals isolated under unchanged IDs. Major C-D3 and C-D4 cover entry routes without a valid editor, source provenance and validation of individual candidates. Rechecked KB recovery and successive autosave examples. The underlying journal and private scratch layout are Copperfold-specific.

Baseline exercise used eda-format test executable to terminate the writer at six boundaries on current routed, tagged routed, copy-input, hierarchical and simulation projects. After first replacement recovery lost one copy input, four attachments and a simulation setup across three projects. Record relative and hash comparisons before accepting C.
Independent recheck approved 042e996f. Implementation pending.

Linux X11 and CLI on 7c3cd5e9. Repeated all 30 writer terminations using the format test executable. At after_replace, prior-copy restored all five projects including 33 expected payloads plus five exact manifests and no extra unrelated.txt, leftover.edapcb or Local.txt. Moved each interrupted source aside. Verified compiled pin groups against the existing hierarchy, routed and RC references. Routed ERC, DRC and ECO matched after excluding request/session and proposal UUIDs. Non-JSON fabrication payloads and RC deck compared byte for byte. CLI candidates and extract on corrupt Power IO board found four usable history ZIPs beside an invalid one, one valid sibling beside a truncated one, Git-only recovery and no candidates on an unbacked copy. All three extractions compiled with the original pin map. Broken board bytes unchanged.

Startup with the damaged sibling case showed Project Recovery, bad candidate diagnostics and a choice with 17 components, 35 tracks and 8 vias. Recover and Open Copy activated a fresh project path. File → Open Project → Browse on the damaged history fixture offered the valid older choices. Cancel returned to the existing recovered owner.

Independent review required one correction batch on 7c3cd5e9. C-I1 blocking. Removing the prior PCB row of a legacy journal left a target schematic row that falsely authorized opening mixed state and retirement. C-I2 major. Cancel reported success after consenting to publication while a copy was still published. C-I3 major. Inaccessible scratch or directory at the journal path hid independent recovery sources. C-I4 minor. A short valid temporary file generated several unrelated diagnostics. Other checks included missing support input refusal, stale token and source locking.

Architect repeated the crash and recovery-copy trials with ab9c0bd3 and the Git, ZIP and sibling tests, including the 33 payload byte checks. Opened a Channels copy with a legacy interrupted intent under Linux X11. The dialog listed divergent schematic and board states and explained that legacy evidence cannot establish owner or completeness. Selected Recover and Open Copy then pressed Escape. The destination opened with the recorded support files.

Independent retest approved ab9c0bd3. C-I1–4 fixed including exact preservation of truncated intent, cancellation before confirmation, publication after confirmation, usable independent sources beside unreadable inputs and short filename diagnostic isolation. Full locked suite passed 980 tests, 20 ignored, one fixture assumed symbols always saved before footprints. Changed that test alone to follow actual manifest order. Independent recheck approved 6d2bde6c after twenty consecutive passes and all eight authoring tests passed. Formatting, locked build, workspace all-target Clippy with warnings denied, affected test Clippy, MCP and desktop smoke, parity and Windows GNU compile check passed. Evidence under target/retro/recoverC and target/retro/recover-c-build.

## D · Repair missing project documents

Baseline 7086f6d. Review of 9943f190 required five amendments. D-D1 major aligns Advanced setting behavior with restart and reset. D-D2 and D-D3 blocking address multiple simultaneous failures and deletion with management disabled. D-D4 and D-D5 major distinguish exact-path replacement, repository state and optional file handling. Checked public missing icon and menu images and System Preferences on 2026-12-21.
Independent design recheck approved 9a104ccb.

### D implementation review · 2026-12-21

Held 03af798c against 9a104ccb. Independent Linux Host and IPC probes on routed and hierarchical copies passed Git PCB recovery, combined repair, blocking DRC on actual absence, allowing it with only an optional attachment missing and refusing removal of required links. Architect exercised the shared desktop build 021dcd67 in isolated X11. Relinking to Alternate.edapcb changed the manifest. Combined IO.edasch and footprint library recovery matched original bytes and the independent Channels pin map. Missing Drawing.pdf remained visible and editing continued. Preliminary tagged Power IO MCP exercise on the preceding build covered all eight R02 names including restore and reopening with J1 back at 12V INPUT. Repeat against the accepted candidate.

| Grouped findings | Reproduction and required change |
| --- | --- |
| D-I1 major H6 | A changed VIN pin under the original symbol ID passed review without identifying the change. Show changed definitions or refuse. |
| D-I2 blocking D-D5 | Replaced or corrupt library allowed stale DRC. Dangling link appeared missing. Detect dependency changes before operations and distinguish invalid inputs. |
| D-I3 major D-B | Rename to POWER_IO.edapcb then restore lower-case from elsewhere admitted a folded collision. Enforce ownership and path checks. |
| D-I4 major D-D4 | Returning Drawing.pdf bypassed confirmation. Retain observed attachment losses for explicit adoption. |
| D-I5 minor D8 | Correct the tooltip for Revert Local Modifications. |
| D-A1 major D-D2 | After recovery, edit J1 via MCP immediately before external loss of IO.edasch. F5, return file, Add Existing, No then Yes, Review repeatedly fails with stale revision. Require a viable retry preserving the edit. |
| D-A2 minor D-A | Missing marker rendered as an empty glyph and long copy summaries stretched individual letters. Use legible marker and wrapping. |

One correction pass requested. Independent retest and integrated gates pending.

Independent retest approved 5d314d47 after the combined pass. Changed definitions appeared in review. Replaced, corrupt and aliased libraries blocked DRC. Eight unchanged passes succeeded. Same-size corruption with restored modification time and a new file identity with equal bytes were detected. The Linux fast path uses identity and high-resolution metadata. Uncertain platforms fall back to digest checks. Returning optional attachments stayed pending. The direct member and folder deletion regression passed. Marker and tooltip independently inspected.

Architect exercised shared desktop 91055c90 on isolated Linux X11. After an MCP change to J1 and loss of IO.edasch, F5 displayed the missing source. Add Existing, No, repeat, Yes, review and Apply retained the changed value and dirty document. Ctrl+Z and Save All restored 12V INPUT and cleared the dirty list. The PDF warning remained. On a separate repository Restore document from VCS showed the matching index and HEAD. Reviewed and applied, compared original board bytes, and verified Other.txt remained staged. The scratch repository also contained untracked session metadata. Repeated all eight R02 MCP paths on a fresh v0.1.0 routed copy and reopened in a separate process. The tool list contained 187 names including all 105 tagged names. R14 owns full schema and negative checks.

Unverified routes include desktop preference restart, all grouped open and external shell routes, second-item deletion failure, process interruption during adoption, Git conflicts and native Windows and macOS. Inspection during required member loss uses a read-only data view. Cold start cannot compare a lost file against an unavailable original. Test results here do not imply full interaction parity.

One combined acceptance run on 5d314d47 in target/retro/missingD. Formatting, locked workspace build, all-target workspace Clippy with warnings denied, CLI and MCP smoke, desktop smoke, parity generation and Windows GNU cross-check passed. Locked workspace tests ran with no-fail-fast. 988 passed, 20 ignored and one test still assumed absence always prevents opening. Test-only correction 828ba1da uses corrupt bytes and restores them. Independently approved. Reran the affected desktop binary suite (237 passed, two ignored), formatting and Copperfold all-target Clippy with warnings denied. See target/retro/missing-build/startup-fix-{tests,lint}. Combined result 989 passed, 20 ignored. Accepted the Linux repair implementation with remaining verification work above.

### D8 and D-D3 follow-up · 2026-12-21

Baseline b98c49c, same H5/H6 contract. Linux isolated X11 and disposable Power IO copies. These results supersede the corresponding earlier untested routes.

- On a v0.1.0 routed copy, single-click selected the PCB row without switching documents. Double-click activated the PCB. Closed the schematic tab. In editor Preferences → System → General → Advanced, cleared WSM.ManageMissingFiles. Modified listed the user setting with reset, default and restart notice. Apply then Cancel persisted false. A new process with a missing PCB offered offline recovery. Cancel left the board absent. Startup Preferences showed the override. Reset restored true. Open Beta contained no rows. OK, fresh process, same project now showed the missing PCB in the protected Projects view. Opened a group with a complete and incomplete copy, activated the incomplete owner via tab then returned to the complete editor via the project path.
- Offline recovery repeated the same Git failure for four members from one commit and drew an empty glyph before the salvage filename. Group identical causes while preserving distinct commit evidence, choices and existing selection tokens. Verify the strict-mode display with the affected Git copy.
- Killed a linked Linux Host probe before first publication and immediately after publishing one and two of Drawing.pdf, IO.edasch and footprints.edapcblib. At restart the missing set contained three, two and one files respectively. Published files compared byte-for-byte. DRC refused each partial state. A new review and retry produced all three original files, accepted DRC and the original Channels pin map. Evidence under target/retro/interruptD. This simulates process death, not storage power loss.
- Separate Git index copies with a staged deletion and an unresolved conflict both refused recovery. SHA-256 of both index files remained unchanged.
- H2 follow-up from R02d B. On a tagged copy placed two 32768-byte versions in an unused private binding. Preferences → Data Management → Local History → Inspect private history showed the directory, 65536 bytes and unreferenced status with recovery warning. Both hashes were unchanged. Retaining these files costs disk space and avoids discarding another version's history.

Independent review approved 37a2cb25 on b98c49c. A second-item change during a reviewed multi-file deletion left only the first item removed. Progress and the offending path were reported, later files and manifest preserved, DRC blocked. The strict option refused member deletion. Direct selection and folder recovery both passed. Git extraction preserved HEAD bytes, source and index. A subsequent identical-byte peer replacement invalidated the selection and published nothing. Implementer also verified extraction using a selection token generated before the UI change.

Architect repeated strict launch under X11. One diagnostic for the commit and missing PCB, one usable board candidate with legible separators. Recover and Open Copy launched a separate project. Recovered PCB matched original bytes. Source PCB remained missing. Untested entry routes include native shell drop, alternate group open commands, and native Windows and macOS interactions.

Accepted Linux follow-up on 37a2cb25. One grouped gate run in target/retro/strictD. Formatting, locked workspace build and tests (991 passed, 20 ignored), all-target Clippy denying warnings, MCP and desktop smoke, parity inventory and Windows GNU compilation passed.

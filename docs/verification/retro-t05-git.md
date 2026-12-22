# T05 · Project version control

[Plan](../plans/retro-0.3.0.md) · [Contract](../specs/retro-t05-git.md) · Linux x86-64 X11. Disposable Power IO copy outside any repository. Local test identity and file-only remotes.

## Design and baseline

Independent design returned 0d45e480. Blocking V2/4/5/6 bind reviewed bytes and target, protect editor during checkout, conflict, remote and release actions. Major V1/2/5 reproduce the public Git example, V1–3 document entry and feedback, V3/7 strengthen history and adapter comparisons, V6 distinguish local manufacturing from staged release. Recheck approved d8d5a7a4. Adjacent DC-150 through DC-152.

- V1/2. Outside any repository in a folder with space and Ω, CLI/MCP agreed on empty status. Project → History & Version Control → Storage Manager opened local history. Projects → Version Control → Add Project to Version Control created main with nine untracked paths. Git agreed. Comment and Commit created a local revision. TP4 moved up and left. Schematic context → History & Version Control → Show History, selected initial revision. Dirty editor showed Restore disabled, TP4 position, IO_IN label and wire vertices. Red and green drawing differences. CLI and MCP attached to the same unsaved revision reported the same three changes. Save All toolbar then Commit recorded only power_io.edasch.
- V3/4. Restore revision → Cancel, then Continue, compared identical to first revision by CLI and MCP. Disk and HEAD clean. Ctrl+Z matched second, Ctrl+Y first. Undid and saved then moved TP4 again. Externally restored first schematic. Ctrl+S and Save All refused overwrite. Back Up Edits & Reload recovered the disk revision with cleared undo. Reopened separate recovery project via CLI. Its schematic digest differed from both saved revisions.
- V5. External Git init, add and bare local origin. Opened, saw Staged. Project → History & Version Control → Commit left remote empty. Refresh overlapped the header without HEAD. On baseline Push → changed local origin URL to a second isolated bare path → Continue updated that new path without warning. Both paths were disposable and file transport only. This reproduces the need to bind review to destination.

## Integrated Linux desktop checks

On the first production patch (dbea926a, before regression additions), using isolated Git configuration and local file transport only.

- V1/2/5/7. History → Branches & Remotes → Push displayed the branch, commit and local destination. Changed the URL while the confirmation was open. Continue reported changed state. Both destinations still empty. Restored URL, F5, Push → Cancel, then Push → Continue updated only main. Set upstream externally. An independent clone renamed TP4 to TP40, applied the designator ECO and saved both documents via MCP. External commit and push. F5 showed last known state until Fetch showed behind 1. Pull fetched and prompted with revision IDs. Continue advanced to 1d5893f. Verified all 17 physical mappings with TP40, empty ECO on the attached owner and a fresh clone, and 1.25 V divider via CLI.
- V6. Release refused missing BOM and placement. Enabled both by MCP, saved, committed through the window, created r1 at dd88286 and selected Release Project, folder and Continue. Verified all six source hashes and Git blobs, 11 output hashes and sizes and zero findings. Re-exported the extracted Source in isolation. Ten outputs identical byte for byte. Only the session UUID changed in drc.json.
- Independent implementation review returned 7df3cb6b. Blocking I1 committed private working bytes after an index deletion and ignore, I2 local path truncated at # in Push. Major I3 branch and tag names collided, I4 stale deleted upstream could advance a checkout, I5 configured squash reported a false fast-forward, I6 hidden attachment change allowed stale release. Reproduced separately by the reviewer using disposable repositories.
- V5. On a separate merge with two conflicts, changed the incoming simulation stage under Use theirs → Continue. The action refused. Restored stages and refreshed. Use theirs staged b8ba593a and backed up 6fc0e371. All three ignore-file stages remained. Use ours staged 03f86acb with a separate backup. Finished the two-parent merge externally and reopened by CLI with 6 V source.

## Corrected batch

Independent Linux retest of 2aea80b8 approved all six fixes. I1 original HEAD unchanged and private contents excluded. I2/I3 literal Local #2 shown and only main pushed despite tag main. I4 missing branch unavailable after Fetch and refused at fast-forward. I5 reviewed SHA reached regardless of squash. I6 hidden attachment edit stopped release without publishing a directory. All 18 VCS tests passed, including nested scope, coherent ECO, independent merges and conflict recovery. The session attachment test also passed for external edits.

On the revised X11 build, created trial with Create & Switch. An unrelated untracked file blocked switching back to main. Moved that file outside the checkout, repeated and confirmed main in Git. Repeated Release Project on r1 into the existing destination. Confirmed refusal and verified original receipt again. An isolated KDE file chooser displayed a KIO worker warning before allowing folder selection.

Limits. Design review covered the whole contract. Desktop exercises sampled the paths above. Remaining alternates including every document context, authentication, linked worktree UI, changed checkout failure recovery, platform-specific file filters, native Windows and macOS remain unverified. No live Altium comparison. See DC-150–152 for separate workflows.

Grouped gates target/retro/t05A passed formatting, locked workspace build, all-target Clippy with warnings denied, workspace tests (1,201 passed, 33 ignored), MCP and desktop smoke, parity and Windows GNU compile. First runner exited 143 during testing. Retried from tests on unchanged code.

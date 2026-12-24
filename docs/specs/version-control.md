# Project version control

Implemented subset on the development branch, 2026-12-14. See [ADR 0021](../adr/0021-project-git.md) and [acceptance results](workflow-matrix.md#project-version-control).

## Reference and scope

Public Altium documentation consulted 2026-12-14 covers [external version control](https://www.altium.com/documentation/altium-designer/using-external-version-control), [Git operations](https://www.altium.com/documentation/altium-designer/using-external-version-control/git), the [Storage Manager](https://www.altium.com/documentation/altium-designer/using-external-version-control/storage-manager-panel) and [design release](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release). Use the Projects panel, Project → History & Version Control and context menus as the entry points. Preserve local document history separately. No live comparison has been made.

Copperfold groups the actions in one window. It offers local initialization as an extension to the externally prepared repository workflow. It treats a coherent project as the commit and restore unit, even from a file context menu. This protects users from committing only half of a schematic-to-board change. A user who needs individual path staging can use external Git. The branch controls, comparison map, merge policy, recovery copy and release receipt are Copperfold engineering choices.

## Start and commit

Install Git on PATH and configure your author name and email. Use a trusted working tree with ordinary Git configuration. The system Git executable uses the user's configured hooks, filters and credential helpers. No hosting account is required.

- Choose **Use Git version control** in Create Project, or click **Version Control** in Projects and choose **Add Project to Version Control**. Reuse an enclosing repository, including a linked worktree. Otherwise initialize a local main branch. Add missing project-level Git rules without overwriting existing ones.
- Generated rules mark schematic, PCB and library documents binary and normalize text documents to LF. Exclude local recovery and session files under `.eda/`, standard outputs, releases and scratch files. When providing custom rules, exclude those paths yourself.
- Save All before committing. The project tree uses an asterisk for unsaved work. Saved changes show Git letters, New or Conflict. The Commit list uses two Git status columns for index and working tree. Refresh on demand, on opening, after desktop saves and periodically while the panel is closed.
- Review the manifest, declared documents including previous paths from HEAD, adjacent `.edasim` setups and the two Git rule files. Keep one project's setups per directory. External models, referenced files elsewhere, arbitrary notes and generated manufacturing folders require separate management. Check the list before committing.
- Enter a message and choose **Commit**. Use path-scoped Git commits and leave unrelated staged work intact. Refuse an empty message, missing required documents, unresolved conflicts, partial staging and a stale review. A commit stays local.

## Inspect and recover

**Show History** lists up to 80 commits touching managed paths across local refs. Select a revision to compare it to the current editor, including unsaved changes. The list matches records by persistent ID and reports added, removed and changed fields. Red indicates old geometry, green indicates new geometry. The overview plots positions and polylines with unchanged context. Use the page selector for other sheets and the PCB. It is a schematic or board overview with limited geometry coverage. Nested properties, libraries and output settings may appear only in the list.

**Restore revision** requires a clean project, matching identity and matching document list. It stages the historical design as an undoable editor operation. Review the result and save explicitly. Git history and auxiliary files stay in place.

An external change to a saved native file blocks editor saves. Refresh and select **Reload Project**. When the editor is dirty, **Back Up Edits & Reload** first writes and reopens a separate native project under `.eda/recovery/<unique id>/`. Reload replaces the design and clears undo history. The copy contains the native editor state, excluding independent simulation files. An unreadable revision must be repaired externally before reloading.

## Branches and collaboration

Branch creation, switch, fast-forward and tagging require a clean repository, including unrelated tracked and non-ignored untracked files. Switching validates the target project's identity and files before checkout. Other project paths in the diff require an external checkout. Reload retains the current session identity and advances the revision.

Set up remotes and authentication with Git. **Fetch** obtains remote refs. **Pull** fetches and fast-forwards from the same branch name only. **Push** asks for confirmation before sending the current committed branch, including any committed history outside the project. No automatic push, forced update or tag publishing. For diverging branches use a separate review.

**Preview merge** uses the common ancestor, current design and selected commit. Noncompeting changes to separate identified records can be combined. Conflicting edits to the same record or incompatible structure stop the operation. Validate the resulting native project. **Apply merged design** makes one undoable edit. This allows selective design integration without recording a Git merge parent. Run project validation, ECO review and board checks before saving. For an actual Git merge use external Git. When an open project detects a file conflict, choose **Use ours** or **Use theirs** to back up the working file under `.eda/conflicts/` and stage the chosen complete version. Finish the merge externally. Resolve deleted files, invalid manifests and projects unable to open with Git.

## Local manufacturing release

The public [local release workflow](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release/local) informed this sequence on 2026-12-14. Enable both copper layers, board outline, NC drill, bill of materials and pick and place in the Output Job. Select any other required layers, including masks and legends. Commit, create or select a local tag at HEAD, then choose **Release Project** and a parent directory. A clean checkout and no pending ECO rows or ERC/DRC errors are required. Warnings are recorded for review.

Read native blobs directly from the tagged commit. Generate in a temporary sibling directory. Publish locally to a new Copperfold-tag folder containing Source, Outputs and release.json with the tag, commit, source SHA-256 values, check results and output manifest including hashes. Existing destinations are refused. This is a traceability check. The designer must still inspect the generated files and verify fabrication requirements.

## Review and confirmation · 2026-12-22

[Review contract](retro-t05-git.md) and [Linux checks](../verification/retro-t05-git.md). F5 refreshes local state. The last known tracking status can be stale until Fetch. Check the history author, project paths and both status columns. Resolve staged deletions with surviving working files outside Copperfold before committing. Cancel clears the comment.

Push shows the destination and outgoing revision. A changed review requires refresh. Pull obtains the incoming revision before confirmation and checks the remote tip again before fast-forwarding. A missing remote branch or an unavailable remote can therefore stop the action even with cached history. A conflict choice applies to the reviewed stages only. A tagged release checks source files including attachments against the extracted revision. Git status alone cannot establish equality.

## Reversing a saved edit

[U1](011-undo.md) and [ADR 0151](../adr/0151-native-undo-save.md) distinguish in-memory revision guards from saved bytes. With a project sheet or PCB open, save an edit, undo and save again. If the restored bytes match the index and no staged change remains, the tracked file is clean. An originally modified file stays modified. Copperfold does not change the index. Separate history ZIPs may appear in repositories without matching ignore rules.

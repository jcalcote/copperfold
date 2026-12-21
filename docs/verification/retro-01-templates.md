# R01d1 · Local PCB project templates

[Plan](../plans/retro-0.1.0.md) · [contract and dated public references](../specs/retro-01-templates.md) · b0c0ed1 · 2026-12-21

## Design review

r01d1_design reviewed 481ac69 against public template creation, management, introduction, project creation, Templates and visibility images and Preferences. Verdict amend. Workspace revisions, migration and project defaults had no substantiated local equivalent. No live product, runtime or file-manager checks. T5 separately required in R01d2.

| Finding | Missed user action or risk | Architect decision |
| --- | --- | --- |
| D1 blocking T1/2/6 | Shared-library deletion or edits affect a second project | T2a manifest-only deletion, explain retained files, refuse unsafe editing, check locks and stale selection |
| D2 major T1/2 | Explore absent and Add conflated with managed workflow | T1a Explore and explicit independent local copy helper |
| D3 major T2/3 | Hidden selection, wrong-folder scan, Cancel and file effects unclear | T2a/b context and toolbar, immediate action boundaries and stale results |
| D4 major T3/6 | Stale parameters used after another client saves, activation fails after publication | T3a closed source, revalidate preview and retain newly published result |
| D5 major T4/6 | Names alone fail to establish full configuration reuse | T4a/T6a verify actual rules, jobs, hierarchy, titles, extensions, substitution, exclusions and retry |

Independent recheck of ec4fe4581aac0fa64f535f82628304c0f98247e8 by r01d1_design approved all five dispositions 2026-12-21. r01d1_implement assigned T1–4 and T6.

## Architect integration

Linux X11 isolated desktop, 2026-12-21. Disposable hierarchical Power IO with nested child, six documents, parameterized titles, opaque extension, local text attachment, Git, generated output and a dummy .env sentinel.

| ID | Design result | Interaction observed |
| --- | --- | --- |
| T1/T2 | Correct source directory supplied to an isolated xdg-open recorder. Loaded project from a copied folder without registration. | Right-click project → Explore. Startup Preferences → Data Management → Templates → folder → Apply, then Cancel. Local selection persisted. Switched to Server Only, OK, no local entries in Create. Restored Both and used toolbar Edit. |
| T2a | Added Style via GTK picker. Replacing its manifest with identical bytes after preview blocked Delete. After refresh and new confirmation, only manifest removed. SHA-256 of sheet and libraries unchanged. | Add → Local PCB Project, preview, Confirm Add. Context Delete, changed-file message, Cancel Delete, Refresh, toolbar Delete and confirm. |
| T3/T4/T6 | PowerAlpha and PowerBeta had new project IDs and independent settings. The six constituent documents matched source bytes and IDs before edits. Correct substituted root and nested names. Only Alpha included guide.txt. No .env, .git or prior outputs. Unknown manifest data retained. | Created Alpha from startup, edited Designer and removed Info. Changed closed source parameter and guide. Created Beta via File → New → Project, observed new value, renamed Designer to Author. Original title reference stayed visible on both Beta PDF pages, Alex rendered on both Alpha pages. |
| T6 | Linking a fabrication output on Beta and saving changed its job bytes. Original template and Alpha hashes stayed fixed. With source directory moved away, both reopened in CLI, had empty ECO and printed both pages as before. | Double-click job, change link and Ctrl+S. Source open via Edit refused selection in New Project. |

## Implementation review

r01d1_implement · independent r01d1_review · contract ec4fe45 · initial diff c18cb7aa29cc2b45fd5e4ee547d4d51ffe9df8be (apps, crates and native-files).

| Finding | Reproduction | Architect resolution |
| --- | --- | --- |
| I1 major T3a | With a local template open in the owner, choosing it reported the lock but left Create enabled. Independent reviewer confirmed Create then published an empty project. | Failed selection must interlock publication until the designer explicitly selects an available option. Keep edits on failed selection. |
| I2 blocking T2a | Reviewer duplicated the historical Power IO manifest to .shared.edaproj in the same folder. Discovery hid that file and Edit incorrectly opened the shared design. | Ownership checks must be independent of the visible catalog. |
| I3 major T6a | A syntactically valid .edasim referencing a damaged embedded SPICE definition survived publication. | Reuse the release validator for embedded inputs and test valid and damaged setups. |
| I4 major T2b | Confirm Delete in first startup window after second window switches to Server Only still removed the selected manifest. | Revalidate committed preferences at management actions, including deferred actions. |

r01d1_review independently verified I1 with Empty and previous local template, blocked publication after failure and successful explicit reselection. I2 now identifies .shared.edaproj and refuses Edit. I3 now reports the setup and digest mismatch, disables Create and recovers after replacing the damaged model with valid data.

I4 fixed. Two-window Linux Xvfb retest reported changed settings and preserved manifest bytes. Reviewer approved all four corrections, all ten focused tests passed including historical and current fixtures. Cancellation and identical source replacement also prevented publication. Architect verified corrected Preferences separator rendering after an initial missing glyph. Reviewer inspected staging, owner, validation and activation code. Native Windows and macOS, every alternate gesture, hostile filesystem races, power interruption, Git setup on template copies and full dirty-switch activation failure were not independently exercised. No importer semantics changed.

Accepted 2026-12-21. Implementation diff e6854a1d08c08eb0e5a31d76a43a21bc52a84314 (apps, crates, native-files). Pinned cargo fmt --all -- --check, locked workspace build and tests (775 passed with historical fixture enabled, 20 ignored), all-target workspace Clippy with -D warnings, scripts/smoke_mcp.py, scripts/smoke_desktop.py, scripts/parity.py, Windows GNU cross-check and git diff --check passed. W01, PRJ-001 and ADR 0088 updated. Continue R01d2.

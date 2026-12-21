# R02b4 · Local project membership review

2026-12-21 · [contract](../specs/retro-02-membership.md) · base b2fdeeb · design 4da86c68

## Design review

Independent review in progress. Compare local file membership, panel organization, automatic connectivity and reuse with the public sources in the contract. No licensed installation or its outputs.

## Integration fixtures

Use disposable Power IO and empty Bare projects, independent Wire, Wired, Blank and Shared sheets from E5–6, corresponding libraries, the divergent peer copy and attachments outside both projects. Capture the incoming directory hashes before testing. Isolate file associations and desktop settings.

### First review

| Severity | ID | Counterexample | Amendment on 0ffec2cb |
| --- | --- | --- | --- |
| Blocking | M1/M4/M6 | Failed manifest save leaves two writers or drops free history. | D1 immediate reviewed transaction and restart cases |
| Blocking | M2 | Third sheet's only port splits earlier joined labels. | D2 Automatic changes on membership and ordinary edits |
| Major | M1/M6 | Nested project owns a file inside another root. | D3 both directions and template copies |
| Major | M4/M5 | Optional PDF absent or executable disguised as attachment. | D4 missing state and opening restrictions |
| Major | M1/M4 | Same-ID board can be a different revision or design. | D5 positive and negative cases per type |
| Minor | M1/M3/M4 | Unclear provenance of recovery and keys. | Explicit R02d/e mapping and local decisions |

All six fixed in design and independently rechecked. Approved revision 0ffec2cb58a880440f0792f5bec77595654d1c8b. Gate B must recheck ordering after independent sheets and exercise mixed batches. R07 retains cross references. Design approval does not establish implementation.

## Gate A · Linux integration

The first menu trial on the disposable hierarchical project used Project → Add Existing to Project, GTK All Files, Ctrl selection of Drawing.pdf, Notes & Details.txt and bom.csv. Review showed three external sources and independent destinations. Attached MCP observed session sequence 1 and saved manifest revision 2, then sequences 2 and 3 after dragging CSV before PDF and board before root sheet. Double-click sent the text path including ampersand as one argument to the test opener. Removed the copied PDF outside Copperfold after closing. An interim debug build panicked on a tree header ID assertion during startup. A new hosted rendering test reproduced the failure. After the header fix the same project opened, order survived, missing PDF was flagged and required design files still hashed identically. End, Shift+F10, Escape, Up and Shift+F10 targeted the missing item. Delete was disabled. Exclude succeeded and project context Add Existing restored it. Left and Right collapsed and expanded Source Documents, Home and Down focused the first group and board. Missing font glyph in the child row prompted a plain text replacement.

On 3d9189de the Power IO child displayed its parent and the design loaded after the earlier failure. Adding Drawing.pdf again showed an existing-member error. Correcting the name to Drawing2.pdf saved a separate copy. With only that copy visible through search, Attachments → Remove All still listed all four paths. Escape left all four intact. Selecting the copy and choosing Project → Exclude from Project initially offered nondestructive exclusion. Explicit Delete File and Confirm Delete File removed only Drawing2.pdf. The source and the earlier local copy matched. A minimal test XLSX opened via the substitute viewer. Project context Explore passed the expected project directory.

### Implementation review

| Severity | Check | Observation | Status |
| --- | --- | --- | --- |
| Blocking | M6 D1 | Restart rolled back an uncommitted copy even though another writer held its lease. | Fixed and independently retested on 0b77a2b7 |
| Major | M5 D4 | Exclude failed when the containing folder disappeared. | Fixed and independently retested on 0b77a2b7 |
| Major | M5 D4 | A comment before a launcher directive bypassed viewer validation. | Fixed and independently retested on 0b77a2b7 |
| Gate | M3 | The partial membership damage fixture accidentally invalidated panel order before testing missing roles. | Synchronize the deliberately damaged list and rerun the existing assertions. |
| Major | M1 | Forged attachment and panel ID equal to a schematic component accepted on load after a BOM edit. | Fixed and independently retested on 0b77a2b7 |

Architect rerun on a3608393 in a disposable Git repository. The panel reported the four untracked attachments. Joined docs/reference.txt in place, moved the entire docs directory away. The row showed Missing. Project → Exclude from Project displayed the full missing path with destructive action disabled. Excluded and independently reopened via MCP with four original attachments and saved manifest revision 11.

Gate A passed independent review on 0b77a2b72a0ff3067d727af6ba375128da0b4b3a after the original 3d9189de. Reviewer repeated the held-lease restart, ID collision, missing folder and commented launcher cases. Six paths shown on filtered Remove All with one missing, Delete disabled and present bytes preserved after confirmation. Reviewer also exercised alias rejection, BOM add/remove, Git, keyboard inactive context, Escape mid-drag, child before parent, CSV and Explore. Workspace testing begun during the identity fix linked an older format crate and failed its new regression. The final coherent build passed fmt, locked workspace build, tests (896 passed, 20 ignored), all-target Clippy with warnings denied, desktop and MCP smoke, parity and Windows GNU compile. Native Windows and macOS, real viewer applications, physical power loss and template creation with attachments remain unverified. Copy and Delete require hard links. File inspection is synchronous up to 256 MiB.

Gate B remains open.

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

## Gate B · design reconciliation on 1c6d312

The independent reviewer found one major omission on 0ffec2cb when applying the design to the accepted A implementation. M4–6 needed to distinguish optional attachments from required Copy Files dependencies. D6 on c93dd88a retains the dependency guard, adds mixed job tests, interrupted mixed transfer and focus checks.
Independent design recheck passed at c93dd88a38dd2d3557bfeb98c68bc7232354c5ad.

### B Linux desktop exercises

Built Alpha through Delta from the E6 wired sheet with separate sheet, document, component and wire IDs, one shared embedded ProbePair definition, unique designators, two SENSE labels then two SENSE ports. Saved independent pin groups from native files after each step and queried ERC through the CLI. ERC reported the deliberately absent physical binding.

- Project → Add Existing to Project, Shift-selected Alpha and Beta. Review showed definition reuse, new local libraries and Global. Q1.2 through Q4.2 compiled as one group. First preview showed generated library UUIDs different from those actually assigned. Requested stable file names.
- Added Gamma. Flat split Q1/Q2, Q3/Q4 and Q5/Q6. Adding Delta joined Q7/Q8 to the last pair only. Project → Exclude from Project while Delta was open retained a free tab, shape and wire. Dragging that tab's Free Documents row onto Bare offered Join in place and restored the four-sheet grouping. Excluded Delta and Gamma, verified Global and the original four-pin group. Free context Add to Project → Bare, Escape. All four native sheet files matched input bytes.

- In another empty project selected seven native files via GTK Ctrl-click (schematic, board, output job, ActiveBOM, refreshed drawing and both libraries). Preview showed stable library file names. Attached MCP listed all seven after a single revision. Right-clicked the open drawing while viewing the library, excluded it and dragged the free row back onto the project. The drawing reopened in its editor. All seven files compared identical to the originals on disk.
- In a third empty project added an Output Job and Instructions.txt in one picker selection. Removal of the attachment was refused with the Copy Files dependency and Fabrication job identified. Both files remained.

- Used Ctrl+A in Add Existing for a routed Power IO schematic, board, library pair, Output Job and required text attachment together. MCP reported the six members at revision 1. Copied the project to another folder, removed the local attachment. CLI export failed with OutputFailed naming Instructions.txt. Restored it, generated successfully and compared copied bytes. DRC findings and ECO rows were empty and compiled groups matched the original Power IO fixture.
- Compared fresh imports of the repository KiCad Dual fixture on each side of the implementation. Same two schematic documents, three occurrences, two components and matching group. Board retained two tracks, one via, two polygons, one arc, two keepouts, two classes, eight rules and one profile. DRC and ECO clear. Gerbonara 1.6.3 comparison passed 558 files in 39 sets and three negative controls. This exercises the existing import and output paths. It does not certify arbitrary external projects.

### Gate B findings on c520075f

| Severity | Check | Observation | Status |
| --- | --- | --- | --- |
| Blocking | M2 D5 | Replaced symbol pin numbers retaining IDs in a transfer with both libraries, schematic and routed board. | Fixed and independently retested on cbaabe1c |
| Major | M1 M2 D1 | Discarding first two pending schematic documents failed Automatic validation. | Fixed and independently retested on cbaabe1c |
| Major | M2 M4 D5 | After deleting the last embedded occurrence, save and exclusion left an orphan in the free stream. Binding changes could also leave stale definitions. | Fixed and independently retested on cbaabe1c |
| Major | M4 D5 | Excluding the library pair after taking out all sheets could lose definitions held only in the manifest. | Fixed and independently retested on cbaabe1c |

The independent Xvfb walkthrough included open primary exclusion and secondary promotion, drag to re-adopt and menu cancellation. In a separate Linux desktop launch the architect selected a template with the required Copy Files input missing. Create was disabled with the missing filename. The intact template listed all six files and created Cloned at a new location. Attached CLI export reproduced Instructions.txt byte for byte.

Correction review approved cbaabe1cd575ea79c2af3eb0e3929b46b8e5e6ad. Independent harness rejected J1 pin X1 with original project unchanged, then admitted the correct project. Both named and unnamed pending pairs discarded. Clearing the final occurrence removed obsolete cache data, exclusion and re-add succeeded. Dormant pair definitions survived reopen and were restored with the original files only. Repeated the Auto pin map and KiCad Dual import on the corrected workspace. The multipart regression imported the complete 74HC02 into the destination first, explicitly assigned its footprint and checked a single 14-pad ECO package after a save and re-add. No physical definition inferred from the free sheet.

Linux gates passed including fmt, locked build and tests (906 passed, 20 ignored), all-target Clippy with warnings denied, MCP and desktop smoke, parity and Windows GNU compile. Native Windows and macOS interactions, actual power loss, every panel focus combination and every template format unverified. Independent root scope limitations remain under R07. Unsupported swapped mappings are rejected on admission. Editable physical mapping of an arbitrary incomplete symbol family remains under R04.

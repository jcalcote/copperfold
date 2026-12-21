# R01c · Empty project and first documents

[Plan](../plans/retro-0.1.0.md) · [contract and public evidence](../specs/retro-01-empty.md) · baseline 171ec29 · 2026-12-21

## Design review

r01c_design independently reviewed draft 34d243a against the Filter and Multivibrator tutorials, document creation, setup, management, saving, release and Output Job documentation on 2026-12-21. Verdict amend. No live session, platform picker, pixel comparison, Workspace or downstream authoring verification.

| Finding | Counterexample | Architect response |
| --- | --- | --- |
| D1 blocking E4–6 | Save All, accept sheet name then cancel PCB or interrupt publication | E4c/d explicit pending group, preflight, retry, revision, rollback and restart checks |
| D2 major E3–5 | First Fabrication job absent from tutorial trace | E3d and supplement include job before PCB. R13 multiple jobs and containers |
| D3 major E2–5 | Tutorials separately save project after each Save As | E4b/c check clean root Save and dirty status, explain native coupling |
| D4 major E4 | Focus sheet while PCB active, save wrong document | E4b per-route hash checks, panel Save, E4c folder rules |
| D5 major E2/3/6 | Bound component lacks backing library, stack edit assumes job | E2c/E3c real resources, both orders and post-reopen ECO |
| D6 major E2/3 | New sheet ignores settings and document templates | E2 restart preference, R01d configured templates, R10 board planning |
| D7 minor E1–3/5 | Inferred PCB route and local decisions mistaken for documented behavior | Explicit attribution and transfer to R02/03 in review decisions |

Design recheck of 524736d8323dc485cb02ce3a6d42996c72459f96 by r01c_design on 2026-12-21 approved D1–D7 at design level. All E1–6 scenarios required. Implementation assigned to r01c_implement.

## Implementation review

r01c_implement · r01c_review · baseline 171ec29 · contract 524736d · initial code/test/supporting docs diff ca327cb0e6a496996dd56366b55426ddb8d4b366.

## Architect integration evidence

Linux x86-64, X11 Xvfb, isolated user preferences. XTest pointer/keyboard exercises against debug binaries during implementation. Test files are disposable.

| IDs | Result | Interaction and limitations |
| --- | --- | --- |
| E1–2 | Filter.edaproj contained only settings (Designer = Jean) and intentional absence. First sheet save added Filter.edasch, symbols and footprints only. Hashes of all four files stayed unchanged on subsequent project Save. | Startup New Project → Empty, add parameter, Create. No editor. Project context → Add New to Project → Schematic. Ctrl+S then Escape, place reviewed ANSI 10k 0603, wire left pin, Ctrl+Z and Ctrl+Y. Context Save As → Browse → GTK name Filter → Save, clean project and sheet. Close Project and Recent reopened without board. |
| E3 | CLI measured 152.4 × 101.6 mm. ECO added R1 once. After Save All and reopening, empty ECO. A second copy resized to 30 × 30 mm through attached MCP measured 30.000001 mm per side on independent reopen. | Project → Add New to Project → PCB, toolbar Save then Escape, File → Save As Filter. Project → Update PCB, Validate, Execute checked Pass and Done. No Output Job. R10 owns graphical resize gestures. |
| E3d | Fabrication.edaoutjob revision 1 with newly linked fabrication output before board existed. F9 produced no files and requested a PCB. | Empty copy → File → New → Output Job File, Settings → Output Job Files, Ctrl+S and Escape, document context Save As, edited link and Ctrl+S. |
| E4b | Edited both documents via attached MCP each time in a Filter copy. With PCB active and sheet focused, before/after SHA-256 changed only PCB on Ctrl+S and toolbar, only sheet on Projects Save and sheet context. Tab Save then File Save changed sheet then PCB. Dirty indicators cleared accordingly. | Double-click PCB to open, single-click sheet for focus. Right-click for context and tab actions. |
| E4c | Canceled without publishing either document, then blocked on existing Dual.edapcb. Foreign bytes preserved and no partial source stack. Moved sentinel aside. Retry created both Dual documents plus libraries and cleared absence marker. | File → New PCB then Schematic on job-only copy. Save All, type first name, select second field and Escape. Retry, enter both and resolve conflict without needing to reenter names. |
| E6 | Deleted every nonempty subset of five references in 31 copies of tagged 0.1.0 routed Power IO. Both pre-change and new CLI rejected all 31, unchanged manifest. Old build rejected new empty manifest as missing root. Empty MCP project returned zero documents. CLI PDF attempts for schematic, board and drawings created no files. | MCP retained all 105 original tool names. Added job, PCB and schematic with explicit Sources/Filter stem in existing subdirectory, repeated stale requests rejected and each first file appeared only after document_save. |
| E3b | From empty, Validate requested schematic. Base.edapcb alone reopened as active, Update PCB required schematic. After adding Sheet1.edasch the SHA-256 of Base.edapcb was unchanged. | Project → Add New to Project → PCB, toolbar Save, close, Recent, Project → Update PCB, File → New → Schematic, Ctrl+S. |

## Adversarial findings

| Finding | Evidence | Disposition |
| --- | --- | --- |
| I1 major E6b | Empty project's erc, drc, eco, export returned success to shell despite MissingDocument JSON. Architect and reviewer independently reproduced. | Require nonzero status with structured output and preserve success for completed checks with findings. |
| I2 major E5/E6 | Reviewer created a drawing on a new PCB, saved manifest and drawing while discarding PCB. Success left unpublishable drawing after reopen. Discarding PCB tab alone also stranded drawing. | Require related-choice validation before any mutation on both routes. |
| I3 major E3/E6 | Direct BOM from sheet only and Pick and Place from PCB only failed due to invalid job name. Both failed with both sources too. | Require valid temporary output settings and no fictitious job revision. |

**Fixed and independently retested.** r01c_review reproduced all three original issues and cleared the corrections. I1 empty ERC/DRC/ECO/export and testpoint commands exit 1 with JSON, job-only export fails, PCB-only DRC and configured export succeed. I2 both conflicted drawing choices fail with affected name and unchanged state. Child-sheet equivalents, full discard/save, retaining options and child-selected first save passed. I3 direct BOM and placement passed with the corresponding source and with both. Gerber succeeded for PCB and correctly failed for sheet alone. Reviewer also recovered a byte-identical prior manifest after injected termination, saved an independent named sheet with a pending PCB, and exercised grouped cancellation, discard and PCB-first save in Xvfb.

E2 restart supplement. Started with isolated saved six-column sheet preferences and title expression `=Designer`. Added a schematic through File → New, saved and terminated the isolated app. Independent CLI schematic PDF from the reopened project had six numbered columns and resolved Jean. No PCB or job required.

No importer or copper representation change. Old project loading remains strict. First publication needs filesystem hard links. Adding root membership starts a new undo history. Existing named edits keep per-document recovery. The independent review inspected the native validator and MCP guards without exercising every tool. Other OS runtime behavior, live Altium parity and all menu permutations remain unverified.

**Accepted 2026-12-21** · final implementation diff 16b3a6359da0fa242cb0b3ba7ccd6ecfb32297af (apps, crates, lock, scripts, native-files and session). Pinned cargo fmt --all -- --check, build and test --workspace --locked (765 passed, 20 ignored), clippy --workspace --all-targets --locked -- -D warnings, scripts/smoke_mcp.py, scripts/smoke_desktop.py, scripts/parity.py, Windows GNU cross-check and git diff --check passed. See W01, PRJ-001 and ADR 0087. Parent R01 open for templates and constraint mode.

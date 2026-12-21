# R01d2 · Document defaults

[Contract and dated sources](../specs/retro-01-defaults.md) · [plan](../plans/retro-0.1.0.md) · baseline 0d8453e · 2026-12-21

## Design review

r01d2_design independently examined Data Management, local templates, schematic setup, document creation and tutorials, Draftsman setup and its New Document image, footprint KB and Output Jobs. Draft 461424d required changes. No live AD, proprietary inputs, historical version comparison or platform runs.

| Finding | Missing behavior and architect decision |
| --- | --- |
| D01 blocking D1/T5 | Official Add image shows eleven types. Four named types apply to Set as Default. Reopen T5 and map all eleven including bare PCB and Symbol. Keep unsupported families in ADV-002/003. |
| D02 major D1 | Revoke outside the folder, refresh and restart. Preserve registration. Distinguish Add, Replace and delete. Test simultaneous defaults across required children. |
| D03 major D2/3 | Populated native document and template inputs both documented. Define exclusions, retained notes, drawings and title resolution. |
| D04 major D2 | Precedence by entry path and explicit adoption of changed defaults. Verify tutorial cancellation, retry and save. |
| D05 major D4 | Layer categories and fabrication expansion in creation. Required R01d2d. |
| D06 major D5 | PCB library layer configuration, L and wizard on existing library. Required R01d2e. |
| D07 major D6 | No silent layer or variant substitution. Test first save without PCB then output validation. Required R01d2c. |

Recheck 0224b8115041934ae1c88574fd29b1d4da7b2e70 approved for R01d2a on 2026-12-21 by r01d2_design. Reviewer confirmed hover Replace is documented after all. The local picker and context Replace are implementation choices. T5 notice added to prior contract. SheetGraphic has no stored ID, so check independent value ownership and ellipse geometry. Other children remain open.

## R01d2a integrated desktop observations · Linux X11 · 2026-12-21

- D1. Isolated startup Preferences, Templates → Default on a loose portrait page (11 × 7 zones), confirmed My Default, applied, then Defaults → Replace via GTK picker. Preview listed a 200 × 160 mm native source with nine columns, four rows, three drawings, one note, =Designer and exclusions. Confirmed and chose OK. Restart retained the selection.
- D2–3. Source was a disposable power_io_routed sheet with a line, rectangle, ellipse, POWER LAB note, literal Old board, Old document, A.123 and =Designer. File → New → Schematic on empty Bare with Designer Jean produced Sheet1 with only the artwork and destination fields. Ctrl+S → Cancel left only the manifest. Ctrl+S → Enter wrote Sheet1 and libraries. Attached CLI PDF text contained POWER LAB, Sheet1 and Jean, without the old literal fields. Restarted with the source moved away and observed the destination title block unchanged.
- Recovery. On another empty project File → New → Schematic reported missing default. Cancel preserved the empty project. Substituted an otherwise valid unmodified Power IO schematic at the same path. The next attempt reported a changed default. Use standard settings created an unsaved sheet. Restored the original source and verified all six file hashes.
- MCP reopened the saved consumer with one sheet, zero bindings/components/junctions/labels/wires and three original graphic extents. The tool list retained 105 historical names among 184 current names.
- Editor Preferences showed the registered path next to the folder items. Right-click → Revoke, Apply, Cancel and reopen retained the registration and cleared My Default. Defaults → Add → From File → Schematic opened GTK picker and the corresponding summary. Confirmed and chose OK. Inspected context options Set as Default, Remove registration and Replace. Alternate context actions not exercised here.

## Independent implementation review

r01d2a_implement → r01d2a_review. Baseline 0d8453e. Implementation diff 9e81f36f12062c473d9716b29b8f66b0d6cf1069 includes Cargo.lock, apps, crates and schematic-reuse.md. Pre-correction workspace checks passed with 779 passed, 20 ignored. The following independent reproductions require correction even though that suite passed.

- I01 major D1/2. Two processes read preferences. A applies 29 columns. B saves a routing favorite and silently restores 8 columns. Protect the complete preference write.
- I02 medium D3. New source has no explicit document number. After Save As to UniqueNewName.edasch, the canvas uses the filename and SVG and PDF omit it. Require both the implicit filename and explicit number cases to agree.
- I03 minor D2. A Drawn By value with an embedded NUL in the page template was accepted, but caused a later PDF failure. Reject XML-invalid controls in retained fields and notes before creation.

### Acceptance

All three fixed. r01d2a_review approved a52016845587b4cfe50eb0504148b2f2b11c5762 after independent retest. Stale favorite and batch strategy writes failed safely, retry retained all 29 columns. UniqueNewName.edasch appeared after reopen in SVG and extracted PDF. Rejected embedded NUL before creation. Denied, linked, substituted and pre-confirmation changes checked. Reviewer ran 16 targeted Cargo tests and 22 overlapping harness tests, including four independent probes. GUI entry points inspected by reviewer and exercised by architect above.

Architect reproduced I02 on the initial consumer PDF and reran after correction. The same file now published Sheet1.edasch. A second desktop creation with Save As BenchReview.edasch showed that filename on canvas and in the PDF generated after closing and reopening, with Jean and POWER LAB. No source metadata leaked in either check.

Linux pinned fmt, locked workspace build, all-target Clippy with warnings denied, locked workspace tests (779 passed, 20 ignored), desktop and MCP smoke, parity generation and Windows GNU compile check passed. One earlier isolated template test failure (OS error 2 in reject_links_new_files_and_expansion_conflicts) did not recur in isolated or complete reruns. Native Windows, macOS and live Altium unverified. Other document types remain separate gates.

## Cross-type acceptance · 2026-12-21

See [PCB](retro-01-pcb-default.md), [job](retro-01-job-default.md), [drawing](retro-01-drawing-default.md), [footprint](retro-01-footprint-default.md), [symbol](retro-01-symbol-default.md) and [ActiveBOM and combined run](retro-01-bom-default.md). Seven supported document settings active together on Linux. Replacement and revocation isolation automated. No harness or multi-board editor. Those four reference menu entries remain ADV-002/003. The original schematic-only check did not establish this result.

The harness and multi-board document families in the default-type inventory have separate acceptance checks under [DC-021 and DC-022](../plans/deferred-capabilities.md). Neither receives coverage credit here.

Separate work tracked under [DC-019](../plans/deferred-capabilities.md) covers authoring reusable schematic templates.

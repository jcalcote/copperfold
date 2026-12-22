# R04 · Component acquisition

Baseline 2ccbe91 · 2026-12-21 · [Contract and public sources](../specs/retro-04-parts.md)

## Design review

Independent inventory of Components, Manufacturer Part Search, acquisition and capture tutorials, KiCad wizard and tagged specs and journeys. Draft d15f7c3a required the following amendments. Reviewer inspected normal and compact panel illustrations and selected desktop sources. No live Altium observation. Post-placement editing and exact timing remain outside this comparison.

| Finding | Counterexample | Decision in 5911cb95 |
| --- | --- | --- |
| D1 major | Enter in search can succeed even if keyboard placement fails. | Distinguish focus, entry and termination, test wrong owner. |
| D2 major | A gate preview alone cannot verify a multipart package. | Test chosen unit, continuation and update rejection through BOM and ECO. |
| D3 blocking | Supplier near matches could cause a wrong package order. | Verify exact identity, explicit offer vs local record handoff and retained CAD. |
| D4 blocking | A successful download can contain the wrong member. | Check per-asset destination, identity, variants and offline ECO. |
| D5 major | Model acquisition left refresh recovery, previews and alternate sources unspecified. | Reconcile local single-part workflow with wizard and tagged CLI and library controls. |
| D6 major | One exact MPN does not exercise discovery. | Specify tutorial order, unavailable records and limits on substitutes. |

See [DC-018 and DC-038–044](../plans/deferred-capabilities.md) for separate user goals.

## Pre-implementation control

Anonymous CLI search of Datasheets.md for STM32F103C8T6 returned STMicroelectronics, UUID f94c4eb9-2ff8-4d76-a776-036103df0dfb. Preview returned 48 pins, 48 pads, LQFP-48 7×7 mm 0.5 mm pitch, a designator notice and an external STEP unavailable notice. On a fresh routed copy, standalone library-import saved both libraries. Second import after restart returned no changes. Native project file hashes matched the first import. Local evidence target/retro/parts-check. No downloaded assets added to the repository.

Design recheck approved 5911cb95. Exercise keyword and exact-number Mouser queries independently. Distinguish acquisition and capture tutorials, recording any interleaved placement as a local adaptation.

### Desktop and independent readback

Linux X11/KWin with an isolated profile, blank Acquisition project, no provider credentials. Components → STM32F103C8T6 → Enter, chose the STMicroelectronics record, Inspect symbol and footprint, Place on schematic, clicked once and escaped. Design → Update PCB Document, Validate, Execute, Close and Save All produced one staged U1. Closed and reopened in a separate profile. A new MCP process on a temporary native copy without any provider call found the same footprint ID as preview, exactly 48 distinct footprint_pad_id links on U1 and pad numbers 1 through 48. Images target/retro/panels/ac-stm-{preview,board}.png. The physical network was still available. This establishes native readback without requesting the catalog, not disconnected transport behavior.

CLI search and MCP library_search returned identical device rows on kicad-74hc02, the snapmagic alias on copperfold-kicad-sample, and LibrePCB fixtures/libraries. MCP preview and import of 74HC02, CF-D2 and BC817 each rejected an obsolete revision, and repeated imports at the current revision were idempotent. Added U91 from the NOR family. library_update_units with a used pin removed returned LibraryImport and retained revision and schematic including bindings. Harness target/retro/parts-check/library.

### Public catalog gaps and controls

Direct text searches at baseline returned no rows for transistor bc547, BC547CG, capacitor 22 nF 16 V 0603, resistor 100 K 5% 0805, resistor 1 K 5% 0805 and 2 pin header. BC547 returned Diotec records, not the tutorial's exact manufacturer and suffix. A plain text query cannot demonstrate the category interaction. No claim that upstream records are absent.

In the desktop, 20k returned just one verified result on page one, a 0201 imperial (0603 metric) 5% 50 mW resistor. Surface mount 0603 1% 100 mW produced zero matches across four six-item pages. 1k also failed the first page. The [provider REST reference](https://datasheets.md/docs/api/rest) and anonymous public/components/ with f_param_Resistance=20 kOhm gave 14 exact records including RC0603FR-0720KL. The 1 kOhm query gave 35 with eight 0603 records. This is a discovery defect, not proof of missing inventory. Sent for correction. Diagnostic records remain outside version control.

## Integrated exercises · Linux X11 on an isolated display

On a915d902, P,P on an empty sheet, type 20k then Enter. Public Datasheets.md returned eight qualified matches among 14 candidates with six incomplete. Surface mount, 0603, 1%, 100 mW narrowed that to RC0603FR-0720KL. Inspect symbol and footprint, Place on schematic, click, Esc. Repeat with 1k, 24 of 35, eleven incomplete, three filtered candidates, deliberately choose the third RC0603FR-071KL. Design → Update PCB, validate and execute both additions, save all, close. MCP object_find and direct native load on an independent copy confirmed R1 and R2, four bindings and the two BOM library references with correct values. The public source used the same capacitor-named 0603 pattern for both. Its name alone cannot certify a recommended resistor land pattern. AC3 failure exposed by the exercise: tolerance and rating disappeared from the saved part and BOM. No supplier order selected.

AC2/4/5 · Reopened the STM32 project under an isolated profile. P,P, type stm32f103c8t6, Enter and select the sole result. Canceled a PDF destination then saved one 114-page PDF. Inspect symbol and footprint exposed separate download controls. Saved the original STM32F103C8T6 symbol (48 pins) and 7×7 mm LQFP (48 pads, 0.5 mm pitch). Retrying the footprint to the same path displayed an overwrite prompt. Esc out of both prompts retained all three hashes. Closing search left revision zero. The isolated KDE file chooser required a short runtime directory to avoid a KIO socket error. Files stay in ignored scratch space.

D6 · Replayed the acquisition sequence on the MCU copy. BC547 returned 12 items. Chose Diotec BC547 TO-92, inspected it, acquired without placement, then found it selected in Components and placed Q1. This is a substitute for BC547CG. 22n returned unrelated text hits online. Used the generic 22n 0603 and edited Voltage mV to 16000, which reset review to Placeholder. Public 0805 5% filters on 100k and 1k found three and one qualified choices respectively. Placed RC0805JR-07100KL and RC0805JR-071KL. Components → header → Row2 displayed 2.54 mm centers, 1 mm holes. Placed J1. Validated and executed five additions. Saved and read six distinct rows back with assembly::bom_csv, including C1 at 16000 mV. No evidence for a manufacturer capacitor or header from these queries.

D5 · On an isolated catalog cache CLI refresh acquired 39 LibrePCB libraries. Blank browse, offset, BC817 search and preview succeeded. A refresh with the network unavailable failed explicitly and the next BC817 search was byte-identical. EasyEDA text search ESP32-C3 returned C2838500 first. Direct preview gave 33 pins and 33 pads. Compared a nested ZIP of CF-D2 through the legacy alias with the KiCad directory. Identical preview pins and pads. Standalone import from ZIP persisted after removing the archive.

## Independent implementation review and corrections

| Finding | Reproduction and result |
| --- | --- |
| IR1 blocking AC3 | a915d902 accepted metric 0603 or a through-hole claim for imperial 0603, a 0201 generic and ratings from a different package. Fixed on c9cf8d85. Independent control kept the valid package and rejected contradictory ones. |
| IR2 major AC1/5 | After dropping C and undoing, D still used the vanished package. Fixed on c9cf8d85. Independent U3D drop then U3E succeeded. |
| IR3 major AC1/3 | Lowercasing M returned a milli-scale project hit. Independent retest distinguished the prefixes. |
| IR4 AC2/5 | Direct acquisition accepted a UUID without comparing details and CAD identity. Independent CLI and UI checks agreed after the fix. Four inconsistent records rejected. |
| IR5 major AC3 | New public placements lost ratings offline. Fixed for new imports. Independent reuse and both CSVs kept 10,000 ppm, 100 mW and no invented order. Editing a test copy to 21 kΩ removed inferred ratings. |
| IR6 AC4 | R02 gate fill gap. KiCad CLI SVG from the repository fixture closes filled arcs through the center. Independent check matched both unit 1 centers within 0.001 mm and verified open outlines. |
| IR7 blocking AC3 | c9cf8d85 still accepted Mouser Case Code - in 0603 alongside Case Code - mm 2012. |
| IR8 major AC3 | c9cf8d85 retained the chosen supplier in both BOMs but omitted local catalog power and tolerance. |

AC1/4 · At c9cf8d85, imported 74HC02, P,P, typed 74hc02 and pressed Enter on the row. Placed A–D consecutively. Esc, double-click Supply, P,P showed U1 E. Placed E from Details. The high-zoom A gate had continuous yellow fill and a clear output bubble. After ECO and Save All, a separate MCP process found 14 pads and one PCB component. The native assembly CSV showed one U1, DIP-14_W7.62mm. Place → Part, canvas context Place → Part and Active Bar opened Components. Wildcard *74* exposed project and generic hits. Context Place and double-click initiated placement, right-click or Esc canceled. Both Panels menus exposed the two entries. Opened Manufacturer Part Search from each and Components from the status list.

AC3/5 · On a new project at c9cf8d85, repeated both public 0603 searches, placement, ECO, save and close. The offline assembly CSV showed Yageo Group, the two expected MPNs, 10000 ppm and 100 mW for both with empty supplier fields. Pre-fix imported definitions have no newly inferred metadata. Repeated the CF-D2 ZIP, CLI and MCP controls. The independent reviewer separately checked repeated placement, drop and keyboard, SKU retention, mismatched package recovery, duplicate import, compact details and invalidation after a concurrent CLI edit. Mouser results and wallet behavior used fixtures and a fake credential store.

6e33212b · Independent retest closed IR7 and IR8. 0603/1608 accepted, 0603/2012 rejected, original negative cases still rejected. Assembly and consolidated BOMs from saved snapshots retained R2–R5 DigiKey 311-20.0KHRTR-ND, 10000 ppm and 100 mW. R6/R7 public rows retained ratings without supplier or SKU. Changing R7 to 21 kΩ removed its inferred ratings. Evidence in target/retro/catalog-review/{check8,reopen.csv,reuse.csv}.

Unverified interaction paths include the exact tutorial provider inventory, alternate catalog assets, system browser launch, actual supplier accounts and OS wallets, View → Panels → Components in this pass, every combination of cancel, wrong-owner and keyboard transitions, other operating systems and live Altium. No verified parity upgrade. Desktop supplier and generic alternatives are distinct from catalog acquisition. Downstream manufacturing geometry and more extensive gate edits remain with the original queue.

The first gate run stopped at Clippy's collapsible_match in the Mouser mounting check. Candidate 43619761 changed only that guard. Independent comparison with 6e33212b matched on 70 valid, negative and unknown cases and all five focused Mouser tests passed. Final implementation review approved.

Combined acceptance 43619761 · target/retro/partsB. Pinned workspace fmt, locked build, all-target Clippy with warnings denied, locked tests (1054 passed, 20 ignored), CLI/MCP and desktop smoke, parity inventory (121 workflows, seven snapshots) and Windows GNU all-target check passed. Windows was compile-only.

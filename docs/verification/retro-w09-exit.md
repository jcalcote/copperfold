# W09 · 0.6.0 reconciliation

2026-12-22 · [Plan](../plans/retro-0.6.0.md), [Contract](../specs/retro-w09-exit.md) 2ce51024, [original journey](../releases/0.6.0.md). Baseline dc794bc. Current main only. The independent W01–08 reviews cover the product gestures. The tagged packaging, site, audit and UTF-8 service checks follow the local comparison exception. See the dated search in the contract.

target/retro/w09/check.py · 5176e61..08f9b40. 20 changesets, 121 paths (44 docs, 37 crates, 20 scripts, 13 apps, five root and two GitHub workflows). All commits mapped in the plan. 7957f28e intentionally occurs twice, for synchronization and device replacement. Literal MCP names grew from 156 to 167. The 11 additions and four new command names persist in current code. This is an inventory check only.

- W01–03 · GenerateFootprints and footprint_batch_preview / footprint_batch_generate.
- W04 · EditSolutions, active_bom and edit_solutions.
- W05–06 · UseRevision, library_capture_revision / library_compare_revision / library_use_revision and datasheet_dimensions.
- W07–08 · UpdateFromLibraries, library_scan / library_preview_updates / library_apply_updates.

## Local distribution and comparison

Independent implementation review against the pinned contract. The first batch 73870282 corrected outdated guide actions and review sequencing for MCP, rejected incomplete dimensions, cleared obsolete radial previews and added browser regressions. **I1 major, fixed.** In both generated Atlas copies, clearing Center X then switching array banks produced a valid-looking export. Changing pad shape after entering circular radius zero silently substituted 5. Independent retest of b5e86b4a retained invalid fields across those transitions and blocked export until repaired (500 and 1234 µm). Intentional removal of fields on mode changes is reported. See [browser checks](../../scripts/verify_array_wizard.py). Local Chrome 157, 375 × 800 and 1280 × 800, keyboard navigation, invalid radial geometry, warning and recovery, responsive navigation, guide, gallery, links, progress filters, issue drafts and seven historical comparisons. Preserved dated snapshots. Final six-file candidate 9e8add7b includes a guide correction from the desktop walk below, independently approved against source, rebuilt archive and rendered Pages. Local logs and captures under target/retro/w09/reviewer. No live publication or user data.

Locked Linux release package from dc794bc0 plus reviewed support files, candidate 0.10.0-retro-dc794bc0. Package smoke with solver, examples, Atlas, notices, image and SHA-256 checks passed. Extracted executable and guide matched local release and guide bytes. Rebuilt local Pages with current workflow inputs, both dashboard checks, site and Atlas browser checks passed including 62 presets and ten guided packages. This checks current source against historical tasks. No changes to tagged releases.

Each of seven tagged fixtures and six extracted projects passed two saves and three observations on disposable copies with spaces. Schematics, board, ERC, DRC and normalized ECO results stayed stable. Tagged 0.1.0 retained 42 DRC findings and raw power_io retained 24 changes. Packaged Power IO, Catalog Power IO and Generic RC were clean. Each bus example retained four open connections and Channel Demo retained 42 ECO changes. The remaining tagged examples were clean. Inputs unchanged. The extracted MCP executable transferred a cited revision through three fresh copies under Résumé µ with literal UTF-8 including RG Ωµ, checked local-only offers, required renewed approval, exported the approved order and excluded stale approval after a height update with one ECO change. Both smoke_mcp subprocess pipes retain explicit UTF-8 from 08f9b409. Linux runtime only.

## Five-step release exercise

Private X11 and native Wayland, 1280 × 800 at 1×, extracted Linux binary. Captures in target/retro/visual/{x,w}/w09a, w09b and w09catalog.

1. P P, electro, template, 470 µF radial, 10 mm case, 5 mm pitch, generated 3D. Cited RG B Case C p4 with height 12 ± 0.5 mm. Incomplete drawing entry rejected on Wayland after missed keystrokes, corrected in place. Checked min/nominal/max 11500/12000/12500 µm and polarity. Reviewed, placed C4, Escape, undo/redo, Save All. Initial voltage actually saved as 25 V on X11 and unspecified on Wayland after simulated input. No credit for identical initial keyboard entry.
2. Project → ActiveBOM, C4, Add Part Choice, demo cap4, fit and pins, 35 V. Supplier fab rg4 at 1.25. Blank currency and date rejected, corrected to USD and 2026-12-22. Saved and approved, USD 1.25 with unknown stock. No purchase. Full purchasing review in [W04](retro-w04-solutions.md).
3. Configure Generic, saved r1.edarev. Reusable citation and candidate, no local approval or quote.
4. Another Power IO, P P → Manage → Component revisions, enter folder then Refresh, right-click Place. Checking local review first changes the snapshot and warns of omitted candidates and link. Cancelled, retried unchanged, placed C4 and confirmed r1 after reopen. Clarified this distinction in step 4 of the guide.
5. Configured 35000 mV, saved r2, cancelled local edit. Tools → Update From Libraries, two sources, Select unmodified, Finish. Compared 25000 or 0 to 35000 respectively. Apply Changes, review PCB ECO, one pending Add C4. Closed and saved without modifying PCB. Fresh MCP reads verified 470 µF at r2 and 35 V on both. Imported candidate still required local confirmation.

Alternate Catalog Power IO, right-click R1 and Replace Component reached the populated chooser on both. Replayed [W08](retro-w08-replace.md) agent check on its augmented disposable fixture using the extracted binary, including guard, board and history. Full pointer remapping covered there. No Windows or macOS runtime, installed browser variations or OS-specific chooser focus claims.

## Accounting

Nine workflows. Eight product design comparisons required amendments. W09 used the local exception. All nine implementation reviews found corrections. W01–03 retain earlier generic and 3D coverage and extend tolerance, inspection and batch recovery. W04–08 revisit sourcing, revision reuse, evidence and substitution across later simulation and library changes. W09 exposed independent browser state loss. See individual records for design omissions versus observed defects. Since 9040eda7 the [register](../plans/deferred-capabilities.md) added DC-254–280 and verified DC-039 and DC-200, leaving 264 open and 16 verified. DC-253 was already verified by the intervening docking review.

About 248 minutes since the prior desktop checkpoint at 18:04, including interruptions and checks, roughly 28 minutes per workflow. No separate per-agent accounting. Final grouped verification in target/retro/w09g passed formatting, locked build, Clippy with warnings denied, 1495 passed and 33 ignored, 187-tool MCP smoke, X11 and native Wayland smoke, Windows GNU compile check, 142 parity tasks and 86 linked fault/control pairs.

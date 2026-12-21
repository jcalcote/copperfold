# R01d2c · Local Output Job default review

0.1.0 retrospective · 2026-12-21 · [plan](../plans/retro-0.1.0.md) · [contract](../specs/retro-01-job-default.md) · baseline 6c65823

## Design review

Independent r01d2c_design. Draft dd833da7b02d55d7e3a373a520f77ce6c3053298. Public sources in contract. No live Altium.

## Fixture and control

Saved a routed Power IO copy with an additional Checks folder linked only to DRC. A second logical job Manufacturing review contains Gerber and NC links and a DRC row without link. Selected Fabrication and the Checks folder. Verified native reopen. On 6c65823 a CLI export of the selection produced only Checks/drc.json and Checks/output_manifest.json. Prepared an independent Power IO copy without a job and checked its empty ECO. Kept the original fixture and output snapshots separate.

| Finding | Decision |
| --- | --- |
| D01 blocking J3/J4 | Top + bottom is ambiguous without the source stack. Require a per-job decision, persist intent and test both scenarios through stack change. Distinguish PCB prints. |
| D02 major J4/J5 | Separate generator dependencies and validation by operation. Unlinked DRC in direct output must not imply validation. |
| D03 major J2/J5 | Add tutorial actions, W10 and MFG-001 adapter and CAM checks, destination changes and the second logical job substitution. |
| D04 major J1/J3 | Do not rely on permissive native decoders to reject unknown extension data. Test nested fields, pending ownership and stale review. |
| D05 minor J1 | Corrected image vs text attribution, classified local context Replace as proposed, assigned adjacent gaps. |

All five fixed on independent design recheck. Approved 9538aba735251257446310e86773333aee89b45a. Implementer r01d2c_implement.

Before implementation, loaded six native files from the actual v0.1.0 tagged power_io_routed fixture into an isolated directory. Exported the untouched job on 6c65823. Independent Gerbonara 1.6.3 comparison via scripts/verify_outputs.py with cam_reference matched the native geometry at 0.001 mm. Six Gerbers contained 101 top and 30 bottom copper objects, NPTH/plated check included 19 plated holes, with clean DRC and matching manifest hashes.

## Integrated observations · Linux X11 · 2026-12-21

- W10. Before and during implementation, in separate disposable copies of the tagged project, opened Settings → Output Job Files → fabrication and used F9. scripts/verify_output_adapters.py reported nine files identical and matching manifests from desktop, CLI and MCP at each revision 0. Independent CAM matched again, unchanged CAM files between builds.
- J1/J2. Startup Preferences → Templates → Default on Review.edaoutjob. Inspected two profiles and selected folder, confirmed and restarted. Right-click Power IO → Add New to Project → Output Job File. No ambiguous choices preselected. Chose All destination copper on Fabrication and Explicit list only on Manufacturing review. Confirmed mappings, saw dirty OutJob1 under Settings, no generated files. Entry right-click Save As, cancel, Ctrl+S retry Fabrication, root Save Project. Right-click Save after switching profiles. Found missing context Close during tutorial, added and exercised on OutJob1. Closed Fabrication via x. Reopened after moving source away, Add Job Assembly and Duplicate → Assembly Copy created empty independent profiles without reapplying the default.
- J3/J5. Compared decoded settings, selection, row and folder order and links, allowing only new IDs, reset revision and chosen copper intent. No shared IDs. F9 from Checks → only DRC and matching manifest (revision 2). Switched to Manufacturing review and Tools → Run → Gerber then NC, five files and not_checked (revision 3). Independent CLI/MCP checks matched each set at its live revision. On another disposable non-versioned copy cleared tracks, prepared local Fabrication with only Manufacturing review assigned. Defined unlinked validation ran and failed with seven DRC_UNROUTED errors. No destination written.
- J4. File → New → Output Job File before PCB. Replaced the template with identical bytes in a different file during review. Add refused at revision zero with recovery choices. Canceled, restored, repeated successfully. F9 without required PCB blocked before output. Reopened, closed via tab context, Project → Add New to Project → PCB. Save As showed two inner foils added only to Fabrication. Parsed persisted active and inactive settings to confirm.
- J5. Engine adoption into independent Power IO with assembly links. Changed R1 comment 1k to 53k, retained library reference, drag moved R1 +200000 native Y units. Reopened results had BOM comment 53k and pick-place Y 12.507999 vs 11.999999 mm. Top copper, mask and silk changed, drill files identical. Gerbonara 1.6.3 compared both sets to their own saved native geometry at 0.001 mm. Both DRCs clean.

## Implementation review

r01d2c_implement and independent r01d2c_review. Baseline 6c65823 · first implementation c99313a37ae12d054b9306e9ca379bb1b4984dca (apps, crates and output-containers.md).

- I01 major J3/J4. Inactive documentation book with 60 mm margins on 100 mm paper accepted. Also accepted schematic mirror, no holes and top mask that generated a byte-identical 20545-byte schematic PDF despite these settings. Reject in both representations. Reviewer exercised the invalid and control cases.
- I02 integration J4. Missing source reported under Assembly variant despite no variant involved. Fixed and retested with Project → Add New to Project → Output Job File in a second empty project. F9 says Add a PCB to this project first. No files generated. Right-click dirty tab Close OutJob1 → Discard returned to empty state with only Bare.edaproj on disk.

## Acceptance

Both fixed. Independent r01d2c_review approved 05413d847f2f8be18e5c0ee9226e41804b65c77a. Retested malformed hidden settings and preserved control output, missing inputs with prior results preserved, and four-layer adoption with distinct intent, actual inner layers and partial release refusal. Locked build and 61 targeted checks passed. Reviewer inspected tab dispatch. Architect exercised dirty and clean Close. Also tested editor Defaults → Add → From File → Output Job File on a saved project constituent, scroll, Confirm, Apply, Cancel. Existing legacy job remained unchanged. Repeated F9, live adapter and independent CAM checks on the corrected build in a fresh revision directory. Original source hashes unchanged.

Linux fmt, locked build, tests (794 passed, 20 ignored), all-target Clippy with warnings denied, desktop/MCP smoke, parity and Windows GNU compile check passed. Platform-specific pickers outside Linux and live Altium unverified. Individual context-menu permutations for registration remain partially tested.

Separate work tracked under [DC-020](../plans/deferred-capabilities.md) covers output job reuse and managed publishing.

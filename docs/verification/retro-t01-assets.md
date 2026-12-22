# T01 · Model acquisition and verification

[Contract](../specs/retro-t01-assets.md) · [Plan](../plans/retro-0.3.0.md) · 2026-12-22 · Linux X11. Disposable Power IO and CF-D2 only.

Independent design review returned ab5896bd. D1 major model discovery, correction and stale status. D2 major missing transistor and DC controls. D3 major source isolation, bounds and integrity. D4 adjacent authoring and discovery coverage. Approved revised 4f141776. [DC-133, DC-140–144](../plans/deferred-capabilities.md) record adjacent work. The local provider path does not establish automatic remote discovery.

## Baseline a27c39a

- Copied routed Power IO with the bundled divider as adjacent default. F9 reported PASS at 1.25 V. Selected J3, Properties → Edit Model showed DIVIDER and HI, TAP, LO mapped to 1, 3, 2. Clearing review and pressing F9 blocked Run, naming J3 and the remedy. Reapproved and reran. Added a second reference via Results, entered 1.5 ±0.25 V, cited Boundary, reran. Both passed. Tightening to 0.24 showed OUTSIDE LIMIT for that check only.
- Paired synthetic ZIP and folder via MCP library_preview. The valid CF-D2 candidate vanished in both when a separate matching file included an unsupported statement. A missing Sim.Name target without a library file gave no notice. Invalid UTF-8 reported only missing, oversized or ambiguous. After library_import and placement on a blank sheet, D1 alone returned unknown reference from simulation_models. Added named ANODE and GND wires to A and K. Saved and reopened. Now simulation_parts and simulation_models returned the definition, digest, terminal order and deliberately reversed hints without review.
- Corrected A/K and explicitly reviewed. MCP at 1 and 10 mA returned 0.600029 and 0.720036 V on rounded N 2.015. From synthetic 0.60 and 0.72 V points simulation_fit_diode returned unreviewed IS 10 nA and N 2.014905831. After review the returned asset solved at 0.600001 and 0.720003 V. No revision change. These are forward numerical controls only.

## Exercise on 79bd3363

- Paired ZIP/folder controls through MCP library_preview agreed. Mixed files retained CF-D2 and identified extra/CF-D2.sp line 1. A mixed file with an unsupported include was omitted whole. Missing file for a named model, missing definition, ambiguous basename and incompatible encoding gave notices. Exact m/test.lib won over test.lib, legacy association selected OTHER, and two definitions without a selector remained available.
- From an empty project used Components → Import from File, pasted the mixed ZIP path, searched cf and pressed Enter. Preview showed A, K, the footprint and actionable skip notice. Save model as before import matched the original source byte for byte. Imported, placed one component, Esc and Save All.
- On the wired sample, chose From part, corrected a deliberately reversed A/K hint, read the two yellow divergence warnings and approved. F9 returned 0.600029 V. Saved reviewed.edasim. Used Load SPICE file, chose OTHER from two definitions under From file and inspected the source. Save model as preserved both definitions byte for byte. F9 was blocked until the new assignment was reviewed. Native KDE picker in this isolated environment needed dismissal of its unrelated KIO tags socket warning.
- CLI on divider accepted the signed current reference and 32 checks. Rejected 33, negative tolerance, absent and disabled traces, blank citation, invalid number, bad digest, unknown definition, repeated pin, missing approval and edited source. Transient returned no DC comparisons.

## Independent review

Returned 79bd3363. Major A1/D3 duplicate Sim.Library could silently choose foo.lib over bar.lib. Major A2/D1 in a subcircuit with terminals A and 1, K=1 could bind the first position instead of the named second terminal. Approved c36ec323 after independent reproduction. Conflicting properties now omit the association with a diagnostic and preserve CAD. Exact terminal names win and the suggestion and warning agree. Ten focused review tests passed.

## Follow-on controls

- After removing the mixed package, reopened the new unwired project via MCP. D1 appeared with no connected pins and a CF-D2 assignment requiring review. Moved the separate wired project and loaded the reviewed experiment from its new location. Both override warnings, terminal order and review remained. F9 still returned 0.600029 V.
- In Models selected Diode. Entered the synthetic cited points, saw explicit forward-region and zero-series-resistance scope, IS 10 nA and N 2.015. Use estimated SPICE model left both disconnected choices unassigned, review disabled and a mapping remedy. Chose A, K, then approved and F9 read 0.600001 V.

Clippy stopped t01A on two constant chunk-size lints. Switched to as_chunks. Independent approval b95f5e47 after comparing 65,536 parser inputs and eight focused tests. Replayed the paired library, diode and divider checks. Reopened the placed CF-D2 on X11 after removing its source ZIP. Properties → Add Model showed one available, Dashboard filtered D1, identified the missing two connections, proposed the sole definition and disabled review with a pin remedy. F9 on this blank project also requested a source. Untested alternate controls, native Windows and macOS remain unverified. Test data are synthetic, with no manufacturer validation.

Integration run t01B exposed one regression. The new pre-wire catalog entries included non-electrical mounting hardware in mounting_pair_is_linked_after_reopen_but_never_assembled. Correction 9f97397d filters by physical packages with at least one symbol pin, retaining all their units. Repeated 33 KiCad rule tests and 27 simulation tests. Existing mounting assertion unchanged.

Independent reviewer approved 9f97397d after reproducing hardware exclusion and retaining unwired J1. Retested paired import, unwired lookup, signed divider and fit. Grouped gates target/retro/t01C passed fmt, locked build and workspace tests (1,182 passed, 23 ignored), Clippy all targets denying warnings, desktop and MCP smoke, parity validation and Windows GNU compile check.

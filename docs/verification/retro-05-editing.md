# R05 · Schematic editing and package identity

Baseline 3dbe737 · 2026-12-21 · [Contract and sources](../specs/retro-05-editing.md)

## Before correction

Linux X11/KWin, new profile, disposable v0.1.0 routed Power IO. Click D2, Edit. Copy and Duplicate available, Paste disabled, no Cut. Ctrl+X left revision zero and D2 in place. D2 context offered properties and component actions but no Cut. Box R1, D2, internal wire and label. Ctrl+C, Ctrl+V, cursor preview, Esc canceled. Ctrl+R, Enter placed two more components and kept a repeating preview. Esc and Ctrl+Z restored 17 placements. Tools → Annotation → Annotate Schematics offered reset unlocked or duplicate, a common start, across/down order and active-sheet scope. No scope for the selected branch. R04 supplied a separate five-unit fixture with U1E on Supply and one 14-pad board footprint for subsequent tests.

## Design review

Independent public chapter, screenshot, tutorial and tag comparison requested changes at 0a1faaa6. Seven amendments rechecked at 77af0798. Final approval 84889b4e after correcting the preferences image link and clarifying that one Duplicate command produces two copies. No authorized live product comparison.

| Finding | Risk and disposition |
| --- | --- |
| D1 blocking | A routed sibling can carry an unintended net across a swap. Require explicit enable, full eligibility and pending synchronization recovery. Separate reviewed stub transfer. |
| D2 blocking | Packing can strand power pins or silently renumber an excluded sibling. Protect the whole physical package and review every affected occurrence. |
| D3 major | Two origin sorts miss displaced designators. Specify four orders, reference, scope, locks and validated execution. |
| D4 major | Successful acquisition cannot prove placement properties or a routed density change. Repeat the tutorial and J1 repair. |
| D5 major | Placing the next unit is different from changing a wired unit. Exercise all three assignment paths and independent terminal oracles. |
| D6 major | Ambiguous modifier, alignment and insertion coverage. Pin gesture precedence and assign the complete insertion case to R06. |
| D7 major | Cut or repeated paste can lose geometry or clipboard state. Pin both anchor modes, atomic failure and undo. |

Separate goals captured as [DC-031–032 and DC-045–051](../plans/deferred-capabilities.md).

## Architect exercises

AC3 D7 · New profile on an independent routed copy, Linux KWin X11. Box the branch around R1 and D2. Ctrl+X reported four objects cut. Read back with attached MCP document_get. Counts fell from 17 parts, 28 wires, 20 labels and 35 bindings to 15, 27, 19 and 31. Ctrl+V, Esc and Ctrl+Z restored every object, ID and binding. Clipboard survived Undo. Ctrl+V, Enter placed R? and D? once. Counts rose to 19, 29, 21 and 39. Junction count stayed eight throughout. Undid the copy.

AC4 D3 · Attached MCP changed C2 to C1 and C3 to C?. Tools → Annotation → Annotate Schematics, Reset duplicate designators, Update Changes List. C1, C1, C? proposed C1, C2, C3. Project readback unchanged before execution. Accept Changes (Create ECO), Validate reported two changes and enabled Execute. Execution restored all five schematic collections exactly including IDs, positions and bindings. Undo, reopen the dialog, choose Down Then Across instead of Across Then Down and repeat. Same result. Save All then Design → Update PCB reported synchronized, zero rows. Board file byte-identical to tag after close. Scratch harness and readbacks in target/retro/panels/{s05,seed,state05,*05.json}.

AC2/3 · Reopened the same saved copy. Pulled J3 from Y125 to Y111.5 mm. Four wires changed on a normal drag, empty ECO. Undo then Ctrl-drag to the identical point left all wire vertices fixed and showed four ECO updates (+5V, GND, IO_IN and IO_OUT). Undo restored all five collections. Turned on Clipboard Reference. Ctrl+X prompted with no revision change. Esc then Ctrl+X again, click on resistor to cut and Ctrl+V previewed from that point. Esc, Undo, new branch selection, one Ctrl+R followed by two clicks and Esc produced two R?, two D?, two wires, two labels and eight additional bindings.

## Implementation review

Independent review of 7bb14743 required changes. Findings below use the final review numbering. See target/retro/edit-review for scratch probes, snapshots and scripts.

| Finding | Reproduction |
| --- | --- |
| IR1 blocking D1 | Touch A2/A3 on SAME and swap with B5/B6 on distinct nets. Pre-swap equality hid the new short. |
| IR2 blocking D2 | Pack two packages whose pin 7 occurrences are on AGND and DGND. Validation accepted a merge and execution introduced a multiple-name error. |
| IR3 major D4 | Hide and show a custom D1 comment. Comment content was lost. |
| IR4 major AC6 | An old MCP lock update cleared unspecified placement lock, visibility and comment. |
| IR5 major D7 | An ordinary wire-only MCP clipboard from Power IO pasted into Gates04 Supply without portable dependencies. |
| IR6 major D6 | Ctrl+Space during Drag Selection rotated the branch. X and Tab had no effect. |

Independent positive controls included duplicate twice, cut recovery, refusal of stale MCP paste and excluded sibling and part locks. Implementation exercise additionally found that choosing Q1 on a reused symbol did not carry the new prefix into Q2.

AC1 D4 · On 6456e4a9, double-click J1 on a fresh routed copy. Footprint → None, Apply Properties, Project → Validate PCB Project showed ERC_MISSING_FOOTPRINT. Double-click the message to center on J1, set HDR_2P_2.54_THT again, Apply Properties, validate. Zero violations under the current rules and an empty PCB comparison. Readback showed the original component and footprint IDs. For this legacy symbol, reassignment used the engine's same-number fallback in eco::mapped_footprint_pads. It did not recreate the two original explicit binding records. Undo twice restored the original bindings.

### Recheck · 6456e4a9

Independent reviewer closed all six findings. Linux :127, disposable Power IO and split package data, saved snapshots, focused engine and MCP probes. Scratch edit-review/final-log.

- IR1–2 fixed. Interactive and reviewed swaps rejected touching pads with different target nets. Configured control swap and back-annotation passed. Conflicting pin 7 packing failed without a revision change. Exclusion and part lock controls passed.
- IR3–5 fixed. D1 retained test on hide/show. Old MCP fields preserved hidden value, comment and lock. Ordinary cross-owner wire paste failed at unchanged revision 0. Explicit portable paste succeeded, stale retry failed.
- IR6 fixed. Drag Selection, Ctrl+Space, X showed alternate bend with mirror at zero degrees. Tab showed those controls. Resume and Enter committed mirrored R1/D2 without rotation. Undo restored originals. Independent custom Q1 then X produced mirrored Q2. Duplicate twice and undo twice restored exact members.

Additional Linux :125 implementation exercises used the original 1k symbol as a prefix and visibility control. Q1/Q2 retained hidden custom comments and bindings across save and reopen. Jump targeted U1B. Twelve test nets, configured package and board enable via MCP, Tools → Pin/Part Swapping → Interactive Part Swapping picked 1 then 4. Saved pending changes for 1/2/3 to 4/5/6. Reopened, discarded, undid and applied Design → Update Schematics. Saved again. Reopen had zero forward rows, same poses and package with just A/B exchanged.

The reused symbol demonstrates the editing sequence only. Full manufacturer tutorial density variants, every menu alternative, all display modes, each via/plane/pour contact and non-Linux interactions remain unverified. R09 retains routed ECO and pad identity cross-checks. Comment typing currently records intermediate edits in undo history. D6 insertion belongs to R06.

Combined gates · 6456e4a9 · target/retro/editA. Pinned formatting, locked workspace build and tests (1,065 passed, 20 ignored), all-target Clippy with warnings denied, MCP and desktop smoke, parity inventory and Windows GNU all-target compile check passed.

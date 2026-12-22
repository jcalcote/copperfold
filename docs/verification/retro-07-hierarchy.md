# R07 · Move routed circuitry between sheets

2026-12-21 · [Contract](../specs/retro-07-hierarchy.md) · d6e2991

## Baseline

Linux KWin X11 on disposable tagged routed Power IO. Project → Add Child Schematic, entered IO, Place Sheet Symbol and clicked free space on parent. First revision contained an empty child and parent symbol. Switched back to parent and enclosed TP4, U2, the horizontal IO_IN and both vertical supply branches. Edit → Refactor → Move Selected Sub-circuit to Different Sheet, selected IO.edasch, OK, moved the ghost and pressed Enter. At revision 2 MCP showed 15 and 2 components, 29 and 6 bindings, four new wires and five new labels. All prior component, wire, label and junction IDs survived. Child ports were +5V, GND, IO_IN and IO_OUT. Save from child listed both sheets and the manifest for confirmation. After confirmation PCB SHA-256 matched the tagged routed board 37db9aad5417ef22ede9d8408d7b571bb26353b5ce561d5f0be4f31a2b0e74e9. On the parent, right-clicking the body offered only Create Sheet Symbol From Sheet under Sheet Actions. No focused synchronization or child rename.

A second run used a new CLI project and real background stdio. Exercised the seven R07 tools with positive schema checks, unknown ID rejection, per-document readback and stale replay. Created a child, resized and moved its symbol, placed and edited parent entry, placed child port, pushed SIGNAL to it, transferred a wire into the child, then moved the same ID back to a specified position. Nine accepted revisions including wire placement and both terminal directions.

## Design review · d249fe2b

Independent public review included hierarchy, refactoring, project options, navigation, shortcuts, preferences, vendor panel images, the capture tutorial, tagged UI and current implementation. Power IO is a representative hierarchy exercise. The capture tutorial has no equivalent task. Timing and all vendor dialog variants remain unobserved.

| Finding | Contract disposition |
| --- | --- |
| D1 blocking | Explicit transition between Automatic scopes. Prevent horizontal sibling shorts when entries introduce hierarchy. |
| D2 major | Add ordinary symbol entry points and gestures. Distinguish linking the first independent sheet from repeating a channel. |
| D3 major | Include port sizing, entry groups, orientation, placement feedback, controls and cancel. |
| D4 major | Distinguish link from electrical connectivity, compare groups, incomplete creation, filter, stale and undo. |
| D5 major | Resolve double-click precedence, Navigate and focus, identify shared references. |
| D6 major | Verify subtree relocation, return path, identity and schema specifics. |

[DC-059–065](../plans/deferred-capabilities.md) record separate goals. Existing DC-007/009/025 cover graph controls, forking and physical lookup. DC-055 is under review here.
Independent recheck approved 9a59c60d. Verify population of the existing paired child after new entries without overwriting edits or duplicating the child.

## Architect candidate exercise · 71c364da

Repeated the original split from a new tagged copy. Ctrl+S on IO, confirmed the manifest and both sheets. Right-clicked the symbol, Sheet Symbol Actions → Synchronize Sheet Entries and Ports. Selected child IO_IN, entered SENSE, applied and filtered unmatched. Only IO_IN and SENSE remained. Attached CLI ERC returned two ERC_SHEET_INTERFACE and one ERC_DUPLICATE_NET. Selected both, Apply Entry to Port. The dialog reported all matched. The four child names were restored at revision 4. Attached CLI ERC and DRC clean, ECO empty. Saved from parent. Context Rename Child Sheet, Signals.edasch, Enter. Tab, tree, file and parent symbol filename changed. Logical sheet stayed IO. Ctrl+double-click on IO_IN entry opened the child, Ctrl+click on the port returned to parent with focus at the entry. Closed, ran fresh CLI checks. ERC and DRC clean and ECO empty. Original PCB SHA-256, all 35 binding records and prior drawing IDs preserved. Background MCP exercise repeated at revision 9.

Observed issues. Matched rows rendered an unsupported arrow glyph in Linux X11. Directional application reported surplus rows unchanged even though D4 requires placement of missing counterparts.

Separate Power IO run. Active Bar → Sheets → Sheet Symbol, Tab, IO and blank filename, Resume, two corners, Esc. Created the symbol and IO.edasch at revision 1. Active Bar → Sheets → Sheet Entry, Tab and Resume. Three clicks on the left edge produced Entry1 through Entry3. Design → Create Sheet From Sheet Symbol added three ports at bottom left of that same child. Sheets → Port, clicked the electrical end and length, Esc. Port1 caused exactly one ERC_SHEET_INTERFACE. Design → Synchronize, selected Port1, Add Sheet Entry, positioned on parent right edge and pressed Enter. Comparison reopened, ERC empty. The panel still showed editable properties although the filter hid the matched row. Closed comparison and undid twice. Document and file revision counters advanced, both sheets otherwise matched revision 5. Undid through creation and returned to the original single document.

## Implementation review · 71c364da

Independent verdict changes required. Linux X11 and MCP on disposable copies. Positive checks included reciprocal entry and port jumps, IO_IN Navigator with three pins and U2-2 focus, fully matched explanation, undo of the misdirected edit, mixed TP4/port refusal, invalid transfer at unchanged revision then retry at (135,84) mm, return transfer, two more round trips and cycle rejection. Readback retained 15/2 components and 29/6 bindings.

- IR1 blocking. Ä and ä were both accepted as inputs at (20,20) and (20,30) mm. Save All succeeded but the saved files failed fresh CLI load due to Unicode vs ASCII name matching.
- IR2 blocking. On routed Power IO plus an independent root, TOP→MID without entries and MID→LEAF with an IO_OUT entry, adding a MID IO_IN port on the entry shorted IO_IN and IO_OUT. The compiler simultaneously linked horizontal ports and vertical pairs. Project Options and D1 require Flat when top entries are absent and ports exist. Also check root diagnostics.
- IR3 major. Selecting child +5V then unlinking IO_IN showed IO_IN selected but Apply Properties renamed +5V. Deselect and filtering left similar stale state.
- IR4 major. Interactive Navigation consumed clicks after Place → Port started and the first Escape left a placement running.
- IR5 major. Architect found a two-to-one comparison omitted interactive creation for the remaining row.
- IR6 minor. Architect observed missing glyphs in matched rows.

Bottom-up control on 71c364da. Added Other.edasch to a routed copy, made IN1 and IN2 input ports over MCP and saved. Design → Create Sheet Symbol From Sheet → Choose Document to Place showed Other.edasch, two ports and First link. Placed and saved. A single symbol with the two names referenced the same file. Other.edasch retained SHA-256 5e79ab972f1f912f612fbba0a911d9e7edf43d9acc909fd0c4a9dfa4949a6def. After closing, fresh CLI ERC/DRC/ECO were empty, original 17 components, 28 wires, 20 labels, 8 junctions and 35 bindings and PCB bytes survived.

### Independent retest · f3c56556

IR1–6 closed. The second Unicode name failed with unchanged revision 2. Desktop Save All and fresh CLI load succeeded and identified the single unmatched port. Flat no longer shorted IO_IN to IO_OUT and the final revision showed only the missing interface. Unlink IO_IN cleared +5V controls. Matched links were readable. Place → Port displaced Interactive Navigation and a two-click port committed before Escape. Ctrl-selecting IO_IN and IO_OUT against A, applying entry to port and pressing Escape committed only the first change. Shift selection followed by Enter placed the remaining IO_OUT. MCP confirmed both ports.

IR7 blocking. Both reviewer and implementer observed a spurious PCB rename at the intermediate step of the nested Flat case. Revision 5 ECO was empty. The isolated nested entry created an enabled upsert of IO_OUT_f56ff0ed over the original three pads at revision 6. Adding MID IO_IN made revision 7 empty again.

### Independent retest · a1ec54c6

IR7 closed. The nested test had empty ECO at revisions 5, 6 and 7. Entry and port retained separate IDs on the shared contact. Both IO_IN and IO_OUT remained distinct. Adding test points to Other and MID with matching TEST_LOCAL labels generated distinct names for those real local nets. All seven original net names and IDs were stable.

IR8 major. Architect coverage recheck against D3 and Schematic preferences found the automatic sheet entry and direction preferences missing. Reopened implementation before acceptance. Preserve manual wiring as default and test named and unnamed connections, occupied and ambiguous targets, cancellation and undo.

### D3 recheck · 7d98399f

On a separate tagged split copy the reviewer disabled automatic placement and got a wire only. Enabled placement previewed Sheet Entry · SENSE. Escape retained revision 5. Confirming at revision 6 inherited Input from the child port. One undo removed both the wire extension and new entry. Ambiguous IO_IN/IO_OUT showed an error without mutation through cancel. Dragging +5V and GND up expanded the top edge, leaving two other entries fixed. LEFT1 and LEFT2 expanded a second symbol left with spacing intact. The reviewer still saw a missing Input arrow at two scales and overlap between the caption and designator at top left. Hiding direction made the placeholder disappear without a document edit. Requested correction.

On 286b2353 IN, OUT and I/O were legible. The top-left entry cleared Test, but the two expanded top captions overprinted each other in both modes. The review case uses a symbol at x = 55 mm, LEFT1 at 60 mm and LEFT2 at 68 mm. Move both left by 14 mm along y = 130 mm. Required neighboring separation with shared hit regions.

Independent b4742b61 retest repeated the actual group drag on a fresh split fixture. LEFT1 and LEFT2 remained legible and clear of Test with direction marks on and off at two zoom levels. Clicking each caption selected the intended entry, including LEFT2 on a second line. IR8 closed. The automated regression covers three scales.

## Qualification limits

Linux X11. No runtime comparison with Altium. Paired native documents replace an unresolved drawing-only placeholder. Generated entry placement defaults off to preserve manual wiring. Use IN, OUT and I/O in the supported font. The direction indicator differs visually from vendor artwork. Bold or alternate vendor panel themes, every keyboard and menu variant, all combinations of mirroring with attachment, shared-writer failures, alternate file dialogs, failure injection during a nested rename, undo after external concurrent edits and comprehensive physical channel navigation were not independently exercised. R15 should reconcile unobserved interactions. DC-055 passes single-child focus only. Keep the physical channel case with DC-025 in 0.2.0.

Combined b4742b61 (target/retro/hierA) passed fmt, locked workspace build, all-target Clippy with warnings denied, 1086 tests with 20 ignored, MCP and desktop smoke, parity validation and Windows GNU compile check. No Windows or macOS runtime claim.

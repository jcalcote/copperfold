# U03 · Connected schematic sections

[Contract](../specs/retro-u03-connected.md) · [Plan](../plans/retro-0.4.0.md). Baseline 6a47131, Linux x86-64, 2026-12-22.

Baseline X11. Ctrl+A on hierarchical Power IO root selected 74. Dragged from U1 and saved. Separate MCP process on a copy showed a common native delta (2952750,2362200) for 15 components, 60 vertices of 29 wires, 21 labels and eight junctions. Compared compiled pin membership without positions. Child and PCB files byte-identical. Active Bar Move showed only Move and Drag. Edit → Move also exposed both selection commands, numeric offset and both rotations.

Design review returned efda871c. Major G1–3 mixed selection, keyboard movement, transform and tutorial coverage. Blocking G4–5 physical changes hidden by same logical net. Accepted 4f71a02e. Shift+G reverse cycles current units. DC-029, 030, 177, 180–182. Baseline Ctrl+A on IO selected 12. Drag via right port and Ctrl+S moved the child group.

Baseline real stdio MCP on disposable hierarchical Power IO. Compared full document values except revision counters, including child file revisions. Used all 74 root IDs then all 12 child IDs separately, including sheet symbol and ports. With keep_connections true and false, native delta (196850,393700) translated precisely the selected drawing, entries once, bindings unchanged. Stale revision refused. Reversed ID order and applied inverse to recover each drawing. Cross-sheet selection, bad ID and unsupported hierarchy rotation rejected with no mutation.

Synthetic same-name T. Three wires, two separate horizontal VBUS islands and a branch on the first. MCP moving the branch and its label parallel to the trunk retained three wires. Moving away produced one additional elbow bridge, inverse with reversed IDs restored three. Landing the endpoint on the other trunk returned ConnectivityChanged at unchanged revision. In X11 a crossing box selected two. A valid green drop one grid short looked almost coincident at page fit. Saved coordinate 49,800,000 vs fixed 50,000,000. Undo, dragged one grid farther, saw red geometry on both circuits, rings, alert badge and rejection message. Released with no revision and Redo preserved. Repeated and retreated to a safe position while held. Release committed one bridge. Undo restored.

## Candidate 994b00ac

Repeated both MCP comparisons. Baseline UnknownId when including an entry alongside its sheet symbol is fixed. Included both and verified exact single displacement, then reversed via owner selection. Zero offset did not advance the revision. Locked group refused in both modes.

X11 Power IO hierarchical copy. S → All selected 74. Active Bar Move now offered selection actions. X,Y initially rejected zero. Entered 100mil and 2.54mm in one action, Ctrl+S, compared separate snapshot. Common delta (1000000,1000000) on all 15 components, 60 vertices, 21 labels and eight junctions. Pin groups identical. Undo then X → All deselected. U1 and Shift-box produced six selected. Drag from U1, G and Shift+G changed grid between 1 and 0.5 mm. Ctrl+Space showed alternate bend without rotating. Esc canceled. Opened IO via project tree Return. Ctrl+A, dragged right port, Ctrl+S. Reload showed identical delta (-10826750,-21259800) for two components, six vertices, three labels and four ports. All root coordinates back to original, compiled pins equivalent, PCB byte-identical. Root revision had changed through earlier save and undo.

## Findings on 994b00ac

Repeated the synthetic T in X11. First retreated to safe position then undid, then released on the prohibited short. Redo remained available. Independent reviewer returned blocking G4/G5. A flag reaching a bare crossing whose wires connect elsewhere could change the ERC exception without changing island IDs. Major G5. Cleanup of two selected inline wires retired one ID, so an immediate inverse using the remaining selection failed to restore original records. Additional blocking G2/G5 desktop regression. Twice on a disposable Power IO preview, Page Up twice over U1, direct drag and release hung and then hit the debug lock timeout. RUST_BACKTRACE showed Response::drag_stopped_by reacquiring the input lock under ui.input at ui.rs:4616. Logs target/retro/u03/crash and crash2.

## Correction batch · 14766b08

Independent retest passed both routing cases and U1 release. Five scratch exercises and 34 connected-drag, 17 hierarchy and three desktop tests. Repeated MCP root, child, lock, entry and T comparisons. In X11 repeated Page Up twice, dragged U1 and released normally. Saved, read in a separate process. U1 changed from (37401575,13779528) to (38385825,15944878), with identical compiled pin groups. Undo and Ctrl at pickup visibly detached U1. Undid again. Space X Y produced a transformed trial with blocked feedback. Escape and release canceled. Saved original coordinates and pin groups.

Not exhaustively exercised in X11: alternative click and lock preferences, focus loss, overlap chooser, offscreen-only alerts, attached arrow motion, repeated-channel variants, context menus, mask vs dim, all snap combinations and explicit inverse after a subsequent save. Native Windows and macOS untested.

Grouped acceptance 14766b08. Logs target/retro/u03A. Pinned fmt, locked workspace build, Clippy all targets with warnings denied, workspace tests (1,255 passed and 33 ignored with opt-in fixtures, interrupted during compilation with exit 143 then retried unchanged), desktop and MCP smoke, parity generation, Windows GNU cross-check and all 84 rule pairs passed.

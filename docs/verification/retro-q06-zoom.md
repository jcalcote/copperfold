# Q06 · Page zoom in both editors

[Contract](../specs/retro-q06-zoom.md) · 55432f0 · Linux X11 2026-12-22

Independent design review returned 6ba4d825. Three major gaps. D1 imported, child and menu coverage, D2 progression and same-frame ordering, D3 floating component recovery and tutorial references. Approved c823ad32 with all three addressed.

XTest baseline on disposable Q04 Power IO before transfer. After Ctrl+PgDn, two rapid Shift+PgUp presses in separate frames increased the schematic body span from 761 px to 799 and 839. Two inverse presses restored 799 then 761 and the original colored pixel count. PCB copper/pad span progressed from 662 to 695 and 728 px then 695 and 662. These do not test event ordering within a single frame.

## Interaction and result

- Translated Dual.kicad_pro (Q01 project-owned two-instance fixture) in a new directory. On PCB1 with anchor (1040,605), fine up twice increased colored span from 438 to 460 then 483 px. On baseline Zoom Last restored 460 but another fine up produced 481. After fit the first fine step gave 458. On 63d09da9 View → Zoom Last then fine up returned exactly 483 and the original 33306 colored pixels. Fit then fine up returned 460 and 29864 pixels. Plain up and down gave 658 and 438.
- An intermediate build inhibited zoom after opening a drawing through Projects. Corrected before review. Retested on imported PCB and Channel.edasch child immediately after double-click, no canvas click. View showed PgUp, PgDn and Ctrl+PgDn. Child body horizontal X bounds at Fit All were 1144–1249, with pointer at (1080,623) plain up gave 1176–1334 and down restored original. Shift up gave 1147–1257 and down restored original. View → Zoom In matched plain. Projects search focused, Page Up left the drawing unchanged.
- Power IO copy with wire J1 to F1 removed. Ctrl+W, start on J1, hover F1, PgUp then Shift+PgUp, click without moving pointer and Escape. Undo caption identified Place wire, save and ERC clear. Second wire canceled. Picked generic resistor, Ctrl+wheel and right drag, Ctrl+PgDn retained the floating symbol. Placed R2 left of sheet. Ctrl+PgDn included it in object extents. View → Fit Document framed paper instead. Undo restored clean ERC. On another copy removed routed VIN12, Ctrl+W, J1 to F1 with same zoom sequence, Escape and Save All. DRC empty. Repeated route start and canceled. Reviewer verified both cancellations without edits.
- On unrouted copy placed J1 at (76,15) mm beyond 50 mm board. Ctrl+PgDn included J1. View → Fit Board omitted J1. Ctrl+wheel at lower left magnified the board and Fit Board restored prior bounds. Ctrl+PgDn recovered J1. These were XTest gestures. Physical keyboard, macOS and Windows behavior unverified.

## Implementation review

Reviewer returned 63d09da9. Major Z1–2. Two Page keys in one frame used the final cursor anchor even when pointer movement separated them. Independent paused X11 delivery left the board stationary, separate presses moved it by 92 px. Twelve focused tests, ownership, modal exclusion, Last and cancellation passed.

Independent retest of c89d3e0d passed. Grouped and separate input moved the left edge from X 368 to 460 with pixel-identical canvas results. Pointer leave retained the anchor. Search focus and Zoom Last passed, as did 13 focused tests. Architect repeated Dual PCB and child via Projects with the same pixel counts and extents as above. Existing DC-023–027 cover adjacent navigation.

Grouped gates on c89d3e0d in target/retro/q06A passed. Pinned fmt, locked workspace build, all-target Clippy with warnings denied, 1168 tests passed, 20 ignored, desktop and MCP smoke, parity and Windows GNU compile check.

# 0165. Keep active pin functions distinct from displayed names

2026-12-25 · [M8J4](../specs/013-m08j4.md) · [Lettering](0164-symbol-lettering.md)

A library pin carries an ordered set of alternative names, electrical types and graphics. The placed component selects at most one electrical assignment per numbered pin. Use the same physical terminal and original connection anchor across assignments. Preserve hidden power identity separately from lettering. The schematic and print resolve an optional literal or set of checked names in definition order. Treat the slash as presentation only. Choosing which names to show cannot change the connection matrix or a PCB pad.

A library edit that removes an active or checked function needs explicit resolution before updating the project. Temporary literals belong to the occurrence and survive compatible updates. Keep library definitions in the strict symbol display extension. Store nonempty assignments, including plain-pin visibility or temporary names without alternatives, in required component option field 14. Earlier readers must fail before they can lose these changes. Continue reading earlier option fields and reject conflicting records.

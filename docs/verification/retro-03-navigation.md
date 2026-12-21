# R03c · Drawing navigation and command interruption

2026-12-21 · [Contract](../specs/retro-03-navigation.md) · b0d815b · Initial design 4688ac6b. Independent design review approved 4abcbc90 on recheck of D1–6. Implementation and independent desktop verification remain open.

## Design review

Independent inventory compared the tagged UI and editor sources with the [public references in the contract](../specs/retro-03-navigation.md). The proposed corrections in 4abcbc90 correspond to these findings in order.

| Finding | Risk in 4688ac6b | Required correction |
| --- | --- | --- |
| D1 major | Fit captions conflate PCB extents, presets and centered zoom unspecified | Exercise each editor menu, Home, scale and region operations. |
| D2 major | Timing alone can merge distinct drags or split one | Check boundaries, auto-pan lifecycle and independent pane history. |
| D3 major | First match can resolve the wrong unit | Resolve owner and root, test Messages and place next action at target. |
| D4 blocking | Pause could silently commit or lose work | Compare geometry and undo across the four tagged edit modes. |
| D5 major | Wheel alone misses existing settings | Check each control and carry actual tool effects into R03d, R05 and R06. |
| D6 minor | Delivery and processing conflated | Check mixed input and OS event delivery independently. |

[DC-023 through DC-027](../plans/deferred-capabilities.md) track adjacent goals from the navigation chapter, editor preferences and shortcuts. R03d retains filtered-only view bounds. See DC-001 through DC-003 for reset, transfer and shortcut authoring.

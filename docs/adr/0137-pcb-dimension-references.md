# 0137. Resolve PCB measurement references in the shared project

Accepted 2026-12-22 for [V07](../specs/retro-v07-profiles.md).

A plausible dimension on a fabrication drawing can become stale after moving the item being measured. The PCB document alone cannot locate a placed pad without the project footprint data. Persist optional owner and feature references with the native points, resolve them on complete project read and reconcile edits in the shared transaction before publishing the revised state. This also covers changes initiated outside the desktop. Independent free dimensions and legacy records require no lookup.

Use stable owner IDs. A feature index within a changing vertex list needs an unambiguous correspondence. Refuse ambiguous remapping. Require explicit resolution of a referenced deletion, with history covering the dependent changes. Keep the rendered points available to geometry consumers and CAM. Never infer an attachment just from coincident coordinates on reopen.

Persist extended primitive lists under required Board/Data field 18. A reader unaware of dependencies must refuse the document. Field 9 remains readable for earlier free dimensions and slots. Reject competing lists and extensions masquerading as legacy records. See [native files](../specs/native-files.md).

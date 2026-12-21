# Deferred capabilities

[Release audits](retrospective.md#scope-of-retrospective-fixes) · [Parity inventory](../parity/README.md) · Updated 2026-12-21

This is the running list of separate user goals found while auditing older releases. **Open** means the work remains to be reviewed or implemented. A release number assigns the first review of that capability. It makes no promise to ship new functionality in that version. Named milestones without versions are unscheduled.

Keep IDs stable. Add a row when design or implementation review uncovers a separate task. Link the evidence, describe the impact, name the owner and specify a check. On handoff, link the receiving plan. Keep completed rows with the reviewed revision and test evidence. At release reconciliation check every entry for that release and update this document. If the original workflow needs the fix, move it back into scope immediately and link its blocking requirement.

## Discovered during the 0.1.0 review

| ID | State | Capability and evidence | User impact | Owner | Closure check |
| --- | --- | --- | --- | --- | --- |
| DC-001 | Open | [Category and global defaults](retro-03-preferences.md) | Resetting many pages requires individual changes. | Preferences Portability | Reset one branch with unrelated changes pending. Verify Apply, Cancel and global reset after restart. |
| DC-002 | Open | [Preferences file transfer](retro-03-preferences.md) | Users cannot carry a setup to another workstation. | Preferences Portability | Export without credentials, load into a fresh profile and recover from a malformed import. |
| DC-003 | Open | [Shortcut customization](../parity/design-environment.md) ENV-004 | Users must use fixed bindings. | Shortcut Editor | Rebind an editor action, resolve a conflict, restart and restore defaults. |
| DC-004 | Open | [Auxiliary previews](../specs/retro-03-insight.md) IN2 | A drawing or library tab can lack a preview. | Navigation and Insight | Preview both inactive types without changing focus. Click through to the correct owner. |
| DC-005 | Open | [Connectivity Insight](../specs/retro-03-insight.md) IN5 | Users cannot inspect all related items through hover. | Navigation and Insight | Hover a multi-part symbol, child and net, then test on-demand activation and dismissal. |
| DC-006 | Open | [Hyperlink Insight](../specs/retro-03-insight.md) IN5 | Link targets cannot be inspected in place. | Navigation and Insight | Preview the URL of an annotation without opening the browser. |
| DC-007 | Open | [Navigation highlighting and graph](../specs/retro-03-insight.md) IN5 | Cross-sheet exploration lacks full graph and power inclusion controls. | Navigation and Insight | Toggle selecting, zoom and dim independently, include and exclude power parts, then clear. |
| DC-008 | Open | [Automatic numbering](../specs/retro-03-insight.md) IN4 | Project position cannot substitute for a sheet number. | Sheet Numbering | Reorder siblings, verify printed identifiers and independently displayed project positions. |
| DC-009 | Open | [Retarget one reused sheet](../specs/retro-02-save.md) D2 | A rename cannot fork just one channel. | 0.2.0 channels review, then Sheet Retargeting | Retarget one symbol and verify sibling identity, connectivity and reopen. |
| DC-010 | Open | [Whole-stack mirroring](../specs/retro-03-stackup.md) LS3 | Replicating half a board requires manual layer creation. | 0.5.0 LAY-002 | Mirror the whole stack both ways with new middle dielectric and distinct foil IDs. |
| DC-011 | Open | [Stack materials and grid](../specs/retro-03-stackup.md) LS2–3 | Labels alone cannot establish material compliance or surface treatment. | 0.5.0 LAY-002 | Reconcile library management, grid columns, visualization, compliance, roughness and finish against a saved stack. |
| DC-012 | Open | [Advanced construction](../specs/retro-03-stackup.md) | Single-layer, high-count, rigid-flex, substack, plane and printed electronics support varies. | 0.5.0 LAY-002 | Inventory each mode and verify construction, region assignment and saved outputs separately. |
| DC-013 | Open | [Via technologies and impedance](../specs/retro-03-stackup.md) | Engineering coverage beyond the editor tutorial is unproven. | 0.5.0 LAY-009 | Verify impedance profiles, span technologies, back drills and fabrication drill groups independently. |
| DC-014 | Open | [Stack templates and publication](../specs/retro-03-stackup.md) | No verified full interchange workflow. | 0.5.0 LAY-002 | Exercise template settings, local save/load and separately document an independent service disposition. |
| DC-015 | Open | [Library pin and symbol editing](../verification/retro-01-symbol-default.md) | Default symbol tests do not establish full authoring. | 0.3.0 authoring review | Edit pin orientation, graphics and text, transfer and verify placed parts. |
| DC-016 | Open | [Footprint primitives and transfer](../specs/retro-01-footprint-default.md) | Unsupported artwork may require another editor. | 0.3.0 authoring review | Inventory layer roles, edit geometry, transfer and compare placement on both faces. |
| DC-017 | Open | [Additional wizard pages](../verification/retro-01-footprint-default.md) | Metric examples cover only part of package generation. | 0.4.0 wizard review | Exercise each delivered family and units against dimensions, numbering and reopened geometry. |
| DC-018 | Open | [Library extraction and lifecycle](../specs/retro-02-free-parts.md) | Placing one part does not demonstrate library extraction or bulk updates. | 0.3.0 library review | Extract from a board and assess bulk update, source association and offline reuse. |
| DC-019 | Open | [Author schematic templates](../specs/retro-01-defaults.md) | Applying a template does not establish complete template authoring. | Schematic Template Authoring | Save As a reusable sheet and verify document parameters and special strings after reuse. |
| DC-020 | Open | [Output job reuse and publishing](../specs/retro-01-job-default.md) | Creating a default job leaves advanced reuse and managed delivery unverified. | Manufacturing Interchange follow-up | Reuse multiple jobs with named classes and verify each generator and destination against the 0.10.0 evidence. |

Earlier review notes also include resolved findings and untested environments. Neither is a deferred feature. For example the R02 overflow problem closed in [R03b](../verification/retro-03-windows.md). Original tasks including library search, wire editing, hierarchy, PCB text, BOM and actual manufacturing remain required under [R04–R15](retro-0.1.0.md#queue).

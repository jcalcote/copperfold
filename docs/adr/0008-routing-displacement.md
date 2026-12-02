# 0008 · Commit routed copper and displaced neighbors together

Accepted 2026-12-02.

Interactive sliding and new-route placement can displace copper on several nets. The shared Rust engine computes a candidate from the current project revision. The desktop renders its changes during the gesture, and the owner recomputes and commits the edit with the same rules on release or route completion. One undo restores the active copper and all affected neighbors. An unsuccessful search discards every intermediate displacement.

The initial solver preserves track identities, terminal positions and existing vias. Sliding advances in bounded increments so a large pointer jump can encounter intervening copper. Neighboring segments can displace further tracks. Limits on propagation and search work bound each attempt and can reject a geometrically possible route. This feature changes native track vertices using the existing document format. [UI specification](../specs/ui.md) · [Command contract](../specs/commands.md) · [Verification](../specs/workflow-matrix.md)

The 2026-12-02 component-drag extension uses the same preview and atomic edit principle. It repositions only the footprint and physically attached terminal tracks. The drag planner preserves copper connectivity and leaves vias and unrelated tracks fixed. The separate plain Move command and its existing callers keep their prior semantics. [W07-01](../specs/workflow-matrix.md#w07-01)

On 2026-12-02 the D1 and R1 drag exposed a distinction between placement and routing coordinates. The desktop resolves the chosen pickup point against the placement grid. The engine receives the resulting footprint origin and computes copper attachment in exact native coordinates from the active footprint. This preserves catalog pad pitch and lets interactive placement, CLI and MCP share one drag operation. [W07-02](../specs/workflow-matrix.md#w07-02)

On 2026-12-02, routing edits gained explicit junction and via targets. The owner derives branch contacts from native centerlines, net and layer. A branch landing inside a trunk keeps its existing track identity across edits. The local planner tries orthogonal and 45-degree connections, checks the moved objects against fixed copper, drills and the outline, and preserves existing physical contacts. Bounded search can reject a legal arrangement. The desktop and MCP use the same planner and transaction. The native file format is unchanged. [Routed editing evidence](../verification/routed-copper-edits/README.md)

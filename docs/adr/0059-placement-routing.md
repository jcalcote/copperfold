# 0059 · Compare placement and routing in the same revision

Accepted 2026-12-17

A legal component move can open one escape while blocking another. Reducing airwire length alone cannot establish routability. Keep the original layout as a control, permit only explicit movement groups and run identical routing settings on candidate boards. Prefer fewer opens, then the global router's existing length, bend and via cost. Preserve the original on ties. For placement alone use estimated pressure, crossings, length and access, and expose the uncertainty in the review.

A private trial uses the normal PCB model. Store movement permissions and distance limits in the job only. Named strategies may reuse the reservation switch. No component IDs persist in preferences. Save the accepted placement as ordinary component coordinates and rotations, with no file format change. Use the same revision-bound command for desktop and MCP. Recheck placement, group connectivity and DRC before replaying additions. Undo restores the previous geometry in one transaction.

The search costs up to three routing runs. Attached copper, placement locks, protected nets and unselected parts restrict the available choices. A rigid group with one immovable member stays fixed. Pin reassignment is a separate logical change requiring independent review. See [workflow and limitations](../specs/batch-routing.md#placement-and-routing).

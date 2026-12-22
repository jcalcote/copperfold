# 0143 · Separate routing intent from review state

2026-12-22 · [V14](../specs/retro-v14-guided.md) · extends [0054](0054-routing-planning.md).

A moving pad can change the preferred airwires without changing which node is a source. Store explicit pad roles on the net using stable pad IDs. Preserve existing From-To constraints and legacy explicit ordering. Recompute candidate edges over the current electrical groups. A topology choice guides connections. A separate physical routing audit would be needed to certify a topology.

Keep an empty allowed-layer list as the existing unrestricted default. Refuse the last individual deselection. Use the explicit protection bit to exclude the net. A guide's layer choice is transient and cannot expand the permitted set.

A revision alone cannot distinguish two previews on an unchanged board. Bind an interactive review to its inputs and require a fresh review when they change. Retain direct, independently validated MCP requests for clients that have never requested a trial or guided review on that connection. Never persist preview or worker state in the PCB. Batch jobs retain their own replay protocol.

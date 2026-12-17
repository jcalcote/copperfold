# 0060 · Separate interchangeability from physical optimization

Accepted 2026-12-17

Routing two devices can be much easier with a different pin assignment. A geometrically favorable assignment may change firmware, peripheral routing, voltage domains or the behavior of the assembled product. Electrical type alone cannot authorize a swap.

Keep default declarations in the project symbol library by symbol and pin UUID. A schematic occurrence can replace the complete declaration, including with an empty exclusion. Keep explicit optimization enablement on the PCB component. Preserve legacy manual swaps on unconfigured boards. New recommendations require both declared equivalence and affirmative PCB enablement. No provider data, equivalent-looking artwork or inferred MCU function grants permission.

Offer alternatives for one current component at a time. Compare open connections on a snapshot and require a separate reviewed command at that revision. A placement or routing trial must never silently change logical assignments. Use the existing paired binding transaction for pins and pairs and the pending gate swap / schematic update flow for subparts. The conservative gate matcher still requires existing structural equivalence in addition to sequence IDs.

Native records gain optional fields, with no changes to bytes for unconfigured designs. Symbol record 20 field 19 carries swap groups, schematic part options carry an optional override, and PCB component record 41 field 15 carries the explicit enable state. Treat configured project data as requiring a compatible reader. See [workflow and tradeoffs](../specs/pcb-signals.md#swap-groups-and-optimization).

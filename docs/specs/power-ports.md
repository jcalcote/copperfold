# Schematic power ports and ERC flags

Implemented 2026-12-15. Altium's public [schematic connectivity guide](https://www.altium.com/documentation/altium-designer/schematic/creating-circuit-connectivity) describes named power ports, the Place and context menus, style, orientation and repeated placement. Copperfold currently follows the global model with exact spelling. Strict hierarchical scoping and Altium's scope exceptions for explicit sheet ports remain open. The ERC flag is a KiCad interoperability choice.

## Place and edit

Choose **Place → Power Port** from the main or schematic context menu. Choose a ground, positive or negative rail, or **PWR_FLAG**. The hot end of the stem is the electrical anchor. Click a pin or wire, or place first and route with **Ctrl+W** to the anchor. **Space** rotates, **Shift+Space** reverses rotation, **Tab** pauses for Properties, and **Esc** finishes repeated placement. Double-click an existing symbol to change its style, rotation, name or coordinates. Enter commits a name. Use Save All to persist changes.

Ground, analog ground, chassis and earth initially use GND, AGND, CHASSIS and EARTH. Positive presets include +3V3, +5V, AVDD and DVDD. The negative preset is -5V. Names are editable independently of appearance. Use the identical name for the same supply on multiple sheets. Ground variants stay separate unless explicitly connected or given the same name. Names cannot be empty or contain leading or trailing whitespace or control characters.

For a legacy global net label, choose **Convert to Power Port** in Properties and select a style. This keeps the ID, name and anchor. Review ERC and the ECO after changes. Existing text provides no reliable indication of which labels used to be power symbols. No automatic migration or recovery of discarded flags occurs. Physical test points remain components.

## Electrical behavior

These are schematic objects with no package, pin binding, footprint or assembly item. A power port can change real pin connectivity and thus existing PCB nets through the normal ECO. A port with no physical pins creates no PCB item. Style and rotation alone have no electrical effect.

Enable **Project Options → Error Reporting → Nets without a driving source** to see the optional undriven-net warning. A flag marks only its compiled net as externally driven. Place one on a wire or visible pin. It supplies no voltage or current for simulation, creates no connection and suppresses no other check. A detached flag or one touching two distinct nets at a crossing gets a floating-anchor finding. Add a junction only when a connection is intended.

See the [MCP tools](mcp.md#power-ports-and-flags), [native representation](native-files.md), [import rules](kicad-project-import.md) and [decision](../adr/0026-power-ports.md).

## Caption and direction

At zero rotation, all ground styles extend downward from the connection and both positive and negative rails extend upward. This convention applies to existing symbols too. Explicit rotations remain relative to this orientation. Drag a port or flag by its glyph to move its anchor. Drag its text to move only the caption. Double-click the text and choose **Auto-position** in Properties to restore the default. Independent caption placement is a Copperfold extension to the documented power-port workflow.

## U01 revisions · 2026-12-22

[Public sources and contract](retro-u01-power.md) · [conversion decision](../adr/0129-power-port-conversion.md). The Active Bar offers VCC and GND and preset menus. While paused with Tab, Esc or Resume returns to placement. Space and Shift+Space rotate in opposite directions and X/Y mirror. During editing, Enter or a delayed second click starts inline naming when enabled. Escape cancels inline edits. With Always Drag enabled, Ctrl inverts connected dragging to a detached move. Hiding a name retains its electrical identity.

Conversion refuses a change in connectivity, including splitting case variants of an older global name. Resolve naming deliberately before retrying. A flag cannot be renamed or changed to a supply. KiCad import checks the definition and anchor of power symbols separately from their displayed value.

## Custom power symbols · 2026-12-25

[Import contract and source comparisons](013-m08k3.md) · [decision](../adr/0168-power-contacts.md). Select a converted symbol and open Properties. A dashed green outline surrounds the selected symbol and visible name. A red cross marks its electrical contact. The name remains a separate drag target. A teal ring identifies local scope on the sheet. Location shows the electrical contact. Rotation and mirror act about that point. Name edits rename an input supply. The eye changes visibility only. A flag retains its source Value for display and asserts drive only where it touches a net.

Choose a native style to substitute its marking. Select Custom to show the original artwork again. The swatch sets the inherited color. Explicit artwork and field colors override it. Text opacity survives palette substitution. The preview includes visible fields. Change caption size, emphasis, alignment and field coordinates separately. Press Enter to commit a typed height, width or coordinate in one edit. Escape discards the active numeric entry. Dragging Value creates a manual location override. Restore source location removes the override. Unlock in Location before moving, editing or deleting a locked symbol.

The bundled Ubuntu Light face substitutes for source fonts. Inspect line spacing and long text in boxes. Copperfold retains explicit line breaks and does not reproduce source font-dependent wrapping. Local rings and selection marks do not print.

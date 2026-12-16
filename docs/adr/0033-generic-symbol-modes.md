# 0033 · Separate generic symbol display from electrical identity

Accepted 2026-12-16

Altium documents [component display modes](https://www.altium.com/documentation/altium-designer/components-libraries/creating-schematic-symbol) in the graphical properties of a placed part. Use a per-instance Mode selector for generic families with alternate drawings. The inherited ANSI or IEC choice in Graphical Editing is a Copperfold extension. It preserves the former resistor preference. A collaborator with a different default sees their preferred drawing on inherited instances. Use explicit modes for identical presentation across machines.

Save the override in the schematic component options. Keep ratings, BOM grouping, simulation, package, symbol and pin IDs independent. Use the same drawing selection for preview, placement and display. Apply alternate artwork only to recognized native families with matching pin anchors. A custom copy takes the displayed graphics into a separate editable definition.

The two style names describe conventions used in this catalog. They imply no standards certification. Arbitrary alternate drawings for imported parts, alternate pin layouts and decomposing multi-unit packages are separate workflows.

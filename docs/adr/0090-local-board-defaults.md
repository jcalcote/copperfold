# 0090 · Reuse a board's physical configuration

Accepted 2026-12-21 · [R01d2b](../specs/retro-01-pcb-default.md)

The public Defaults menu offers PCB. The available references do not specify all the inherited settings. Choose a reviewed subset that a designer can apply before the first ECO. Preserve exact substrate geometry and the stack, mechanical holes, tenting and standalone restrictions. A polygon exclusion must keep its own layer and meaning. A source plane assigned to a net needs decisions about electrical intent, so reject that source until prepared for reuse.

Keep editor preferences and rules with the receiving project. Show exclusions in advance, even with an unpopulated board. Use a project template for a complete starting design. Retain the ordinary first-save workflow. Migrate existing Output Jobs under the same rules as a layer-stack edit and surface changed selections. Intentional partial plots remain useful. A fabrication release must detect incomplete copper coverage.

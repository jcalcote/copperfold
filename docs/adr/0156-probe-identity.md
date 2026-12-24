# 0156. Distinguish a measurement from its sensor and annotation

2026-12-24 · [S8](../specs/012-s08.md) · [S6](0154-simulation-scope.md)

A modeled pin can carry both a current and a power probe. Give each measurement a separate identity in the experiment. Share the zero-volt sensor when gathering data. A hidden sensor needed to calculate power must never make a disabled current appear in the wave list. Retain the earlier joint current and DC power interpretation when the saved setup has no explicit pin mode.

For DC, collect supplemental operating readings separately from requested outputs so a display toggle can reveal a reading without solving again. Outward current has the opposite sign from the inward pin sensor. Terminal power depends on the chosen voltage reference. A complete device total sums the signed terminal powers, including returns. A complex AC magnitude product is unsuitable for instantaneous power.

Names, colors and drawing offsets belong to the experiment. A style edit must leave the underlying electrical identity intact. Recheck an electrical attachment against the selected occurrence and circuit before presenting its measurement. No project source or physical component needs an edit to inspect a quantity.

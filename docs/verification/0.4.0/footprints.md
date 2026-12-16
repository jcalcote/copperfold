# Generic footprint review, 2026-12-16

Pairwise distances cannot detect reflection. The Rust test `top_view_stock_patterns_and_arrays_agree_on_pin_order` checks orientation separately.

Millimeters, top view. Span measures outermost pad **centers** along X and Y.
The comparison column gives the largest absolute difference among all corresponding
pad-pair distances, followed by the absolute drill difference against the named
KiCad footprint (local library). This allows a rotation or translation and does
not detect reflection. Pad dimensions are Copperfold's own. For pitch-only
families we checked contact count and spacing against the family definition.
Single test contacts have no pitch. These are nominal examples. Check the
actual package drawing, mounting orientation, lead diameter, pin assignment,
pad size, polarity and manufacturing tolerances before layout.

The short legend stroke identifies pad 1. For diodes and LEDs this is K.
The oscillator uses contiguous 1–4 for EN, GND, OUT and VCC, corresponding
to DIP sites 1, 7, 8 and 14. Its long side runs from EN to GND.
The generic library tests check pad separation and drill margins across all families.

|Pattern|Count|Span|Pad|Drill|Comparison|Δ spacing / drill|
|---|---:|---|---|---:|---|---|
|0402|2|1 × 0|0.55 × 0.6|0|R_0402_1005Metric|0.020 / 0.00|
|0603|2|1.7 × 0|0.9 × 0.8|0|R_0603_1608Metric|0.050 / 0.00|
|0805|2|2 × 0|1.15 × 1.4|0|R_0805_2012Metric|0.175 / 0.00|
|1206|2|3.1 × 0|1.4 × 1.8|0|R_1206_3216Metric|0.175 / 0.00|
|1210|2|3.1 × 0|1.4 × 2.7|0|R_1210_3225Metric|0.175 / 0.00|
|1812|2|4.5 × 0|1.6 × 3.4|0|C_1812_4532Metric|0.400 / 0.00|
|2010|2|4.9 × 0|1.7 × 2.8|0|R_2010_5025Metric|0.275 / 0.00|
|2512|2|6.1 × 0|1.9 × 3.4|0|R_2512_6332Metric|0.175 / 0.00|
|Axial10.16|2|10.16 × 0|1.7 × 1.7|0.9|10.16 pitch|—|
|Axial15.24|2|15.24 × 0|2.2 × 2.2|1.1|15.24 pitch|—|
|Axial20.32|2|20.32 × 0|2.2 × 2.2|1.1|20.32 pitch|—|
|Axial7.62|2|7.62 × 0|1.7 × 1.7|0.9|7.62 pitch|—|
|DIP14|14|7.62 × 15.24|1.65 × 1.65|0.85|DIP-14_W7.62mm|0.000 / 0.05|
|DIP14Osc|4|7.62 × 15.24|1.8 × 1.8|0.9|Oscillator_DIP-14|0.000 / 0.10|
|DIP4|4|7.62 × 2.54|1.65 × 1.65|0.85|DIP-4_W7.62mm|0.000 / 0.05|
|DIP6|6|7.62 × 5.08|1.65 × 1.65|0.85|DIP-6_W7.62mm|0.000 / 0.05|
|DIP8|8|7.62 × 7.62|1.65 × 1.65|0.85|DIP-8_W7.62mm|0.000 / 0.05|
|DO35|2|7.62 × 0|1.6 × 1.6|0.8|D_DO-35_SOD27_P7.62mm_Horizontal|0.000 / 0.00|
|DO41|2|10.16 × 0|2 × 2|1.1|D_DO-41_SOD81_P10.16mm_Horizontal|0.000 / 0.00|
|Grid4|4|5.08 × 2.54|1.8 × 1.8|1|5.08 × 2.54 grid|—|
|Grid6|6|5.08 × 5.08|1.8 × 1.8|1|5.08 × 2.54 grid|—|
|HC49|2|4.88 × 0|1.7 × 1.7|0.9|Crystal_HC49-U_Vertical|0.000 / 0.10|
|Inline3|3|2.54 × 0|1.02 × 1.65|0.7|TO-92_Inline|0.000 / 0.05|
|Radial10|2|10 × 0|1.7 × 1.7|0.9|10.0 pitch|—|
|Radial15|2|15 × 0|2.2 × 2.2|1.1|15.0 pitch|—|
|Radial2.5|2|2.5 × 0|1.7 × 1.7|0.9|2.5 pitch|—|
|Radial2.54|2|2.54 × 0|1.7 × 1.7|0.9|2.54 pitch|—|
|Radial5|2|5 × 0|1.7 × 1.7|0.9|5.0 pitch|—|
|Radial7.5|2|7.5 × 0|1.7 × 1.7|0.9|7.5 pitch|—|
|Row10|10|22.86 × 0|1.75 × 1.75|1|PinHeader_1x10_P2.54mm_Vertical|0.000 / 0.00|
|Row12|12|27.94 × 0|1.75 × 1.75|1|PinHeader_1x12_P2.54mm_Vertical|0.000 / 0.00|
|Row16|16|38.1 × 0|1.75 × 1.75|1|PinHeader_1x16_P2.54mm_Vertical|0.000 / 0.00|
|Row2|2|2.54 × 0|1.75 × 1.75|1|PinHeader_1x02_P2.54mm_Vertical|0.000 / 0.00|
|Row20|20|48.26 × 0|1.75 × 1.75|1|PinHeader_1x20_P2.54mm_Vertical|0.000 / 0.00|
|Row3|3|5.08 × 0|1.75 × 1.75|1|PinHeader_1x03_P2.54mm_Vertical|0.000 / 0.00|
|Row4|4|7.62 × 0|1.75 × 1.75|1|PinHeader_1x04_P2.54mm_Vertical|0.000 / 0.00|
|Row5|5|10.16 × 0|1.75 × 1.75|1|PinHeader_1x05_P2.54mm_Vertical|0.000 / 0.00|
|Row5x3|3|10.16 × 0|2.2 × 2.2|1.1|5.08 pitch|—|
|Row5x4|4|15.24 × 0|2.2 × 2.2|1.1|5.08 pitch|—|
|Row5x5|5|20.32 × 0|2.2 × 2.2|1.1|5.08 pitch|—|
|Row6|6|12.7 × 0|1.75 × 1.75|1|PinHeader_1x06_P2.54mm_Vertical|0.000 / 0.00|
|Row7|7|15.24 × 0|1.75 × 1.75|1|PinHeader_1x07_P2.54mm_Vertical|0.000 / 0.00|
|Row8|8|17.78 × 0|1.75 × 1.75|1|PinHeader_1x08_P2.54mm_Vertical|0.000 / 0.00|
|Row9|9|20.32 × 0|1.75 × 1.75|1|PinHeader_1x09_P2.54mm_Vertical|0.000 / 0.00|
|SMA|2|4.2 × 0|2.2 × 2|0|D_SMA|0.200 / 0.00|
|SMB|2|4.3 × 0|2.3 × 2.5|0|D_SMB|0.000 / 0.00|
|SOD123|2|3.3 × 0|1.2 × 1.2|0|D_SOD-123|0.000 / 0.00|
|SOD323|2|2.1 × 0|0.9 × 0.8|0|D_SOD-323|0.000 / 0.00|
|SOIC14|14|5.4 × 7.62|1.6 × 0.65|0|SOIC-14_3.9x8.7mm_P1.27mm|0.450 / 0.00|
|SOIC8|8|5.4 × 3.81|1.6 × 0.65|0|SOIC-8_3.9x4.9mm_P1.27mm|0.450 / 0.00|
|SOT23|3|2.2 × 1.9|1.2 × 0.6|0|SOT-23|0.294 / 0.00|
|SOT23-5|5|2.2 × 1.9|1.2 × 0.6|0|SOT-23-5|0.075 / 0.00|
|TO220|3|5.08 × 0|1.9 × 2.5|1.2|TO-220-3_Vertical|0.000 / 0.10|
|Terminal2|2|5.08 × 0|2.8 × 2.8|1.35|5.08 pitch|—|
|Terminal3|3|10.16 × 0|2.8 × 2.8|1.35|5.08 pitch|—|
|Terminal4|4|15.24 × 0|2.8 × 2.8|1.35|5.08 pitch|—|
|Terminal5|5|20.32 × 0|2.8 × 2.8|1.35|5.08 pitch|—|
|Terminal6|6|25.4 × 0|2.8 × 2.8|1.35|5.08 pitch|—|
|Terminal8|8|35.56 × 0|2.8 × 2.8|1.35|5.08 pitch|—|
|TestHole|1|0 × 0|1.8 × 1.8|1|Test contact|—|
|TestPad|1|0 × 0|1.8 × 1.8|0|Test contact|—|

# KiCad library import baseline

On 2026-12-10, Copperfold exercised the KiCad 10.0.6 libraries installed on Fedora. The sampler walked 223 symbol libraries and picked up to two distinct base symbols per library in a deterministic hash order. Each candidate needed an assigned footprint, supplied directly or by its parent. The 26 libraries without assigned footprints included power symbols and generic connectors.

| Outcome | Parts |
| --- | ---: |
| Native preview, project import and save succeeded | 52 |
| Native preview rejected the package | 321 |
| Referenced footprint absent from the installation | 1 |
| Total sampled from 197 libraries | 374 |

The sample referenced 246 distinct footprints. Each attempt kept the upstream symbol and its inheritance chain together and used the installed footprint file. Each successful preview went through the normal CLI import and save on a fresh copy of routed Power IO. The run used local files only. It measures paired 2D import compatibility. Standalone symbol downloads, STEP content, placement, visual fidelity and fabrication equivalence need separate checks.

### First reported failures

| Reason | Parts |
| --- | ---: |
| Unsupported hidden pin | 147 |
| Symbol circle | 36 |
| Open-collector pin | 34 |
| Pad `remove_unused_layers` setting | 32 |
| Symbol text | 20 |
| Paste-only pad | 13 |

Each count is the first failure encountered per device. Fixing an early failure may reveal another. Hidden-pin and electrical-role failures need connectivity tests. Circles and text are the largest measured schematic drawing gaps. Keep malformed input and genuinely unsupported geometry distinguishable from safe metadata.

### Reproduce

From the repository root with KiCad libraries installed:

```sh
cargo build --locked -p copperfold
python3 scripts/check_kicad_corpus.py --report /tmp/copperfold-kicad-corpus.jsonl
```

Use `--kicad` to specify a different installation and `--per-library` to change the sample size. The per-device report names the library, symbol, footprint, stage and diagnostic. Compare reports from the same KiCad version and sample size to identify regressions or recovered devices.

### After the symbol geometry changes · 2026-12-10

Reran the same 374 orderable parts on Linux with KiCad 10.0.6. **62 imported and saved**, 311 stopped during preview and one had no installed footprint. All 52 baseline successes still imported. Eight additional imports had previously stopped on a symbol circle, including the SN74LVC2G14DBV inverter and MMBTA44 transistor. Two had previously stopped on body text, the GD65232PW and P8X32A-Q44. The five previous foreground-polyline failures now reach later checks or report a concave fill. The count measures complete part imports; a symbol can pass conversion and still have an unsupported footprint.

### Formatted text and concave fills · 2026-12-10

The same 374-part sample produced **64 saved imports**, 309 preview rejections and one missing footprint. All 62 previous successes remained. DSP56301 passed after adding bold annotations. The EE2-4.5NUH relay passed after preserving its retraced contact stems separately from their triangular fills. AD630ARZ passed the subscript that previously blocked it, then reached an unsupported open-collector pin. Two audio jacks now reach an unsupported footprint drawing layer, and the M2GL090T-FG484 reaches a hidden pin.

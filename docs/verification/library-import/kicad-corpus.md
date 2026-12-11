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

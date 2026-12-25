# Exact-name migration fixtures

These are disposable Copperfold designs. Pair comes from the case-only control in [the 0.13 audit](../../scripts/audit_kicad_013.py). Dual extends [the four-layer project](../kicad_rules/) with two repeated parent paths. [The test builder](../../crates/eda-engine/tests/kicad_names.rs) creates the matching project settings, scoped rule, slash variant and path collision in temporary directories.

KiCad CLI 10.0.6 XML checked 2026-12-24. Pair separates Data (R1.1) and DATA (R2.2). Dual separates /Data (D1.A, D2.A) and /DATA (D3.A, D4.A). VCC connects all four cathodes. XML can render two distinct /A/B networks with exactly the same text. Check pin identities.

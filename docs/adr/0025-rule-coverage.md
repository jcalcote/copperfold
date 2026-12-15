# 0025 · Audit rule coverage against a dated reference

Accepted 2026-12-14

A passing board can leave entire rule families untested. An Altium constraint can affect several operations, while a single Copperfold diagnostic can cover parts of several constraints.

Maintain a [dated reference inventory](../specs/rule-coverage.md) separately from the engine registry. Classify each entry by supported scope and link every engine identifier to a live scenario. The desktop uses the shared registry. Exercise defects, repairs, thresholds and object combinations in the engine. Keep historical fixtures stable so fixes cannot erase failing examples.

Linux CI checks inventory drift offline. Review public documentation at release time and whenever the relevant workflow changes. A human must still evaluate changes in semantics, applicability, defaults and test quality. A clean result applies only to checks run with the current project settings.

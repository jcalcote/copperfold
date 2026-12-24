# 0153. Separate model terminals from physical pad identities

Accepted 2026-12-24 · [S5 G1–G4](../specs/012-s05.md) · [Candidate assets](0019-simulation-assets.md) · [Per-channel approval](0020-simulation-channels.md)

A SPICE terminal's position in a declaration says nothing about the package pad number. A diode may list A before K and use pad 2 for A. Generating a symbol in terminal order and carrying an old footprint forward could produce a circuit that simulates correctly and is assembled backwards.

A generated model symbol or simulation generic therefore has a distinct virtual role. It participates in schematic editing and simulation. Its numbered terminals never authorize physical placement. Retain supplier identity for review. Keep virtual devices out of assembly and PCB synchronization and block manufacturing release while unresolved. Physical replacement must preserve the intended electrical connections and require a new check of model correspondence. Existing physical parts remain physical even when their footprint is missing.

Keep the editable extraction data with the model candidate. The original CSV or online graph may disappear. A later reviewer needs the points, units, operating conditions, exclusions and source citation to reproduce the estimate. Distinguish the evidence for the recorded curve from the model's untested characteristics. A change to generated source breaks its link to the fit unless the data still reproduce it. Never infer engineering approval from the residual, the identity of a tool caller or successful solver execution.

The price is a replacement step before manufacturing and a larger model snapshot. Designers can still use the ordinary physical symbol and attach a reviewed model directly.

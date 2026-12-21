# 0093 · Separate footprint authoring views from manufactured geometry

Accepted 2026-12-21 · [R01d2e](../specs/retro-01-footprint-default.md)

A local PCB library can contain many different footprints. Changing which one is selected must not change what another designer receives from a template.

Store a designated library profile and separate view settings on footprints. The first blank seeds the default. For multiple footprints use explicit promotion. Match typed mechanical definitions within single or paired classes, preserving top and bottom and rejecting incompatible numbers. A template contributes only settings. Use the same reviewed input for manual and wizard creation. Existing project parts retain their own settings.

Isolate external library drafts from project session writes. Save a standalone copy outside an owning project before editing its library independently. A view change may dirty a footprint library but cannot move pads, change the physical board stack or alter fabrication artwork. Definition-only roles remain identified in the UI.

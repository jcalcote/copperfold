# 0132 · Resolve inherited drawing modes at direct print time

Accepted 2026-12-22 · [ADR 0033](0033-generic-symbol-modes.md) · [U07](../specs/retro-u07-artwork.md)

The personal ANSI or IEC preference can differ between collaborators. Direct schematic print and its PDF export should match the active desktop. Resolve inherited styles on the private print snapshot when opening the dialog, without editing the project, shared definitions or Undo stack.

Output jobs and unattended publication keep a deterministic ANSI fallback. Set explicit modes when distributing a project that requires the same graphical presentation on all systems. Eligibility requires stock geometry and matching pin records. An edited drawing takes precedence over a template.

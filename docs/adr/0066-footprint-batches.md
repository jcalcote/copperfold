# 0066 · Generate footprint batches as one project change

Accepted 2026-12-18

The [Altium PCB library workflow](https://www.altium.com/documentation/altium-designer/components-libraries/file-based-libraries/pcb) supports multi-file footprint generation. Copperfold already owns the destination library and has a versioned physical recipe and single-package generator.

Use versioned CSV templates and carry their contents across the session boundary. Never reopen an input path at commit time. Expand densities before calling the ordinary package generator. Recheck against the current project under the engine revision guard. Keep matching IDs, preserve attached STEP overrides and block incompatible geometry or name collisions. Reject invalid batches before modifying the library. This trades partial success for a single predictable undo and repeatable reruns.

Generated variants use the existing native representation. No CSV dependency remains in the project. KiCad footprint data continues through its own importer and does not encode Copperfold's batch inputs. See [P4](../specs/parametric-packaging.md#footprints-batch-generator--p4).

# 0065 · Generate package solids from the project recipe

Accepted 2026-12-18

A land pattern, its mechanical preview and an exported assembly must agree on the mounting plane and terminal positions. Saving a separate mutable model alongside every generated recipe would create two sources of dimensions.

Keep the optional generation settings on the physical footprint revision. Derive closed faceted solids in local millimetres for preview, board inspection and STEP. Apply the board transformation once, at assembly. Preserve the simple envelope when generation is off. An explicit linked STEP takes precedence until removed. Freeze the STEP on conversion to a custom part so it can leave the generator.

This keeps projects portable and allows drawing a footprint without a 3D model. It also means changes to the generator can affect regenerated shapes. Preserve these dimensional contracts and test older recipes before revising geometry. Users needing an immutable exchange model can save the STEP. See [P3](../specs/parametric-packaging.md#generated-package-bodies--p3).

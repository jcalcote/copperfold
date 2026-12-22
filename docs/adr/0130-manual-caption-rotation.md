# 0130 · Distinguish authored orientation from legacy upright text

Accepted 2026-12-22. Qualifies [0027](0027-schematic-captions.md). [U02 sources and contract](../specs/retro-u02-captions.md).

An existing project can contain a manual offset on a rotated component with no authored baseline. Treating that absence as a local rotation of zero would rotate the text on first open. Keep an absent angle upright in sheet space. Continue to compute automatic placement from the owner. A new manual edit captures the displayed center and baseline in the owner's local axes. Apply the owner's transformation to both when drawing, picking and publishing. A reflection changes baseline direction while the glyphs remain readable. Reset clears the offset and the angle together. No migration on open.

Keep each placed gate's graphical fields independent of shared component data. An editor selection of just a caption must never give a destructive command an implicit selection of the owner. A graphical transaction updates placement without renaming a component or moving its electrical anchors.

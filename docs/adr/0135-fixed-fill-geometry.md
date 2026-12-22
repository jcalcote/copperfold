# 0135. Retain the four physical corners of a rotated fill

Accepted 2026-12-22. Extends [0042](0042-fixed-copper.md) for [V05](../specs/retro-v05-fixed-pattern.md).

A diagonal pair alone cannot distinguish rectangles of different orientations. Store the four ordered native points in the existing required shape record and derive dimensions and angle from them. A two-point request still creates an axis-aligned rectangle. Preserve the fill kind so selection and editing retain the rectangle constraint. Reject folds, skew and inconsistent diagonals beyond integer rounding. Slide an edge along the normal to its stationary opposite edge. Reusing a previously rounded short edge as a direction amplified error during resizing.

Existing axis-aligned records remain readable. Older validators can refuse rotated fills. Flattening to a bounding box would add copper. Checks, mechanical meshes and plots must consume the same corners.

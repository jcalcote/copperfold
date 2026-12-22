# 0134 · Validate package marks against the mapped terminal

Accepted 2026-12-22. [U09](../specs/retro-u09-guides.md) extends [manual marks](0133-manual-terminal-marks.md) to [package artwork](0035-footprint-artwork.md).

Use the first populated electrical pad for an explicitly chosen positive or negative sign. Resolve the pad number through the generic symbol before accepting the mark. Refuse a conflict with a known + or − pin. A footprint in isolation has no reliable electrical semantics. The browser simulator therefore requires a later mapping check in Copperfold. Unspecified polarity stays the designer’s responsibility.

Choose a clear direction for the requested indicator outside the combined envelope. If enclosed, require a different pattern or an explicit decision to use no mark. Retain stored project definitions, films and prior terminal positions on read. Changing the generated artwork creates a distinct definition and requires review and ECO for existing placements.

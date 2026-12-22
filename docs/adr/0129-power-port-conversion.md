# 0129 · Preserve electrical membership when converting a supply label

Accepted 2026-12-22. Extends [0026](0026-power-ports.md) and [0120](0120-native-schematic-connectivity.md). [U01 references](../specs/retro-u01-power.md).

The first typed power symbol for a name can introduce exact-case matching in an older design. Converting VCC when a legacy global vcc belongs to the same net could silently split that net. Conversion is a presentation operation. Compare the compiled groups before accepting it, using persistent drawing and physical pin identities. Reject membership changes and ambiguous attachment without a partial update. Keep explicit rewiring or renaming separate so a designer can review the electrical change.

Retain the existing name, anchor and label identity. Stock bar appearance, reflection and name visibility are presentation fields. A hidden caption still names a supply. A flag never becomes a supply by editing these fields. Preserve the project’s existing identifier mode, including imported designs. Hierarchical power localization remains DC-063.

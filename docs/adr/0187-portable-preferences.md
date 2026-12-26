# 0187 · Portable desktop preferences

2026-12-26 · Accepted · [Requirements](../specs/014-m02.md)

Designers want to move their editing setup between workstations without moving credentials, identity, local paths or previous projects. Copperfold's live settings evolve with the application and contain workstation-specific state. The launcher also exposes a smaller set of controls than an open project.

Use a versioned .cfprefs snapshot with explicit field ownership and portable allowlist. New application settings require deliberate review before becoming portable. Loading validates the entire snapshot before staging changes. Apply or OK remains the persistence boundary. Page, category and global reset operate on the visible host's supported settings, independent of temporary search results.

This preserves the familiar local Save and Load workflow from [Altium Preferences](https://www.altium.com/documentation/altium-designer/preferences) with an independent file format. It adds versioning and validation work, and requires separate configuration of machine-specific paths on a new workstation.

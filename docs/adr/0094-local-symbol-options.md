# 0094 · Seed symbol authoring options without transferring devices

Accepted 2026-12-21 · [R01d2f](../specs/retro-01-symbol-default.md)

Altium's Defaults menu shows Symbol. Its public documentation explains library settings but does not specify which objects a default transfers.

Store General options once per standalone library. Seed them from the reviewed selection at creation. A later preference change does not modify an open library. Project components have independent authoring snapshots because combined project authoring uses a shared project library, often containing existing supplier data. Treat option edits as display changes separate from electrical revisions. Keep distances in native units across display unit switches.

A Symbol default carries no devices, paths, solutions or electrical attributes. Hidden pin inspection requires the library option and a separate transient component control. Neither changes a placed schematic or net assignment. Keep this mapping provisional until stronger public evidence is available.

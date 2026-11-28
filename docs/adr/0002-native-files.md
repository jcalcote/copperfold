# ADR 0002: Native project files and per-document save

**Date:** 2026-11-28  
**Status:** Accepted direction; record details proposed in linked specification

## Decision

The Altium Designer clone owns its native format: a UTF-8 text project manifest, separate CFB binary schematic/PCB/library documents, and a text output job. Document streams use a main schematic record stream and PCB object-kind groups, but bytes and version numbers are project-owned. Save replaces one changed document at a time and retains prior local versions. Save All is sequential, with an intent marker to aid diagnosis, not a whole-project atomic transaction. Released schema changes are migrated at release boundaries. See [native file and recovery contract](../specs/native-files.md).

## Reason and consequences

Separate documents and Altium-like stream organization support the familiar project workflow while allowing the model to grow without inventing a new public schema version after each intra-release edit. A power loss can leave documents at different saved revisions. Recovery therefore reports revisions, pending ECO differences, and retained versions; it never silently asserts a coherent older set exists. Native bytes alone do not establish Altium file compatibility. Altium import/export remains a later, separately measured capability. [Altium saving behavior](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

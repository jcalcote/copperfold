# ADR 0002: Native project files and per-document save

**Date:** 2026-11-28  
**Status:** Accepted direction; record details proposed in linked specification

## Decision

The Altium Designer clone owns its native format: a UTF-8 text project manifest, separate CFB binary schematic/PCB/library documents, and a text output job. Document streams use a main schematic record stream and PCB object-kind groups, but bytes and version numbers are project-owned. Save replaces one changed document at a time and retains prior local versions. Save All is sequential, with an intent marker to aid diagnosis, not a whole-project atomic transaction. Released schema changes are migrated at release boundaries. See [native file and recovery contract](../specs/native-files.md).

## Reason and consequences

Separate documents and Altium-like stream organization support the familiar project workflow while allowing the model to grow without inventing a new public schema version after each intra-release edit. A power loss can leave documents at different saved revisions. Recovery therefore reports revisions, pending ECO differences, and retained versions; it never silently asserts a coherent older set exists. Native bytes alone do not establish Altium file compatibility. Altium import/export remains a later, separately measured capability. [Altium saving behavior](https://www.altium.com/documentation/altium-designer/saving-projects-documents)

## Mechanical hole records, 2026-11-30

The PCB owns each standalone round non-plated hole as a board-space center, diameter and persistent ID. This models a bare mounting hole independently of a component, net or copper land. Boards without such holes retain their previous bytes. Older readers reject the required hole record so they cannot silently remove drilling instructions on save. Altium documents separate files by plating class. The first slice implements that output choice for round holes. [Native record](../specs/native-files.md) · [Altium fabrication data](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/output-jobs/fabrication-data)

## Manual reconstruction after an interrupted Save All, 2026-12-01

Present the observed document states, then let the user choose a separate verified copy of the prior project. Use the intent’s prior hashes and retained per-document versions. An unavailable prior file produces a named diagnostic. This project-specific recovery action preserves the interrupted working set while the user evaluates the result. Altium documents individual local-history backups and user-initiated reversion in Storage Manager. [Native recovery contract](../specs/native-files.md) · [Altium Local History](https://www.altium.com/documentation/altium-designer/preferences/data-management)

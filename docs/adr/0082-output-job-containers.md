# 0082. Separate output configuration from folder membership

Accepted 2026-12-20 · [M2](../specs/output-containers.md) · [Publishing](0076-drawing-publication.md)

A designer can produce the same plot for more than one recipient without configuring it twice. Keep independent named jobs with stable identities. Within a job, store generator settings once and assign ordered links to each folder. Snapshot the chosen folder and project revision for generation. Another folder's validation result cannot authorize this release.

One local .edaoutjob owns the save and undo boundary for these jobs. This substitutes for multiple Altium project files and avoids introducing several partial saves during a selection change. Preserve existing projects as a single implicit job until edited. Distinguish the outer document identity from the logical job in output evidence.

Use a portable relative folder below the chosen root and keep non-replacing output generation. Restrict names instead of silently rewriting them. This also keeps the same job usable when moved to another computer. The editor may propose a new revision directory on repeat. Release review must show the actual destination.

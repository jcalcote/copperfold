# 0170 · Embed original schematic image files

Accepted 2026-12-25 · [M8K5](../specs/013-m08k5.md)

Source directories and temporary downloads may disappear after migration. Store the original image in the sheet with its own instance identity, density evidence, frame, aspect choice and orientation. Browse replaces the content explicitly. Copperfold always embeds the image. It does not refresh from a linked external file. The Properties panel makes this difference visible.

Keep drawing order stable across transforms and save. Use the same fitted or stretched rectangle in the editor and the published page. Validate bounded image content before use. Ordinary project reads return metadata and a content digest. Older readers must reject an image-bearing sheet to prevent losing pictures on save.

This increases sheet and history size. [Current limits and encoding](../specs/native-files.md#embedded-sheet-images--2026-12-25) apply even when images are reused. Original bytes may include metadata, so check the file before sharing a project.

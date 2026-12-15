# 0027 · Keep schematic captions with their owners

Accepted 2026-12-15

[Direct parameter dragging](../specs/schematic-symbol-rendering.md#moving-schematic-text) needs an independent position per visible instance. A multipart component may show its shared value on several gates in different locations.

Store each manual text center in the local axes of the placed component or power symbol. Convert sheet coordinates once in the engine for desktop and MCP. The renderer transforms centers with their owners and keeps glyphs upright. Removing the offset restores automatic layout. This leaves electrical identities and library definitions untouched. Older editors that ignore the optional keys may discard manual placement on save.

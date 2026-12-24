# 0152. Identify native files with Copperfold extensions

2026-12-23 · [N1](../specs/011-names.md) · [Native files](../specs/native-files.md)

A generic eda prefix makes it difficult to tell which program owns a design file. Starting in 0.11.0, generate cf-prefixed extensions for all 17 native file types. The project remains a text manifest pointing to separate documents. Keep the same on-disk formats and internal identifiers.

Recognize both spellings of a type on input. Retain paths exactly on normal save, including in mixed projects. Never repair a missing reference by trying a file with the other extension. A design can contain both files with different content. Avoid a bulk migration that would disrupt references, external scripts and Git history. Tools that discover files by extension should include both families.

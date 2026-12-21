# 0085 · Create local starters in a fresh folder

Accepted 2026-12-20 · [R01a](../specs/retro-01-create.md)

A failed first save could leave a half-created project and prevent retry. Cleanup by expected filename could erase data written by someone else. The initial starter contains a fixed, flat set of documents. Render them with the native encoders in a private sibling directory. Create files exclusively, check that the staged project loads and publish with an operation that refuses an existing destination. On failure remove only recognized intact files. Report residual data for inspection. Git initialization and session startup can fail independently after publication. Retain the saved project and tell the user where to find it.

This decision concerns first creation. Existing projects keep independent document saves, history and the save intent journal. The initial publication requires filesystem support for an exclusive directory move. It does not promise power-loss durability or protection against a hostile process modifying the staging directory concurrently.

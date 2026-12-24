# 0151. Preserve native bytes when saving a reversed edit

2026-12-23 · [U1](../specs/011-undo.md) · [Git integration](0021-project-git.md)

A project session tracks changes for concurrency and a native file records a persisted revision. Using a new persisted revision after fully reversing a saved edit can leave a Git change with no design difference.

For project sheets and PCBs, reuse a known equivalent native version from the session when it is safe to do so. This includes the original container representation. Keep live concurrency checks independent. Retain ordinary external change checks, history and save recovery. If equivalence is uncertain, write normally. Do not query Git for replacement bytes, filter its status, stage files or discard changes. The session can begin with important uncommitted work.

A restored native revision can be older than the version it replaces. Never infer event order from that number alone. Historical files and their integrity checks remain unchanged.

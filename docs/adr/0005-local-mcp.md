# ADR 0005: Local MCP bridge to the owner

**Date:** 2026-11-28  
**Status:** Accepted direction; tool schemas proposed in linked specification

## Decision

Provide built-in local MCP over stdio. It attaches to the sole project owner through authenticated same-user IPC. When no owner exists, an agent may request visible or background opening. Tool schemas adapt the [shared command contract](../specs/commands.md); MCP does not maintain another writable model. See [MCP](../specs/mcp.md) and [session](../specs/session.md).

## Reason and consequences

An agent can discover IDs, query state, edit a visible project, or run a project without a window using the same rules as the desktop. The adapter must preserve revision, validation, progress, and error fields. It adds process lifecycle and cross-platform IPC testing but no network listener in the first slice. [Official Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk)

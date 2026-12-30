---
type: reference
title: Selected conversations and MCP
description: Save only an approved exchange and retrieve saved knowledge across hosts.
status: active
tags: [agents, omp, pi, mcp, privacy]
sources:
  - repo://adapters/README.md#L1-L33
  - repo://adapters/package.json#L1-L22
  - repo://crates/cli/src/mcp.rs#L7-L22
  - repo://docs/knowledge.md#L78-L90
---

# Selected conversations and MCP

[Wiki index](../index.md) · [Knowledge API](knowledge.md)

The extension can see the current branch **when asked**. MCP can read the saved library, not the host's active conversation. Neither requires automatic transcript collection.

## Save in OMP, read in Pi

Start with the [quickstart](../quickstart.md). In the same shell, from the repository root, with the hosts installed:

```sh
export KNOWLEDGE_BIN="$(command -v knowledge)"
export KNOWLEDGE_LIBRARY="$LIB"
export KNOWLEDGE_PROFILE=personal
omp -e ./adapters/omp/index.ts
```

1. After a non-sensitive exchange, enter `/knowledge-capture latest`. Inspect the preview. Redact inside `text` values only. Cancel to discard, or submit and confirm to write.
2. Copy `conversation_id` and exit OMP. Run `pi -e ./adapters/pi/index.ts` with the same environment. Enter `/knowledge-read CONVERSATION_ID` with the returned ID. This displays the saved content locally, not in a model prompt.
3. If the entry isn't found, compare the absolute library paths. The profile identifies an origin; it doesn't select a library.

`branch` selects the active ancestry, not siblings. `range` includes both endpoint entries; optional byte offsets must land on UTF-8 boundaries and the end offset is exclusive. For uncertain ancestry, use [manual selection](../../adapters/README.md#manual-selection) rather than inventing parent IDs.

## Read-only tool access

Configure the MCP host to launch `knowledge --library /absolute/path/to/library mcp` over stdio. Its tools are `knowledge_read`, `knowledge_history`, `knowledge_search`, `knowledge_resolve` and `knowledge_connections`. Restart to change libraries. Read-only does not mean private: connect only a host trusted to read the selected library. If an upgrade is required, [back up first](../operations/recovery.md), then migrate via the normal local CLI.

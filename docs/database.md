# Database

Living draft · [Architecture](architecture.md)

## Current: durable library

SQLite is the Rust kernel’s source of truth. A stable object ID identifies the object across edits; a revision ID identifies a saved version. Writes check the expected version before advancing the current revision. Live lookups of merged concepts resolve to the survivor, but a historical lookup can still retrieve the original object at its original revision. References that pin a revision must not silently follow the current pointer.

FTS5 is a rebuildable search index over projected titles, bodies, and aliases, not the source of note content. The kernel updates the search entry in the same transaction as the edit. See the [knowledge kernel](../openwiki/architecture/kernel.md) for transaction and identity semantics.

Attachments are library assets backed up alongside the database, including assets referenced only by historical revisions. For recovery, use the supported backup operation rather than copying the live SQLite file. Restore into a new, nonexistent directory and inspect it before switching clients. Restore validates the database and assets before publication. JSONL export is for interchange, not a replacement for an operational snapshot; Markdown export is read-only. See the [recovery runbook](../openwiki/operations/recovery.md) for commands and failure handling.

## Proposed: native Mac workspace

Keep local workspace state—open tabs, pane layout, and cursor position—separate from durable knowledge. It can point to library objects by stable ID, but resetting it must not modify notes, revision history, or attachments. Swift should use the Rust boundary for library reads and writes rather than opening SQLite directly. Any unsaved edit must be treated as user content, not disposable layout state.

Rich-text and Vim editing must operate on the same document without a lossy conversion. Switching modes without editing must preserve the document and must not create a revision. A Vim edit must retain untouched structure, formatting, links, and attachment references; a mode switch or save must never silently flatten unsupported content to plain text or Markdown. Save actual changes through the kernel’s existing revision checks.

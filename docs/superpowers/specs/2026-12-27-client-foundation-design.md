# Client foundation and offline recall

## Ownership

The Mac library remains authoritative. Rust owns validation, identity, revision history, graph traversal, search, board persistence and synchronization rules. Android owns its existing capture library and outbound queue plus a separate, replaceable, read-only projection of one paired Mac. Neither UI opens SQLite directly. No frontend framework choice, browser extension, two-way editing or semantic retrieval in this pass.

## Client boundary

Use one versioned Rust client contract with typed requests, stable IDs, bounded pages and structured errors, exercised through a Mac host and Android UniFFI. Reuse kernel operations, not a second implementation of search or a CLI subprocess. Expose library identity and commit sequence for refresh and cursor invalidation. Reads pin one snapshot. Writes carry a request ID and version precondition; conflicts require a refresh, never a silent overwrite. Keep persistence separate from UI state such as selection, scroll position and draft gestures.

A board stores placements and visual lines independently from the referenced knowledge. Editing one note updates every placement. Moving, removing or restoring a placement cannot change citations. Promoting a line to a semantic assertion requires explicit confirmation. Preserve boards in backup and interchange.

## Offline mirror

A Mac owner explicitly enables outbound library access for a paired device. Existing capture-only credentials do not automatically grant it. Use authenticated, pinned transport and check authorization for each transfer. Include all visible saved text, notes, captured conversations, source locators, relationships, relevant evidence and attachment descriptors. Exclude trash, hidden descendants, secrets, operational receipts and attachment bytes. Never transmit a raw SQLite backup. Historical citations retain their original revision IDs. A missing attachment is not reported as available offline.

Bootstrap once, then transfer incremental changes and deletions. Compare content digests of stable projection records from one Mac snapshot with the phone's committed inventory. Bind each delta to the expected base and target, verify library identity, sequence, format, checksums and references, then publish transactionally. Reject rollback or library substitution. A canceled, corrupt or out-of-space refresh leaves the previous mirror readable and outbound captures untouched. Purge removed records and stale search entries on successful replacement. Fetch individual attachments on demand only when authorized and still visible; verify size and digest before publishing. Remove cached files no longer referenced. Unpair locally clears the mirror and its media, not local captures. Remote revocation stops new requests but cannot erase an offline copy.

## Acceptance

- Measure repeatable search, graph, first-page and refresh workloads against a generated library with mixed notes, conversations, sources and high-degree nodes. Report corpus, timings and storage; do not assume fixture performance extrapolates to a personal library.
- Race independent clients editing one version; verify one winner, a conflict and safe retry after lost response. Interrupt writes, migration and mirror publication, reopen, check integrity, then compare search, evidence and IDs after rebuild and restore.
- Exercise the same recall cases on Mac and the offline Android mirror, including historical citations, deletion, stale cursors, unsupported versions, denied writes, wrong pairing, interrupted refresh and missing media. Verify attachment download and revocation separately.
- Exercise board edit, move, remove, restore, promotion and export/import without a UI. Validate actual Android bindings and Mac client entry points. Report any untested physical-device behavior separately.

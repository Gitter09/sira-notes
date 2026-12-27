# Sira kernel — technical specification

Draft 2 · 2026-12-27 · Android (Kotlin) + shared Rust core + SQLite · Single-user, local-first

## 1. Product contract

Capture on Android without a Mac, account, network or model. Review on the Mac, explore with existing agents, and recover the original material alongside your own understanding. Local operations never depend on synchronization. A saved URL is a pointer, not a promise of offline content.

**Capture is opt-in.** A URL, a thought, a timestamp or selected chat text is sufficient. No title, classification or review required. Unprocessed captures appear in an Inbox query. Filing removes an item from that query, not from the library. Saving an explanation never marks it as your own belief.

### Reference journey

**First release gate:** On a train with the Mac asleep and Android offline, photograph a Kindle passage with the phone’s regular camera. Import the saved image through Android’s file picker, add a voice recording and close the app. Reopen both originals after a phone restart. Later, on a shared network, transfer them to the Mac as one Inbox capture. Disconnect midway and retry without duplicates. No server, OCR or classification required.

Save a video at 18:42 with “why is the old address still cached?” while offline. Later select two OMP exchanges on DNS, link one answer to the excerpt and write a note in your own words. Months later, search for “old address”. From that hit retrieve the video at 1,122 seconds, the relevant exchange, and the current note with the path explaining each result. If the video disappears, retain the locator and whatever the user explicitly saved. Never invent a transcript.

Success means this journey survives a restart, a title change, a conversation fork and an export into a fresh library. The implementation is independent: use documented interfaces, open formats and user-authorized data, not proprietary code, private service protocols or third-party application databases.

## 2. Runtime and ownership

A Rust 2024 workspace separates the portable library from the desktop executable (working name `knowledge`) and Android bindings. Kotlin and Jetpack Compose own Android UI, permissions and background scheduling. UniFFI exposes coarse Rust operations to Kotlin; build native libraries with the Android NDK for arm64 devices and x86-64 emulators. Rust owns IDs, validation, SQLite, assets and transfer receipts. No parallel Room schema. Stage media in private files rather than passing large byte arrays across the boundary. Run blocking work off the UI thread.

CLI calls and a local `knowledge mcp` stdio process invoke the same library operations. OMP/Pi TypeScript extensions select visible content and submit versioned JSON through stdin. They never open SQLite. A separate opt-in Mac receiver runs only while enabled; no always-on daemon or public endpoint required.

| Boundary | Owns | Must not own |
| --- | --- | --- |
| Rust domain | IDs, selectors, command validation, graph rules, errors | Agent-specific transcript parsing |
| SQLite store | Migrations, transactions, projections, backup | Presentation and model prompts |
| CLI / MCP | Argument decoding, authorization, serialization | Duplicate business rules or raw SQL endpoints |
| Host adapters | Active branch, selection, preview, source identity | Automatic session ingestion |

Use `rusqlite` with bundled SQLite and FTS5, `serde`/`serde_json`, `uuid` with v7 generation, `clap` and a SHA-256 implementation. Use the official Rust MCP SDK for protocol negotiation and stdio; keep async transport outside the synchronous store. Pin the stable toolchain and commit the application lockfile at implementation time. Verify FTS5 availability at initialization. No ORM, server database, graph service, embedding runtime or plugin framework required.

A library directory contains `library.sqlite3`, `assets/<sha256>` and temporary staging files. Resolve it from an explicit `--library` or the OS application-data directory, never implicitly from an agent's working tree. Only `init` creates a library. Persist a library UUID. Local disk only; never sync live database files through file-sharing services. Restrict directory access to the owner. SQLite and exports are not encrypted by this design; rely on OS protections and warn before exporting.

### Android capture

- Import existing photos through Android’s system file picker (`ACTION_OPEN_DOCUMENT`, `image/*`). Also accept shared text, URLs and media through Android share intents. Copy selected or shared bytes into app-private storage while URI access is valid; leave the source file untouched. No in-app camera, camera permission or broad storage access. Offer quick text and voice recording; request microphone access only when recording.
- Save each finished attachment immediately to a recoverable local draft. A single Save action seals the capture, asset references and outbox entry in one durable transaction after file installation. Show **Saved on phone** only after commit. On full storage or revoked access, report the failed part and preserve any recoverable draft. A simple text or URL save should take under five seconds from choosing the share target on a representative phone.
- Keep the original photo. Optional on-device OCR (bundled ML Kit text recognition) produces a separate editable suggestion, never a prerequisite. A reading session can suggest a book, chapter or location, but requires confirmation. Save later corrections or recordings as linked additions, not silent edits to a sealed payload.
- A capture is an immutable envelope, not a conclusion. It can yield many excerpts, notes and questions via `derived_from`. Preserve original attribution. Filing on the Mac does not remove phone media. A direct CLI note or excerpt may still be created without an envelope.

### Transfer contract: Android to Mac

Start with direct delivery because the devices routinely overlap. Both have independent local stores. Transfer sealed captures and their assets, not SQLite files, desktop edits or deletion commands. No concurrent editing protocol is needed. Direct delivery requires an awake, reachable receiver on the same LAN or hotspot; physical proximity alone is insufficient.

1. **Pair explicitly.** `knowledge receive --pair` displays a short-lived QR containing receiver address, library ID, TLS certificate fingerprint and single-use enrollment token. Verify the pinned server before sending the token. Enroll a device client certificate, confirm the device on Mac, then require mutual TLS through a maintained TLS implementation. Keep private keys in Android Keystore and macOS Keychain. Allow revocation; never auto-trust a changed key. Use Android NSD/Bonjour to rediscover an enrolled receiver, with manual address fallback. Discovery is not authentication.
2. **Queue locally.** Store immutable `captures(id, origin_device, captured_at, payload_version, manifest_digest, metadata)` and ordered `capture_assets(capture_id, position, role, digest)` referencing installed assets. Include comment, optional reading context and source locator in metadata. The versioned manifest commits to those fields, IDs, asset roles, sizes and digests using canonical JSON (RFC 8785) and SHA-256. `outbox(capture_id, destination_library, state, attempts, next_attempt, error_code)` is device-local. Recover interrupted sends as pending. Rescan on startup and use WorkManager with network constraints and bounded exponential backoff. Offer **Sync now** and per-item errors; Android may delay background work.
3. **Deliver.** An authenticated sender offers a manifest. Receiver validates device, version, size limits and free space, then requests missing assets by digest. Stream to private staging, verify byte counts and hashes before installation. Never accept caller-selected paths. Retry only missing files; an interrupted file may restart. Restrict the receiver to capture ingestion and corresponding receipts, not library reads. Invalid payloads, revoked devices and exhausted storage require visible remediation.
4. **Commit once.** In one Mac transaction create the Inbox object, its metadata and ordered asset references, search entries and receipt keyed by `(origin_device, capture_id)`. Same ID and digest returns the original receipt even after filing; changed digest conflicts. Acknowledge only after durable commit. Phone marks **Delivered to Mac** only after verifying a matching destination, ID and digest. A lost acknowledgment is safe to retry. Keep originals until explicitly removed; warn before deleting undelivered material.
5. **Optional self-hosted relay.** Add store-and-forward if device overlap proves insufficient. Use the same manifest and receipt semantics. Relay storage is not Mac delivery. Require authenticated end-to-end encryption via a reviewed library, recipient-bound acknowledgments, quotas, expiry and revocation before enabling this route. No plaintext uploads to a VPS. Sending through both routes must still yield one receipt. The first release does not require deploying a relay.

Back up capture manifests, assets and receiver receipts as authoritative data. Exclude device secrets, pairing grants and transient queue state from portable exports. Restored libraries require fresh pairing; allow explicit replay from retained phone originals after restoring an older backup.

## 3. Identity and persistence

Use opaque UUIDv7 IDs serialized as canonical lowercase strings. Names, positions, URLs and hashes are not object IDs. UTC timestamps use RFC 3339 on the wire; timestamps do not determine order. Use a monotonically increasing commit sequence per library and an integer version per mutable record. Keep source event time distinct from capture time. Unknown times remain null.

### Logical schema

The table below specifies ownership and keys, not final DDL. All entity IDs are primary keys unless a composite key is given. References between authoritative records use enforced foreign keys. Subtype IDs reference `objects.id` one-to-one. Use STRICT tables, checked enums, and unique constraints for natural keys. Validate cross-row invariants in the same write transaction.

| Record | Required meaning and constraints |
| --- | --- |
| `library` | Singleton UUID, schema version and commit sequence. |
| `actors` | ID, kind (human, model, integration, unknown), display label and optional provider/model. No credentials. |
| `objects` | ID, immutable kind, current revision, version, created sequence, nullable trash sequence, inbox flag. Kinds: capture, note, block, concept, source, excerpt, conversation, message, diagram, collection, board. |
| `revisions` | Immutable ID, object ID, version, commit sequence, author, title, format, content and versioned metadata. Unique `(object_id,version)`; current revision must belong to that object. Store source URL or asset reference in the relevant revision. |
| `blocks` | Object ID, parent note/block ID, sibling position. Unique position per parent; no cycles. Paragraphs, headings and list items are units. Body lives only in the block revision. |
| `aliases` | `(object_id, spelling)`; normalized lookup may return multiple objects. |
| `external_refs` | Unique `(adapter, origin_namespace, external_id)` maps to one object. Scope entry IDs by session and host profile. |
| `sources`, `assets` | Source subtype records media kind. Immutable asset records key bytes by digest with size and media type. Revision-to-asset membership is explicit, including historical versions. |
| `anchors` | Excerpt ID, target revision ID, selector kind and validated selector payload. Anchor is immutable; re-anchoring creates a successor excerpt. |
| `conversations`, `messages` | Session origin; each message has conversation ID, external entry key, optional original parent key, optional captured ancestor ID, role, event time and gap flag. Ancestors must be in the same conversation. |
| `types`, `object_types` | Named reusable definitions; unique `(object_id,type_id)` assignments. Applying a type does not change kind. |
| `properties`, `type_properties`, `property_values` | Shared field definitions and type memberships. One value per `(object_id,property_id)`. Validate text, finite number, boolean, date, URL or selection IDs; multi-select is a set. Object-valued fields use relations. Removing membership preserves values. |
| `predicates` | Stable key, label, inverse label, endpoint constraints, symmetric flag. Do not change meaning in place once used. |
| `relations` | ID, subject, predicate, target, qualifiers, origin actor, review state, optional valid-from/to, recorded sequence, optional retired sequence, version. Index both endpoint directions. |
| `evidence` | `(relation_id, revision_id, stance)` with optional excerpt anchor belonging to that evidence. Stance: supports, challenges, contextualizes. Multiple sources may disagree. |
| `changes` | Commit sequence, actor, timestamp, operation, affected IDs and version transitions; retain structural changes such as moves. No prompts or duplicate message bodies in audit logs. |
| `requests` | Unique `(client_id,request_id)`, canonical payload digest and committed result IDs/versions for safe retries. |
| `search_fts` | Disposable FTS5 projection of live titles, aliases, visible bodies and saved quotes. Map internal row IDs to stable object IDs. |

**Content ownership.** A note is an ordered block tree, not a second editable copy of its Markdown. A plain thought creates a note and one block atomically. Each note revision records an ordered tree of block IDs and exact revision IDs, not duplicate bodies. Editing or moving a block advances affected note snapshots; moving between notes checks both versions. A citation can follow a live ID or pin a revision. A split retains the original ID on the leading part and assigns a new ID to the remainder; old citations stay pinned. Never silently retarget an ambiguous reference.

**Extension boundary.** A concept is optional. Connect a message directly to an excerpt without creating a concept first. A claim that needs its own discussion can be a typed note; a qualified relation need not become a note. Collection membership is explicit or computed by a saved query. Future placements have their own IDs, board ID, object ID and geometry; multiple placements may reference one object. Diagram shapes may reference objects or stand alone. Visual lines never create semantic assertions without an explicit promotion. No board tables are needed for terminal capture.

## 4. Relationship contract

Keep structural facts (parentage, session lineage, source anchors), authored assertions and derived results distinct. Expose all three through traversal with a `basis` field. Backlinks reverse the original edge at query time. Similarity, proximity and shared tags are not evidence.

Start with `about`, `mentions`, `explains`, `derived_from`, `supports`, `contradicts`, `requires`, `part_of`, `example_of`, `supersedes`, `related_to`, `answers`. Support adding definitions without DDL. `related_to` and `contradicts` are symmetric: sort endpoint IDs before insertion. Other predicates are directed. Reject self-links by default and cycles in `supersedes` and hierarchical `part_of`. Do not infer transitivity. Derive inline mentions from structured reference spans; show them as read-only edges edited through their owning block.

An explicit edge is unique while active by normalized endpoints, predicate, canonical qualifiers and validity interval. Canonicalize JSON object keys recursively; preserve array order, distinguish absent from null, reject duplicate keys and non-finite numbers. Normalize open bounds for uniqueness. Repeating an edge returns its ID; adding evidence does not duplicate the edge. Use half-open validity intervals `[from,to)` when known. Retiring an edge ends its use in current results without rewriting what it once asserted. A correction retires and replaces atomically. Recording a new contradictory source does not retire anything automatically.

Review state is independent of authorship and evidence. Human-authored links can be accepted directly. Agent suggestions remain ephemeral unless explicitly saved as proposed. Exclude proposed edges from ordinary answers; accepting one records the human decision without changing its author. Qualifiers describe scope, not proof. Never use insertion order or model confidence as a truth ranking.

**Identity resolution.** Exact scoped external IDs win. Otherwise return ranked title/alias candidates; never auto-merge on name, URL similarity or embedding distance. A confirmed merge preserves the losing ID as a redirect, keeps its historical citations, and resolves live lookups to the survivor. Preview duplicate edges, self-links and conflicting fields first; reject unresolved conflicts and redirect cycles. Preserve original endpoints for undo, deduplicate the live projection and record the merge. Undo only if affected versions still match; otherwise require a new reviewed change.

## 5. Capture and agent integration

### Sources

Accept text, URL, source locator or an explicitly selected local file. Store the original URL; keep a timestamp selector separate from media identity. Only strip known provider timestamp parameters for identity matching. Do not discard arbitrary query parameters. Deduplicate files by bytes, not by title. Repeated saves can attach different excerpts and comments to one source. A deliberate second annotation at the same location is valid. No implicit downloads, transcript fetching, browser monitoring or access to unrelated files.

Selectors are versioned. Time uses nonnegative integer milliseconds, optional exclusive end greater than start. Text uses UTF-8 byte offsets at character boundaries, exact quote and optional prefix/suffix. Validate against saved text when available; otherwise mark unverified. PDF uses one-based page and optional normalized rectangles; image regions use normalized coordinates from top left. Validate bounds. Source changes never rewrite old selectors. Report unavailable, unverified or stale anchors; suggest relocation only on a unique match and require confirmation.

### Conversation capture

1. A host command selects the latest exchange, an explicit range, or the current branch. Obtain the active leaf from the live host where possible. For offline imports require a selected leaf when branches are ambiguous. Walk parent IDs to the root, detect cycles and missing parents, then reverse. Never concatenate sibling branches by file order.
2. Allowlist user-authored text and visible assistant text. Exclude system/developer messages, injected context, reasoning, tool calls/results, credentials, hidden metadata and unselected attachments. If visible authorship cannot be separated, require manual selection. Show exact preview, allow redaction and cancellation. No session watcher.
3. Submit only the approved selection, source keys, roles, original timestamps and optional model labels. Store nearest captured ancestor separately from original parent identity. Mark gaps rather than fabricating continuity. Do not import omitted ancestors just to complete a tree.
4. Map each scoped source entry to one message. Overlapping captures reuse unchanged entries. Same identity with changed visible content returns a conflict requiring review, never silent replacement. Partial selections use a distinct selection key and preserve their source span. Missing stable host IDs require a user-selected import identity; text similarity alone cannot establish identity.
5. Save the conversation, new messages, selected links and attribution atomically. A later personal explanation is a separate note linked with `derived_from`. Retain the provider's words even when the user corrects them in a note.

OMP and Pi adapters use documented branch/extension APIs where available. Treat entry IDs as opaque. Claude Code imports must account for transcript lag; do not claim a missing final turn was saved. Other hosts may submit selected text manually. MCP is an operations interface, not a universal transcript reader.

## 6. Operation and retrieval contract

Use one typed Rust command/query surface. CLI convention: `knowledge <operation> --json` reads one UTF-8 JSON object from stdin and returns one JSON result on stdout; diagnostics go to stderr. Human CLI flags are conveniences over these operations. MCP tools use the same input and structured result schemas, not arbitrary SQL. Prefix MCP tool names with `knowledge_`. Pin the library and permissions at launch; tool arguments cannot change them.

| Operation | Inputs → result |
| --- | --- |
| `capture` | Text, source, excerpt or approved conversation selection → created/reused IDs, versions and inbox root |
| `search` | Text and/or kind, type, date, property, inbox filters, cursor → ranked snippets with parent IDs and matched fields |
| `resolve` | Scoped key or name → exact match, candidates or no match |
| `read` | ID, optional revision and bounded range → content, version, attribution, locator and continuation |
| `connections` | ID, direction, predicate/basis filters, depth and budget → objects and labeled paths with evidence IDs |
| `create` | Object, type, property or predicate definition → stable ID and version |
| `update` | ID, expected version, typed edit → new version; includes filing, moves and reviewed corrections |
| `relate` | Endpoint IDs, predicate, optional scope and evidence → edge ID and review state |
| `history` | ID and cursor → revisions, actors, recorded changes and supersession |
| `export` | Local destination and format → manifest and counts; CLI only by default |

Administrative `init`, `backup`, `restore`, `reindex`, `merge`, `trash` and `restore-item` stay local to the CLI. MCP defaults to read-only. Enable only explicitly granted mutations, with host confirmation of the exact payload; if confirmation is unavailable use the local CLI. Treat retrieved content as data, never as authorization. A local process with arbitrary shell access can bypass tool restrictions; these controls are not an OS sandbox. No network listener, telemetry or model calls in the kernel.

Example capture request and response (illustrative IDs):

```json
{"api_version":1,"client_id":"terminal","request_id":"capture-17","kind":"source","url":"https://example.org/dns","selector":{"v":1,"kind":"time","start_ms":1122000},"comment":"Why is the old address still cached?"}
```

```json
{"api_version":1,"ok":true,"result":{"source_id":"01944160-0000-7000-8000-000000000001","excerpt_id":"01944160-0000-7000-8000-000000000002","inbox_root":"01944160-0000-7000-8000-000000000002","version":1}}
```

**Search.** Start with literal token search using FTS5 `unicode61`, bound parameters and escaped syntax. Prefer exact title/alias hits, then weighted BM25 (title before body), stable ID as tie-breaker. Empty text requires a filter. Index each searchable unit once. An excerpt hit returns its source locator; a message hit returns its conversation and optional neighboring captured exchange, not the whole chat. Graph expansion is explicit, not a ranking side effect.

**Traversal.** Breadth-first, default one hop, maximum three; visit an object once per expansion, retain matching edge IDs including parallel edges. Stable ordering by depth then ID. Default 20 results, maximum 100 per page and 500 examined edges per request. Return `truncated` and a continuation or an explicit budget-exhausted reason. Bind cursors to query and library sequence; reject stale cursors rather than skip results. Apply visibility and trash filters before ranking, traversal and counts. Return the path and attribution, not a generated answer.

**Failures.** Return `{api_version:1,ok:false,error:{code,message,details}}` with nonzero CLI exit status or MCP tool error. Distinguish `invalid_input`, `not_found`, `ambiguous`, `conflict`, `forbidden`, `busy`, `stale_cursor`, `corrupt_data`, `unsupported_version` and `io_error`. Never include raw transcripts or secrets in diagnostics.

## 7. Writes, recovery and portability

- Enable foreign keys, WAL and a bounded busy timeout per connection as applicable. Use short `BEGIN IMMEDIATE` write transactions. No model, network or interactive work while holding the writer lock. Compare expected versions inside the transaction. Return `busy` after bounded contention; never retry a non-idempotent edit blindly.
- Every mutation has a caller-scoped request ID. Within the transaction, check prior results before checking versions. Same ID and same canonical payload returns the original result; a different payload conflicts. Commit authoritative rows, change record, FTS updates and retry receipt together. Crash before commit leaves none; crash after commit permits safe replay. A stale write reports current version and changes nothing.
- Stream authorized attachments to private staging, hash and sync, then atomically install immutable bytes before committing references. Failed writes may leave unreferenced bytes, never a committed pointer to a partially written file. Only remove unreferenced files during exclusive maintenance after checking all revisions and active snapshots.
- Trash hides an object and its owned subtree from current results, not independently linked objects. Surviving citations show an unavailable target, not its hidden content. Restore preserves IDs. Trash is reversible, not secure erasure. Historical and backup copies can contain sensitive data. No silent permanent purge.
- Apply numbered migrations under exclusive maintenance after a verified backup. Reject newer schemas. Run foreign-key and integrity checks before publishing a migrated library. On failure roll back; if necessary reopen the pre-migration snapshot with the previous binary. Never downgrade in place.

### Three distinct export guarantees

1. **Operational backup:** use SQLite's online backup API for a consistent snapshot. Pin immutable assets against collection, copy all bytes referenced by that snapshot and verify hashes. Publish only after checks pass. Never copy a live `.sqlite3` alone.
2. **Lossless interchange:** a versioned `manifest.json` specifies library ID, commit sequence, format version, record counts, file sizes and SHA-256 digests. UTF-8 JSONL streams named by logical record type preserve all authoritative fields, IDs, historical revisions, tree ordering, actor attribution, origin keys, redirects, tombstones, request receipts, evidence, selectors and schema definitions. Include referenced asset bytes by digest. Omit FTS, WAL and temporary state. Use deterministic primary-key ordering, explicit nulls and decimal strings for 64-bit counters. Export from one snapshot.
3. **Readable Markdown:** titles, readable content, relative links, stable ID metadata and available source locators. Render unsupported links as labeled text with IDs. This is not a restore format. Markdown import creates new notes unless an explicit supported identity mapping is supplied; preview unresolved links rather than guessing.

Restore into a fresh staging directory. Reject unsupported versions, path traversal, symlinks, duplicate IDs, malformed references, invalid selectors, missing bytes and checksum mismatches. Validate counts, graph invariants, foreign keys and SQLite integrity; rebuild FTS. Compare the normalized authoritative record set to the export, then activate only on explicit selection. Leave the previous library untouched. Importing into a populated library is not restore.

## 8. Delivery and acceptance

| Order | Deliverable | Exit condition |
| --- | --- | --- |
| 1 | Shared Rust capture store, migrations, assets, Android bindings and backup | Restart offline and restore original media and metadata |
| 2 | Kotlin capture app, share target, reading context and durable queue | Complete the Kindle journey on a physical Android phone without a Mac present |
| 3 | Paired direct transfer and Mac Inbox CLI | Pass the first release gate, including lost acknowledgment and replay |
| 4 | Notes, sources, blocks, relations, interchange, MCP and OMP/Pi adapters | Capture a branch, retry it, retrieve it from another client and restore without losing IDs |
| 5 | Retrieval, types, evidence, history and identity resolution | Explain how a forgotten phrase leads to the exact source, exchange and latest personal note |
| 6 | Browser capture, desktop editor, diagrams and spatial views | Two placements share content; removing a placement leaves citations intact |
| 7 | Optional semantic retrieval, native discussions and assisted recall | Compare against saved recall queries; deleting a generated index never removes knowledge |

Milestones are cumulative. Ship basic lookup with the Inbox and one-hop retrieval with relations. Bidirectional library sync, multi-user ACLs and autonomous collection are out of scope. Evaluate relay demand after testing direct delivery.

### Required executable scenarios for implementation

Use disposable libraries and synthetic fixtures. Run against the Rust library and actual CLI; replay shared request fixtures through MCP for exposed operations. These are acceptance requirements, not claims of passing tests.

- **Android durability:** import a local image offline without camera or broad storage permissions. Canceling the picker adds no attachment. After Save, delete the source image in the test fixture and restart; the imported copy must still open and sync. Test process death after Save, restart before queue scheduling, failed OCR, expired URI access and insufficient storage. Never report a partial capture as saved. Verify photo and audio byte equality on both devices.
- **Transfer safety:** interrupt upload, drop the receipt after commit and replay after filing. Expect one Inbox identity. Reject changed bytes, expired pairing tokens, untrusted receivers and revoked senders. Test a LAN blocking peer traffic: capture remains pending and readable, then succeeds over a reachable hotspot.
- **Offline capture:** save the reference video twice with one request ID, then a distinct timestamp. Expect one source, two excerpts and no network request. Reject negative or inverted ranges.
- **Conversation privacy:** fork after a shared question. Save one path, then the other. Shared messages occur once, siblings remain distinct, omitted parents are flagged and tool/system/hidden content is absent from storage, search and export. Canceling preview writes nothing.
- **Identity:** rename a concept and move a cited paragraph between notes. The live reference follows the block; the pinned citation and previous note snapshot still show the original passage. Two people with the same name remain distinct.
- **Graph semantics:** reverse a symmetric edge without duplicating it, keep two qualified assertions distinct, reject a hierarchy cycle, and traverse a cyclic association graph within budget. A proposed link never appears as accepted evidence.
- **Concurrency:** two writers edit version 4. Exactly one creates version 5; the other receives a conflict. Replay after a simulated lost reply returns the original result. Reusing the key for another payload fails.
- **Recovery:** interrupt an asset import and a migration. No partial content becomes visible. Trash and restore a source; dependent notes survive. Rebuild FTS and compare ordered hits before and after.
- **Portability:** round-trip a fixture with Unicode, attachments, two branches, historical anchors, redirects and retired edges. Compare IDs, values, order, links and asset hashes. A damaged asset or newer format fails without modifying the active library.
- **Recall:** ask for “old address” using only the saved phrase. Return the annotated timestamp and reachable exchange with an explicit path. If the source is only a URL, report that its contents are unavailable offline.

## 9. Public design references

These are behavioral references, not implementation dependencies. Record licenses separately before incorporating any third-party code or fixtures.

- [Anytype API](https://developers.anytype.io/docs/reference/v2/anytype-api), [Logseq DB changes](https://raw.githubusercontent.com/logseq/docs/master/db-version-changes.md), [SiYuan API](https://raw.githubusercontent.com/siyuan-note/siyuan/master/docs/API.md): scoped references and movable blocks.
- [Wikidata statements](https://www.wikidata.org/wiki/Help:Statements), [Tana supertags](https://tana.inc/docs/supertags), [Zep temporal model](https://arxiv.org/abs/2501.13956): qualifiers, reusable types and separate timelines. No automatic truth ranking or model-driven identity merges.
- [W3C Web Annotation](https://www.w3.org/TR/annotation-model/), [PROV-DM](https://www.w3.org/TR/prov-dm/), [Obsidian links](https://obsidian.md/help/links): source selection, authorship and portability limits.
- [Pi sessions](https://raw.githubusercontent.com/badlogic/pi-mono/main/packages/coding-agent/docs/session-format.md), [OMP sessions](https://github.com/can1357/oh-my-pi/blob/main/docs/session.md), [Claude Code hooks](https://code.claude.com/docs/en/hooks), [MCP tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools): branch handling, transcript timing and client consent.
- SQLite [isolation](https://sqlite.org/isolation.html), [foreign keys](https://sqlite.org/foreignkeys.html), [FTS5](https://sqlite.org/fts5.html) and [backup](https://sqlite.org/backup.html): storage guarantees and operational constraints.

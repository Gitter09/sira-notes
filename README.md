# Sira · सिरा

**Pick up the thread.** Sira is a local-first learning library for Android and Mac. Save a passage, a voice note or part of a conversation. When you remember a few words weeks later, search for them and follow the links back to the original source.

Suppose you remember asking why a computer still used the *old address*. In Sira’s [retrieval example](crates/kernel/tests/recall.rs), those two words lead to a video at **18:42**, the answer about DNS caching and a note whose title has since changed. You can still see which revision supported the answer.

## What works today

- **Android:** capture text, shared links, photos and audio offline. Send queued captures to a paired Mac. Optionally search a read-only copy of the Mac library and fetch attachments on demand.
- **Mac:** use the `knowledge` CLI to review captures, write notes, connect evidence, search, back up and export. A Swift client exercises board persistence. There is no desktop GUI yet.
- **Agents:** preview and save selected OMP or Pi exchanges. A read-only MCP server exposes saved knowledge, not active conversations.

Sira is in development. Start with sample data. [Test results and limitations](openwiki/project/status-and-evidence.md) distinguish hardware checks from synthetic workloads.

## Try it on macOS

Install the Xcode command-line tools, Rust via rustup and OpenSSL development files. The repository pins its Rust toolchain. From the repository root:

```sh
cargo build --locked -p knowledge
export PATH="$PWD/target/debug:$PATH"
LIB="$(mktemp -d)/library"
knowledge --library "$LIB" init
printf '%s\n' '{"client_id":"demo","request_id":"one","kind":"note","title":"DNS","text":"Why is the old address still cached?"}' | knowledge --library "$LIB" create --json
printf '%s\n' '{"text":"old address"}' | knowledge --library "$LIB" search --json
```

Look for the match under `result.items`. This is a temporary library. For real use, choose a private, persistent directory and [make a backup](openwiki/operations/recovery.md). Keep using the original path if you already have a library.

## How your data moves

The Rust kernel manages SQLite records and separate attachment files. The phone keeps its own originals. Pairing authorizes uploads, including pending captures. **Enabling the mirror separately shares the entire visible text library**, including saved conversations. Revocation stops future access but cannot erase a disconnected device.

No cloud account is required. Keep libraries, backups and exports outside the checkout. JSONL plus assets supports migration; Markdown is for reading. Exports are not encrypted.

## Developer guide

| Task | Start here |
| --- | --- |
| Understand the codebase | [OpenWiki](openwiki/index.md) · [Repository map](openwiki/project/repository-map.md) |
| Build Android and pair a device | [Device runbook](openwiki/operations/devices.md) |
| Integrate Swift or Kotlin | [Native contracts](openwiki/reference/clients.md) · [CLI examples](docs/knowledge.md) |
| Configure OMP, Pi or MCP | [Agent guide](openwiki/reference/agents.md) |
| Run focused checks | [Verification](openwiki/operations/verification.md) |

## License

Copyright © 2026 Gitter09. Sira’s original source is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`), without warranty. Third-party components retain their own terms. The Android build uses Google ML Kit for text recognition; review its redistribution terms before distributing compiled apps.

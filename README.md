# Sira · सिरा

**Pick up the thread.** Sira is a local-first learning library for Android and Mac. Save a passage, a voice note or part of a conversation. When you remember a few words weeks later, search for them and follow the links back to the original source.

Suppose you remember asking why a computer still used the *old address*. In Sira’s [retrieval example](crates/kernel/tests/recall.rs), those two words lead to a video at **18:42**, the answer about DNS caching and a note whose title has since changed. You can still see which revision supported the answer.

## What works today

- **Android:** capture text, shared links, photos and audio offline. Send queued captures to a paired Mac. Optionally search a read-only copy of the Mac library and fetch attachments on demand.
- **Mac:** try the native Phase 3 sample workspace. Receive captures, review originals, create linked notes and search passages beside your work. Use the `knowledge` CLI for backup and export.
- **Agents:** preview and save selected OMP or Pi exchanges. A read-only MCP server exposes saved knowledge, not active conversations.

Sira is in development. Start with sample data. [Test results and limitations](openwiki/project/status-and-evidence.md) distinguish hardware checks from synthetic workloads.

## Try it on macOS

Install the Xcode command-line tools, Rust via rustup and Perl. The repository pins its Rust toolchain. Cargo builds OpenSSL from source and links it statically into Sira. No Homebrew OpenSSL installation is required.

### Native workspace (macOS 14 or later)

From the repository root:

```sh
./scripts/build-mac.sh
open target/mac-client/Sira.app
```

The build creates an ad hoc signed app. **⇧⌘I** opens [Inbox](docs/frontend.md#capture-review). Phase 3 keeps the existing sample library and edits in `~/Library/Application Support/Sira/Phase0`. To try a fresh disposable library, quit the app and launch it with a separate directory:

```sh
SIRA_HOME="$(mktemp -d)" target/mac-client/Sira.app/Contents/MacOS/Sira
```

Use **⌘K** for the command palette, **⌘P** or **⌘O** for note titles, and **⇧⌘L** for Library Search. In Library Search, press Return to read a result or **⌥Return** to read it beside the list. Use **⌥⌘L** to follow selections in a linked reader and **⌃⌘L** to freeze it. Open a specific revision from History to read the version that supported a claim. See [default shortcuts](docs/frontend.md#default-bindings).

**Sample library only.** Never point `SIRA_HOME` at a real library. Native editing is limited to single-block notes. Vim mode is an experimental subset, not full Vim or Neovim. Rich-text formatting stays local to this workspace; the library stores plain note text.

### Command-line library

From the repository root:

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
| Contribute or resume work | [Agent contract](AGENTS.md) · [Changelog](openwiki/CHANGELOG.md) · [Learnings](openwiki/LEARNINGS.md) |
| Build Android and pair a device | [Device runbook](openwiki/operations/devices.md) |
| Integrate Swift or Kotlin | [Native contracts](openwiki/reference/clients.md) · [CLI examples](docs/knowledge.md) |
| Configure OMP, Pi or MCP | [Agent guide](openwiki/reference/agents.md) |
| Run focused checks | [Verification](openwiki/operations/verification.md) |

## License

Copyright © 2026 Gitter09. Sira’s original source is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`), without warranty. Third-party components retain their own terms. The Android build uses Google ML Kit for text recognition; review its redistribution terms before distributing compiled apps.

---
type: guide
title: Save and find your first note
description: Try the native Mac workspace or local CLI retrieval without pairing a phone.
status: active
tags: [quickstart, mac, cli, recall]
sources:
  - repo://docs/frontend.md#L7-L15
  - repo://docs/superpowers/specs/2026-12-29-public-repository-design.md#L3-L7
  - repo://docs/frontend.md#L99-L103
  - repo://scripts/build-mac.sh#L8-L27
  - repo://rust-toolchain.toml#L1-L2
  - repo://crates/cli/Cargo.toml#L1-L12
  - repo://crates/cli/src/main.rs#L49-L66
  - repo://docs/knowledge.md#L1-L10
  - repo://docs/knowledge.md#L54-L68
  - repo://crates/kernel/tests/recall.rs#L79-L87
  - repo://crates/kernel/tests/recall.rs#L111-L130
---

# Save and find your first note

[Wiki index](index.md) · [Knowledge API](reference/knowledge.md)

## Try the native Mac workspace

Install the Xcode command-line tools, Rust via rustup, and Perl. The [toolchain](../rust-toolchain.toml) pins Rust. The build targets macOS 14 or later and statically links vendored OpenSSL; no Homebrew OpenSSL is needed. From the repository root, with any running Sira app quit:

```sh
./scripts/build-mac.sh
SIRA_HOME="$(mktemp -d)" target/mac-client/Sira.app/Contents/MacOS/Sira
```

This starts the ad hoc signed source preview with a fresh sample library. Edit sample data only; never set `SIRA_HOME` to a personal library. **⌘K** opens the command palette, **⌘P** finds notes by title, and **⇧⌘L** searches passages. **⇧⌘I** opens Inbox as a workspace tab. Use the tab or split menu to split in any direction; open a note in one pane to work beside Inbox. **⌘W** closes the active pane; the last pane closes its tab.

The sample need not contain a phone capture. For review and pairing steps, see [Capture review](../docs/frontend.md#capture-review). For disposable checks, see [Verification](operations/verification.md#native-mac-checks).

## Try the CLI

From the repository root, run the following in one shell. This uses Cargo's default target directory and creates a new temporary CLI library outside the checkout, separate from the Mac sample workspace.

```sh
cargo build --locked -p knowledge
export PATH="$PWD/target/debug:$PATH"
LIB="$(mktemp -d)/library"
knowledge --library "$LIB" init
printf '%s\n' '{"client_id":"demo","request_id":"first","kind":"note","title":"DNS","text":"Why is the old address still cached?"}' | knowledge --library "$LIB" create --json
printf '%s\n' '{"text":"old address"}' | knowledge --library "$LIB" search --json
```

Look for `ok: true` and inspect `result.items`. The match can be a block within a note. Use the **create reply's** `result.id` to [read or edit the whole note](../docs/knowledge.md#notes-inbox-and-links). Repeating the identical create request in this library should return the original result, not another note. Use a fresh request ID for different content.

## Go from a phrase to its source

The small demo has no relationships. The [recall fixture](../crates/kernel/tests/recall.rs) shows the next step: “old address” leads to a video excerpt at 18:42, then two incoming links lead through an answer to the renamed note. The locator is saved even when the video is unavailable offline.

For a permanent CLI library choose a private directory outside temporary storage. Next: [set up Android](operations/devices.md), [capture an explicitly reviewed exchange or try read-only MCP](reference/agents.md), or [make a backup](operations/recovery.md).

## Contribute

Clone the repository and use the setup above for the Mac or CLI, or the [device runbook](operations/devices.md) for Android. Use synthetic data and run the [focused checks](operations/verification.md) for the area you touch.

See [Contributing](../CONTRIBUTING.md) for first contributions, per-clone hooks and PR review. Write every PR summary yourself. Disclose [any AI assistance](../CONTRIBUTING.md#ai-assisted-contributions) in the PR description and explain what you independently verified.

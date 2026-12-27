---
type: guide
title: Save and find your first note
description: Try local retrieval without pairing a phone or connecting an agent.
status: active
tags: [quickstart, cli, recall]
sources:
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

From the repository root on a Mac with Rust via rustup, a native compiler and OpenSSL development files, run the following in one shell. The [toolchain](../rust-toolchain.toml) pins Rust. This example uses Cargo's default target directory and creates a new temporary library outside the checkout.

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

For a permanent library choose a private directory outside temporary storage. Next: [connect a phone](operations/devices.md), [capture an exchange](reference/agents.md) or [make a backup](operations/recovery.md).

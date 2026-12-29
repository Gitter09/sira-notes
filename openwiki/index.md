---
okf_version: "0.2"
---

# Sira — personal learning library

Save a passage on your phone. Connect it to a note or a conversation on your Mac. Later, search for the few words you remember and follow the evidence back to the source.

**[Try it with a disposable library](quickstart.md)** · [What's implemented?](project/status-and-evidence.md) · [Where to change code](project/repository-map.md)

## Start with a task

- **Use the Mac app:** [Build and launch](quickstart.md#try-the-native-mac-workspace) · [Commands and shortcuts](../docs/frontend.md) · [Review a capture](../docs/frontend.md#capture-review)
- **Change Sira:** [Agent contract](../AGENTS.md) · [Design guide](../docs/design-guide.md) · [Checks by subsystem](operations/verification.md)
- **Understand a decision:** [Changelog](CHANGELOG.md) · [Learnings and regression checks](LEARNINGS.md) · [Product brief](../PRODUCT.md)

## Architecture

- [Mac workspace](architecture/workspace.md) — tab groups, shared documents, capture review, keyboard focus and recovery.

- [Knowledge kernel](architecture/kernel.md) — why an edit changes a note without rewriting its citations.
- [Capture delivery and offline mirror](architecture/sync.md) — what crosses the network in each direction and who can authorize it.

## Reference

- [Knowledge API](reference/knowledge.md) — create a note, cite a revision, traverse links and review a merge.
- [Native clients](reference/clients.md) — connect Swift and Kotlin, refresh a snapshot or save a board.
- [Agents and MCP](reference/agents.md) — save a selected exchange and retrieve it from another host.

## Operations

- [Pair Android with a Mac](operations/devices.md) — build, enroll, troubleshoot and revoke.
- [Backup, restore and interchange](operations/recovery.md) — choose a snapshot, JSONL or Markdown.
- [Verification and troubleshooting](operations/verification.md) — match a symptom to a focused check.

## Maintaining this wiki

[Authoring rules](INSTRUCTIONS.md) · [Documentation log](log.md)

---
okf_version: "0.2"
---

# Sira — a learning workspace

**Learn the way you think.** The vision: sketch how a browser finds a website, ask an agent what the sketch misses, then explain it in your own words. Or start with the conversation and sketch afterward. The full workflow is not yet available.

The source preview offers a sample-only Mac workspace, Android offline capture with an optional read-only mirror, reviewed agent excerpts and read-only MCP.

**[Try it with a disposable library](quickstart.md)** · [What's implemented?](project/status-and-evidence.md) · [Where to change code](project/repository-map.md)

## Start with a task

- **Get help:** [Support and discussions](../SUPPORT.md) · [Report security issues privately](../SECURITY.md) · [Preview changes](../CHANGELOG.md)

- **Use the Mac preview:** [Build and launch](quickstart.md#try-the-native-mac-workspace) · [Commands and shortcuts](../docs/frontend.md) · [Review a capture](../docs/frontend.md#capture-review)
- **Use Android:** [Build, capture and pair](operations/devices.md)
- **Change Sira:** [Contributor setup](quickstart.md#contribute) · [Checks by subsystem](operations/verification.md) · [Design guide](../docs/design-guide.md) · [Brand assets](../docs/brand-guidelines.md)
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

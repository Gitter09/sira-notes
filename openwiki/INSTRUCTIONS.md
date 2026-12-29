---
type: guide
title: Wiki scope and maintenance
description: Keep client instructions, operating procedures and evidence tied to their sources.
status: active
tags: [documentation, maintenance]
sources:
  - repo://PRODUCT.md#L1-L13
  - repo://docs/knowledge.md#L1-L16
  - repo://docs/verification/android-mac.md#L14-L24
---

# Wiki scope and maintenance

[Wiki index](index.md) · [Documentation log](log.md)

Write for a reader trying the library, a developer wiring a client or an operator recovering data. Keep one canonical explanation per topic. Link to it from the other workflows.

1. Check current implementation and tests before copying a command from an older plan. A test describes a check; it doesn't prove a physical run. Date observed results and name the environment and exclusions.
2. Keep `index.md` at OKF 0.2. Give each topic YAML `type`, `title`, `description`, `status`, `tags` and `sources`. Cite inspected lines as `repo://relative/path#L1-L10` and use relative Markdown links for navigation. The index and chronological log are special pages.
3. When a contract changes, update the affected topic, [quickstart](quickstart.md) and index routes as needed. Record changes to the documentation set in the [documentation log](log.md). Preserve superseded observations with context.
4. Check frontmatter, source bounds, local links, anchors, reachability and shell syntax. Test examples against disposable libraries, never a personal inbox. Don't publish enrollment strings, device identifiers, private transcripts or machine-specific paths.

## Where a new fact belongs

- [Agent contract](../AGENTS.md): standing rules and ownership, not a diary.
- [Changelog](CHANGELOG.md): append a dated heading, the change or decision, why it mattered, evidence and remaining limits. Include a commit only if one exists. Like the documentation log, this chronological record is exempt from topic frontmatter. Append corrections rather than erasing history.
- [Learnings](LEARNINGS.md): group by failure mechanism, not date. Give the symptom, the wrong assumption, the safer action and a way to check it. Link to the owning test or runbook; do not duplicate the changelog.
- [Evidence ledger](project/status-and-evidence.md): current coverage and gaps. Identify hardware, fixtures and actual transport. Keep proposals and completed checks separate.

Read directly as Markdown or use `openwiki visualize openwiki` from the repository root with the CLI installed. Static export is a reader check. Do not use `--init` to preview: it can replace content. This hand-maintained wiki makes no claim of automated generation or Claims certification.

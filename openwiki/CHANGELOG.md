# Sira changelog

[Wiki index](index.md) · [Learnings](LEARNINGS.md) · [Current evidence](project/status-and-evidence.md) · [Documentation log](log.md)

Append chronologically. Do not rewrite an earlier decision when it changes; add the correction and update the current guide. The initial backfill covers five available project conversations, 26–29 December 2026, cross-checked against the eight founding commits, design records, implementation and test reports. Dates are work dates, not release tags. Historical checks below were reported at the time, not rerun for this backfill. No personal captures or transcripts are reproduced.

## 2026-12-26 — From product research to a personal learning library

**Discovery.** Initial local tooling and Heptabase research led to a narrower question: how should one idea connect to its original context and to several visual arrangements? Comparative research covered knowledge apps, SQLite, existing agent hosts and MCP. The goal became an independent learning workflow, not reproducing another application's UI or requiring its trial, accounts or storage. Research tools are not build dependencies.

**Decision.** Start from deliberately selected reading, video, conversations and diagrams. Use existing agents rather than require a new chatbot. Choose SQLite and a Rust knowledge kernel. Keep identity independent of titles, folder structure and board position. The [kernel design](../docs/superpowers/specs/2026-12-26-knowledge-kernel-design.md) records the early proposal, not proof that every proposed interface shipped.

**Course correction.** The limiting step was getting a thought into the library while away from the Mac, not querying an already populated graph. Move offline capture ahead of advanced retrieval. Keep interpretation optional at save time. See the [product brief](../PRODUCT.md).

## 2026-12-27 — Local storage and Android capture

**Change.** The [implementation plan](../docs/superpowers/plans/2026-12-27-personal-learning.md) led to a local Rust store and a native Kotlin/Compose capture client. Accept text, URLs, selected images and recordings with optional context. Use the system picker rather than a second camera or broad filesystem access. Preserve imported bytes independently of the source URI. Keep OCR separate from the original.

**Evidence.** The [Android report](../docs/verification/android-mac.md) records 21 instrumentation cases on each of an Android 17 phone and emulator, a picker import that survived source removal and restart, and ten synthetic URL saves below five seconds. The timing excludes the chooser. The owner separately confirmed offline recording, capture and recovery. Synthetic media does not measure recognition quality.

## 2026-12-27 — Authenticated Android-to-Mac delivery

**Change.** A persistent outbox and a Mac receiver separated durable local save from acknowledged delivery. Pair a device explicitly, check the server pin, retry a lost receipt without duplicating the capture, and include media in backup and restore. Tests moved to a separate verification application so resetting a fixture cannot erase the personal Inbox.

**Evidence.** USB forwarding, direct Wi-Fi and a fresh phone hotspot connection were exercised with synthetic photo and audio. The wrong pin was rejected. Dropping an acknowledgment and re-offering produced one Inbox item; both restored hashes matched. A LAN timeout on Android 17 required Local Network permission, not a protocol change. Network handoff and physical power loss were not tested. [Delivery report](../docs/verification/android-mac.md#android--mac-delivery)

## 2026-12-27 — M4: connect originals, explanations and exchanges

**Change.** Added nested note blocks, history, live references and pinned citations; source locations for text, time, pages and image regions; typed relationships, backlinks, evidence and reviewable suggestions. Added CLI operations, read-only MCP, reviewed OMP/Pi selection with preview, redaction and cancellation, lossless JSONL interchange and human-readable Markdown. The extensions were not globally enabled.

**Evidence.** The milestone reported 117 Rust and nine adapter tests, TypeScript checks, formatting, Clippy, a release build and a synthetic OMP capture retrieved in Pi. Recovery included relationships. [Knowledge reference](reference/knowledge.md) · [Agent workflow](reference/agents.md) · [Recovery choices](operations/recovery.md)

## 2026-12-27 — First simplification pass, applied

**Decision.** Consolidate repeated CLI test drivers, fixtures and validation instead of adding indirection. The session reported all 13 recommendations applied, a net reduction of 267 lines and two direct dependencies. The reduced checks included 86 Rust and 16 Android tests, end-to-end transfer and media recovery. Counts across milestones are not directly comparable: overlapping checks were consolidated. This is distinct from the later read-only audit.

## 2026-12-27 — M5: recall and identity

**Change.** Added aliases and structured properties, duplicate review and identity resolution, bounded traversal and explainable passage retrieval. Keep stable references across renames and preserve the original evidence when merging. Update migration coverage to check the actual pre-upgrade backup rather than an obsolete version label.

**Evidence.** In the [recall fixture](../crates/kernel/tests/recall.rs), searching for “old address” recovers the 18:42 video excerpt, an approved exchange and a renamed note. Follow incoming links to explain the match rather than trusting a title alone. [Kernel invariants](architecture/kernel.md)

## 2026-12-27 — Foundation hardening and native clients

**Decision.** Mac remains the editor of record. Android can search a local read-only projection, with permission separate from uploading. Both use the same Rust operations through UniFFI. Place a note on multiple boards without copying it. A line on a board is not a semantic relationship until deliberately promoted.

**Change.** Large inventories made sending the full digest set on every refresh too expensive. Use checkpoint deltas with an inventory fallback, explicit removals and verified on-demand assets. Keep the prior mirror readable on failed refresh. The [client design](../docs/superpowers/specs/2026-12-27-client-foundation-design.md) and [sync guide](architecture/sync.md) explain the boundary.

**Evidence.** Swift created and reopened a board placement. Tests exercised two placements sharing one edited note, placement removal without citation loss, concurrent edits and recovery. A generated local run reported a 1.32 s initial mirror, 47 ms single-edit refresh and 66-byte request / 805-byte response. First search page: 9.7 ms; median page: 37.9 ms; three-hop traversal: 23.1 ms. These exclude network and rendering and are not service targets. [Workload](../crates/kernel/tests/foundation.rs)

## 2026-12-27 — Physical mirror round trip

**Evidence.** After the emulator, an isolated Android 17 phone completed direct Wi-Fi enrollment, upload, lost-response replay, offline reading, attachment download, incremental refresh and restore. The later mirror run took 1.59 s without USB forwarding. This extended the earlier upload-only report; it did not exercise the future native Mac pairing sheet. [Evidence and limitations](project/status-and-evidence.md)

## 2026-12-27 — Naming, licensing and initial history

**Decision.** Adopt Sira and GPL-3.0-only. Retain library locations, Android package identity, pairing state and the `knowledge` executable. Introduce a source-linked OpenWiki and runnable example. The publication review reported checking 141 files for credentials and generated artifacts. Organize the initial history by independently understandable boundaries:

| Commit | Scope |
| --- | --- |
| `544ef6a` | Product brief and license |
| `53f64bb` | SQLite kernel and offline capture store |
| `4e5add3` | Authenticated receiver and authorized mirrors |
| `16ad9c3` | CLI and read-only MCP |
| `381e667` | Shared Kotlin and Swift contracts |
| `7340a25` | Android capture, pairing and offline reading |
| `942da97` | Reviewed OMP and Pi capture |
| `a12ed79` | README, quickstart and initial wiki |

## 2026-12-29 — Project migration and publication

**Change.** Renamed the research checkout to Sira with the project-aware OMP move rather than a filesystem-only rename. A live session with a parked worker blocked the first attempt. After closing it, both prior conversations migrated, the original conversation resumed and repository integrity was checked. The eight existing commits were pushed to `Gitter09/sira-notes` after approval. Later local UI milestones below are not asserted to be in that push.

## 2026-12-29 — Six-screen product study

**Decision.** Organize around capture, review, understanding, connection, writing and recall. Prototype Android capture, Inbox and offline reading alongside Mac workspace, Inbox processing and search. Keep the Android experience native and prioritize the Mac implementation first.

**Evidence.** The [interactive prototype](../prototype/index.html) used browser-local state and simulated connectivity. The session exercised all six screens, layouts down to 320 px, and capture through linked note editing to phone retrieval. This was not a live Rust round trip or microphone test. The feasibility review chose composable native panes over a fixed set of destinations. [Design references](../docs/design-guide.md)

## 2026-12-29 — Mac Phase 0 and the first close crash

**Change.** Built the SwiftUI/AppKit feasibility app with nested splits, tabs, windows, restoration, commands and shared TextKit editing. Added rich text and an experimental Vim subset, undo, independent view positions, draft recovery, autosave and external edit protection. Keep automatic substitutions off by default. The sample workspace is separate from personal knowledge. Rich formatting stays local.

**Correction.** Closing a second tab or window with ⌘W crashed during AppKit teardown. Disconnecting the layout manager while the editor was already being destroyed was too late. Cleanup moved earlier; native keyboard close and subsequent run-loop work became part of the [workspace exercise](../mac/App.swift). A model-only remove test would have missed it.

## 2026-12-29 — Mac Phases 1 and 2

**Phase 1.** Added the adaptive shell, named workspace save/open/rename/delete, pinned and reordered tabs, history, fuzzy commands and Quick Open, shortcut remapping with conflict checks, and system/light/dark appearance. Preserved the Phase 0 workspace rather than starting over.

**Phase 2.** Added Rust-backed writing and retrieval, passage search, connections, sources, revision history and linked or frozen readers. A reader can follow a selection without taking editor focus. The toolbar and sidebar frame the inset workspace. Search presentation and tab ownership changed again below. [Frontend guide](../docs/frontend.md)

## 2026-12-29 — Design refinement and second audit

**Design.** The first implementation borrowed structure but did not yet match the desired visual hierarchy. Refined type, spacing, focus, tooltips, compact controls, motion and pane-key hints. Rex informed workspace interaction, Nimbra stable hover geometry, Pi Roam composability, and Raycast, Vercel and Linear command and chrome treatment. [Design guide](../docs/design-guide.md)

**Audit only.** A separate read-only review suggested a native HTML dialog, shared scroll configuration, removing a single-use Android attachment wrapper, consolidating mutation replies and sharing library-open preconditions. Estimated 26 lines, no dependencies. No changes were applied in that review. Keep the Rust boundary, native clients, command registry and prototype; recheck any suggestion against current code before acting.

## 2026-12-29 — Mac Phase 3: process a capture

**Change.** Added Inbox archive/restore, original image inspection, audio playback, on-device OCR, and side-by-side review. Create a linked note or append to an existing one, optionally associating a source. Added QR enrollment with explicit upload approval. Preserve original bytes and provenance. [Capture review](../docs/frontend.md#capture-review)

**Evidence.** The session reported 16 Rust tests, Clippy, formatting, Swift integration, native checks and signing. An appended note remained editable. Physical pairing through this new sheet was not tested. A linker warning discovered during this phase was addressed below.

## 2026-12-29 — Search, Trash and window controls

**Change.** Inbox initially moved from a separate window to a temporary workspace view. Search became a floating popup that leaves tabs alone until a result opens. Added confirmed Move Note to Trash, tab close on hover, tighter toolbar geometry, fullscreen leading alignment, independent control hover, focus with a manually hidden sidebar and aligned pane-key hints. The temporary Inbox model was superseded immediately below, not retained as a second mode.

## 2026-12-29 — Each tab owns its split tree

**Decision.** Put Inbox on equal footing with editors. One window strip shows an unboxed single title or equal-width tabs; stacked icons reveal a selectable pane list. Split left, right, above or below. Move, close by × and reopen a whole group. Migrate legacy visible splits together and promote background leaf tabs rather than discard them. Narrow Inbox panes switch between list and detail.

**Corrections and evidence.** Native snapshots exposed an unreadable transparent picker; it now has its own opaque surface. Position labels distinguish two views of the same note. Shifted menu equivalents needed uppercase characters. Checks exercised all four directions, picker selection, mixed Inbox/editor panes, detachment and restoration across two windows. [Workspace model](architecture/workspace.md)

## 2026-12-29 — One Close command and quieter hover

**Correction.** Removed the separate Close Pane command. ⌘W dismisses Search first, then closes only the active pane in a split; an unsplit tab follows normal close rules. The × still targets its whole group. Adjacent pill fills made an inactive hovered tab appear selected. Only its title and icon brighten; the close affordance retains its own circle. Checked a rendered hover and repeated keyboard close from three panes to one and back to the previous tab. [Native checks](operations/verification.md#native-mac-checks)

## 2026-12-29 — Remove the Homebrew OpenSSL runtime dependency

**Cause and change.** A macOS 14 deployment target was linking Homebrew libraries built for macOS 27. The development OS was not the problem. Enable Cargo's vendored OpenSSL, compile native dependencies for 14 and remove `pkg-config` OpenSSL flags from Swift linking. Keep the deployment floor instead of raising it to the build machine's OS.

**Evidence.** The [Mac build](../scripts/build-mac.sh) completed without those warnings. `otool -L` showed no Homebrew or dynamic OpenSSL dependency; `vtool -show-build` reported `minos 14.0`. Bridge, native self-test, menu routing, workspace exercise, restoration and strict signature verification passed. Running on actual macOS 14 remains unverified.

## 2026-12-29 — Contributor contract and history backfill

**Documentation.** Extended the existing wiki rather than creating a parallel manual. Added [AGENTS.md](../AGENTS.md), a [workspace guide](architecture/workspace.md), current native runbooks, this chronology and a [failure-oriented learning record](LEARNINGS.md). The original wiki log remains a record of documentation changes. Future entries belong here when behavior, decisions or evidence change.

## 2026-12-29 — Public preview and commit policy

**Decision.** Present Sira as a composable learning workspace, with the sketch–conversation–explanation workflow labeled as vision. Keep source-preview limits explicit and direct readers to the [quickstart](quickstart.md). Use Conventional Commits for new work without rewriting history.

**Evidence and limits.** The [local regression check](../scripts/test-commits.sh) exercises Git hooks, titles and intermediate commits. The [verification runbook](operations/verification.md#commit-policy) covers GitHub activation separately: a passing local run does not prove remote protection.

## 2026-12-29 — Contributor onboarding and branch cleanup

The [contributor guide](../CONTRIBUTING.md) now covers non-code help, focused verification and responsibility for AI-assisted work. Every PR requires a human-written summary and disclosure of any AI assistance. GitHub’s `delete_branch_on_merge` setting was enabled and confirmed by API; it does not remove contributors’ local branches or branches in forks.

## 2026-12-29 — Community support and preview checks

GitHub now routes questions and examples to Discussions and accepts private vulnerability reports. The [support guide](../SUPPORT.md) distinguishes those paths from public bugs. The [verification runbook](operations/verification.md#pull-request-checks-and-preview-drafts) separates hosted checks and versioned draft archives from physical device evidence and publication. The root changelog is for readers; this log retains engineering decisions.

## 2026-12-30 — Repository artwork

The [brand guide](../docs/brand-guidelines.md) separates the mark-led share card from the README’s split-workspace preview. Both use the same bilingual lockup. Check the two README themes at narrow widths; GitHub’s social preview requires a separate upload. The [roadmap](../README.md#roadmap) distinguishes preview workflows from future goals.

## 2026-12-30 — Preserve cursor and enrollment compatibility

The new SHA-256 digest type no longer formats as lower hex. Encode the same bytes explicitly to preserve [query cursors](reference/knowledge.md). Enable only the QR library’s standard error support so terminal enrollment still propagates encoding failures without image dependencies. Neither change alters the data format.

## 2026-12-30 — Dependency review cadence

Fourteen version-update branches competed for review. [Limit concurrent version updates](operations/verification.md#pull-request-checks-and-preview-drafts) to one per ecosystem and group compatible releases monthly. GitHub confirmed automated security fixes were enabled and not paused. The limit is not a cleanup mechanism for existing PRs.

## 2026-12-30 — CI runner setup and branch retention

Keep checkout, Node and Android setup pinned to reviewed commits after Dependabot retired the grouped update. The adapter runtime remains Node 22. GitHub deletes merged heads, but several closed Dependabot branches remained. [Branch cleanup](operations/verification.md#pull-request-checks-and-preview-drafts) deletes only unchanged, unused bot heads without checking out PR code. The preview draft still requires a manual run.

## 2026-12-29 — Independent Android sync results

An upload failure no longer prevents an authorized manual library refresh. Inbox observes visible delivery states instead of polling each row. [Transfer cases](../android/app/src/androidTest/java/app/sira/android/TransferTest.kt) distinguish retry, denial and cancellation; the real receiver case requires separate device authorization. No schema or permission expansion.

## 2026-12-29 — Offline mirror recovery

Preserve readable snapshots through compatible upgrades and stage incompatible replacements only after an authorized response. A stale download that cannot be removed no longer makes a committed refresh look like a rollback. [Recovery checks](../crates/kernel/tests/mirror.rs) cover synthetic versions, interrupted publication, cleanup and transfer caps. These are not hardware power-loss tests.

## 2026-12-29 — Faster offline library bootstrap

Removed repeated scans during reference checks and alias indexing. The [local 10,000-object bootstrap](project/status-and-evidence.md#after-indexing-the-mirror-and-grouping-search-aliases) fell from 10.32 s to 314 ms with unchanged wire sizes. Incremental work remains sensitive to total library size. No device latency claim.

## 2026-12-29 — Incremental document refresh

A known checkpoint can now refresh ordinary text, reference and title edits without rescanning the library. [Measured host results](project/status-and-evidence.md#incremental-document-edits) show faster edits but slower restart recovery. Full comparison remains the recovery path for older clients and changes affecting structure or visibility. Checked inventory parity, failed commits, replay, migration, batch boundaries and authorization over loopback TLS. No physical device timing.

## 2026-12-30 — Separate library consent in Devices

[Devices](operations/devices.md) can grant or end library reads for one verified phone without changing upload approval. Android Sync displays the phone ID and certificate fingerprint. Inbox keeps the previous page after a failed read and defers refresh during review. The Android 17 emulator replayed a synthetic photo and recording over adb reverse: one Mac item after backup and restore. The harness approved reads automatically after verifying denial. Native Mac sheet approval on physical hardware and an open draft during a refresh burst still need direct verification.

## 2026-12-30 — In-app pairing and physical consent checks

Android now scans a Mac enrollment offline with bundled ZXing, keeps the current orientation and previews the address before confirmation. Paste remains optional. Physical Android 17 direct Wi-Fi replay restored one capture with both media files. The native scan and authorized refresh succeeded. With the receiver still running, ending reads denied the next refresh without losing the cached capture. A Mac draft survived three refresh shortcuts. The first reported refresh failure was not reproduced; these checks cover the query API, not a Library screen.

## 2026-12-30 — Bundled SQLite upgrade

Enable rusqlite 0.44’s `fallible_uint` feature to retain checked integer conversions without changing query code, schema or formats. The receiver still maps SQLite’s disk-full error to HTTP 507. Use the [recovery runbook](operations/recovery.md#verifying-a-bundled-sqlite-upgrade) before release; compilation alone does not verify an upgraded library.

## 2026-12-30 — Coordinated Android toolchain upgrade

Migrated Gradle, AGP, Kotlin Compose and the Compose BOM together. AGP now owns Kotlin compilation; the build still consumes generated bindings and native libraries. Compose rejected SDK 37.0 during dependency checks, so use 37.1 without changing the supported Android versions or the isolated instrumentation package. See the [Android checks](operations/verification.md#android-build-and-instrumentation).

## 2026-12-30 — Node declaration compatibility

Dependabot proposed Node 26 declarations for a Node 22-only adapter. [Limit declaration updates](operations/verification.md#pull-request-checks-and-preview-drafts) to the supported runtime major while allowing 22.x fixes.

GitHub blocked the `pull_request_target` cleanup trigger under its public-repository policy. Run cleanup daily or manually from `main` instead, without relaxing that policy. A closed branch may remain until the next run.

## 2026-12-30 — Faster adapter toolchain and type-aware lint (`tsrs`, `oxnode`, `@cloudflare/oxlint-config`)

**Decision.** Switch `adapters/` `typecheck` from `tsc --noEmit` to `tsrs --noEmit --fast` (keeping `typescript@5.9.3` installed alongside `tsrs@7.1.0`), replace `tsx` with `@oxc-node/cli` (`oxnode --test`), and adopt [`@cloudflare/oxlint-config`](../adapters/oxlint.config.ts) (`0.4.0`) with `oxlint` (`1.100.0`) so type-aware lint guardrails run alongside typecheck and tests. Raise `adapters/package.json` `engines.node` to `>=22.18 <23` so Node loads `oxlint.config.ts` natively without flags.

**Change.** Updated [`adapters/package.json`](../adapters/package.json) and `adapters/package-lock.json`, added [`adapters/oxlint.config.ts`](../adapters/oxlint.config.ts) with all 231 preset rules enabled (zero rules disabled, zero disable comments), fixed all 94 initial lint findings across the 6 adapter `.ts` files, wired `npm run lint` into [Verify](../.github/workflows/checks.yml), and updated [verification](operations/verification.md), [agents](reference/agents.md), [AGENTS.md](../AGENTS.md) and [CONTRIBUTING.md](../CONTRIBUTING.md).

**Evidence and limits.** Measured locally on macOS arm64 (Node `v22.22.3`, alternating 5-run medians): `typecheck` dropped from 907.3 ms / 289.2 MB peak RSS (`tsc --noEmit`) to 71.7 ms / 66.2 MB (`tsrs --noEmit`) and 62.2 ms / 74.6 MB (`tsrs --noEmit --fast`, 14.6× faster) with identical 6-file coverage and `TS2322` probe diagnostics; `test` dropped from 245.8 ms / 79.8 MB (`tsx --test`) to 170.5 ms / 58.6 MB (`oxnode --test`, 1.44× faster) with 9/9 passing tests and matching seeded failure exit codes; `oxlint .` ran 231 rules across 7 files in 149.5 ms median (103.9 MB RSS) with 0 warnings/errors and caught a seeded floating-promise probe missed by `tsrs` and tests. Clean `npm --prefix adapters ci --offline` completed with 0 vulnerabilities. Hosted CI runner behavior is verified via PR checks.

## 2026-12-30 — Android Library landing and navigation

Library now opens before Capture so readers can search the local mirror and preview a result without contacting the Mac. Settings owns Devices and available storage. Navigation and share tests cover returning to Inbox and recreating the activity without replaying a share. Activity recreation alone does not prove process recovery, TalkBack usability or physical-device layout.

On an isolated Android 17 emulator, all six NavigationTest and ShareTest cases passed. Separately, killing the background process and reopening from the launcher restored Capture with one copy of the shared text. Checked unpaired Library at compact and expanded widths with large dark-mode text, and Save above the keyboard. A populated paired Library, TalkBack and physical layouts remain unverified.

## 2026-12-30 — Android quick capture

The launcher and home-screen widget open the same draft for text or voice without starting the microphone. Navigation tests cover text focus, voice entry over Inbox and draft restoration. Launcher presentation depends on the installed home app.

All eight NavigationTest and ShareTest cases passed over USB on a physical Android 17 phone with the isolated verification package. The voice test launched the system-published shortcut from Inbox. This did not test placing or tapping the widget in the phone's launcher.

## 2026-12-30 — Physical offline Library check

The isolated Android 17 app refreshed a synthetic DNS note over USB reverse. After the receiver stopped, a fresh instrumentation run found “old address”, opened the matching passage, retained its preview and query across Capture → Back and activity recreation, and showed no results for an unmatched query. Replay and backup restore produced one Inbox capture with matching photo and audio hashes. The search hit was a passage, not the note title. TalkBack is deferred and widget placement was skipped. Delivery-alert routing is not implemented; the worker updates Inbox status without posting a notification.

## 2026-12-30 — Optional delivery notifications

Android can now post a quiet notification after a matching Mac receipt is recorded. Each alert opens its own Inbox capture without showing the original text in system UI. The setting defaults to off. Delivery tests distinguish retries and invalid receipts from accepted delivery; routing tests cover multiple alerts, missing originals and recreation.

On the Android 17 emulator, 14 focused checks passed. A separate ADB reverse receiver run posted one silent alert after receipt replay. Tapping it after fixture cleanup opened “Capture unavailable” and dismissed the alert. The posting test opened a retained capture through its notification action. Both routing tests passed on the Android 17 phone; the phone’s permission prompt and notification shade remain unverified.

## 2026-12-30 — Physical delivery alert verified

On a physical Android 17 phone, the owner allowed the isolated app’s notification prompt and tapped the single generic alert after a synthetic USB delivery. A temporary instrumentation check confirmed the alert dismissed, the correct original opened with “Delivered to Mac”, and Back returned to Library. Receipt replay and backup restore retained one capture with matching photo and audio hashes. Both verification packages and the USB tunnel were removed. This checked the Allow path, not denial or later revocation.

## 2026-12-30 — Multiple photos in one Android draft

Capture now journals each selected image before reading the next so an inaccessible file does not discard other selections. On the API 37 emulator, 26 draft, import, share and navigation checks passed. In airplane mode, two copies of a synthetic PNG and a shared URL survived microphone denial, force-stop and removal of both sources. Saving with added text retained the original SHA-256. This was not a hardware recording or Mac delivery test.

## 2026-12-30 — Manual photo review on Android

Recognition now targets the chosen photo, not always the first. Each saved review keeps a phone-only comparison with the original and machine text. The linked capture still carries the correction as its comment, not a machine quote that could override the correction in Mac review. Offline API 37 instrumentation exercised recognition, editing, activity recreation and reopening. Kernel Inbox tests checked the desktop projection separately, not a live transfer. A process kill between writing the private comparison and saving the addition can leave an unreferenced comparison file.

## 2026-12-30 — Correct saved phone captures without breaking delivery replay

Inbox can revise text, URL and reading details before the first delivery claim. Schema 5 freezes claimed, upgraded and restored payloads because a pending item may already have reached a Mac. Corrections to these items become linked follow-ups. Rust checks covered the claim race, interrupted writes, stale edits, lost acknowledgements, migration and recovery. Fourteen offline API 37 checks passed, including reopening a correction with a separate draft intact. Regenerated Kotlin and Swift bindings built and the Swift Inbox smoke test passed. No physical-device transfer was run.

## 2026-12-30 — Physical offline correction and delivery

The receiver harness can now reuse the capture recovered after a phone force-stop instead of creating a new fixture at enrollment. Physical API 37 verified both original files, the newer draft, corrected Mac Inbox text, lost-ack replay and one restored capture over USB. The first offline preview timed out; both the unchanged rerun and standard harness passed. See [evidence and limits](project/status-and-evidence.md#offline-capture-and-correction).

## 2026-12-30 — Inbox history

Android now pages phone originals and separates delivery receipts from cached Mac processing and archive status. Rust tests covered identity matching, hidden notes, archive/restore and receiver withdrawal. Swift smoke and 25 API 37 emulator checks passed. No physical run for these filters. Opening notes waits for the offline reader.

## 2026-12-30 — Offline Library and reader

Android can now find a remembered passage, resume its saved revision and open a visible note from Inbox without the Mac. Downloads remain explicit. The [offline gate](project/status-and-evidence.md#offline-reader) passed on the API 37 emulator, not physical hardware. Generated bindings still require API compatibility review.

## 2026-12-30 — Android compatibility and receiver trust

Kept minimum API 26, targeted API 37 and made lint warnings fail all three Android variant checks. Android now uses platform TLS validation with the exact Mac certificate instead of a custom trust manager. Existing phones need a [one-time rescan](operations/devices.md), not a new pairing. The [emulator and lint checks](project/status-and-evidence.md#offline-reader), eight receiver tests and Mac bridge build passed. Physical scanning and old Android runtime checks remain open.

## 2026-12-30 — Android app identity

The app now uses `app.sira.android` and the isolated build uses `app.sira.android.verification`. Launcher, system splash, delivery notifications and the widget picker use the Sira mark. Android treats the new ID as a [separate installation](operations/devices.md); it does not move data or pairing. No installation or runtime verification was performed for this change.

## 2026-12-30 — Connected reading and native identity

Collections group objects without moving them. The [client contract](reference/clients.md#collections-and-connected-reading) covers offline scope, original revisions and destination-bound thoughts. The Android [screen studies](../prototype/android-phase5/index.html) retain all alternatives; the shared compact frame keeps Capture accessible. The Mac bundle is `app.sira.mac`, with the Sira icon and wordmark. Focused kernel and bridge tests passed, including refresh, duplicate delivery and changed originals. These tests do not prove physical-device behavior.

[Emulator and Mac verification](project/status-and-evidence.md#collections-and-connected-reading) subsequently passed. Refreshing the reader in place preserves the save confirmation when delivery state changes.

## 2026-12-30 — Android release review

[Physical offline reading and hotspot replay passed](project/status-and-evidence.md#android-release-review). Keep release on hold: the delivery backlog is unbounded, the post-transfer test order failed once, and background, network transition and upgrade coverage is incomplete.

## 2026-12-30 — Bound delivery and protect restored quotes

Delivery now pages pending IDs. Restoring a backup clears routing, but a quote may still only go to its original library. Both manual and background claims enforce that boundary. [Physical retry across networks, replacement pairing, post-transfer instrumentation and recovery tests passed](project/status-and-evidence.md#android-release-review). The earlier timeout did not recur. Fault injection is not physical power-loss evidence.

## 2026-12-30 — Make phone pairing readable and check upgrades

Android preserves pending entry actions and improves navigation, search and keyboard layout. Rotating QR codes let the phone read a dense enrollment without dropping its certificate. [Native review and populated upgrade checks](project/status-and-evidence.md#android-release-review) passed across phone and emulator. Local APK packaging now checks signing identity, alignment and version for [future Obtainium updates](operations/devices.md#updates-with-obtainium); no release was published.

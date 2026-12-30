---
type: guide
title: Lessons from building Sira
description: Failure mechanisms, decisions and practical regression checks from capture to recovery.
status: active
tags: [engineering, troubleshooting, decisions, verification]
sources:
  - repo://PRODUCT.md#L3-L13
  - repo://docs/verification/android-mac.md#L5-L24
  - repo://docs/database.md#L5-L17
  - repo://docs/knowledge.md#L54-L68
  - repo://crates/kernel/tests/recall.rs#L79-L130
  - repo://crates/kernel/tests/foundation.rs#L179-L205
  - repo://adapters/README.md#L3-L21
  - repo://mac/App.swift#L252-L277
  - repo://mac/App.swift#L300-L330
  - repo://mac/Checks.swift#L363-L448
  - repo://mac/PaneBar.swift#L379-L410
  - repo://mac/Sessions.swift#L193-L352
  - repo://mac/KnowledgeChecks.swift#L142-L205
  - repo://scripts/build-mac.sh#L8-L27
---

# Lessons from building Sira

[Wiki index](index.md) · [Chronology](CHANGELOG.md) · [Run the checks](operations/verification.md)

Use this page to choose a check before editing. The changelog records when a lesson arose. This page records the failure to prevent. A suggested check is not a claim that hardware was tested.

## Capture and review

SQLite's `json_set` can embed an object inside `json_array` where a mirror row requires a text column. Keep projected metadata as text (`|| ''`) or a hidden processing target can make a valid delta fail decoding. Exercise the hidden-note transition in `cargo test --locked -p kernel --test history`.

**Capture is the bottleneck.** A reader on a train may have a few seconds and no connection. Requiring a title, OCR, classification or a live Mac loses material before search can help. Save the original first. Try a photo without text, remove the picker source, force-stop and reopen offline. The bytes must still be available. A thumbnail alone proves nothing. [Device evidence](../docs/verification/android-mac.md)

**Keep interpretation reversible.** A transcription can be wrong. Display the original beside the working copy; never overwrite a photo with OCR or turn an archive operation into deletion. After appending, edit and reopen the destination: a readable result that the single-block editor can no longer save is a regression. If the write succeeded and refresh failed, retry the read, not the append. [Inbox checks](../mac/KnowledgeChecks.swift)

**Consent applies to the selected range.** Conversation branches can share a prefix. Review the exact messages and excerpt boundaries, not the whole log or all descendants. Preview after redaction. Cancellation must leave no object. Test with synthetic branches, not a personal transcript. Read-only MCP must not migrate a library as a side effect of opening it. [Adapters and MCP](reference/agents.md)

## Identity, retrieval and recovery

**A delivery refresh is not a new reading session.** Replacing the entire page when the outbox changed disposed an open thought sheet during save. Refresh the pinned page in place; reset only for a different reader route or page. [The offline journey](../android/app/src/androidTest/java/app/sira/android/NavigationTest.kt) checks the visible confirmation, stored quote and unrelated draft.

**A matching title is not an identity.** Rename a note and follow a backlink. The reference should still resolve. Compare a live link with a pinned revision after another edit. A video locator should still identify the moment even without playable media. Use the [old-address fixture](../crates/kernel/tests/recall.rs) to test the route from a remembered phrase to the evidence.

**Location is not ownership.** Put one note on two boards, edit it and remove one placement. The surviving placement must reflect the edit and citations must survive. A drawn line does not assert a fact until the owner confirms promotion. The same distinction applies to closing a tab versus trashing a note. [Client operations](reference/clients.md)

**Retry uncertain writes, not stale intentions.** If a response disappears, repeat the identical request with its original client and request IDs. A changed payload is a different action. If the revision is stale, preserve the draft and compare versions instead of blindly retrying with a new version. Restart a stale search cursor; pages from two snapshots cannot be combined reliably. [Knowledge API](reference/knowledge.md)

**A readable export is not necessarily a backup.** Markdown is for people; use supported snapshots or lossless interchange for restoration. Restore into a fresh destination and inspect historical references, relations and media hashes, not just row counts. Test migration with old fixtures and verify the pre-upgrade copy. A rebuildable index cannot reconstruct missing originals. [Recovery runbook](operations/recovery.md)

**Compilation cannot verify a storage-engine upgrade.** When a bundled SQLite update changes Rust integer support, keep signed conversions checked at the database boundary. Verify rejection of negative values in unsigned fields and unsigned values above SQLite's signed maximum. Use the [recovery runbook](operations/recovery.md#verifying-a-bundled-sqlite-upgrade) for old-library and snapshot checks.

## Delivery and offline reading

**A timeout is not proof that the receiver is down.** Android 17 denied LAN access while USB forwarding still worked. Check permission on the actual package, then route, listener and pairing. Test Wi-Fi without a reverse tunnel. Do not bypass pin validation. A fresh hotspot connection is not a roaming test. [Devices](operations/devices.md)

**An empty route does not mean unrestricted content.** Restore deliberately clears routing. A quoted thought still names its original library. Test the atomic claim after restore, not just manual assignment: reject a different library, then replay to the original and verify a single receipt. [Recovery cases](../crates/kernel/tests/recovery.rs)

**A missing acknowledgment is not a missing commit.** Drop the reply after the receiver commits. The phone should retry; the Mac should have one capture, not two. Confirm receipt identity and restore both assets. Keep “saved locally” distinct from “delivered.” [Delivery architecture](architecture/sync.md)

**A clean runner has no local build products.** The adapter host test launches `target/debug/knowledge`; build the CLI on macOS before running the Node suite. Provision Android command-line tools before using `sdkmanager` rather than relying on the runner image’s PATH. See [verification](operations/verification.md).

**A paired phone is not automatically a library reader.** Upload success and an empty mirror can both be correct. Check the separate read grant and manual sync. Authorization covers more than the phone's own submissions. Revocation stops future access; it cannot remotely erase an offline copy. Never clear app storage casually: unsent originals live there too.

**A warm share is an event, not a new launch identity.** Replacing the launch intent with `ACTION_SEND` left `ActivityScenario` tracking a paused activity when recreating a launcher-started task. Consume the share in `onNewIntent` without replacing the launch intent. Exercise Inbox → share → recreate → Back in `NavigationTest` and check process death separately.

**Test the shortcut Android publishes.** A direct activity intent misses both the literal resource ID Android can put into `targetPackage` and the platform's `CLEAR_TASK` flag on static shortcuts. Use literal variant-specific package names, isolate the shortcut launch from the reader task and exercise the `ShortcutManager` intent from Inbox.

**Measure the request as well as the response.** Returning one edited row still wastes bandwidth if the client uploads the whole inventory each time. Exercise bootstrap, a one-edit delta, receiver restart, lost response and fallback. Interrupt a refresh or simulate full storage: the previous snapshot must remain readable. A descriptor is not a downloaded asset. [Verification cases](operations/verification.md#choose-the-boundary)

## Native Mac workspace

**Share the document, not the view.** Two panes of the same note need shared text and undo but independent selection, scroll and navigation. Edit one, switch tabs, move a window, then restore. Do not store focus in the knowledge database or reuse rich text after the underlying plain text or revision changed. [Workspace persistence](architecture/workspace.md#shared-documents-and-recovery)

**Test teardown through AppKit.** Removing a model node succeeded even when ⌘W crashed. TextKit cleanup during destruction was too late. Exercise the actual menu equivalent with a second editor and a second window, then let the run loop advance before checking the surviving responder. Also close a three-pane group one pane at a time and separately reopen a group closed with ×. [Keyboard exercise](../mac/App.swift)

**A workspace tab owns the split tree.** A separate Inbox window or back-only replacement prevents comparing a capture with a note. Split Inbox, open a note beside it, detach and restore. In an older layout preserve the visible tree and promote background tabs. When two panes show the same title, use their positions to disambiguate the picker. [Layout migration](architecture/workspace.md#layout-migration-and-restore)

**Make transient actions reversible.** Search should not allocate a tab before a result is chosen. Escape restores focus. A linked reader follows selection without taking focus; freezing it stops future updates. Toggle focus with the sidebar already hidden and restore the user's previous arrangement, not a default sidebar preference.

**Keyboard labels are not executable proof.** A synthetic lowercase `d` with Shift selected the wrong split. The native menu and event need the shifted equivalent. Check physical placement for all four directions, not just the number of leaves. Route menus, pane-key hints, buttons and the palette through one action. [Native UI checks](../mac/Checks.swift)

**Inspect neighboring states together.** Hovering an inactive tab next to the selected tab produced two touching rounded fills. Brighten only the label and icon; reserve the fill for selection. In a 30-point capsule a 22-point close circle leaves four points on each side. Inspect single, multiple and stacked tabs, fullscreen and windowed traffic lights, and the picker over busy text. The first transparent picker passed interaction checks but was unreadable. [Design guide](../docs/design-guide.md)

## Building and maintaining the project

**Upgrade the Android toolchain together.** A new Compose BOM can raise the compile SDK requirement without changing the runtime floor. AGP 9 also changes the Kotlin plugin and source-set configuration. Check the Gradle wrapper, SDK provisioning, generated binding inputs and isolated test tasks together. [Android checks](operations/verification.md#android-build-and-instrumentation)

**The deployment target is not the host OS.** Linking a macOS 27 Homebrew dylib into a macOS 14 target warned even on a newer Mac. Vendoring OpenSSL removes the runtime dependency. After the [native build](operations/verification.md#native-mac-checks), inspect the executable, not the developer's installed OpenSSL:

```sh
app=target/mac-client/Sira.app/Contents/MacOS/Sira
otool -L "$app"
vtool -show-build "$app"
codesign --verify --strict target/mac-client/Sira.app
```

Expect no Homebrew `libssl` or `libcrypto` path and `minos 14.0`. This does not test launch on the oldest OS, notarization or distribution. A bundled dependency also needs a rebuild when its locked version changes.

**Keep proof scoped.** Browser simulation validates a design, a Swift smoke client validates bindings, an isolated phone validates the path it actually used, and an app pairing sheet needs its own physical run. Report the environment and the untested step. Never upgrade a proposed test or audit estimate into a completed change. [Evidence ledger](project/status-and-evidence.md)

**Preserve project identity during moves.** A folder rename can strand path-keyed conversation history. Use the host's project migration facility, close active writers first and verify the old conversations resume before removing the old location. Renaming the product does not justify changing package IDs, CLI names or library paths.

**Commit and cleanup are separate outcomes.** A failed unlink after SQLite commit does not roll back the checkpoint. Deny access using current metadata, keep reads available and retry cleanup on reopen. The [mirror tests](../crates/kernel/tests/mirror.rs) use a directory at a stale digest path to force unlink failure even with elevated permissions.

**Small wire payloads do not mean small SQL workloads.** At 800 concepts, deferred foreign-key checks during change insertion took 1,278,400 full-scan steps and the correlated alias lookup took 639,200. Indexing child keys and grouping aliases once reduced those counts to 0 and 799. Keep foreign keys enabled. Run `cargo test --locked -p kernel --lib bootstrap_sql_work` to compare SQLite instruction growth for two fixture sizes without a machine-specific clock threshold.

**Filter the sequence window before grouping.** For a single edit, grouping directly on the object index grew from 25 to 93 SQLite progress callbacks as the fixture grew fourfold. Materializing the recent range before grouping kept source work at four callbacks at both sizes. The same SQL growth check now covers preparation and application of one edit. Never infer an edit from a generic update: moving a block can shift siblings without revising them.

**A certificate identifies a phone, not a grant lifetime.** A fresh pairing can reuse the origin and certificate. Bind the Devices selection to this run’s pairing ID and test same-certificate replacement as well as revocation. A read denial must not destroy a previously downloaded snapshot. See the [receiver checks](../crates/receiver/tests/mirror.rs).

**Test QR capture on the actual screen and phone.** The scanner’s default activity forced landscape. Inherit the host orientation, disable the scanner’s rotation lock and render the Mac code at whole-module scale with a white margin. A successful decode must still require confirmation before sending captures.

**Pending does not mean never offered.** Restore and destination changes reset attempt counts. A missing acknowledgement can hide a successful import. Freeze the payload at claim time, independently of retry bookkeeping, and [race corrections against claims](../crates/kernel/tests/correction.rs).

**A passage hit is not a page boundary.** Starting a full page at an arbitrary match repeats text when paging backward. Align pages first and return the match position within the page. The [mirror regression](../crates/kernel/tests/mirror.rs) opens hits on both sides of a page boundary and checks adjacent passages.

**The JVM toolchain does not set Android runtime availability.** UniFFI’s default Kotlin handle clone calls `Reference.reachabilityFence`, missing on API 26–27. Use its `java_8_compatible` generator option to retain a volatile fence and JNA cleanup. [Lint regenerated bindings](operations/verification.md#android-build-and-instrumentation); a current emulator alone would miss the regression.

**Finding QR corners is not decoding.** A sharp, enlarged certificate-bearing code still failed on a physical phone. Keep the certificate, rotate small frames and count only distinct parts of one digest. Verify the reassembled bytes before normal enrollment validation. Test repeats, mixed sessions, corrupt data and the original single-code path, then [scan from the Mac display](operations/devices.md).

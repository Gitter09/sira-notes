---
type: report
title: Current status and evidence
description: Distinguish physical transfer observations, synthetic tests and unbuilt product surfaces.
status: active
tags: [evidence, android, mac, limitations]
sources:
  - repo://android/app/src/androidTest/java/app/sira/android/NavigationTest.kt#L32-L85
  - repo://android/app/src/androidTest/java/app/sira/android/LibraryTest.kt#L7-L35
  - repo://crates/kernel/tests/mirror.rs#L17-L144
  - repo://android/app/src/androidTest/java/app/sira/android/TransferTest.kt#L121-L235
  - repo://crates/receiver/tests/android.rs#L131-L153
  - repo://docs/verification/android-mac.md#L1-L24
  - repo://crates/receiver/tests/android.rs#L11-L26
  - repo://crates/receiver/tests/android.rs#L86-L106
  - repo://android/app/src/androidTest/java/app/sira/android/TransferTest.kt#L35-L64
  - repo://crates/android/tests/DesktopClient.swift#L3-L27
  - repo://crates/kernel/tests/foundation.rs#L179-L205
  - repo://docs/superpowers/plans/2026-12-27-personal-learning.md#L145-L158
  - repo://docs/frontend.md#L7-L39
  - repo://docs/frontend.md#L91-L103
  - repo://mac/Checks.swift#L9-L24
  - repo://mac/App.swift#L252-L277
  - repo://mac/App.swift#L329-L355
  - repo://mac/KnowledgeChecks.swift#L142-L161
  - repo://scripts/build-mac.sh#L8-L27
---

# Current status and evidence

[Wiki index](../index.md) · [Verification](../operations/verification.md) · [Repository map](repository-map.md)

## What has run

### Android release review

**2026-12-30 · Shell, consent and upgrade follow-up.** The Android 17 phone paired with an isolated native Mac using rotating codes. The single dense code had not decoded even after enlargement. A synthetic text share delivered while library reads were denied. After a separate grant, the phone refreshed and read the capture offline. The Mac created a linked note from Inbox. After restarting receiving, updating the address and granting reads again, the phone synced and opened that note with the receiver stopped. The earlier photo/audio harness remains separate evidence, not a native OCR walkthrough.

The populated verification upgrade retained pairing identity, mirror, draft and reading position on the phone. The unfinished pairing write recovered. The phone went to sleep before the subsequent UI assertion; the complete upgrade and offline reader passed on the API 37 emulator. The emulator reported 57 tests passing. Compact dark mode at 1.6× font, IME, expanded width, rotation and process recreation were checked separately. TalkBack focus was visible and a share saved with TalkBack active; speech quality and physical widget placement were not assessed. Physical gesture Back returned from Settings.

All three Android lint variants, focused receiver Clippy, Rust formatting, Mac bridge, signature, self-test and workspace restoration passed. A disposable key signed versions 0.1.0 and 0.1.1; the emulator upgraded `app.sira.android` from code 1000 to 1001. Packaging rejected a mismatched fingerprint. No production signing, publication or live Obtainium update was tested.

**2026-12-30 follow-up · Phase 6 verification.** On the same physical Android 17 phone, the isolated app upgraded in place from the prior build. Its empty library was set aside before staging synthetic data. The [two-network check](../operations/devices.md#background-retry-on-a-second-network) took 367 seconds including the operator pause. The phone queued a thought with the listener stopped, retried in the background, moved from its hotspot to a second Wi-Fi network and delivered after the address update. No manual sync delivered the thought. The restored Mac copy matched its digest. Replacement enrollment removed the old key and mirror, retained both captures and the newer draft and sent nothing to the second library.

The phone reported `OK (51 tests)` immediately after replacement and again after the ordinary direct Wi-Fi journey. The earlier Library timeout did not recur; its cause is unknown. Hardware-only checks require their own arguments. All three Android lint variants, Rust formatting and strict focused Clippy passed. The Swift bridge, native self-test, signature and workspace restoration passed separately. Physical transfer used the Mac Rust harness, not interactive Mac consent sheets.

The [queue regression](../../crates/kernel/tests/history.rs) crossed the 50-ID boundary with earlier rows still pending and a new save during the drain. [Recovery tests](../../crates/kernel/tests/recovery.rs) interrupted a reconstructed v4 upgrade with a SQLite conflict, reopened after retry and verified the original media. A restored queued quote rejected both claim modes for a different library and replayed a lost receipt to its source without duplication. Storage exhaustion and interrupted media with receiver restart were host fault tests, not physical disk exhaustion or power loss. The APK upgrade was not a populated historical installation. These checks are development evidence, not distribution approval.

### Initial review findings (historical)

The findings below describe the pre-fix build. The follow-up above supersedes its backlog, background retry, replacement pairing and restored thought findings. The roaming test checks a pending job with an attempt count, not the exact failure of each attempt. An empty replacement Inbox proves no delivery was observed, not that refresh succeeded.

**2026-12-30 · `be365c2` · CPH2649 Android 17, isolated deviceTest APK · macOS 27.3.1, arm64.** USB controlled the phone; no port forwarding for the test receiver. Synthetic inputs: 79-byte PNG, 1,644-byte WAV, 15-passage DNS note and Networking collection.

- With Local network denied the connection timed out before TLS in five seconds. In airplane mode, force-stop and deletion of the two input files left both private originals, corrected comment and newer draft intact. Turning airplane mode off did not restore the hotspot route. The prepared transfer timed out before pairing. It was **not** the capture delivered below.
- After reconnecting to the phone hotspot, two fresh runs rejected the unrelated certificate, upgraded the legacy pairing, replayed a lost acknowledgement and restored one Mac Inbox item with both hashes intact. With the receiver stopped, the physical reader found the passage, restored its position and opened the processed note. The harness took 12.14 and 13.27 seconds including offline UI checks, not just sync.
- Mac processing in that harness used Rust. Separately the Swift smoke client, ad hoc signature, native self-test and two-window restoration passed with `CARGO_PROFILE_DEV_BUILD_OVERRIDE_DEBUG=true`. This does not prove one uninterrupted phone → Mac GUI → phone journey.
- Instrumentation immediately after transfer timed out awaiting Library in the warm delivery test, before sending either intent. A clean verification install passed 49 tests. Cause unresolved; keep the post-transfer ordering as a separate check.

**Single observations, not thresholds.** Cold activity launch after force-stop was 417 ms (`am start -W`). Temporary elapsed-time probes around Compose input → visible offline hit and scroll action → visible resolver step 10 measured 604 ms and 213 ms. These include automation overhead, not frame times. Phase 0 has no equivalent phone baseline.

Serial [Phase 0 workload](#incremental-document-edits), milliseconds, one process per fixture. Concurrent builds distorted an earlier run. Bootstrap and restart were faster than the recorded baseline; the largest one-edit difference was +0.114 ms. Single samples cannot establish a regression.

| Fixture | Bootstrap | One edit | Restart | Peak RSS (bytes) |
|---|---:|---:|---:|---:|
| 1,000 concepts | 24.77 | 0.727 | 7.24 | 16,351,232 |
| 10,000 concepts | 297.22 | 0.874 | 63.49 | 48,168,960 |
| 12,000 mixed | 559.20 | 0.901 | 119.05 | 100,040,704 |

**Release blockers.** Inbox history returns 50 rows, but [delivery](../../android/app/src/main/java/app/sira/android/TransferWorker.kt#L121-L143) still materializes all pending IDs; [full Inbox reads](../../crates/kernel/src/outbox.rs#L323-L335) collect every manifest. No prolonged background recovery, successful in-flight network switch or physical replacement pairing was demonstrated. Receiver restart during interrupted upload and low-storage rollback passed in host tests, not by interrupting phone writes or filling the device.

**Recovery.** Checked-in v1 manifests, reconstructed prior schemas, staged mirror failures, correction replay, reopen and backup/restore passed. Still missing: prior APK upgrades including drafts and reading preferences, termination during schema and pairing migration, and restore and delivery of the queued thought itself. Do not downgrade a live store. Stop writes, preserve originals and outbox, then use a compatible build or [verified staged restore](../operations/recovery.md). Roll back UI alone only with compatible formats. Withdrawing read access stops new reads, not access to cached copies.

### Offline reader

**2026-12-30, API 37 ARM64 emulator.** A temporary Mac receiver and isolated Android package used loopback forwarding. A synthetic DNS note had 15 passages. After stopping the receiver, a fresh process found “old address”, opened the matching passage, adjusted spacing, searched from the reader, pinned the note and restored the scrolled passage after Capture and recreation. The same run showed a missing audio download action and opened the processed Inbox explanation. The transfer check verified a downloaded photo byte for byte, replayed a lost acknowledgement and restored one capture. Seven focused instrumentation tests also passed.

Rust covered revision selection, cursor restart, hidden results, paging, source timestamps, conversations and board placements. Swift exercised the typed bridge. No physical phone or TalkBack check.

On 2026-12-30, regenerating Kotlin with UniFFI’s Java 8 compatibility option removed the API 28 calls first traced to `ea441b5`. Debug, deviceTest and release lint reported no findings. The API 37 ARM64 emulator reported `OK (48 tests)`; the separate loopback transfer gate rejected an unrelated TLS certificate, upgraded a fingerprint-only pairing, replayed a lost acknowledgment and reopened the reader offline. No API 26–27 runtime or physical QR scan was tested.

### Offline capture and correction

**Physical Android 17, 2026-12-30.** In airplane mode the isolated app imported a synthetic PNG and WAV from temporary cache files, saved a mixed capture, persisted a newer draft and corrected the saved comment. After force-stop and deletion of both input files, a new process verified the private originals byte for byte, their digests, the correction and the newer draft. After reconnecting over USB loopback, the Mac Inbox review API returned the correction. Replaying a dropped acknowledgement and restoring a backup left one capture with the same manifest and both matching SHA-256 hashes. The [standard and pre-staged checks](../operations/devices.md#physical-offline-gate) both passed.

The first run timed out displaying an offline search preview after receiver shutdown. An unchanged rerun passed; the cause is unknown. Three separate phone checks passed for manual second-photo recognition and review, reopening a correction with an unrelated draft, and follow-up replay. This did not exercise a live microphone, external picker provider, Wi-Fi transport or the Mac GUI.

### Earlier delivery observations

**Android 17, 2026-12-27.** The [earlier device report](../../docs/verification/android-mac.md) covers offline capture, delivery and a fresh hotspot connection. Its upload-only instructions predate the optional [library mirror](../architecture/sync.md).

In the later physical mirror check, the isolated verification app timed out until the user granted local-network access. Direct Wi-Fi then completed the synthetic round trip in **1.59 seconds**, without USB forwarding. This is one observed run, not a latency guarantee. The [device case](../../android/app/src/androidTest/java/app/sira/android/TransferTest.kt) rejects a wrong pin, retries after dropping a receipt, reads the mirrored capture and compares a downloaded asset. The [Mac harness](../../crates/receiver/tests/android.rs) checks for one Inbox item and verifies both restored asset hashes.

**Mac.** The [Swift smoke client](../../crates/android/tests/DesktopClient.swift) created a note and a board, placed the note, and reopened the board at sequence 3. That checks persistence through native bindings, separately from the app.

**Native macOS, 2026-12-29.** Native interaction checks, workspace restoration, and code signing passed on the development Mac. The workspace exercise checks all four split directions (Right and Below in the editor, Left and Above in Inbox), mixed Inbox/editor panes, and closing, detaching and reopening a split Inbox tab. The native self-test uses synthetic data; its Inbox fixture checks creation and append through the bridge and saving subsequent edits. These are local checks, not a phone pairing run. See [how to repeat them](../operations/verification.md#native-mac-checks).

## Offline mirror measurements

On 2026-12-29, the [release-mode kernel workload](../../crates/kernel/tests/mirror.rs) ran both endpoints on the same arm64 Mac, one process per size. Each synthetic object was a short concept. Times cover request construction, delta generation and application, not fixture creation, TLS, UI or Android storage. Bytes are request / response bodies. Restart fallback includes the missed checkpoint and the full inventory request, not HTTP overhead. Peak RSS is `/usr/bin/time -l` for the whole process including setup.

| Objects | Bootstrap | One title edit | Receiver restart, no new edits | Peak RSS |
|---|---|---|---|---|
| 1,000 | 127 ms · 86 / 503,052 B | 10.2 ms · 66 / 808 B | 8.2 ms · 269,226 / 248 B | 14,811,136 B |
| 10,000 | 10,315 ms · 86 / 5,066,057 B | 137 ms · 66 / 813 B | 74.6 ms · 2,681,227 / 249 B | 55,164,928 B |

Both sizes fit the existing caps. Bootstrap took about 81 times longer for ten times as many objects in these single runs. Profile indexing and insertion separately before choosing a protocol change. These are not predictions for mixed personal libraries. To repeat, build `cargo test --locked --release -p kernel --test mirror --no-run` and run its printed test executable with `MIRROR_SIZE=1000` or `MIRROR_SIZE=10000` and arguments `--exact mirror_cost --ignored --nocapture` under `/usr/bin/time -l`.

Android 17 emulator instrumentation verified cleanup-pending results and reopening through generated Kotlin bindings. The physical pairing test was skipped. The Swift smoke client built and ran using `CARGO_PROFILE_DEV_BUILD_OVERRIDE_DEBUG=true` for host build dependencies. Neither check simulated actual device power loss.

### After indexing the mirror and grouping search aliases

On 2026-12-29 the same local workload was repeated after the [Phase 0.2 baseline](#offline-mirror-measurements) at `3e4ea0b`. Request and response byte counts were identical in all six cases.

| Objects | Bootstrap | One title edit | Receiver restart | Peak RSS |
|---|---|---|---|---|
| 1,000 | 28.2 ms | 9.2 ms | 8.0 ms | 14,876,672 B |
| 10,000 | 314.3 ms | 132.0 ms | 70.5 ms | 53,723,136 B |

The 10,000-object bootstrap was 32.8× faster. This is a single run per size, not a latency guarantee. The one-edit path still scans the source projection and verifies a full inventory; 56.4 ms of its 132.0 ms preceded application. Treat the small changes in edit and fallback times as inconclusive. The bootstrap timer excludes fixture creation and opening the mirror, including first-time index creation on a populated older mirror.

### Incremental document edits

Repeat the release `mirror_cost` workload with `MIRROR_SIZE=1000` and `10000`. For the mixed run use `MIRROR_MIXED=1 MIRROR_SIZE=12000`: 4,000 notes with a block each, 4,000 web sources and 4,000 concepts. Each run edits one concept title. Baseline: `a49ec6a`.

| Fixture | Bootstrap | One edit | Restart after edit | Peak RSS |
|---|---|---|---|---|
| 1,000 concepts | 28.04 ms | 0.716 ms | 9.93 ms | 15,450,112 B |
| 10,000 concepts | 311.25 ms | 0.760 ms | 92.42 ms | 51,707,904 B |
| 12,000 mixed inputs | 592.71 ms | 0.892 ms | 168.78 ms | 99,696,640 B |

The 10,000-concept edit fell from 132.02 ms to 0.760 ms (72 B request, 811 B response). Restart recovery rose from 70.5 to 92.4 ms: it verifies a canonical inventory again after a chained checkpoint. The mixed restart sent 4,557,233 B including the failed checkpoint request. Mixed bootstrap returned 9,555,547 B. These are separate single-run host measurements, not percentiles or phone/network latency. They exclude initial open, fixture creation and downloads. Peak RSS covers the whole test process.

## Native Mac scope

- **Phase 0 — Workspace and editor:** nested splits, multiple windows, independent pane selection and scroll positions, and shared document sessions with autosave, undo and failed-save recovery. Only single-block notes are editable; Vim is an experimental subset, and rich formatting stays in a local sidecar.
- **Phase 1 — Workspace shell:** named layouts, pinnable and reorderable tabs, per-tab history, command palette, Quick Open, remappable shortcuts and appearance.
- **Phase 2 — Retrieval:** passage search, Connections, History and Source References, plus linked and frozen readers. Open a revision from History when the exact historical version matters.
- **Phase 3 — Capture review:** Inbox in a regular split-capable tab, original photo/audio inspection, on-device image text recognition, draft review, linked note creation or append with optional source, and archive/restore. The Mac receiver requires explicit approval after QR pairing; this permits capture upload, not library reads.

## Collections and connected reading

2026-12-30 · API 37 ARM64 emulator, isolated verification package, temporary Mac library and loopback TLS over ADB reverse. [The journey](../../crates/receiver/tests/android.rs) delivered one mixed capture after replay and verified both restored assets. After the receiver stopped, [Android navigation](../../android/app/src/androidTest/java/app/sira/android/NavigationTest.kt) exercised collection search, position restoration, a processed Inbox link, Connections and saving a quoted thought without overwriting the existing draft. [Kernel checks](../../crates/kernel/tests/mirror.rs) separately covered a changed source, wrong destination and mismatched quotation. This is not physical-device, LAN or release-signing evidence.

The emulator runner reported 49 tests OK; opt-in scenarios require their own flags. Debug, deviceTest and release lint reported no issues. The Mac build, ad hoc signature verification, self-test and two-window restoration passed. The host build used Rust's LLVM linker with the macOS 15.2 SDK because the default host linker produced a misaligned proc-macro string pool.

A separate physical Android 17 check installed the 0.1.0 debug APK, resolved the launcher and confirmed a cold start and the `app.sira.android` process. The app was no longer foreground at visual inspection. The rendered checks above are emulator evidence only. No personal pairing, data migration or physical sync was performed in this check.

## What remains open

- Validate long-running background delivery and automatic recovery across network changes. A new connection on a hotspot does not establish either.
- Evaluate retrieval on a real library. The [generated workload](../../crates/kernel/tests/foundation.rs) measures local work, not network or rendering time.
- Physical Android pairing through the Phase 3 Mac Devices sheet remains unverified. The earlier direct Wi-Fi result used a different harness; it does not exercise real photo/audio review or image recognition in the app.
- The vendored OpenSSL build targets macOS 14 and does not require Homebrew OpenSSL. That target and successful signing do not establish runtime compatibility on macOS 14; older macOS runtime coverage is unverified.
- The browser selection adapter and model-assisted retrieval remain [planning topics](../../docs/superpowers/plans/2026-12-27-personal-learning.md). Android cannot edit the mirrored library.

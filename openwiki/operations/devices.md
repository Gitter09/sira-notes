---
type: runbook
title: Pair and sync Android with a Mac
description: Build Android, pair on a trusted LAN, and recover failed transfers.
status: active
tags: [android, mac, pairing, recovery]
sources:
  - repo://scripts/build-android.sh#L1-L20
  - repo://docs/verification/android-mac.md#L5-L28
  - repo://crates/receiver/src/lib.rs#L241-L331
  - repo://android/app/src/main/java/local/learning/SyncPanel.kt#L73-L177
  - repo://android/app/src/main/java/local/learning/TransferWorker.kt#L57-L125
  - repo://android/app/src/androidTest/java/local/learning/TransferTest.kt#L12-L60
  - repo://crates/receiver/tests/android.rs#L1-L106
---

# Pair and sync Android with a Mac

[Wiki index](../index.md) · [Sync and privacy](../architecture/sync.md) · [Native clients](../reference/clients.md)

1. Run `./scripts/build-android.sh` from the repository root with Rust, the Android NDK and `cargo ndk` available. It generates Kotlin bindings and `arm64-v8a`/`x86_64` libraries. In `android/`, run `./gradlew :app:assembleDebug`. Install the debug build on your intended device for personal use. For automated verification, skip personal setup and use the [isolated build instructions](../../docs/verification/android-mac.md).
2. On a trusted LAN, set `LIB` to a private Mac library directory. Run `knowledge --library "$LIB" init` only for a new library. Start `knowledge --library "$LIB" receive --pair` in an interactive terminal. Keep the single-use enrollment private; it expires in five minutes.
3. Paste the enrollment into Android **Sync**. On Android 17, grant Local Network access; denial can look like a timeout. **Pair and send pending captures** authorizes sending every queued capture to that Mac. Confirm only the expected phone with `yes` in the Mac terminal.
4. Leave the receiver running, use **Sync now** and inspect `knowledge --library "$LIB" inbox --json`. On later runs, omit `--pair`; enable [mirror reads](../architecture/sync.md) only if intended.

If delivery remains pending, check permission, LAN reachability and the receiver. If only its address changed, use **Update address** with `https://IPv4:port`; don't re-pair just for an address change. If the TLS identity changed, verify the Mac before re-pairing. To revoke, stop the receiver and run `knowledge --library "$LIB" receive --revoke "$ORIGIN"` with the phone origin UUID. Forget the pairing on Android to clear its mirror without removing local captures.

Test with the isolated `deviceTest` APKs, never the personal app. With an empty verification app, authorized `adb`, selected `ANDROID_SERIAL`, Local Network access and `TEST_ADDRESS` set to the Mac LAN IPv4 address, run `cargo test -p receiver --test android -- --ignored --nocapture`. It exercises lost-ack replay, mirror reads, attachment fetch and backup/restore against a disposable library.

See the [library guide](../../docs/knowledge.md).

# Android capture verification — 2026-12-27

Physical CPH2649, Android 17 (API 37), arm64; Medium Phone API 37 arm64 emulator. Workspace not under Git. Debug APK SHA-256: `3d3fc007cb6a8a4c12105f981e133fb32a061e8507dcb246f94ed6739ca0ffdc` (personal app installed before test-only package isolation).

Run `./scripts/build-android.sh` at root; from `android/` run `./gradlew :app:assembleDebug :app:lintDebug :app:connectedDeviceTestAndroidTest`. Instrumentation uses the separate `app.sira.android.verification` application ID. Do not target or uninstall the personal library to reset fixtures.

- Rust workspace: 45 passing tests; formatting and Clippy passed. Backup and recovery tests used disposable libraries.
- Debug build and lint passed. Before the package rename, both devices passed all 21 tests via `adb shell am instrument -w local.learning.verification.test/androidx.test.runner.AndroidJUnitRunner` using the isolated APKs. These include synthetic photo and audio, reopened stores, repeated shares, rotation and separate OCR text persistence. They do not prove real microphone input or recognition quality.
- Physical URL timing, milliseconds from synthetic ACTION_SEND launch to save confirmation including automated Save: 790, 783, 669, 788, 793, 801, 789, 776, 789, 780. All below five seconds; excludes user interaction with the OS chooser.
- Emulator system picker: imported synthetic PNG via Downloads, saved, removed source and force-stopped. Reopened Inbox; retained SHA-256 `487b747be89a204fe18e667737f9715974dfad9ecf9626a5c67b2ecc7940ef49` matched the original.

The owner confirmed offline recording, capture and recovery on the phone.

## Android → Mac delivery

On Android 17 the physical CPH2649 needed the local network permission even with target SDK 36. With permission denied, the TCP connection timed out; after enabling it, the separate verification app completed a real Wi-Fi transfer. Only synthetic fixtures entered the disposable library. The personal app was upgraded in place, not enrolled. Debug APK SHA-256 `ebaaef620dfce16fffa36ebd15ac18716f395e71e1d2350012741e09dc86a4a8`.

- Rust workspace: 52 ordinary tests passed. Release CLI, fmt, Clippy, arm64 and x86-64 JNI, Android build and lint passed (24 lint warnings). Physical instrumentation reported `OK (23 tests)`; the hardware-only case was also explicitly run with the test receiver.
- The test receiver used an ephemeral TLS identity and approved the test key, not the personal Keychain or interactive terminal. The Android client rejected an incorrect server pin before successful enrollment. USB reverse transport completed in 1.68 seconds; direct Wi-Fi in 1.83 seconds. One simulated lost acknowledgment, one re-offer, six successful HTTP responses including enrollment. Exactly one Mac Inbox capture after replay and one after backup/restore. Restored SHA-256 values:
  - `photo` — `487b747be89a204fe18e667737f9715974dfad9ecf9626a5c67b2ecc7940ef49`
  - `audio` — `26e1cada3e2b7a85c5784e974f3e563ac7abd6dba50d6a13edb03f0b3fdc7e04`
- Run the hardware case with both isolated APKs installed, `adb` on PATH, `ANDROID_SERIAL` selected, local network permission granted, and `TEST_ADDRESS` set to the Mac LAN IPv4 address: `cargo test -p receiver --test android -- --ignored --nocapture`. Use only an empty verification app on a trusted network. It never targets the personal package.
- Android-hosted Wi-Fi hotspot: Mac Wi-Fi gateway matched the phone's hotspot interface. No reverse tunnel on the test port. Fresh enrollment, mixed upload, one lost-acknowledgment replay and restore passed in 1.90 seconds. One Inbox item, same two hashes. USB was used for test orchestration only. This verifies a fresh connection, not automatic rediscovery during a network switch.
- Interrupted uploads and process restart are covered by receiver and outbox tests, not physical mid-upload power loss. Peer isolation was excluded by the owner. Long-running background retries and interactive production Keychain approval remain unverified.

### Personal use

For a new Sira library, run `target/release/knowledge --library "$HOME/Sira" init` once. For an existing library, keep its original directory and skip initialization. Follow the [device guide](../../openwiki/operations/devices.md) for pairing and revocation. This historical test covered uploads; [offline reading](../knowledge.md#native-clients-and-offline-reading) now requires a separate grant.

#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
generated="$PWD/android/app/build/generated"
host_target="$PWD/android/app/build/rust-host"
case "$(uname -s)" in
    Darwin) host_library=liblearning_bridge.dylib ;;
    Linux) host_library=liblearning_bridge.so ;;
    *) printf 'Expected a macOS or Linux build host.\n' >&2; exit 1 ;;
esac
host=$(rustc -vV | sed -n 's/^host: //p')

cargo build --locked -p android-bridge --lib --target "$host" --target-dir "$host_target"
cargo run --locked -p android-bridge --features bindgen --bin uniffi-bindgen \
    --target "$host" --target-dir "$host_target" -- \
    generate --library "$host_target/$host/debug/$host_library" \
    --language kotlin --out-dir "$generated/uniffi" --no-format
cargo ndk -t arm64-v8a -t x86_64 -o "$generated/jniLibs" \
    build --locked --release -p android-bridge --lib

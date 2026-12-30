#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
tag=${1:?usage: bash scripts/package-android.sh vMAJOR.MINOR.PATCH}
part='(0|[1-9][0-9]{0,2})'
if ! [[ $tag =~ ^v(0|[1-9][0-9]{0,3})\.$part\.$part$ ]]; then
    echo 'Expected vMAJOR.MINOR.PATCH (minor and patch below 1000, no leading zeros)' >&2
    exit 1
fi
code=$((BASH_REMATCH[1]*1000000 + BASH_REMATCH[2]*1000 + BASH_REMATCH[3]))
if ((code < 2 || code > 2100000000)); then
    echo 'Android version code must be between 2 and 2100000000' >&2
    exit 1
fi
: "${SIRA_KEYSTORE:?Set the path to the private release keystore outside the checkout}"
: "${SIRA_KEY_ALIAS:?Set the release key alias}"
: "${SIRA_CERT_SHA256:?Set the expected signing certificate SHA-256 (lowercase hex)}"
tools=${ANDROID_HOME:?}/build-tools/37.0.0
[[ -f $SIRA_KEYSTORE && -x $tools/apksigner && $SIRA_CERT_SHA256 =~ ^[a-f0-9]{64}$ ]] || {
    echo 'Check keystore, expected fingerprint and Android build-tools 37.0.0' >&2
    exit 1
}
./scripts/build-android.sh >&2
./android/gradlew -p android -PsiraVersionName="${tag#v}" -PsiraVersionCode="$code" :app:lintRelease :app:assembleRelease >&2
out=$(mktemp -d)
name="sira-$tag.apk"
"$tools/apksigner" sign --ks "$SIRA_KEYSTORE" --ks-key-alias "$SIRA_KEY_ALIAS" --v4-signing-enabled false \
    --out "$out/$name" android/app/build/outputs/apk/release/app-release-unsigned.apk >&2
cd "$out"
cert=$("$tools/apksigner" verify --print-certs "$name" | sed -n 's/^.* certificate SHA-256 digest: //p' | sort -u)
if [[ $cert != "$SIRA_CERT_SHA256" ]]; then
    rm -f "$name"
    echo 'Unexpected signing certificate' >&2
    exit 1
fi
"$tools/zipalign" -c -P 16 4 "$name" >&2
"$tools/aapt" dump badging "$name" | grep -F "package: name='app.sira.android' versionCode='$code' versionName='${tag#v}'" >&2
shasum -a 256 "$name" > "$name.sha256"
shasum -a 256 -c "$name.sha256" >&2
printf '%s\n' "$out"

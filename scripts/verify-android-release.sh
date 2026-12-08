#!/usr/bin/env bash
set -euo pipefail
: "${ANDROID_HOME:?Android SDK is required}"
: "${KEYSTORE_PATH:?Release keystore is required}"
: "${KEYSTORE_PASSWORD:?Release keystore password is required}"
: "${KEY_ALIAS:?Release key alias is required}"
# Passwords stay in the environment, never command-line arguments or logs.
certificate=$(mktemp)
trap 'rm -f "$certificate"' EXIT
keytool -exportcert -keystore "$KEYSTORE_PATH" -storepass:env KEYSTORE_PASSWORD -alias "$KEY_ALIAS" -file "$certificate" >/dev/null
expected=$(sha256sum "$certificate" | cut -d' ' -f1)
apksigner=$(find "$ANDROID_HOME/build-tools" -name apksigner -type f | sort -V | tail -1)
test -x "$apksigner"
shopt -s nullglob
apks=(android/app/build/outputs/apk/release/*.apk)
[ "${#apks[@]}" = 4 ] || { echo 'Expected arm64, armv7, x86_64 and universal release APKs' >&2; exit 1; }
for apk in "${apks[@]}"; do
    report=$("$apksigner" verify --verbose --print-certs "$apk")
    actual=$(printf '%s\n' "$report" | sed -n 's/^Signer #1 certificate SHA-256 digest: //p')
    [ "$actual" = "$expected" ] || { echo "Wrong signing certificate: $apk" >&2; exit 1; }
    echo "Verified release signature: $(basename "$apk") ($actual)"
done

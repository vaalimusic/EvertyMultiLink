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
    report=$("$apksigner" verify --verbose --print-certs-pem "$apk")
    # Compare DER certificate bytes, independent of SDK-specific signer labels.
    actual=$(printf '%s\n' "$report" | python3 -c '
import base64, hashlib, re, sys
certificates = re.findall(r"-----BEGIN CERTIFICATE-----\s*(.*?)\s*-----END CERTIFICATE-----", sys.stdin.read(), re.S)
digests = {hashlib.sha256(base64.b64decode(re.sub(r"\s+", "", c), validate=True)).hexdigest() for c in certificates}
if not digests:
    raise SystemExit("apksigner returned no signing certificates")
print("\n".join(sorted(digests)))')
    [ "$actual" = "$expected" ] || { printf 'Wrong signing certificate: %s\nExpected: %s\nObserved: %s\n' "$apk" "$expected" "$actual" >&2; exit 1; }
    echo "Verified release signature: $(basename "$apk") ($actual)"
done

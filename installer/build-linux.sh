#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
  echo 'Run this script on x86_64 Linux (or the Linux GitHub Actions runner).' >&2; exit 1
fi
for tool in cargo curl python3 dpkg-deb rpmbuild sha256sum desktop-file-validate; do
  command -v "$tool" >/dev/null || { echo "Missing build tool: $tool" >&2; exit 1; }
done
version="$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "multilink-app"))')"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo 'Unsupported package version' >&2; exit 1; }
work="$root/artifacts/linux"
mkdir -p "$work/downloads"
download() {
  local url="$1" dest="$2" hash="$3"
  if ! test -f "$dest" || ! echo "$hash  $dest" | sha256sum -c - >/dev/null 2>&1; then
    curl -fL --retry 3 "$url" -o "$dest.partial"
    echo "$hash  $dest.partial" | sha256sum -c -
    mv "$dest.partial" "$dest"
  fi
}
core=mihomo-linux-amd64-compatible-v1.19.33.gz
source=mihomo-v1.19.33-source.zip
download "https://github.com/MetaCubeX/mihomo/releases/download/v1.19.33/$core" "$work/downloads/$core" 386508bfb1c72c43b6a0eda73708ecdce82546581b0ebcb16366c53757c622b6
download https://codeload.github.com/MetaCubeX/mihomo/zip/refs/tags/v1.19.33 "$work/downloads/$source" bb705aa873fc0e9db352fdc69b992c93fad5b310756e0e5f81194a0e0c108e21
cargo build --release --locked -p multilink-app --target x86_64-unknown-linux-gnu
stage="$(mktemp -d "$work/stage.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
install -Dm755 target/x86_64-unknown-linux-gnu/release/multilink-app "$stage/usr/lib/everty-multilink/multilink-app"
gzip -dc "$work/downloads/$core" > "$stage/usr/lib/everty-multilink/mihomo"
chmod 755 "$stage/usr/lib/everty-multilink/mihomo"
install -d "$stage/usr/bin"
cat > "$stage/usr/bin/everty-multilink" <<'EOF'
#!/bin/sh
exec /usr/lib/everty-multilink/multilink-app "$@"
EOF
chmod 755 "$stage/usr/bin/everty-multilink"
install -Dm644 installer/linux/ru.everty.multilink.desktop "$stage/usr/share/applications/ru.everty.multilink.desktop"
desktop-file-validate "$stage/usr/share/applications/ru.everty.multilink.desktop"
# Normalize the existing product logo rather than introduce a second visual identity.
python3 - "$stage/usr/share/icons/hicolor/512x512/apps/ru.everty.multilink.png" <<'PY'
import sys
from pathlib import Path
# logo.png is already a high-resolution PNG; icon themes may scale it at runtime.
p=Path(sys.argv[1]); p.parent.mkdir(parents=True, exist_ok=True); p.write_bytes(Path('logo.png').read_bytes())
PY
install -d "$stage/usr/share/doc/everty-multilink"
install -m644 LICENSE docs/linux.md installer/Third-party.txt assets/meta-rules-dat.LICENSE "$stage/usr/share/doc/everty-multilink/"
cp "$work/downloads/$source" "$stage/usr/share/doc/everty-multilink/"
python3 - "$work/downloads/$source" "$stage/usr/share/doc/everty-multilink/Mihomo.LICENSE.txt" <<'PY'
import sys,zipfile
from pathlib import Path
with zipfile.ZipFile(sys.argv[1]) as z: Path(sys.argv[2]).write_bytes(z.read('mihomo-1.19.33/LICENSE'))
PY
# RPM payload excludes Debian metadata.
mkdir -p "$work/rpmbuild/"{SOURCES,SPECS,BUILD,BUILDROOT,RPMS,SRPMS}
tar -czf "$work/rpmbuild/SOURCES/payload.tar.gz" -C "$stage" usr
sed "s/@VERSION@/$version/g" installer/linux/everty-multilink.spec.in > "$work/rpmbuild/SPECS/everty-multilink.spec"
rpmbuild -bb --define "_topdir $work/rpmbuild" --define '_build_id_links none' --define '__os_install_post %{nil}' "$work/rpmbuild/SPECS/everty-multilink.spec"
cp "$work/rpmbuild/RPMS/x86_64/everty-multilink-$version-1.x86_64.rpm" "$work/EvertyMultiLink-$version-linux-x86_64.rpm"
mkdir -p "$stage/DEBIAN"
cat > "$stage/DEBIAN/control" <<EOF
Package: everty-multilink
Version: $version
Architecture: amd64
Maintainer: Everty MultiLink
Section: net
Priority: optional
Depends: libc6 (>= 2.39), libgcc-s1, libstdc++6, libfontconfig1, libfreetype6, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libsecret-tools, zenity, xdg-utils, libcap2-bin
Recommends: gnome-keyring
Homepage: https://github.com/vaalimusic/EvertyMultiLink
Description: Everty MultiLink VPN desktop client
 Subscription import and traffic routing with the bundled Mihomo core.
EOF
install -m755 installer/linux/postinst "$stage/DEBIAN/postinst"
dpkg-deb --root-owner-group --build "$stage" "$work/EvertyMultiLink-$version-linux-x86_64.deb"
(cd "$work" && sha256sum "EvertyMultiLink-$version-linux-x86_64.deb" > "EvertyMultiLink-$version-linux-x86_64.deb.sha256" && sha256sum "EvertyMultiLink-$version-linux-x86_64.rpm" > "EvertyMultiLink-$version-linux-x86_64.rpm.sha256")
echo "Linux DEB/RPM packages: $work"

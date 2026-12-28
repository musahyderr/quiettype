#!/usr/bin/env bash
# Builds Quiet Type and packs it: a .dmg on macOS, a .deb on Linux.
# Run from the repository root after the build tools are set up (see README, "Build it yourself").
# The result goes to target/package with a SHA256SUMS.txt beside it.
set -euo pipefail
umask 022 # everyone who uses the computer must be able to read what is packed
root=$(pwd)
version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
# Keep build-machine folders (user name, home) out of the program, as the Windows build does.
# (The encoded form keeps folders with a space in their name in one piece.)
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=crates"$'\x1f'"--remap-path-prefix=$root=quiet-type"
cargo build --release --bin mello --locked --target-dir target/dist
bin=target/dist/release
out=target/package
rm -rf "$out"; mkdir -p "$out"
python3 -I scripts/notices.py "$out/THIRD-PARTY-NOTICES.txt"

# The engine for the Cohere voices and Tidy Up: llama.cpp's own release b13649, put in
# target/release/engine once by hand or by the build workflow.
engine=target/release/engine
[ -x "$engine/llama-server" ] || { echo "The engine is missing: $engine/llama-server" >&2; exit 1; }

# The program must know to look for its libraries beside itself, or it can't start once installed.
case "$(uname -s)" in
Darwin) otool -l "$bin/mello" | grep -A2 LC_RPATH | grep -q '@executable_path' ;;
Linux) readelf -d "$bin/mello" | grep -E 'RPATH|RUNPATH' | grep -q 'ORIGIN' ;;
esac || { echo "mello has no path to its own libraries (see build.rs)" >&2; exit 1; }

case "$(uname -s)" in
Darwin)
  app="$out/Quiet Type.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$bin/mello" "$bin"/*.dylib "$app/Contents/MacOS/"
  cp -R "$engine" "$app/Contents/MacOS/engine"
  cp LICENSE "$out/THIRD-PARTY-NOTICES.txt" "$app/Contents/Resources/"
  sed "s/VERSION/$version/g" installer/mac/Info.plist > "$app/Contents/Info.plist"
  icons="$out/QuietType.iconset"; mkdir -p "$icons"
  for s in 16 32 128 256 512; do
    sips -z $s $s assets/logo/quiet-type-1024.png --out "$icons/icon_${s}x${s}.png" >/dev/null
    sips -z $((s*2)) $((s*2)) assets/logo/quiet-type-1024.png --out "$icons/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$icons" -o "$app/Contents/Resources/QuietType.icns"
  rm -rf "$icons"
  # Not signed by Apple: an ad-hoc signature only, so macOS blocks the first open
  # until Open Anyway is clicked in System Settings > Privacy & Security.
  # The engine's files first: the app's signature covers theirs.
  find "$app/Contents/MacOS/engine" -type f -exec codesign --force --sign - {} \;
  codesign --force --deep --sign - "$app"
  codesign --verify --deep --strict "$app"
  # A disk image: open it and drag Quiet Type onto Applications.
  stage="$out/dmg"; mkdir -p "$stage"
  mv "$app" "$stage/"
  ln -s /Applications "$stage/Applications"
  file="QuietType-$version-mac-arm64.dmg"
  hdiutil create -volname "Quiet Type" -srcfolder "$stage" -ov -format UDZO "$out/$file"
  rm -rf "$stage"
  (cd "$out" && shasum -a 256 "$file" > SHA256SUMS.txt)
  ;;
Linux)
  # A .deb for Ubuntu, Debian, Mint and friends: double-click to install. It goes to
  # /opt/quiet-type with a menu entry; the libraries it needs come from the system.
  deb="$out/deb"
  mkdir -p "$deb/DEBIAN" "$deb/opt/quiet-type" "$deb/usr/bin" "$deb/usr/share/applications" "$deb/usr/share/pixmaps"
  cp "$bin/mello" "$deb/opt/quiet-type/quiet-type"
  cp "$bin"/*.so* "$deb/opt/quiet-type/"
  cp -R "$engine" "$deb/opt/quiet-type/engine"
  cp LICENSE "$out/THIRD-PARTY-NOTICES.txt" "$deb/opt/quiet-type/"
  ln -s /opt/quiet-type/quiet-type "$deb/usr/bin/quiet-type"
  cp installer/linux/quiet-type.desktop "$deb/usr/share/applications/"
  cp assets/logo/quiet-type-1024.png "$deb/usr/share/pixmaps/quiet-type.png"
  cat > "$deb/DEBIAN/control" <<CONTROL
Package: quiet-type
Version: $version
Architecture: amd64
Maintainer: musahyderr <291293247+musahyderr@users.noreply.github.com>
Homepage: https://github.com/musahyderr/quiettype
Section: utils
Priority: optional
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, libayatana-appindicator3-1, libasound2t64 | libasound2, libxdo3, libx11-6, libxi6, libxtst6, libgomp1, libssl3t64 | libssl3, libstdc++6
Recommends: libvulkan1
Description: Offline voice typing: hold a key, speak, let go
 Speech is turned into text on this computer; nothing you say is sent anywhere.
CONTROL
  file="quiet-type_${version}_amd64.deb"
  dpkg-deb --root-owner-group --build "$deb" "$out/$file"
  rm -rf "$deb"
  (cd "$out" && sha256sum "$file" > SHA256SUMS.txt)
  ;;
*) echo "This script packs for macOS or Linux only." >&2; exit 1 ;;
esac
ls -l "$out"

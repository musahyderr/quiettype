#!/usr/bin/env bash
# Builds Quiet Type and packs it: a zipped "Quiet Type.app" on macOS, a .tar.gz on Linux.
# Run from the repository root after the build tools are set up (see README, "Build it yourself").
# The result goes to target/package with a SHA256SUMS.txt beside it.
set -euo pipefail
root=$(pwd)
version=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
# Keep build-machine folders (user name, home) out of the program, as the Windows build does.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=crates --remap-path-prefix=$root=quiet-type"
cargo build --release --bin mello --locked --target-dir target/dist
bin=target/dist/release
out=target/package
rm -rf "$out"; mkdir -p "$out"
python3 -I scripts/notices.py "$out/THIRD-PARTY-NOTICES.txt"

case "$(uname -s)" in
Darwin)
  app="$out/Quiet Type.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$bin/mello" "$bin"/*.dylib "$app/Contents/MacOS/"
  cp LICENSE "$out/THIRD-PARTY-NOTICES.txt" "$app/Contents/Resources/"
  sed "s/VERSION/$version/g" installer/mac/Info.plist > "$app/Contents/Info.plist"
  icons="$out/QuietType.iconset"; mkdir -p "$icons"
  for s in 16 32 128 256 512; do
    sips -z $s $s assets/logo/quiet-type-1024.png --out "$icons/icon_${s}x${s}.png" >/dev/null
    sips -z $((s*2)) $((s*2)) assets/logo/quiet-type-1024.png --out "$icons/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$icons" -o "$app/Contents/Resources/QuietType.icns"
  rm -rf "$icons"
  # Not signed by Apple: an ad-hoc signature only, so macOS asks once (right-click > Open).
  codesign --force --deep --sign - "$app"
  file="QuietType-$version-mac-arm64.zip"
  (cd "$out" && ditto -c -k --keepParent "Quiet Type.app" "$file" && rm -rf "Quiet Type.app")
  (cd "$out" && shasum -a 256 "$file" > SHA256SUMS.txt)
  ;;
Linux)
  name="QuietType-$version-linux-x64"
  dir="$out/$name"
  mkdir -p "$dir"
  cp "$bin/mello" "$dir/quiet-type"
  cp "$bin"/*.so* "$dir/" 2>/dev/null || true
  cp installer/linux/quiet-type.desktop assets/logo/quiet-type-1024.png LICENSE "$out/THIRD-PARTY-NOTICES.txt" "$dir/"
  mv "$dir/quiet-type-1024.png" "$dir/quiet-type.png"
  tar -C "$out" -czf "$out/$name.tar.gz" "$name"
  rm -rf "$dir"
  (cd "$out" && sha256sum "$name.tar.gz" > SHA256SUMS.txt)
  ;;
*) echo "This script packs for macOS or Linux only." >&2; exit 1 ;;
esac
ls -l "$out"

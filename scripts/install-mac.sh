#!/bin/sh
# Installs Quiet Type on a Mac with one line in Terminal:
#   curl -fsSL https://raw.githubusercontent.com/musahyderr/quiettype/main/scripts/install-mac.sh | sh
# It downloads the latest release's .dmg from GitHub, checks its SHA-256 fingerprint against the
# release's SHA256SUMS.txt, copies Quiet Type into Applications and opens it.
# A file fetched this way isn't marked "from the internet", so macOS doesn't stop the first open.
set -eu
repo=musahyderr/quiettype
app="/Applications/Quiet Type.app"

[ "$(uname -s)" = Darwin ] || { echo "This installer is for macOS." >&2; exit 1; }
[ "$(uname -m)" = arm64 ] || { echo "Quiet Type needs a Mac with Apple silicon (M1 or newer)." >&2; exit 1; }

tag=$(curl -fsSL "https://api.github.com/repos/$repo/releases/latest" \
  | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)
[ -n "$tag" ] || { echo "Couldn't find the latest release." >&2; exit 1; }
file="QuietType-${tag#v}-mac-arm64.dmg"
base="https://github.com/$repo/releases/download/$tag"

tmp=$(mktemp -d)
trap 'hdiutil detach -quiet "$tmp/disk" 2>/dev/null || true; rm -rf "$tmp"' EXIT
echo "Downloading Quiet Type ${tag#v}..."
curl -fL --progress-bar -o "$tmp/$file" "$base/$file"
curl -fsSL -o "$tmp/SHA256SUMS.txt" "$base/SHA256SUMS.txt"
(cd "$tmp" && grep "  $file\$" SHA256SUMS.txt | shasum -a 256 -c -) \
  || { echo "The download doesn't match its fingerprint; nothing was installed." >&2; exit 1; }

hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/disk" "$tmp/$file"
# The new copy is put beside the old one and checked first. Only then do they change places, and
# if that fails the old one goes back: a full disk never leaves you without the app.
new="/Applications/.Quiet Type.new.app"
old="/Applications/.Quiet Type.old.app"
rm -rf "$new"
if ! ditto "$tmp/disk/Quiet Type.app" "$new" || ! codesign --verify --deep --strict "$new"; then
  rm -rf "$new"
  echo "Couldn't copy Quiet Type into Applications (is the disk full?). Nothing was changed." >&2
  exit 1
fi
pkill -f "^$app/Contents/MacOS/mello" 2>/dev/null || true
if [ -e "$app" ]; then rm -rf "$old"; mv "$app" "$old"; fi
if ! mv "$new" "$app"; then
  if [ -e "$old" ]; then mv "$old" "$app"; fi
  rm -rf "$new"
  echo "Couldn't put the new version in place; the one you had is back." >&2
  exit 1
fi
rm -rf "$old"
echo "Installed. Opening Quiet Type: allow the microphone, then tick it under"
echo "System Settings > Privacy & Security > Accessibility."
open "$app"
